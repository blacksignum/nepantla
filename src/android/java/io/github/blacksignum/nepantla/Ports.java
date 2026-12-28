// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.net.Uri;
import android.util.Log;
import android.webkit.WebMessage;
import android.webkit.WebMessagePort;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.security.SecureRandom;
import java.util.ArrayDeque;
import java.util.HashMap;
import java.util.IdentityHashMap;
import java.util.Map;

final class Ports {
    static final Object LOCK = new Object();
    static final int TEXT = 0, NONE = 3;
    private static final int CMD_PORT = 128;
    private static final int POST = 1, MESSAGE = 2, CLOSE = 3, FROM_PAGE = 1, DROPPED = 2;
    private static final int APP = 0x80000000, MAX_IDS = 4096;
    private static final byte[] EMPTY = new byte[0];
    private static final int[] NO_IDS = new int[0];
    private static final SecureRandom RANDOM = new SecureRandom();

    private final Sender sender;
    private final Map<Long, End> ends = new HashMap<>();
    private int posts, left;
    private boolean closed;
    private volatile boolean live;

    interface Sender {
        boolean command(int kind, int a, int b, byte[] bytes);
    }

    static final class End {
        final Ports where;
        final int id, tag, post;
        Object to;

        End(Ports where, int id, int tag, int post, Object to) {
            this.where = where;
            this.id = id;
            this.tag = tag;
            this.post = post;
            this.to = to;
            where.ends.put(key(id, tag), this);
        }

        void forget() {
            where.ends.remove(key(id, tag), this);
        }

        void lost() {
            forget();
            if (to instanceof Port) ((Port) to).far = null;
            if (to instanceof End) ((End) to).forget();
        }
    }

    Ports(Sender sender) {
        this.sender = sender;
    }

    private static long key(int id, int tag) {
        long n = id & 0xffffffffL;
        return (id & APP) != 0 ? n : (tag & 0xffffffffL) << 32 | n;
    }

    static Port[] ours(WebMessagePort[] given) {
        if (given == null) return new Port[0];
        Port[] ports = new Port[given.length];
        for (int i = 0; i < given.length; i++) {
            if (given[i] == null) throw new NullPointerException();
            ports[i] = (Port) given[i];
        }
        return ports;
    }

    WebMessagePort[] channel() {
        synchronized (LOCK) {
            if (closed) return null;
            Port a = new Port(), b = new Port();
            a.partner = b;
            b.partner = a;
            return new WebMessagePort[] {a, b};
        }
    }

    void post(WebMessage message, Uri targetOrigin) {
        String data = message.getData(), target = targetOrigin.toString();
        Port[] ports = ours(message.getPorts());
        synchronized (LOCK) {
            if (closed) {
                Log.w(Factory.TAG, "Application attempted to call on a destroyed WebView");
                return;
            }
            if (!live) return;
            Map<Port, Boolean> seen = new IdentityHashMap<>();
            for (Port p : ports) {
                if (p.closed || p.transferred || seen.put(p, true) != null)
                    throw new IllegalStateException("Port is already closed or transferred");
                if (p.started) throw new IllegalStateException("Port is already started");
            }
            for (Port p : ports) p.transferred = true;
            int post = ++posts;
            int[] ids = give(ports, post);
            if (command(POST, 0, TEXT, 0, post, "*".equals(target) ? "" : target, units(data == null ? "" : data), ids))
                forward(ports, ids, post);
            else
                lose(ports);
        }
    }

    void spoke() {
        if (!live) live = true;
    }

    boolean page(int last, boolean shown) {
        synchronized (LOCK) {
            live = shown;
            boolean had = last - left > 0;
            if (had) left = last;
            return had;
        }
    }

    void drained(int last) {
        synchronized (LOCK) {
            for (End e : ends.values().toArray(new End[0]))
                if (e.post - last <= 0) e.lost();
        }
    }

    void received(int tag, ByteBuffer b) {
        int op = b.getInt(), id = b.getInt(), kind = b.getInt(), n = b.getInt();
        byte[] data = new byte[n];
        b.get(data);
        int[] ids = new int[b.getInt()];
        for (int i = 0; i < ids.length; i++) {
            ids[i] = b.getInt();
            if (op == FROM_PAGE && (ids[i] & APP) != 0) throw new IllegalArgumentException("port " + ids[i] + " is not the page's");
        }
        synchronized (LOCK) {
            if (closed) return;
            if (op == DROPPED) {
                lost(key(id, tag));
                for (int k : ids) lost(key(k, tag));
                return;
            }
            if (op != FROM_PAGE) return;
            End at = ends.get(key(id, tag));
            Port[] ports = new Port[ids.length];
            for (int i = 0; i < ids.length; i++) {
                ports[i] = new Port();
                ports[i].far = new End(this, ids[i], tag, at != null ? at.post : left, ports[i]);
            }
            if (at == null) {
                lose(ports);
            } else if (at.to instanceof Port) {
                ((Port) at.to).receive(kind, kind == TEXT ? text(data) : data, ports);
            } else {
                End e = (End) at.to;
                e.where.command(MESSAGE, e.id, kind, e.tag, e.post, "", data, e.where.give(ports, e.post));
            }
        }
    }

    void close() {
        synchronized (LOCK) {
            closed = true;
            for (End e : ends.values().toArray(new End[0])) e.lost();
        }
    }

    static void send(Port from, int kind, String data, Port[] ports) {
        if (from.partner != null) {
            from.partner.receive(kind, data, moved(ports));
        } else if (from.far != null) {
            End e = from.far;
            int[] ids = e.where.give(ports, e.post);
            if (e.where.command(MESSAGE, e.id, kind, e.tag, e.post, "", units(data), ids))
                e.where.forward(ports, ids, e.post);
            else
                lose(ports);
        } else {
            lose(ports);
        }
    }

    static void shut(Port p) {
        ArrayDeque<Port> work = new ArrayDeque<>();
        work.add(p);
        while (!work.isEmpty()) {
            Port q = work.poll();
            if (q.partner != null) q.partner.partner = null;
            q.partner = null;
            End e = q.far;
            q.far = null;
            if (e != null) {
                e.forget();
                e.where.command(CLOSE, e.id, NONE, e.tag, e.post, "", EMPTY, NO_IDS);
            }
            while (!q.queue.isEmpty()) {
                for (Port c : (Port[]) q.queue.poll()[2]) {
                    c.transferred = true;
                    work.add(c);
                }
            }
        }
    }

    static void lose(Port[] ports) {
        for (Port p : ports) {
            p.transferred = true;
            shut(p);
        }
    }

    private static Port[] moved(Port[] ports) {
        Port[] fresh = new Port[ports.length];
        for (int i = 0; i < ports.length; i++) {
            Port p = ports[i], n = fresh[i] = new Port();
            n.partner = p.partner;
            if (n.partner != null) n.partner.partner = n;
            n.far = p.far;
            if (n.far != null) n.far.to = n;
            n.queue.addAll(p.queue);
            p.queue.clear();
            p.partner = null;
            p.far = null;
        }
        return fresh;
    }

    private int[] give(Port[] ports, int post) {
        int[] ids = new int[ports.length];
        for (int i = 0; i < ports.length; i++) {
            Port p = ports[i];
            int k = APP | RANDOM.nextInt();
            while (ends.containsKey(key(k, 0))) k = APP | RANDOM.nextInt();
            ids[i] = k;
            if (p.partner != null) {
                p.partner.far = new End(this, k, 0, post, p.partner);
                p.partner.partner = null;
            } else if (p.far != null) {
                p.far.to = new End(this, k, 0, post, p.far);
            }
            p.partner = null;
            p.far = null;
        }
        return ids;
    }

    private void forward(Port[] ports, int[] ids, int post) {
        ArrayDeque<Object[]> work = new ArrayDeque<>();
        work.add(new Object[] {ports, ids});
        while (!work.isEmpty()) {
            Object[] w = work.poll();
            Port[] from = (Port[]) w[0];
            int[] at = (int[]) w[1];
            for (int i = 0; i < from.length; i++) {
                while (!from[i].queue.isEmpty()) {
                    Object[] m = from[i].queue.poll();
                    Port[] carried = (Port[]) m[2];
                    int[] next = give(carried, post);
                    int kind = (Integer) m[0];
                    if (command(MESSAGE, at[i], kind, 0, post, "", kind == TEXT ? units((String) m[1]) : (byte[]) m[1], next))
                        work.add(new Object[] {carried, next});
                    else
                        lose(carried);
                }
                if (!ends.containsKey(key(at[i], 0))) command(CLOSE, at[i], NONE, 0, post, "", EMPTY, NO_IDS);
            }
        }
    }

    private void lost(long key) {
        End e = ends.get(key);
        if (e != null) e.lost();
    }

    private boolean command(int op, int id, int kind, int tag, int post, String target, byte[] data, int[] ids) {
        if (!closed && post - left > 0 && ids.length <= MAX_IDS
                && sender.command(CMD_PORT, op, id, encode(post, kind, tag, target, data, ids))) return true;
        for (int k : ids) lost(key(k, 0));
        return false;
    }

    private static byte[] encode(int post, int kind, int tag, String target, byte[] data, int[] ids) {
        byte[] t = target.getBytes(StandardCharsets.UTF_8);
        ByteBuffer b = ByteBuffer.allocate(24 + t.length + data.length + 4 * ids.length).order(ByteOrder.LITTLE_ENDIAN);
        b.putInt(post).putInt(kind).putInt(tag).putInt(t.length).put(t).putInt(data.length).put(data).putInt(4 * ids.length);
        for (int k : ids) b.putInt(k);
        return b.array();
    }

    static byte[] units(String s) {
        ByteBuffer b = ByteBuffer.allocate(2 * s.length()).order(ByteOrder.LITTLE_ENDIAN);
        b.asCharBuffer().put(s);
        return b.array();
    }

    static String text(byte[] d) {
        return ByteBuffer.wrap(d, 0, d.length & ~1).order(ByteOrder.LITTLE_ENDIAN).asCharBuffer().toString();
    }
}
