// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.util.Log;
import android.webkit.WebResourceError;

final class PageError extends WebResourceError {
    private final int code;
    private final CharSequence description;

    private PageError(int code, CharSequence description) {
        this.code = code;
        this.description = description;
    }

    static WebResourceError make(int code, CharSequence description) {
        try {
            return new PageError(code, description);
        } catch (LinkageError e) {
            Log.w(Factory.TAG, "WebResourceError not available", e);
            return null;
        }
    }

    @Override
    public int getErrorCode() {
        return code;
    }

    @Override
    public CharSequence getDescription() {
        return description;
    }
}
