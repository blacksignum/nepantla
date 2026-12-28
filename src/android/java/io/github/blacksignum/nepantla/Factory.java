// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.content.Intent;
import android.net.Uri;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;
import android.webkit.ValueCallback;
import android.webkit.WebView;
import android.webkit.WebViewDelegate;
import com.android.webview.chromium.DrawFunctor;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Method;
import java.lang.reflect.Proxy;

public final class Factory implements InvocationHandler {
    static final String TAG = "Nepantla";
    static final ClassLoader LOADER = Factory.class.getClassLoader();
    static final Handler MAIN = new Handler(Looper.getMainLooper());

    final WebViewDelegate delegate;
    final int renderMode;
    final String userAgent;
    private final Object statics;

    private Factory(WebViewDelegate delegate) {
        this.delegate = delegate;
        Cookies.targetSdk = delegate.getApplication().getApplicationInfo().targetSdkVersion;
        Profile.load(delegate.getApplication(), delegate.getDataDirectorySuffix());
        NetLink.INSTANCE.own(delegate.getApplication());
        Cookies.INSTANCE.wake();
        userAgent = "Mozilla/5.0 (Linux; Android " + Build.VERSION.RELEASE
                + "; wv) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/4.0 Mobile Safari/605.1.15";
        int mode = -1;
        try {
            System.loadLibrary("webviewchromium_plat_support");
            System.loadLibrary("nepantla");
            mode = Native.init(DrawFunctor.table());
            if (Profile.hello != null) Native.profile(Profile.hello);
        } catch (Throwable t) {
            Log.e(TAG, "native part unavailable", t);
        }
        renderMode = mode;
        statics = Proxy.newProxyInstance(LOADER, new Class<?>[] {type("android.webkit.WebViewFactoryProvider$Statics")},
                new Statics());
        Log.i(TAG, "factory ready, render mode " + mode);
    }

    public static Object create(WebViewDelegate delegate) {
        return Proxy.newProxyInstance(LOADER, new Class<?>[] {type("android.webkit.WebViewFactoryProvider")},
                new Factory(delegate));
    }

    static Class<?> type(String name) {
        try {
            return Class.forName(name, false, LOADER);
        } catch (ClassNotFoundException e) {
            throw new IllegalStateException(name, e);
        }
    }

    static <T> void reply(final ValueCallback<T> callback, final T value) {
        if (callback == null) return;
        MAIN.post(new Runnable() {
            @Override
            public void run() {
                callback.onReceiveValue(value);
            }
        });
    }

    @Override
    public Object invoke(Object proxy, Method m, Object[] a) {
        if (m.getDeclaringClass() == Object.class) return Values.object(proxy, m, a);
        switch (m.getName()) {
            case "createWebView":
                return Provider.create(this, (WebView) a[0], a[1]);
            case "getStatics":
                return statics;
            case "getCookieManager":
                return Cookies.INSTANCE;
            case "getGeolocationPermissions":
                return Singletons.geolocation();
            case "getWebStorage":
                return Singletons.STORAGE;
            case "getWebIconDatabase":
                return Singletons.ICONS;
            case "getWebViewDatabase":
                return Singletons.DATABASE;
            case "getServiceWorkerController":
                return Workers.CONTROLLER;
            case "getTracingController":
                return Singletons.TRACING;
            case "getWebViewClassLoader":
                return LOADER;
            default:
                return Values.neutral(m.getReturnType());
        }
    }

    private final class Statics implements InvocationHandler {
        @Override
        @SuppressWarnings("unchecked")
        public Object invoke(Object proxy, Method m, Object[] a) {
            if (m.getDeclaringClass() == Object.class) return Values.object(proxy, m, a);
            switch (m.getName()) {
                case "getDefaultUserAgent":
                    return userAgent;
                case "getSafeBrowsingPrivacyPolicyUrl":
                    return Uri.EMPTY;
                case "initSafeBrowsing":
                    reply((ValueCallback<Boolean>) a[1], Boolean.FALSE);
                    return null;
                case "setSafeBrowsingWhitelist":
                    reply((ValueCallback<Boolean>) a[1], Boolean.FALSE);
                    return null;
                case "parseFileChooserResult":
                    return Chooser.parse((Integer) a[0], (Intent) a[1]);
                case "clearClientCertPreferences":
                    Identities.forget((Runnable) a[0]);
                    return null;
                default:
                    return Values.neutral(m.getReturnType());
            }
        }
    }
}
