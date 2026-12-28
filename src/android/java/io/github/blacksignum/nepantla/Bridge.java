// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.os.Handler;
import android.os.HandlerThread;
import android.os.MessageQueue;
import android.os.ParcelFileDescriptor;
import android.os.SystemClock;
import android.system.ErrnoException;
import android.system.Os;
import android.system.OsConstants;
import android.system.StructPollfd;
import android.util.Log;
import android.util.SparseArray;
import android.webkit.JavascriptInterface;
import android.webkit.ValueCallback;
import java.io.FileDescriptor;
import java.io.IOException;
import java.io.InterruptedIOException;
import java.lang.ref.WeakReference;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.CharBuffer;
import java.nio.charset.CharacterCodingException;
import java.nio.charset.CodingErrorAction;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;

final class Bridge {
    private static final int CALL = 1, RELEASE = 2, GONE = 3, RESULT = 4, NAV = 5, PORT = 128, LISTEN = 129;
    private static final int OK = 0, THREW = 1, NO_METHOD = 2, INCOMPATIBLE = 4;
    private static final int KNOWN = -1, HEAD = 12, MAX_FRAME = 64 * 1024 * 1024, SMALL = 8192, KEEP = 1024 * 1024;
    private static final int CALLS = 0, RESULTS = 1, MAX_PEERS = 32, SEND_TIMEOUT_MS = 10000;
    private static final byte[] REPLACEMENT = {(byte) 0xef, (byte) 0xbf, (byte) 0xbd};
    private static final Map<Class<?>, Shape> SHAPES = new HashMap<>();
    private static int lastShape;
    private static final Handler[] THREADS = new Handler[2];

    private final Handler ui;
    private final Guard guard;
    private final Map<String, Entry> names = new TreeMap<>();
    private final Map<Object, Entry> known = new IdentityHashMap<>();
    private final SparseArray<Entry> objects = new SparseArray<>();
    private final Map<Peer, SparseArray<Document>> peers = new IdentityHashMap<>();
    private final SparseArray<ValueCallback<String>> waiting = new SparseArray<>();
    private List<Entry> retired = new ArrayList<>(), older = new ArrayList<>();
    private int lastId, lastScript;
    private boolean closed;

    private static final class Shape {
        final int id;
        final Map<String, List<Method>> methods = new TreeMap<>();

        Shape(Class<?> c, int id) {
            this.id = id;
            for (Method m : c.getMethods()) {
                if (!m.isAnnotationPresent(JavascriptInterface.class)) continue;
                m.setAccessible(true);
                List<Method> same = methods.get(m.getName());
                if (same == null) methods.put(m.getName(), same = new ArrayList<>(1));
                same.add(m);
            }
        }

        Method find(String name, int count) {
            List<Method> same = methods.get(name);
            if (same == null) return null;
            for (Method m : same) if (m.getParameterTypes().length == count) return m;
            return null;
        }
    }

    private static final class Entry {
        final int id;
        final Object target;
        final Shape shape;
        int named, held, retired;

        Entry(int id, Object target) {
            this.id = id;
            this.target = target;
            shape = shape(target.getClass());
        }
    }

    private static final class Document {
        final Map<Entry, Integer> held = new IdentityHashMap<>();
        final Map<Shape, Boolean> described = new IdentityHashMap<>();
    }

    interface Guard {
        boolean overrides(String url, int flags);

        void port(int document, ByteBuffer b);

        void spoke();

        void heard(int document, ByteBuffer b);
    }

    Bridge(Handler ui, Guard guard) {
        this.ui = ui;
        this.guard = guard;
    }

    private static Shape shape(Class<?> c) {
        synchronized (SHAPES) {
            Shape s = SHAPES.get(c);
            if (s == null) SHAPES.put(c, s = new Shape(c, ++lastShape));
            return s;
        }
    }

    private static synchronized Handler thread(int kind) {
        if (THREADS[kind] == null) {
            HandlerThread t = new HandlerThread(kind == CALLS ? "JavaBridge" : "NepantlaResults");
            t.start();
            THREADS[kind] = new Handler(t.getLooper());
        }
        return THREADS[kind];
    }

    synchronized byte[] add(Object target, String name) {
        if (closed || target == null || name == null) return null;
        Entry old = names.get(name);
        if (old != null && old.target == target) return null;
        if (old != null) unname(old);
        Entry e = entry(target);
        e.named++;
        names.put(name, e);
        return describe();
    }

    synchronized byte[] remove(String name) {
        Entry old = name == null ? null : names.remove(name);
        if (closed || old == null) return null;
        unname(old);
        return describe();
    }

    private void unname(Entry e) {
        if (--e.named > 0 || retired.contains(e)) return;
        e.retired++;
        retired.add(e);
    }

    synchronized void newPage() {
        List<Entry> gone = older;
        older = retired;
        retired = new ArrayList<>();
        for (Entry e : gone) {
            e.retired--;
            forget(e);
        }
    }

    private Entry entry(Object target) {
        Entry e = known.get(target);
        if (e == null) {
            e = new Entry(++lastId, target);
            known.put(target, e);
            objects.put(e.id, e);
        }
        return e;
    }

    private void forget(Entry e) {
        if (e.named > 0 || e.held > 0 || e.retired > 0) return;
        known.remove(e.target);
        objects.remove(e.id);
    }

    private byte[] describe() {
        if (names.isEmpty()) return new byte[0];
        StringBuilder b = new StringBuilder("[");
        for (Map.Entry<String, Entry> n : names.entrySet()) {
            if (b.length() > 1) b.append(',');
            b.append('[');
            quote(b, n.getKey());
            b.append(',').append(n.getValue().id).append(",[");
            boolean first = true;
            for (String m : n.getValue().shape.methods.keySet()) {
                if (!first) b.append(',');
                first = false;
                quote(b, m);
            }
            b.append("]]");
        }
        return b.append(']').toString().getBytes(StandardCharsets.US_ASCII);
    }

    private static void quote(StringBuilder b, String s) {
        b.append('"');
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (c >= ' ' && c < 0x7f && c != '"' && c != '\\')
                b.append(c);
            else
                b.append(String.format("\\u%04x", (int) c));
        }
        b.append('"');
    }

    synchronized int expect(ValueCallback<String> callback) {
        if (callback == null) return 0;
        if (++lastScript <= 0) lastScript = 1;
        waiting.put(lastScript, callback);
        return lastScript;
    }

    void answer(final int id, final String text) {
        final ValueCallback<String> callback;
        synchronized (this) {
            callback = waiting.get(id);
            waiting.remove(id);
        }
        if (callback == null) return;
        ui.post(new Runnable() {
            @Override
            public void run() {
                synchronized (Bridge.this) {
                    if (closed) return;
                }
                callback.onReceiveValue(text);
            }
        });
    }

    void lost(int last) {
        List<Integer> ids = new ArrayList<>();
        synchronized (this) {
            for (int i = 0; i < waiting.size(); i++) if (waiting.keyAt(i) <= last) ids.add(waiting.keyAt(i));
        }
        for (int id : ids) answer(id, "null");
    }

    void adopt(int fd, int kind) {
        ParcelFileDescriptor socket = ParcelFileDescriptor.adoptFd(fd);
        try {
            int flags = Os.fcntlInt(socket.getFileDescriptor(), OsConstants.F_GETFL, 0);
            Os.fcntlInt(socket.getFileDescriptor(), OsConstants.F_SETFL, flags | OsConstants.O_NONBLOCK);
        } catch (ErrnoException e) {
            Log.w(Factory.TAG, "page socket unusable: " + e);
            quiet(socket);
            return;
        }
        Peer p = new Peer(this, socket, kind == RESULTS ? RESULTS : CALLS);
        synchronized (this) {
            if (!closed && peers.size() < MAX_PEERS) {
                peers.put(p, new SparseArray<Document>());
                thread(p.kind).getLooper().getQueue().addOnFileDescriptorEventListener(socket.getFileDescriptor(),
                        MessageQueue.OnFileDescriptorEventListener.EVENT_INPUT, p);
                return;
            }
        }
        quiet(socket);
    }

    void close() {
        synchronized (this) {
            closed = true;
            waiting.clear();
            names.clear();
            retired.clear();
            older.clear();
            known.clear();
            objects.clear();
            for (Peer p : peers.keySet()) {
                try {
                    Os.shutdown(p.socket.getFileDescriptor(), OsConstants.SHUT_RDWR);
                } catch (ErrnoException e) {
                    Log.i(Factory.TAG, "page socket already closed: " + e);
                }
            }
        }
    }

    @Override
    protected void finalize() throws Throwable {
        try {
            close();
        } finally {
            super.finalize();
        }
    }

    private static void quiet(ParcelFileDescriptor socket) {
        try {
            socket.close();
        } catch (IOException e) {
            Log.w(Factory.TAG, "page socket: " + e);
        }
    }

    static byte[] utf8(String s) {
        for (int i = 0; i < s.length(); i++) {
            if (!Character.isSurrogate(s.charAt(i))) continue;
            try {
                ByteBuffer b = StandardCharsets.UTF_8.newEncoder().onMalformedInput(CodingErrorAction.REPLACE)
                        .replaceWith(REPLACEMENT).encode(CharBuffer.wrap(s));
                byte[] exact = new byte[b.remaining()];
                b.get(exact);
                return exact;
            } catch (CharacterCodingException e) {
                break;
            }
        }
        return s.getBytes(StandardCharsets.UTF_8);
    }

    private void frame(Peer p, int op, int document, ByteBuffer b) throws ErrnoException, IOException {
        if ((op == RESULT || op == PORT || op == LISTEN) != (p.kind == RESULTS))
            throw new IOException("message " + op + " on the wrong socket");
        switch (op) {
            case CALL:
                guard.spoke();
                call(p, document, b);
                break;
            case RELEASE:
                release(p, document, b.getInt(), b.getInt());
                break;
            case GONE:
                synchronized (this) {
                    SparseArray<Document> documents = peers.get(p);
                    if (documents == null) break;
                    drop(documents.get(document));
                    documents.remove(document);
                }
                break;
            case NAV:
                ask(p, b.getInt(), bytes(b, b.remaining()));
                break;
            case PORT:
                guard.port(document, b);
                break;
            case LISTEN:
                guard.heard(document, b);
                break;
            case RESULT:
                int id = b.getInt();
                String text = "null";
                try {
                    if (b.getInt() != 0) text = bytes(b, b.remaining());
                } catch (OutOfMemoryError e) {
                    Log.w(Factory.TAG, "result of " + b.remaining() + " bytes dropped: " + e);
                }
                answer(id, text);
                break;
            default:
                throw new IOException("message " + op);
        }
    }

    private void ask(final Peer p, final int flags, final String url) {
        ui.post(new Runnable() {
            @Override
            public void run() {
                final boolean stop = guard.overrides(url, flags);
                thread(p.kind).post(new Runnable() {
                    @Override
                    public void run() {
                        try {
                            p.send(new byte[] {(byte) (stop ? 1 : 0)});
                        } catch (ErrnoException | IOException e) {
                            Log.i(Factory.TAG, "page left before the answer: " + e);
                        }
                    }
                });
            }
        });
    }

    private void call(Peer p, int document, ByteBuffer b) throws ErrnoException, IOException {
        Entry e;
        Object[] a;
        String name;
        synchronized (this) {
            e = objects.get(b.getInt());
            name = bytes(b, b.getInt());
            a = values(b, b.getInt(), true);
        }
        if (e == null) {
            p.send(new byte[] {OK, 1});
            return;
        }
        Method m = e.shape.find(name, a.length);
        if (m == null) {
            p.send(new byte[] {NO_METHOD});
            return;
        }
        Class<?> type = m.getReturnType();
        Object result = null;
        try {
            Class<?>[] types = m.getParameterTypes();
            for (int i = 0; i < a.length; i++) a[i] = Coerce.argument(types[i], a[i]);
            if (!type.isArray()) result = m.invoke(e.target, a);
        } catch (Coerce.Incompatible x) {
            p.send(new byte[] {INCOMPATIBLE});
            return;
        } catch (InvocationTargetException x) {
            Log.w(Factory.TAG, "exception in an app interface: " + x.getCause().getClass().getSimpleName());
            p.send(new byte[] {THREW});
            return;
        } catch (IllegalAccessException x) {
            Log.w(Factory.TAG, "app interface not called: " + x.getClass().getSimpleName());
            p.send(new byte[] {THREW});
            return;
        }
        p.send(reply(p, document, type, result));
    }

    private byte[] reply(Peer p, int document, Class<?> type, Object v) {
        if (type == void.class || type.isArray()) return new byte[] {OK, 0};
        if (type == String.class) {
            if (v == null) return new byte[] {OK, 0};
            byte[] text = utf8((String) v);
            return buffer(6 + text.length, 4).putInt(text.length).put(text).array();
        }
        if (type == boolean.class) return new byte[] {OK, 2, (byte) ((Boolean) v ? 1 : 0)};
        if (type.isPrimitive()) {
            double d = v instanceof Character ? (Character) v : ((Number) v).doubleValue();
            return buffer(10, 3).putDouble(d).array();
        }
        if (v == null) return new byte[] {OK, 1};
        synchronized (this) {
            SparseArray<Document> documents = peers.get(p);
            if (closed || documents == null) return new byte[] {OK, 1};
            Entry e = entry(v);
            Document d = documents.get(document);
            if (d == null) documents.put(document, d = new Document());
            Integer held = d.held.get(e);
            d.held.put(e, held == null ? 1 : held + 1);
            e.held++;
            if (d.described.put(e.shape, Boolean.TRUE) != null)
                return buffer(14, 6).putInt(e.id).putInt(e.shape.id).putInt(KNOWN).array();
            List<byte[]> all = new ArrayList<>();
            int size = 14;
            for (String m : e.shape.methods.keySet()) {
                byte[] text = utf8(m);
                all.add(text);
                size += 4 + text.length;
            }
            ByteBuffer b = buffer(size, 6).putInt(e.id).putInt(e.shape.id).putInt(all.size());
            for (byte[] text : all) b.putInt(text.length).put(text);
            return b.array();
        }
    }

    private static ByteBuffer buffer(int size, int tag) {
        return ByteBuffer.allocate(size).order(ByteOrder.LITTLE_ENDIAN).put((byte) OK).put((byte) tag);
    }

    private Object[] values(ByteBuffer b, int count, boolean top) {
        if (count < 0 || count > b.remaining()) throw new IllegalArgumentException("values");
        Object[] v = new Object[count];
        for (int i = 0; i < count; i++) v[i] = value(b, top);
        return v;
    }

    private Object value(ByteBuffer b, boolean top) {
        int tag = b.get();
        switch (tag) {
            case 0:
                return Coerce.UNDEFINED;
            case 1:
                return null;
            case 2:
                return b.get() != 0;
            case 3:
                double d = b.getDouble();
                int n = (int) d;
                if (n == d && (n != 0 || 1 / d > 0)) return (long) n;
                return d;
            case 4:
                return bytes(b, b.getInt());
            case 5:
                if (!top) throw new IllegalArgumentException("list in a list");
                return values(b, b.getInt(), false);
            case 6:
                Entry e = objects.get(b.getInt());
                return new Coerce.Reference(e == null ? null : e.target);
            case 7:
                return Coerce.OBJECT;
            case 8:
                return b.getInt() & 0xffffffffL;
            case 9:
                return b.getDouble();
            default:
                throw new IllegalArgumentException("value " + tag);
        }
    }

    private static String bytes(ByteBuffer b, int size) {
        if (size < 0 || size > b.remaining()) throw new IllegalArgumentException("text");
        String s = new String(b.array(), b.arrayOffset() + b.position(), size, StandardCharsets.UTF_8);
        b.position(b.position() + size);
        return s;
    }

    private synchronized void release(Peer p, int document, int id, int count) {
        SparseArray<Document> documents = peers.get(p);
        Document d = documents == null ? null : documents.get(document);
        Entry e = objects.get(id);
        Integer held = d == null || e == null ? null : d.held.get(e);
        if (held == null || count <= 0) return;
        int n = Math.min(held, count);
        if (n == held)
            d.held.remove(e);
        else
            d.held.put(e, held - n);
        e.held -= n;
        forget(e);
    }

    private void drop(Document d) {
        if (d == null) return;
        for (Map.Entry<Entry, Integer> h : d.held.entrySet()) {
            h.getKey().held -= h.getValue();
            forget(h.getKey());
        }
        d.held.clear();
    }

    private synchronized void left(Peer p) {
        SparseArray<Document> documents = peers.remove(p);
        for (int i = 0; documents != null && i < documents.size(); i++) drop(documents.valueAt(i));
    }

    private static final class Peer implements MessageQueue.OnFileDescriptorEventListener {
        final ParcelFileDescriptor socket;
        final int kind;
        private final WeakReference<Bridge> owner;
        private ByteBuffer in = ByteBuffer.allocate(SMALL).order(ByteOrder.LITTLE_ENDIAN);

        Peer(Bridge bridge, ParcelFileDescriptor socket, int kind) {
            owner = new WeakReference<>(bridge);
            this.socket = socket;
            this.kind = kind;
        }

        @Override
        public int onFileDescriptorEvents(FileDescriptor fd, int events) {
            Bridge bridge = owner.get();
            try {
                if (bridge != null && receive(bridge)) return EVENT_INPUT;
            } catch (Throwable e) {
                Log.w(Factory.TAG, "page socket dropped: " + e);
            }
            if (bridge != null) bridge.left(this);
            thread(kind).post(new Runnable() {
                @Override
                public void run() {
                    quiet(socket);
                }
            });
            return 0;
        }

        private boolean receive(Bridge bridge) throws ErrnoException, IOException {
            int n;
            try {
                n = Os.read(socket.getFileDescriptor(), in);
            } catch (InterruptedIOException e) {
                return true;
            } catch (ErrnoException e) {
                if (e.errno == OsConstants.EAGAIN || e.errno == OsConstants.EINTR) return true;
                if (e.errno == OsConstants.ECONNRESET) return false;
                throw e;
            }
            if (n <= 0) return false;
            in.flip();
            int need = 0;
            while (in.remaining() >= HEAD) {
                int at = in.position(), size = in.getInt(at);
                if (size < 0 || size > MAX_FRAME) throw new IOException("frame of " + size + " bytes");
                need = HEAD + size;
                if (in.remaining() < need) break;
                int op = in.getInt(at + 4), document = in.getInt(at + 8), limit = in.limit();
                in.position(at + HEAD).limit(at + need);
                bridge.frame(this, op, document, in.slice().order(ByteOrder.LITTLE_ENDIAN));
                in.limit(limit).position(at + need);
                need = 0;
            }
            in.compact();
            if (!in.hasRemaining())
                resize(Math.min(need, 2 * in.capacity()));
            else if (in.position() == 0 && in.capacity() > KEEP)
                resize(SMALL);
            return true;
        }

        private void resize(int size) {
            in.flip();
            in = ByteBuffer.allocate(size).order(ByteOrder.LITTLE_ENDIAN).put(in);
        }

        void send(byte[] text) throws ErrnoException, IOException {
            FileDescriptor fd = socket.getFileDescriptor();
            ByteBuffer out = ByteBuffer.allocate(4 + text.length).order(ByteOrder.LITTLE_ENDIAN);
            out.putInt(text.length).put(text).flip();
            long end = SystemClock.uptimeMillis() + SEND_TIMEOUT_MS;
            while (out.hasRemaining()) {
                try {
                    Os.write(fd, out);
                } catch (InterruptedIOException e) {
                    continue;
                } catch (ErrnoException e) {
                    if (e.errno == OsConstants.EINTR) continue;
                    if (e.errno != OsConstants.EAGAIN) throw e;
                    long left = end - SystemClock.uptimeMillis();
                    StructPollfd p = new StructPollfd();
                    p.fd = fd;
                    p.events = (short) OsConstants.POLLOUT;
                    if (left <= 0 || Os.poll(new StructPollfd[] {p}, (int) left) == 0)
                        throw new IOException("page not reading");
                }
            }
        }
    }
}
