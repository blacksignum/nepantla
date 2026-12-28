// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package com.android.webview.chromium;

public final class DrawFunctor {
    private DrawFunctor() {}

    public static long table() {
        return nativeGetFunctionTable();
    }

    private static native long nativeGetFunctionTable();
}
