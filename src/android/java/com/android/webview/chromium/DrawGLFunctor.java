// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package com.android.webview.chromium;

final class DrawGLFunctor {
    private DrawGLFunctor() {}

    private static native long nativeCreateGLFunctor(long viewContext);

    private static native void nativeDestroyGLFunctor(long functor);

    private static native void nativeSetChromiumAwDrawGLFunction(long functionPointer);
}
