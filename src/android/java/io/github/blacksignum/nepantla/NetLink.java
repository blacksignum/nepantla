// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.Manifest;
import android.app.Application;
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.SystemClock;
import android.security.NetworkSecurityPolicy;
import android.util.Log;
import android.util.SparseArray;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.util.LinkedList;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.ThreadFactory;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.concurrent.TimeUnit;

final class NetLink {
    private static final int CLEARTEXT = 1, BLOCKED = 2, SUPPLY = 4, PICK = 8, JUDGE = 16, FORGET = 35, MAX_JUDGES = 4, NO_PERMISSION = 5, NO_CLEARTEXT = 6, FAILED = 7;
    private static final int WORKERS = 1 << 24;
    private static final int MAX_DIALS = 64, REST_S = 10, RETRY_MS = 50, MAX_RETRY_MS = 2000;
    static final NetLink INSTANCE = new NetLink();

    private final ThreadPoolExecutor judges = new ThreadPoolExecutor(MAX_JUDGES, MAX_JUDGES, REST_S, TimeUnit.SECONDS,
            new LinkedBlockingQueue<Runnable>());
    private final ThreadPoolExecutor dialers = new ThreadPoolExecutor(MAX_DIALS, MAX_DIALS, REST_S, TimeUnit.SECONDS,
            new LinkedBlockingQueue<Runnable>(), new ThreadFactory() {
                @Override
                public Thread newThread(Runnable r) {
                    Thread t = new Thread(r, "NepantlaDial");
                    t.setDaemon(true);
                    return t;
                }
            });
    private Application app;
    private int views, blocking, pause;
    private boolean started;
    private volatile RequestChannel current;

    private NetLink() {
        dialers.allowCoreThreadTimeOut(true);
        judges.allowCoreThreadTimeOut(true);
    }

    private static final class RequestChannel {
        final SparseArray<ByteBuffer> dialing = new SparseArray<>();
        private final LinkedList<Runnable> clearing = new LinkedList<>();
        private int fd;

        RequestChannel(int fd) {
            this.fd = fd;
        }

        synchronized ByteBuffer begin(int id) {
            ByteBuffer cancelled = ByteBuffer.allocateDirect(4).order(ByteOrder.nativeOrder());
            dialing.put(id, cancelled);
            return cancelled;
        }

        synchronized void cancel(int id) {
            ByteBuffer b = dialing.get(id);
            if (b != null) b.putInt(0, 1);
        }

        synchronized void answer(int id, int result) {
            dialing.remove(id);
            Native.answerRequest(fd, id, result);
        }

        synchronized void forget(Runnable done) {
            if (fd < 0) {
                if (done != null) Factory.MAIN.post(done);
                return;
            }
            clearing.addLast(done);
            Native.answerRequest(fd, 0, -FORGET);
        }

        synchronized void forgotten() {
            Runnable done = clearing.pollFirst();
            if (done != null) Factory.MAIN.post(done);
        }

        synchronized void close() {
            while (!clearing.isEmpty()) forgotten();
            for (int i = 0; i < dialing.size(); i++) dialing.valueAt(i).putInt(0, 1);
            Native.closeRequests(fd);
            fd = -1;
        }
    }

    void own(Application app) {
        this.app = app;
    }

    void forgetIdentities(Runnable done) {
        RequestChannel channel = current;
        if (channel != null) channel.forget(done);
        else if (done != null) Factory.MAIN.post(done);
    }

    Application app() {
        return app;
    }

    boolean permitted() {
        return app != null && app.checkSelfPermission(Manifest.permission.INTERNET) == PackageManager.PERMISSION_GRANTED;
    }

    synchronized void blocks(boolean now) {
        blocking += now ? 1 : -1;
    }

    private synchronized boolean blocked() {
        return views > 0 && blocking >= views;
    }

    synchronized void view(boolean opened) {
        views += opened ? 1 : -1;
        if (views == 0) Media.closeAll();
        notifyAll();
        if (started || views <= 0 || Profile.hello == null) return;
        started = true;
        Thread t = new Thread("NepantlaNet") {
            @Override
            public void run() {
                while (true) serve();
            }
        };
        t.setDaemon(true);
        t.start();
    }

    private synchronized void rest(long ms) {
        long end = SystemClock.uptimeMillis() + ms;
        for (long left = ms; views <= 0 || left > 0; left = end - SystemClock.uptimeMillis()) {
            try {
                wait(views <= 0 ? 0 : left);
            } catch (InterruptedException e) {
                Log.w(Factory.TAG, "network: " + e);
            }
        }
    }

    private void serve() {
        int fd;
        do {
            rest(pause);
            pause = Math.min(Math.max(pause * 2, RETRY_MS), MAX_RETRY_MS);
            fd = Native.openRequests(Profile.hello);
        } while (fd < 0);
        final RequestChannel channel = new RequestChannel(fd);
        current = channel;
        int[] head = new int[3];
        for (byte[] host; (host = Native.nextRequest(fd, head)) != null; ) {
            final int id = head[0], port = head[1], flags = head[2];
            pause = 0;
            if (host.length == 0) {
                if (id == 0 && flags == FORGET) channel.forgotten();
                else channel.cancel(id);
                continue;
            }
            if ((flags & (SUPPLY | PICK)) != 0) {
                Supply.Reply reply = new Supply.Reply() {
                    @Override
                    public void give(int result) {
                        channel.answer(id, result);
                    }
                };
                if ((flags & PICK) != 0)
                    Chooser.ask(host, port, reply);
                else
                    Supply.ask(host, port, reply);
                continue;
            }
            if ((flags & JUDGE) != 0) {
                final byte[] question = host;
                judges.execute(new Runnable() {
                    @Override
                    public void run() {
                        channel.answer(id, -Trust.judge(question));
                    }
                });
                continue;
            }
            final byte[] name = host;
            final ByteBuffer cancelled = channel.begin(id);
            dialers.execute(new Runnable() {
                @Override
                public void run() {
                    int result = -FAILED;
                    try {
                        if (cancelled.getInt(0) == 0) result = dial(name, port, flags, cancelled);
                    } catch (RuntimeException e) {
                        Log.w(Factory.TAG, "network: " + e);
                    }
                    channel.answer(id, result);
                }
            });
        }
        channel.close();
    }

    static boolean refusesCleartext(String host) {
        return Cookies.targetSdk >= Build.VERSION_CODES.O
                && !NetworkSecurityPolicy.getInstance().isCleartextTrafficPermitted(host);
    }

    private int dial(byte[] host, int port, int flags, ByteBuffer cancelled) {
        if ((flags & Media.FLAG) != 0) return Media.open(app, host);
        if ((flags & CLEARTEXT) != 0 && refusesCleartext(new String(host, StandardCharsets.UTF_8))) return -NO_CLEARTEXT;
        boolean shut = (flags & BLOCKED) != 0 || (flags & WORKERS) == 0 && blocked();
        if (!permitted() || shut) return -NO_PERMISSION;
        return (flags & Rtc.FLAGS) != 0 ? Rtc.open(host, port, flags) : Native.dial(host, port, cancelled);
    }
}
