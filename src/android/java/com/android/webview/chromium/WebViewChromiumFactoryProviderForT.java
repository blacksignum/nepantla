// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package com.android.webview.chromium;

import android.webkit.WebViewDelegate;

public final class WebViewChromiumFactoryProviderForT {
    private WebViewChromiumFactoryProviderForT() {}

    public static Object create(WebViewDelegate delegate) {
        return io.github.blacksignum.nepantla.Factory.create(delegate);
    }

    public static boolean preloadInZygote() {
        return true;
    }
}
