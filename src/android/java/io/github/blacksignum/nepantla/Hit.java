// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.util.Log;
import android.webkit.WebView;
import java.lang.reflect.Method;

final class Hit {
    private final WebView.HitTestResult result = Singletons.make(WebView.HitTestResult.class);
    private int type = WebView.HitTestResult.UNKNOWN_TYPE;
    private String extra;

    void at(int newType, String newExtra) {
        type = newType;
        extra = newExtra.isEmpty() ? null : newExtra;
    }

    WebView.HitTestResult result() {
        if (result == null) return null;
        try {
            Method setType = WebView.HitTestResult.class.getMethod("setType", int.class);
            Method setExtra = WebView.HitTestResult.class.getMethod("setExtra", String.class);
            setType.invoke(result, type);
            setExtra.invoke(result, extra);
        } catch (ReflectiveOperationException e) {
            Log.w(Factory.TAG, "no hit test result", e);
        }
        return result;
    }
}
