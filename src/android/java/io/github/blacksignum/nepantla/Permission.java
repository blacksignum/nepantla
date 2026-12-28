// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.webkit.PermissionRequest;
import android.webkit.WebChromeClient;
import android.webkit.WebView;
import java.lang.ref.WeakReference;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

final class Permission {
    static final int EV_ASK = 64, EV_CANCELED = 65, CMD = 64;
    private static final int AUDIO = 1, VIDEO = 2;

    // Send the allowed device types in CMD, or zero to deny access.
    interface Answer {
        void give(int id, int types);
    }

    private final Answer answer;
    // Keep a weak reference so garbage collection can deny a request the app discarded without answering.
    private final Map<Integer, WeakReference<Request>> pending = new LinkedHashMap<>();

    Permission(Answer answer) {
        this.answer = answer;
    }

    void ask(WebView view, WebChromeClient chrome, int id, int types, String origin) {
        types &= AUDIO | VIDEO;
        if (pending.containsKey(id)) return;
        if (chrome == null || types == 0) {
            answer.give(id, 0);
            return;
        }
        Request r = new Request(id, types, Uri.parse(origin), view.getWebViewLooper());
        pending.put(id, new WeakReference<>(r));
        chrome.onPermissionRequest(r);
    }

    // The worker canceled the request after navigation, frame removal or WebView destruction.
    void cancel(WebChromeClient chrome, int id) {
        WeakReference<Request> held = pending.remove(id);
        Request r = held == null ? null : held.get();
        if (r == null) return;
        r.gone = true;
        if (chrome != null) chrome.onPermissionRequestCanceled(r);
    }

    void cancelAll(WebChromeClient chrome) {
        List<Integer> ids = new ArrayList<>(pending.keySet());
        for (int id : ids) cancel(chrome, id);
    }

    private final class Request extends PermissionRequest {
        private final int id, types;
        private final Uri origin;
        private final Looper looper;
        private boolean answered;
        boolean gone;

        Request(int id, int types, Uri origin, Looper looper) {
            this.id = id;
            this.types = types;
            this.origin = origin;
            this.looper = looper;
        }

        @Override
        public Uri getOrigin() {
            return origin;
        }

        @Override
        public String[] getResources() {
            List<String> r = new ArrayList<>();
            if ((types & VIDEO) != 0) r.add(RESOURCE_VIDEO_CAPTURE);
            if ((types & AUDIO) != 0) r.add(RESOURCE_AUDIO_CAPTURE);
            return r.toArray(new String[0]);
        }

        @Override
        public void grant(String[] resources) {
            int given = 0;
            for (String s : resources) {
                if (RESOURCE_VIDEO_CAPTURE.equals(s)) given |= VIDEO;
                if (RESOURCE_AUDIO_CAPTURE.equals(s)) given |= AUDIO;
            }
            finish((types & given) == types ? types : 0);
        }

        @Override
        public void deny() {
            finish(0);
        }

        private void finish(int allowed) {
            if (Looper.myLooper() != looper)
                throw new IllegalStateException("Either grant() or deny() should be called on UI thread");
            if (answered) throw new IllegalStateException("Either grant() or deny() has been already called.");
            answered = true;
            if (gone) return;
            pending.remove(id);
            answer.give(id, allowed);
        }

        @Override
        protected void finalize() throws Throwable {
            try {
                if (!answered && !gone) {
                    new Handler(looper).post(new Runnable() {
                        @Override
                        public void run() {
                            if (pending.remove(id) != null) answer.give(id, 0);
                        }
                    });
                }
            } finally {
                super.finalize();
            }
        }
    }
}
