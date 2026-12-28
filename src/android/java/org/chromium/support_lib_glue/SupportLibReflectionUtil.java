// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package org.chromium.support_lib_glue;

import io.github.blacksignum.nepantla.Compat;
import java.lang.reflect.InvocationHandler;

public final class SupportLibReflectionUtil {
    private SupportLibReflectionUtil() {
    }

    public static InvocationHandler createWebViewProviderFactory() {
        return Compat.factory();
    }
}
