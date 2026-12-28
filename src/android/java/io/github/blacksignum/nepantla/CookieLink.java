// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.net.LocalSocket;
import android.net.LocalSocketAddress;
import android.os.Handler;
import android.os.Looper;
import android.os.StrictMode;
import android.os.SystemClock;
import android.system.ErrnoException;
import android.system.Os;
import android.system.OsConstants;
import android.system.StructPollfd;
import android.util.Log;
import android.util.SparseArray;
import android.webkit.ValueCallback;
import java.io.FileDescriptor;
import java.io.IOException;
import java.io.InterruptedIOException;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;

final class CookieLink {
    static final int SET = 1, GET = 2, REMOVE_SESSION = 3, REMOVE_ALL = 4, HAS = 5, FLUSH = 6, POLICY = 7, REMOVE_STORAGE = 8;
    static final String[] PATHS = {"/run/xdg/anhaven-window/nepantla-cookies.sock", "/run/xdg/anhaven-hub/nepantla-cookies.sock"};
    private static final int HEAD = 12, MAX_TEXT = 16 * 1024 * 1024, START_MS = 3000, RETRY_MS = 50;
    private static final int PATIENT_MS = 4000, HASTY_MS = 200, SETTLE_MS = 1000, SLOW_MS = 10000;

    private final Object order = new Object();
    private final SparseArray<Reply> waiting = new SparseArray<>();
    private final ArrayList<Reply> open = new ArrayList<>();
    private Handler watch;
    private boolean watching;
    private LocalSocket socket;
    private boolean ending;
    private byte[] policy;
    private int lastId;
    private volatile long patientUntil;
    private volatile int patience = PATIENT_MS;

    static final class Reply {
        final ValueCallback<Boolean> callback;
        final Handler handler;
        boolean sent;
        boolean done;
        int result;
        String text;
        int op;
        long since;
        boolean told;
        volatile String stage = "order";

        Reply(ValueCallback<Boolean> callback, Handler handler) {
            this.callback = callback;
            this.handler = handler;
        }
    }

    Reply call(int op, byte[] data) {
        Reply r = new Reply(null, null);
        long end = SystemClock.uptimeMillis() + patience;
        send(op, data, r, end);
        synchronized (this) {
            waitFor(r, end);
            if (!r.done) {
                patience = HASTY_MS;
                int i = waiting.indexOfValue(r);
                if (i >= 0) waiting.removeAt(i);
                Log.w(Factory.TAG, "cookies: no answer from Linux");
                over(r);
            }
        }
        return r;
    }

    void send(int op, byte[] data, Reply r) {
        send(op, data, r, SystemClock.uptimeMillis() + patience);
    }

    private void begin(int op, Reply r) {
        synchronized (open) {
            r.op = op;
            r.since = SystemClock.uptimeMillis();
            open.add(r);
            if (watching) return;
            watching = true;
            if (watch == null) watch = new Handler(Looper.getMainLooper());
            watch.postDelayed(look, SLOW_MS);
        }
    }

    private void over(Reply r) {
        synchronized (open) {
            if (open.remove(r) && r.told)
                Log.w(Factory.TAG, "cookies: request " + r.op + " over after " + (SystemClock.uptimeMillis() - r.since) + " ms");
        }
    }

    private final Runnable look = new Runnable() {
        @Override
        public void run() {
            synchronized (open) {
                long now = SystemClock.uptimeMillis();
                for (Reply r : open) {
                    if (r.told || now - r.since < SLOW_MS) continue;
                    r.told = true;
                    Log.w(Factory.TAG, "cookies: request " + r.op + " still open after " + (now - r.since) + " ms, stage " + r.stage + ", " + open.size() + " open");
                }
                watching = !open.isEmpty();
                if (watching) watch.postDelayed(this, SLOW_MS);
            }
        }
    };

    private void send(int op, byte[] data, Reply r, long end) {
        begin(op, r);
        StrictMode.ThreadPolicy rules = StrictMode.getThreadPolicy();
        StrictMode.setThreadPolicy(StrictMode.ThreadPolicy.LAX);
        try {
            synchronized (order) {
                for (int i = 0; i < 2; i++) {
                    r.stage = "connect";
                    LocalSocket s = connected(end);
                    if (s == null) continue;
                    r.stage = "write";
                    if (write(s, op, data, r, end)) return;
                }
            }
        } finally {
            StrictMode.setThreadPolicy(rules);
        }
        Log.w(Factory.TAG, "cookies: no Linux side");
        finish(r, 0, null);
    }

    void policy(int value) {
        byte[] data = ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(value).array();
        synchronized (order) {
            policy = data;
        }
        send(POLICY, data, new Reply(null, null));
    }

    void wake() {
        patientUntil = SystemClock.uptimeMillis() + START_MS;
        Thread t = new Thread("NepantlaCookiesWake") {
            @Override
            public void run() {
                do {
                    synchronized (order) {
                        if (connected(0) != null) return;
                    }
                    SystemClock.sleep(RETRY_MS);
                } while (SystemClock.uptimeMillis() < patientUntil);
            }
        };
        t.setDaemon(true);
        t.start();
    }

    void settle() {
        byte[] again;
        synchronized (order) {
            synchronized (this) {
                again = socket == null ? policy : null;
            }
        }
        if (again != null) send(POLICY, again, new Reply(null, null));
        synchronized (this) {
            if (waiting.size() == 0) return;
            Reply last = waiting.valueAt(waiting.size() - 1);
            waitFor(last, SystemClock.uptimeMillis() + Math.min(patience, SETTLE_MS));
            if (!last.done) patience = HASTY_MS;
        }
    }

    private void waitFor(Reply r, long end) {
        boolean interrupted = false;
        for (long left; !r.done && (left = end - SystemClock.uptimeMillis()) > 0; ) {
            try {
                wait(left);
            } catch (InterruptedException e) {
                interrupted = true;
            }
        }
        if (interrupted) Thread.currentThread().interrupt();
    }

    private LocalSocket connected(long limit) {
        synchronized (this) {
            for (long left; ending && (left = limit - SystemClock.uptimeMillis()) > 0; ) {
                try {
                    wait(left);
                } catch (InterruptedException e) {
                    Thread.currentThread().interrupt();
                    return null;
                }
            }
            if (ending) return null;
            if (socket != null) return socket;
        }
        byte[] hello = Profile.hello;
        if (hello == null) return null;
        long end = Math.min(limit, patientUntil);
        while (true) {
            for (String path : PATHS) {
                LocalSocket s = new LocalSocket(LocalSocket.SOCKET_STREAM);
                try {
                    s.connect(new LocalSocketAddress(path, LocalSocketAddress.Namespace.FILESYSTEM));
                    FileDescriptor fd = s.getFileDescriptor();
                    int flags = Os.fcntlInt(fd, OsConstants.F_GETFL, 0);
                    Os.fcntlInt(fd, OsConstants.F_SETFL, flags | OsConstants.O_NONBLOCK);
                    transfer(fd, ByteBuffer.wrap(hello), true, SystemClock.uptimeMillis() + RETRY_MS);
                } catch (IOException | ErrnoException e) {
                    quiet(s);
                    continue;
                }
                start(s);
                return policy == null || write(s, POLICY, policy, new Reply(null, null), SystemClock.uptimeMillis() + HASTY_MS) ? s : null;
            }
            if (SystemClock.uptimeMillis() >= end) return null;
            SystemClock.sleep(RETRY_MS);
        }
    }

    private void start(final LocalSocket s) {
        synchronized (this) {
            socket = s;
        }
        Thread t = new Thread("NepantlaCookies") {
            @Override
            public void run() {
                try {
                    while (receive(s)) patience = PATIENT_MS;
                } catch (IOException | ErrnoException | RuntimeException e) {
                    Log.w(Factory.TAG, "cookies: " + e);
                }
                drop(s);
                synchronized (order) {
                    quiet(s);
                }
            }
        };
        t.setDaemon(true);
        t.start();
    }

    private boolean write(LocalSocket s, int op, byte[] data, Reply r, long end) {
        ByteBuffer out = ByteBuffer.allocate(HEAD + data.length).order(ByteOrder.LITTLE_ENDIAN);
        int id;
        synchronized (this) {
            if (socket != s || ending) return false;
            id = ++lastId;
            waiting.put(id, r);
        }
        out.putInt(data.length).putInt(id).putInt(op).put(data).flip();
        try {
            transfer(s.getFileDescriptor(), out, true, end);
            synchronized (this) {
                r.sent = r.done || waiting.get(id) == r;
                if (!r.done) r.stage = "answer";
                return r.sent;
            }
        } catch (IOException | ErrnoException e) {
            Log.w(Factory.TAG, "cookies: " + e);
            if (e instanceof IOException) patience = HASTY_MS;
        }
        synchronized (this) {
            waiting.remove(id);
            ending = socket == s;
        }
        try {
            Os.shutdown(s.getFileDescriptor(), OsConstants.SHUT_WR);
        } catch (ErrnoException e) {
            Log.i(Factory.TAG, "cookies: already closed: " + e);
        }
        return false;
    }

    private boolean receive(LocalSocket s) throws IOException, ErrnoException {
        ByteBuffer head = ByteBuffer.allocate(HEAD).order(ByteOrder.LITTLE_ENDIAN);
        if (!transfer(s.getFileDescriptor(), head, false, 0)) return false;
        int size = head.getInt(0), id = head.getInt(4), result = head.getInt(8);
        if (size < 0 || size > MAX_TEXT) throw new IOException("answer of " + size + " bytes");
        ByteBuffer text = ByteBuffer.allocate(size);
        if (!transfer(s.getFileDescriptor(), text, false, 0)) return false;
        String answer = new String(text.array(), StandardCharsets.UTF_8);
        synchronized (this) {
            Reply r = waiting.get(id);
            waiting.remove(id);
            if (r != null) finish(r, result, answer);
        }
        return true;
    }

    private static boolean transfer(FileDescriptor fd, ByteBuffer b, boolean write, long end) throws IOException, ErrnoException {
        while (b.hasRemaining()) {
            try {
                int n = write ? Os.write(fd, b) : Os.read(fd, b);
                if (n <= 0 && !write) return false;
            } catch (InterruptedIOException e) {
                continue;
            } catch (ErrnoException e) {
                if (e.errno == OsConstants.EINTR) continue;
                if (e.errno == OsConstants.ECONNRESET && !write) return false;
                if (e.errno != OsConstants.EAGAIN) throw e;
                long left = write ? end - SystemClock.uptimeMillis() : -1;
                StructPollfd p = new StructPollfd();
                p.fd = fd;
                p.events = (short) (write ? OsConstants.POLLOUT : OsConstants.POLLIN);
                if (write && left <= 0 || Os.poll(new StructPollfd[] {p}, (int) left) == 0) throw new IOException("Linux not reading");
            }
        }
        return true;
    }

    private void finish(final Reply r, int result, String text) {
        synchronized (this) {
            r.result = result;
            r.text = text;
            r.done = true;
            notifyAll();
        }
        over(r);
        if (r.callback == null) return;
        final boolean ok = result != 0;
        r.handler.post(new Runnable() {
            @Override
            public void run() {
                r.callback.onReceiveValue(ok);
            }
        });
    }

    private void drop(LocalSocket s) {
        SparseArray<Reply> lost;
        synchronized (this) {
            if (socket != s) return;
            socket = null;
            ending = false;
            lost = waiting.clone();
            waiting.clear();
            notifyAll();
        }
        for (int i = 0; i < lost.size(); i++)
            if (lost.valueAt(i).sent) finish(lost.valueAt(i), 0, null);
    }

    private static void quiet(LocalSocket s) {
        try {
            s.close();
        } catch (IOException e) {
            Log.w(Factory.TAG, "cookies: " + e);
        }
    }
}
