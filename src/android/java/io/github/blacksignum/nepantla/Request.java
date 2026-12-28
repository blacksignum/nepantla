// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.net.Uri;
import android.webkit.WebResourceRequest;
import java.util.Collections;
import java.util.Map;

final class Request implements WebResourceRequest {
    private final Uri url;
    private final String method;
    private final boolean redirect, gesture, main;
    private final Map<String, String> headers;

    Request(String url, String method, boolean redirect, boolean gesture, boolean main) {
        this(url, method, redirect, gesture, main, Collections.<String, String>emptyMap());
    }

    Request(String url, String method, boolean main, Map<String, String> headers) {
        this(url, method, false, false, main, headers);
    }

    private Request(String url, String method, boolean redirect, boolean gesture, boolean main, Map<String, String> headers) {
        this.url = Uri.parse(url);
        this.method = method;
        this.redirect = redirect;
        this.gesture = gesture;
        this.main = main;
        this.headers = headers;
    }

    @Override
    public Uri getUrl() {
        return url;
    }

    @Override
    public boolean isForMainFrame() {
        return main;
    }

    @Override
    public boolean isRedirect() {
        return redirect;
    }

    @Override
    public boolean hasGesture() {
        return gesture;
    }

    @Override
    public String getMethod() {
        return method;
    }

    @Override
    public Map<String, String> getRequestHeaders() {
        return headers;
    }
}
