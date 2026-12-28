// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.util.Log;
import android.webkit.ServiceWorkerClient;
import android.webkit.ServiceWorkerController;
import android.webkit.ServiceWorkerWebSettings;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.concurrent.TimeUnit;

final class Workers {
    static final String KEY = "sw";
    private static final int HOP = 2, ONLY_CACHE = 20, CACHE_FIRST = 21, NO_CACHE = 22;
    private static final Object CHANGES = new Object();
    private static final ThreadPoolExecutor CALLS = new ThreadPoolExecutor(1, 1, Supply.REST_S, TimeUnit.SECONDS,
            new LinkedBlockingQueue<Runnable>(), Supply.MAKER);
    private static final WorkerSettings SETTINGS = new WorkerSettings();
    private static volatile ServiceWorkerClient client;
    private static volatile boolean intercepting;

    static final ServiceWorkerController CONTROLLER = new ServiceWorkerController() {
        @Override
        public ServiceWorkerWebSettings getServiceWorkerWebSettings() {
            return SETTINGS;
        }

        @Override
        public void setServiceWorkerClient(ServiceWorkerClient next) {
            install(next);
        }
    };

    static {
        CALLS.allowCoreThreadTimeOut(true);
    }

    private Workers() {}

    static boolean wanted() {
        return intercepting || SETTINGS.restricts();
    }

    static void answer(final WebResourceRequest r, int port, final Supply.Reply reply) {
        ServiceWorkerClient c = client;
        final int otherwise = SETTINGS.otherwise();
        if (c == null && SETTINGS.untouched()) {
            reply.give(-Supply.NOT_MINE);
        } else if (c == null || (port & HOP) != 0) {
            reply.give(-otherwise);
        } else {
            CALLS.execute(new Runnable() {
                @Override
                public void run() {
                    call(r, otherwise, reply);
                }
            });
        }
    }

    private static void call(WebResourceRequest r, int otherwise, Supply.Reply reply) {
        ServiceWorkerClient c = client;
        WebResourceResponse a;
        try {
            a = c == null ? null : c.shouldInterceptRequest(r);
        } catch (Throwable e) {
            Log.e(Factory.TAG, "ServiceWorkerClient.shouldInterceptRequest threw " + e.getClass().getSimpleName());
            reply.give(-Supply.FAILED);
            rethrow(e);
            return;
        }
        if (a == null)
            reply.give(-otherwise);
        else
            Supply.stream(a, r, false, reply);
    }

    private static void rethrow(final Throwable e) {
        Factory.MAIN.post(new Runnable() {
            @Override
            public void run() {
                if (e instanceof Error) throw (Error) e;
                throw e instanceof RuntimeException ? (RuntimeException) e : new RuntimeException(e);
            }
        });
    }

    private static void install(final ServiceWorkerClient next) {
        final boolean overriding = next != null && overrides(next);
        change(new Runnable() {
            @Override
            public void run() {
                client = next;
                intercepting = overriding;
            }
        });
    }

    private static boolean overrides(ServiceWorkerClient c) {
        try {
            return c.getClass().getMethod("shouldInterceptRequest", WebResourceRequest.class).getDeclaringClass()
                    != ServiceWorkerClient.class;
        } catch (NoSuchMethodException e) {
            return true;
        }
    }

    private static void change(Runnable how) {
        boolean turned;
        synchronized (CHANGES) {
            boolean before = wanted();
            how.run();
            turned = before != wanted();
        }
        if (turned) for (Provider p : Supply.views()) p.workersChanged();
    }

    private static final class WorkerSettings extends ServiceWorkerWebSettings {
        private final boolean permitted = NetLink.INSTANCE.permitted();
        private int cacheMode = WebSettings.LOAD_DEFAULT;
        private boolean contentAccess = true, fileAccess = true, blockNetwork = !permitted;

        @Override
        public void setCacheMode(final int mode) {
            change(new Runnable() {
                @Override
                public void run() {
                    synchronized (WorkerSettings.this) {
                        cacheMode = mode;
                    }
                }
            });
        }

        @Override
        public synchronized int getCacheMode() {
            return cacheMode;
        }

        @Override
        public synchronized void setAllowContentAccess(boolean allow) {
            contentAccess = allow;
        }

        @Override
        public synchronized boolean getAllowContentAccess() {
            return contentAccess;
        }

        @Override
        public synchronized void setAllowFileAccess(boolean allow) {
            fileAccess = allow;
        }

        @Override
        public synchronized boolean getAllowFileAccess() {
            return fileAccess;
        }

        @Override
        public void setBlockNetworkLoads(final boolean flag) {
            if (!flag && !permitted)
                throw new SecurityException("Permission denied - application missing INTERNET permission");
            change(new Runnable() {
                @Override
                public void run() {
                    synchronized (WorkerSettings.this) {
                        blockNetwork = flag;
                    }
                }
            });
        }

        @Override
        public synchronized boolean getBlockNetworkLoads() {
            return blockNetwork;
        }

        synchronized boolean restricts() {
            return cacheMode != WebSettings.LOAD_DEFAULT || blockNetwork && permitted;
        }

        synchronized boolean untouched() {
            return cacheMode == WebSettings.LOAD_DEFAULT && blockNetwork != permitted;
        }

        synchronized int otherwise() {
            if (blockNetwork || cacheMode == WebSettings.LOAD_CACHE_ONLY) return ONLY_CACHE;
            if (cacheMode == WebSettings.LOAD_CACHE_ELSE_NETWORK) return CACHE_FIRST;
            return cacheMode == WebSettings.LOAD_NO_CACHE ? NO_CACHE : Supply.NOTHING;
        }
    }
}
