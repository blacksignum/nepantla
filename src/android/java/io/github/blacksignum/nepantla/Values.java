// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import java.lang.reflect.Method;

final class Values {
    private Values() {}

    static Object neutral(Class<?> type) {
        if (!type.isPrimitive() || type == void.class) return null;
        if (type == boolean.class) return Boolean.FALSE;
        if (type == int.class) return 0;
        if (type == long.class) return 0L;
        if (type == float.class) return 0f;
        if (type == double.class) return 0d;
        if (type == short.class) return (short) 0;
        if (type == byte.class) return (byte) 0;
        return (char) 0;
    }

    static Object object(Object self, Method m, Object[] a) {
        switch (m.getName()) {
            case "equals":
                return self == a[0];
            case "hashCode":
                return System.identityHashCode(self);
            default:
                return "Nepantla " + m.getDeclaringClass().getSimpleName() + "@"
                        + Integer.toHexString(System.identityHashCode(self));
        }
    }
}
