// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.util.Log;
import android.webkit.GeolocationPermissions;
import android.webkit.TracingConfig;
import android.webkit.TracingController;
import android.webkit.ValueCallback;
import android.webkit.WebIconDatabase;
import android.webkit.WebStorage;
import android.webkit.WebView;
import android.webkit.WebViewDatabase;
import java.io.OutputStream;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.Executor;

final class Singletons {
    private Singletons() {}

    static final WebIconDatabase ICONS = new WebIconDatabase() {
        @Override
        public void open(String path) {}

        @Override
        public void close() {}

        @Override
        public void removeAllIcons() {}

        @Override
        public void requestIconForPageUrl(String url, WebIconDatabase.IconListener listener) {}

        @Override
        public void retainIconForPageUrl(String url) {}

        @Override
        public void releaseIconForPageUrl(String url) {}
    };

    static final WebViewDatabase DATABASE = new WebViewDatabase() {
        @Override
        public boolean hasUsernamePassword() {
            return false;
        }

        @Override
        public void clearUsernamePassword() {}

        private final Map<List<String>, String[]> passwords = new HashMap<>();

        @Override
        public synchronized boolean hasHttpAuthUsernamePassword() {
            return !passwords.isEmpty();
        }

        @Override
        public synchronized void clearHttpAuthUsernamePassword() {
            passwords.clear();
        }

        @Override
        public synchronized void setHttpAuthUsernamePassword(String host, String realm, String username, String password) {
            if (host != null && realm != null) passwords.put(Arrays.asList(host, realm), new String[] {username, password});
        }

        @Override
        public synchronized String[] getHttpAuthUsernamePassword(String host, String realm) {
            String[] found = passwords.get(Arrays.asList(host, realm));
            return found == null ? null : found.clone();
        }

        @Override
        public boolean hasFormData() {
            return false;
        }

        @Override
        public void clearFormData() {}
    };

    static final TracingController TRACING = new TracingController() {
        @Override
        public void start(TracingConfig config) {}

        @Override
        public boolean stop(OutputStream out, Executor executor) {
            return false;
        }

        @Override
        public boolean isTracing() {
            return false;
        }
    };

    static final WebStorage STORAGE = new WebStorage() {
        @Override
        public void getOrigins(ValueCallback<Map> callback) {
            Factory.reply(callback, new HashMap<>());
        }

        @Override
        public void getUsageForOrigin(String origin, ValueCallback<Long> callback) {
            Factory.reply(callback, 0L);
        }

        @Override
        public void getQuotaForOrigin(String origin, ValueCallback<Long> callback) {
            Factory.reply(callback, 0L);
        }

        @Override
        public void setQuotaForOrigin(String origin, long quota) {}

        @Override
        public void deleteOrigin(String origin) {
            Log.w(Factory.TAG, "site data of one site cannot be deleted alone");
        }

        @Override
        public void deleteAllData() {
            Cookies.INSTANCE.removeStorage();
        }
    };

    private static GeolocationPermissions geolocation;

    static synchronized GeolocationPermissions geolocation() {
        if (geolocation == null) geolocation = make(GeolocationPermissions.class);
        return geolocation;
    }

    static <T> T make(Class<T> type) {
        try {
            return type.getDeclaredConstructor().newInstance();
        } catch (ReflectiveOperationException | RuntimeException e) {
            Log.w(Factory.TAG, "no " + type.getName(), e);
            return null;
        }
    }
}
