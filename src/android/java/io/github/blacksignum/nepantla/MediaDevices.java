// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.app.Application;
import android.content.Context;
import android.hardware.camera2.CameraManager;
import android.hardware.display.DisplayManager;
import android.media.AudioDeviceCallback;
import android.media.AudioDeviceInfo;
import android.media.AudioManager;
import android.os.Handler;
import android.os.HandlerThread;
import android.view.Display;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Iterator;
import java.util.List;

final class MediaDevices {
    // Allow one subscription per watching page process plus a few spares. Evict the oldest subscription first.
    private static final int MAX = 16, SETTLE_MS = 200;
    private static final List<Watcher> WATCHERS = new ArrayList<>();
    private static Application app;
    private static Handler handler;
    private static boolean registered;

    private static final Runnable CHANGED = new Runnable() {
        @Override
        public void run() {
            changed();
        }
    };
    private static final CameraManager.AvailabilityCallback CAMERAS = new CameraManager.AvailabilityCallback() {
        @Override
        public void onCameraAvailable(String id) {
            settle();
        }

        @Override
        public void onCameraUnavailable(String id) {
            settle();
        }
    };
    private static final AudioDeviceCallback SOUNDS = new AudioDeviceCallback() {
        @Override
        public void onAudioDevicesAdded(AudioDeviceInfo[] added) {
            settle();
        }

        @Override
        public void onAudioDevicesRemoved(AudioDeviceInfo[] removed) {
            settle();
        }
    };

    private static final DisplayManager.DisplayListener DISPLAYS = new DisplayManager.DisplayListener() {
        @Override
        public void onDisplayAdded(int id) {}

        @Override
        public void onDisplayRemoved(int id) {}

        @Override
        public void onDisplayChanged(int id) {
            if (id == Display.DEFAULT_DISPLAY) settle();
        }
    };

    private static final class Watcher {
        final int fd;
        String told;

        Watcher(int fd, String told) {
            this.fd = fd;
            this.told = told;
        }
    }

    private MediaDevices() {}

    private static String list() {
        StringBuilder b = new StringBuilder();
        MediaCamera.list(app, b);
        MediaSound.list(app, b);
        return b.append('\n').toString();
    }

    static synchronized int open(Application application) {
        app = application;
        for (Iterator<Watcher> i = WATCHERS.iterator(); i.hasNext(); ) {
            Watcher w = i.next();
            if (Media.listened(w.fd)) continue;
            Media.drop(w.fd);
            i.remove();
        }
        while (WATCHERS.size() >= MAX) Media.drop(WATCHERS.remove(0).fd);
        String now = list();
        int[] kept = {-1};
        int theirs = Media.listPair(kept);
        if (theirs < 0) return -Media.FAILED;
        if (!Media.tell(kept[0], now.getBytes(StandardCharsets.UTF_8))) {
            Media.drop(kept[0]);
            Media.drop(theirs);
            return -Media.FAILED;
        }
        WATCHERS.add(new Watcher(kept[0], now));
        watch(true);
        return theirs;
    }

    static synchronized void closeAll() {
        for (Watcher w : WATCHERS) Media.drop(w.fd);
        WATCHERS.clear();
        watch(false);
    }

    private static void watch(boolean on) {
        if (on == registered) return;
        if (handler == null) {
            HandlerThread t = new HandlerThread("NepantlaDevices");
            t.setDaemon(true);
            t.start();
            handler = new Handler(t.getLooper());
        }
        CameraManager cameras = (CameraManager) app.getSystemService(Context.CAMERA_SERVICE);
        AudioManager audio = (AudioManager) app.getSystemService(Context.AUDIO_SERVICE);
        DisplayManager displays = (DisplayManager) app.getSystemService(Context.DISPLAY_SERVICE);
        if (on) {
            cameras.registerAvailabilityCallback(CAMERAS, handler);
            audio.registerAudioDeviceCallback(SOUNDS, handler);
            displays.registerDisplayListener(DISPLAYS, handler);
        } else {
            cameras.unregisterAvailabilityCallback(CAMERAS);
            audio.unregisterAudioDeviceCallback(SOUNDS);
            displays.unregisterDisplayListener(DISPLAYS);
            handler.removeCallbacks(CHANGED);
        }
        registered = on;
    }

    // Wait for a burst of device changes to settle before refreshing the list.
    private static synchronized void settle() {
        if (!registered) return;
        handler.removeCallbacks(CHANGED);
        handler.postDelayed(CHANGED, SETTLE_MS);
    }

    private static synchronized void changed() {
        if (!registered) return;
        String now = list();
        byte[] bytes = now.getBytes(StandardCharsets.UTF_8);
        for (Iterator<Watcher> i = WATCHERS.iterator(); i.hasNext(); ) {
            Watcher w = i.next();
            if (now.equals(w.told)) continue;
            if (Media.tell(w.fd, bytes)) {
                w.told = now;
            } else {
                Media.drop(w.fd);
                i.remove();
            }
        }
        if (WATCHERS.isEmpty()) watch(false);
    }
}
