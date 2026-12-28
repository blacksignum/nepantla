// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package com.android.webview.chromium;

final class GraphicsUtils {
    private GraphicsUtils() {}

    private static native long nativeGetDrawSWFunctionTable();

    private static native long nativeGetDrawGLFunctionTable();
}
