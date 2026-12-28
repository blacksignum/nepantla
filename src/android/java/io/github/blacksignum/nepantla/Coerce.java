// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import java.lang.reflect.Array;
import java.math.BigDecimal;
import java.math.MathContext;
import java.math.RoundingMode;

final class Coerce {
    static final Object UNDEFINED = new Object(), OBJECT = new Object();

    static final class Incompatible extends Exception {
        private static final long serialVersionUID = 1L;
    }

    static final class Reference {
        final Object target;

        Reference(Object target) {
            this.target = target;
        }
    }

    private Coerce() {}

    static Object argument(Class<?> type, Object v) throws Incompatible {
        if (type.isPrimitive()) return primitive(type, v);
        if (type.isArray()) return array(type.getComponentType(), v);
        if (v instanceof Reference && type != String.class) {
            Object target = ((Reference) v).target;
            if (target != null && !type.isInstance(target)) throw new Incompatible();
            return target;
        }
        if (type != String.class || v == null) return null;
        if (v instanceof String) return v;
        if (v instanceof Boolean || v instanceof Long) return v.toString();
        if (v instanceof Double) return number((Double) v);
        return "undefined";
    }

    private static Object array(Class<?> element, Object v) throws Incompatible {
        if (!(v instanceof Object[]) || !(element.isPrimitive() || element == String.class)) return null;
        Object[] values = (Object[]) v;
        Object result = Array.newInstance(element, values.length);
        for (int i = 0; i < values.length; i++) {
            Object e = values[i];
            if (element.isPrimitive())
                Array.set(result, i, primitive(element, e));
            else if (e instanceof String)
                Array.set(result, i, e);
        }
        return result;
    }

    private static Object primitive(Class<?> type, Object v) {
        if (type == boolean.class) return Boolean.TRUE.equals(v);
        if (v instanceof Long) {
            long n = (Long) v;
            if (type == int.class) return (int) n;
            if (type == long.class) return n;
            if (type == double.class) return (double) n;
            if (type == float.class) return (float) n;
            if (type == short.class) return (short) n;
            if (type == byte.class) return (byte) n;
            return (char) n;
        }
        double d = v instanceof Double ? (Double) v : 0;
        if (type == int.class) return (int) d;
        if (type == long.class) return (long) d;
        if (type == double.class) return d;
        if (type == float.class) return (float) d;
        if (type == short.class) return (short) (int) d;
        if (type == byte.class) return (byte) (int) d;
        return (char) 0;
    }

    static String number(double d) {
        if (Double.isNaN(d)) return "nan";
        if (Double.isInfinite(d)) return d > 0 ? "inf" : "-inf";
        if (d == 0) return 1 / d < 0 ? "-0" : "0";
        BigDecimal b = new BigDecimal(d).round(new MathContext(6, RoundingMode.HALF_EVEN));
        int exponent = b.precision() - b.scale() - 1;
        if (exponent >= -4 && exponent < 6) return b.stripTrailingZeros().toPlainString();
        String digits = b.unscaledValue().abs().toString();
        int end = digits.length();
        while (end > 1 && digits.charAt(end - 1) == '0') end--;
        StringBuilder s = new StringBuilder(d < 0 ? "-" : "").append(digits.charAt(0));
        if (end > 1) s.append('.').append(digits, 1, end);
        int e = Math.abs(exponent);
        return s.append('e').append(exponent < 0 ? '-' : '+').append(e < 10 ? "0" : "").append(e).toString();
    }
}
