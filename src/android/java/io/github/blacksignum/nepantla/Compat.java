// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.net.InetAddresses;
import android.net.Uri;
import android.os.Handler;
import android.util.Log;
import android.webkit.WebView;
import java.io.ByteArrayOutputStream;
import java.lang.ref.WeakReference;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Method;
import java.net.IDN;
import java.net.Inet4Address;
import java.net.InetAddress;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.Iterator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.WeakHashMap;
import java.util.concurrent.Callable;

public final class Compat {
    private static final String[] FEATURES = {"WEB_MESSAGE_LISTENER", "DOCUMENT_START_SCRIPT:1"};
    private static final String BOUNDARY = "org.chromium.support_lib_boundary.";
    private static final int CMD_COMPAT = 129, CMD_REPLY = 130;
    private static final int MAIN_FRAME = 1;
    private static final Map<WebView, WeakReference<Compat>> VIEWS = new WeakHashMap<>();
    private static final InvocationHandler FACTORY = new InvocationHandler() {
        @Override
        public Object invoke(Object proxy, Method m, Object[] a) {
            if (m.getDeclaringClass() == Object.class) return Values.object(proxy, m, a);
            switch (m.getName()) {
                case "getSupportedFeatures":
                    return FEATURES.clone();
                case "createWebView":
                    return of((WebView) a[0]).host;
                default:
                    throw new UnsupportedOperationException(m.getName());
            }
        }
    };

    private final WebView view;
    private final Handler ui;
    private final Ports.Sender sender;
    private final Map<String, Listener> listeners = new LinkedHashMap<>();
    private final Map<Integer, Script> scripts = new LinkedHashMap<>();
    private final Map<Long, WeakReference<Reply>> replies = new HashMap<>();
    private final InvocationHandler host = new Host();
    private int last;
    private boolean closed;

    private static final class Listener {
        final int id;
        final String name;
        final String[] rules;
        final InvocationHandler app;
        final Method posted;

        Listener(int id, String name, String[] rules, InvocationHandler app) {
            this.id = id;
            this.name = name;
            this.rules = rules;
            this.app = app;
            Method m = null;
            try {
                Class<?> c = Class.forName(BOUNDARY + "WebMessageListenerBoundaryInterface", false, app.getClass().getClassLoader());
                m = c.getMethod("onPostMessage", WebView.class, InvocationHandler.class, Uri.class, boolean.class,
                        InvocationHandler.class);
            } catch (ReflectiveOperationException | LinkageError e) {
                Log.w(Factory.TAG, "a message listener cannot be called: " + e.getClass().getSimpleName());
            }
            posted = m;
        }
    }

    private static final class Script {
        final int id;
        final String source;
        final String[] rules;

        Script(int id, String source, String[] rules) {
            this.id = id;
            this.source = source;
            this.rules = rules;
        }
    }

    Compat(WebView view, Handler ui, Ports.Sender sender) {
        this.view = view;
        this.ui = ui;
        this.sender = sender;
        synchronized (VIEWS) {
            VIEWS.put(view, new WeakReference<>(this));
        }
    }

    public static InvocationHandler factory() {
        return FACTORY;
    }

    private static Compat of(WebView view) {
        synchronized (VIEWS) {
            WeakReference<Compat> w = VIEWS.get(view);
            Compat c = w != null ? w.get() : null;
            if (c == null) throw new UnsupportedOperationException("not a Nepantla WebView");
            return c;
        }
    }

    private final class Host implements InvocationHandler {
        @Override
        public Object invoke(Object proxy, Method m, Object[] a) {
            if (m.getDeclaringClass() == Object.class) return Values.object(proxy, m, a);
            switch (m.getName() + "/" + (a == null ? 0 : a.length)) {
                case "addWebMessageListener/3":
                    listen((String) a[0], (String[]) a[1], (InvocationHandler) a[2]);
                    return null;
                case "removeWebMessageListener/1":
                    unlisten((String) a[0]);
                    return null;
                case "addDocumentStartJavaScript/2":
                    return script((String) a[0], (String[]) a[1]);
                default:
                    throw new UnsupportedOperationException(m.getName());
            }
        }
    }

    private final class Remover implements InvocationHandler {
        private final int id;

        Remover(int id) {
            this.id = id;
        }

        @Override
        public Object invoke(Object proxy, Method m, Object[] a) {
            if (m.getDeclaringClass() == Object.class) return Values.object(proxy, m, a);
            if (!m.getName().equals("remove")) throw new UnsupportedOperationException(m.getName());
            synchronized (Compat.this) {
                if (scripts.remove(id) != null) send();
            }
            return null;
        }
    }

    private static final class Message implements InvocationHandler {
        private final String data;

        Message(String data) {
            this.data = data;
        }

        @Override
        public Object invoke(Object proxy, Method m, Object[] a) {
            if (m.getDeclaringClass() == Object.class) return Values.object(proxy, m, a);
            switch (m.getName()) {
                case "getData":
                case "getAsString":
                    return data;
                case "getPorts":
                    return new InvocationHandler[0];
                case "getMessagePayload":
                    return this;
                case "getType":
                    return Ports.TEXT;
                case "getSupportedFeatures":
                    return new String[0];
                default:
                    throw new UnsupportedOperationException(m.getName());
            }
        }
    }

    private final class Reply implements InvocationHandler {
        private final int tag, id;
        private Object peer;

        Reply(int tag, int id) {
            this.tag = tag;
            this.id = id;
        }

        @Override
        public Object invoke(Object proxy, Method m, Object[] a) throws Exception {
            if (m.getDeclaringClass() == Object.class) return Values.object(proxy, m, a);
            switch (m.getName()) {
                case "postMessage":
                    reply(tag, id, (String) a[0]);
                    return null;
                case "getOrCreatePeer":
                    synchronized (this) {
                        if (peer == null) peer = ((Callable<?>) a[0]).call();
                        return peer;
                    }
                default:
                    throw new UnsupportedOperationException(m.getName());
            }
        }
    }

    private void listen(String name, String[] rules, InvocationHandler app) {
        if (app == null) throw new NullPointerException("listener shouldn't be null");
        if (name == null || name.isEmpty()) throw new IllegalArgumentException("jsObjectName shouldn't be null or empty string");
        String[] canonical = rules(rules);
        synchronized (this) {
            if (listeners.containsKey(name))
                throw new IllegalArgumentException("jsObjectName " + name + " was already added for world.");
            listeners.put(name, new Listener(++last, name, canonical, app));
            send();
        }
    }

    private synchronized void unlisten(String name) {
        if (listeners.remove(name) != null) send();
    }

    private InvocationHandler script(String source, String[] rules) {
        if (source == null) throw new IllegalArgumentException("script shouldn't be null.");
        String[] canonical = rules(rules);
        synchronized (this) {
            Script s = new Script(++last, source, canonical);
            scripts.put(s.id, s);
            send();
            return new Remover(s.id);
        }
    }

    synchronized void resend() {
        send();
    }

    synchronized void close() {
        closed = true;
    }

    private void send() {
        if (closed) return;
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        word(out, listeners.size());
        for (Listener l : listeners.values()) {
            word(out, l.id);
            part(out, l.name);
            rules(out, l.rules);
        }
        word(out, scripts.size());
        for (Script s : scripts.values()) {
            word(out, s.id);
            part(out, s.source);
            rules(out, s.rules);
        }
        sender.command(CMD_COMPAT, 0, 0, out.toByteArray());
    }

    void heard(final int tag, ByteBuffer b) {
        final int id = b.getInt(), flags = b.getInt(), kind = b.getInt(), n = b.getInt();
        if (n < 0 || n > b.remaining()) throw new IllegalArgumentException("origin of " + n + " bytes");
        byte[] origin = new byte[n];
        b.get(origin);
        final String from = new String(origin, StandardCharsets.UTF_8);
        final byte[] data = new byte[b.remaining()];
        b.get(data);
        ui.post(new Runnable() {
            @Override
            public void run() {
                deliver(tag, id, (flags & MAIN_FRAME) != 0, kind, from, data);
            }
        });
    }

    private void deliver(int tag, int id, boolean main, int kind, String origin, byte[] data) {
        Listener l = listener(id);
        if (l == null || l.posted == null) return;
        if (kind != Ports.TEXT) {
            Log.w(Factory.TAG, "message to the app dropped: only strings are supported");
            return;
        }
        Object[] a = {view, new Message(Ports.text(data)), Uri.parse(origin), main, reply(tag, id)};
        try {
            l.app.invoke(null, l.posted, a);
        } catch (RuntimeException | Error e) {
            throw e;
        } catch (Throwable t) {
            throw new RuntimeException(t);
        }
    }

    private synchronized Listener listener(int id) {
        if (closed) return null;
        for (Listener l : listeners.values())
            if (l.id == id) return l;
        return null;
    }

    private InvocationHandler reply(int tag, int id) {
        long key = (long) tag << 32 | (id & 0xffffffffL);
        synchronized (replies) {
            WeakReference<Reply> w = replies.get(key);
            Reply r = w != null ? w.get() : null;
            if (r != null) return r;
            for (Iterator<WeakReference<Reply>> i = replies.values().iterator(); i.hasNext();)
                if (i.next().get() == null) i.remove();
            r = new Reply(tag, id);
            replies.put(key, new WeakReference<>(r));
            return r;
        }
    }

    private void reply(int tag, int id, String text) {
        byte[] units = Ports.units(text);
        byte[] message = ByteBuffer.allocate(4 + units.length).order(ByteOrder.LITTLE_ENDIAN).putInt(Ports.TEXT).put(units).array();
        synchronized (this) {
            if (listener(id) != null) sender.command(CMD_REPLY, tag, id, message);
        }
    }

    private static void word(ByteArrayOutputStream out, int v) {
        out.write(v);
        out.write(v >>> 8);
        out.write(v >>> 16);
        out.write(v >>> 24);
    }

    private static void part(ByteArrayOutputStream out, String s) {
        byte[] b = s.getBytes(StandardCharsets.UTF_8);
        word(out, b.length);
        out.write(b, 0, b.length);
    }

    private static void rules(ByteArrayOutputStream out, String[] rules) {
        word(out, rules.length);
        for (String r : rules) part(out, r);
    }

    private static String[] rules(String[] given) {
        for (int i = 0; i < given.length; i++)
            if (given[i] == null || given[i].isEmpty())
                throw new IllegalArgumentException("allowedOriginRules[" + i + "] is null or empty");
        List<String> canonical = new ArrayList<>();
        for (String g : given) {
            String r = rule(g);
            if (r == null) throw new IllegalArgumentException("allowedOriginRules " + g + " is invalid");
            if (!r.isEmpty()) canonical.add(r);
        }
        return canonical.toArray(new String[0]);
    }

    static String rule(String raw) {
        if (raw == null) return null;
        int from = 0, to = raw.length();
        while (from < to && " \t\n\u000b\f\r".indexOf(raw.charAt(from)) >= 0) from++;
        while (to > from && " \t\n\u000b\f\r".indexOf(raw.charAt(to - 1)) >= 0) to--;
        String r = raw.substring(from, to);
        if (r.equals("*")) return r;
        int at = r.indexOf("://");
        if (at <= 0) return null;
        String scheme = r.substring(0, at), rest = r.substring(at + 3);
        if (!scheme.equals("http") && !scheme.equals("https")) return !rest.isEmpty() ? null : scheme(scheme) ? scheme + "://" : "";
        if (rest.isEmpty() || rest.matches(".*[/?#@\\\\].*")) return null;
        int colon = rest.lastIndexOf(':');
        if (rest.startsWith("[") && colon < rest.lastIndexOf(']')) colon = -1;
        String host = colon < 0 ? rest : rest.substring(0, colon);
        int port = scheme.equals("http") ? 80 : 443;
        if (colon >= 0) {
            String digits = rest.substring(colon + 1);
            if (digits.isEmpty() || !digits.matches("[0-9]+")) return null;
            String trimmed = digits.replaceFirst("^0+(?=.)", "");
            if (trimmed.length() > 5 || Integer.parseInt(trimmed) > 65535) return null;
            port = Integer.parseInt(trimmed);
        }
        boolean sub = host.startsWith("*.");
        if (sub) host = host.substring(2);
        if (!sub && host.isEmpty() || host.indexOf('*') >= 0) return null;
        if (host.startsWith("[")) {
            String v6 = sub ? null : ipv6(host);
            return v6 == null ? null : scheme + "://" + v6 + ":" + port;
        }
        if (host.isEmpty()) return "";
        String canonical = host(host);
        if (canonical == null) return null;
        if (canonical.isEmpty() || sub && canonical.matches("[0-9.]+")) return "";
        return scheme + "://" + (sub ? "*." : "") + canonical + ":" + port;
    }

    private static boolean scheme(String s) {
        if (s.isEmpty() || s.charAt(0) < 'a' || s.charAt(0) > 'z') return false;
        for (int i = 1; i < s.length(); i++) {
            char c = s.charAt(i);
            if (!(c >= 'a' && c <= 'z' || c >= '0' && c <= '9' || c == '+' || c == '-' || c == '.')) return false;
        }
        return true;
    }

    private static String host(String h) {
        String a;
        try {
            a = IDN.toASCII(h, IDN.ALLOW_UNASSIGNED).toLowerCase(Locale.ROOT);
        } catch (IllegalArgumentException e) {
            return "";
        }
        String[] labels = a.split("\\.", -1);
        int n = labels.length;
        if (n > 1 && labels[n - 1].isEmpty()) n--;
        if (number(labels[n - 1]) >= 0 || labels[n - 1].matches("[0-9]+")) return ipv4(labels, n);
        for (int i = 0; i < a.length(); i++) {
            char c = a.charAt(i);
            if (!(c >= 'a' && c <= 'z' || c >= '0' && c <= '9' || c == '-' || c == '.' || c == '_')) return "";
        }
        return a.isEmpty() ? "" : a;
    }

    private static String ipv4(String[] labels, int n) {
        if (n > 4) return null;
        long address = 0;
        for (int i = 0; i < n; i++) {
            long v = number(labels[i]);
            if (v < 0 || i < n - 1 && v > 255 || i == n - 1 && v >= 1L << 8 * (5 - n)) return null;
            address += i < n - 1 ? v << 8 * (3 - i) : v;
        }
        return (address >> 24) + "." + (address >> 16 & 255) + "." + (address >> 8 & 255) + "." + (address & 255);
    }

    private static long number(String label) {
        if (label.isEmpty()) return -1;
        int radix = 10, from = 0;
        if (label.length() >= 2 && (label.startsWith("0x") || label.startsWith("0X"))) {
            radix = 16;
            from = 2;
        } else if (label.length() >= 2 && label.charAt(0) == '0') {
            radix = 8;
            from = 1;
        }
        long v = 0;
        for (int i = from; i < label.length(); i++) {
            int d = Character.digit(label.charAt(i), radix);
            if (d < 0) return -1;
            v = v * radix + d;
            if (v > 0xffffffffL) return 1L << 33;
        }
        return v;
    }

    private static String ipv6(String h) {
        if (!h.endsWith("]") || !h.substring(1, h.length() - 1).matches("[0-9A-Fa-f:.]*:[0-9A-Fa-f:.]*")) return null;
        InetAddress a;
        try {
            a = InetAddresses.parseNumericAddress(h.substring(1, h.length() - 1));
        } catch (IllegalArgumentException e) {
            return null;
        }
        byte[] b = a.getAddress();
        if (a instanceof Inet4Address) b = new byte[] {0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -1, -1, b[0], b[1], b[2], b[3]};
        int[] g = new int[8];
        for (int i = 0; i < 8; i++) g[i] = (b[2 * i] & 0xff) << 8 | b[2 * i + 1] & 0xff;
        int best = -1, length = 1;
        for (int i = 0; i < 8; i++) {
            int j = i;
            while (j < 8 && g[j] == 0) j++;
            if (j - i > length) {
                best = i;
                length = j - i;
            }
            if (j > i) i = j;
        }
        StringBuilder s = new StringBuilder("[");
        for (int i = 0; i < 8; i++) {
            if (i == best) {
                s.append(i == 0 ? "::" : ":");
                i += length - 1;
                continue;
            }
            s.append(Integer.toHexString(g[i]));
            if (i < 7) s.append(':');
        }
        return s.append(']').toString();
    }
}
