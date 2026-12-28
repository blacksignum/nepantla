// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.app.Application;
import android.os.Process;
import android.util.Log;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

final class Media {
    static final int FLAG = 1 << 19;
    static final int NAME = 1, NO_PERMISSION = 5, FAILED = 7;
    private static final int MAX_SESSIONS = 16;
    private static final Set<Session> LIVE = new HashSet<>();

    private Media() {}

    // Runs on a NetLink dialer thread. Returns a caller-owned file descriptor or a negative NEPANTLA_NET_* error code.
    static int open(Application app, byte[] ask) {
        String[] w = new String(ask, StandardCharsets.UTF_8).split(" ", -1);
        try {
            if (w.length == 1 && w[0].equals("devices")) return MediaDevices.open(app);
            if (w.length == 5 && w[0].equals("camera"))
                return MediaCamera.open(app, w[1], Integer.parseInt(w[2]), Integer.parseInt(w[3]),
                        Integer.parseInt(w[4]));
            if (w.length == 3 && w[0].equals("microphone"))
                return MediaSound.microphone(app, Integer.parseInt(w[1]), Integer.parseInt(w[2]));
            if (w.length == 3 && w[0].equals("speaker"))
                return MediaSound.speaker(app, Integer.parseInt(w[1]), Integer.parseInt(w[2]));
            return -FAILED;
        } catch (SecurityException e) {
            Log.w(Factory.TAG, "media: " + e);
            return -NO_PERMISSION;
        } catch (RuntimeException e) {
            Log.w(Factory.TAG, "media: " + e);
            return -FAILED;
        }
    }

    // The last WebView has closed. Schedule cleanup off the main thread because camera and audio service calls can
    // block while holding session locks.
    static void closeAll() {
        final List<Session> all = live();
        new Thread("NepantlaMediaEnd") {
            @Override
            public void run() {
                for (Session s : all) s.end();
                MediaDevices.closeAll();
            }
        }.start();
    }

    // Raise the current thread's priority if permitted. Device access still works at normal priority.
    static void priority(int priority) {
        try {
            Process.setThreadPriority(priority);
        } catch (RuntimeException e) {
            Log.w(Factory.TAG, "media: " + e);
        }
    }

    static List<Session> live() {
        synchronized (LIVE) {
            return new ArrayList<>(LIVE);
        }
    }

    // Each session owns a device and a socket thread. Only that thread frees the native link. Other threads must
    // hold the lock to access it.
    abstract static class Session extends Thread {
        final Object lock = new Object();
        private long link;
        private int peer = -1;

        Session(String name) {
            super(name);
            setDaemon(true);
        }

        // Returns false if the session limit has been reached or socket creation fails.
        final boolean connect() {
            synchronized (LIVE) {
                if (LIVE.size() >= MAX_SESSIONS) return false;
                int[] other = {-1};
                long made = Media.link(other);
                if (made == 0) return false;
                synchronized (lock) {
                    link = made;
                }
                peer = other[0];
                LIVE.add(this);
                return true;
            }
        }

        // 0 once the session is over.
        final long link() {
            synchronized (lock) {
                return link;
            }
        }

        // Start the session thread and return the page's file descriptor.
        final int go() {
            int fd = peer;
            peer = -1;
            start();
            return fd;
        }

        // Release resources if the session never started.
        final void abandon() {
            release();
            if (peer >= 0) drop(peer);
            peer = -1;
            finish();
        }

        // Safe to call repeatedly from any thread. Notify the peer and wake the session thread.
        void end() {
            synchronized (lock) {
                if (link != 0) Media.end(link);
            }
        }

        @Override
        public final void run() {
            try {
                serve();
            } catch (RuntimeException e) {
                Log.w(Factory.TAG, "media: " + e);
            } finally {
                end();
                release();
                finish();
            }
        }

        private void finish() {
            synchronized (lock) {
                if (link != 0) Media.free(link);
                link = 0;
            }
            synchronized (LIVE) {
                LIVE.remove(this);
            }
        }

        abstract void serve();

        // Release the device once, either on the session thread or during cleanup after a failed start.
        abstract void release();
    }

    private static native long link(int[] peer);

    private static native void end(long link);

    private static native void free(long link);

    static native void drop(int fd);

    static native int listPair(int[] kept);

    static native boolean tell(int fd, byte[] text);

    static native boolean listened(int fd);

    static native boolean ring(long link, int width, int height);

    static native boolean released(long link);

    // A full-range frame uses values from 0 to 255. The capture timestamp uses CLOCK_MONOTONIC nanoseconds, like
    // System.nanoTime().
    static native int frame(long link, ByteBuffer[] planes, int[] strides, int[] crop, int rotation, boolean full,
            int width, int height, long taken);

    static native int send(long link, ByteBuffer pcm, int frames, int channels, long taken);

    static native int receive(long link, ByteBuffer pcm, int channels, int waitMs);

    static native boolean played(long link, long frames, int onTheWay);

    static native boolean suspend(long link);
}
