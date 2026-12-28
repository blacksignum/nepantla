// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.content.ContentResolver;
import android.content.Context;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.os.Process;
import android.util.Log;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.lang.ref.WeakReference;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.SynchronousQueue;
import java.util.concurrent.ThreadFactory;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.concurrent.TimeUnit;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

final class Supply {
    interface Reply {
        void give(int result);
    }

    static final int NOTHING = 8, NOT_MINE = 9, FAILED = 7, REST_S = 10;
    private static final int DENIED = 10, MISSING = 11, EMPTY = 12;
    private static final int THREADS = 64, PIECE = 64 * 1024, HEAD = 4;
    private static final String ASSETS = "/android_asset/", RESOURCES = "/android_res/";
    private static final Pattern RANGE = Pattern.compile("(?i)\\s*bytes\\s*=\\s*(\\d{0,18})\\s*-\\s*(\\d{0,18})\\s*");
    private static final Map<String, WeakReference<Provider>> VIEWS = new HashMap<>();
    static final ThreadFactory MAKER = new ThreadFactory() {
        @Override
        public Thread newThread(Runnable r) {
            Thread t = new Thread(r, "NepantlaSupply");
            t.setDaemon(true);
            return t;
        }
    };
    private static final ThreadPoolExecutor WORKERS = new ThreadPoolExecutor(THREADS, THREADS, REST_S, TimeUnit.SECONDS,
            new LinkedBlockingQueue<Runnable>(), MAKER);
    private static final ThreadPoolExecutor PIPES = new ThreadPoolExecutor(0, Integer.MAX_VALUE, REST_S, TimeUnit.SECONDS,
            new SynchronousQueue<Runnable>(), MAKER);
    private static int last;

    static {
        WORKERS.allowCoreThreadTimeOut(true);
    }

    private Supply() {}

    static synchronized String enter(Provider p) {
        String key = Process.myPid() + ":" + ++last;
        VIEWS.put(key, new WeakReference<>(p));
        return key;
    }

    static synchronized void leave(String key) {
        VIEWS.remove(key);
    }

    static synchronized List<Provider> views() {
        List<Provider> all = new ArrayList<>();
        for (WeakReference<Provider> r : VIEWS.values()) {
            Provider p = r.get();
            if (p != null) all.add(p);
        }
        return all;
    }

    static void run(Runnable r) {
        PIPES.execute(r);
    }

    static synchronized Provider view(String key) {
        WeakReference<Provider> p = VIEWS.get(key);
        return p == null ? null : p.get();
    }

    static boolean intercepts(WebViewClient c) {
        if (c == null) return false;
        for (Class<?> second : new Class<?>[] {WebResourceRequest.class, String.class}) {
            try {
                if (c.getClass().getMethod("shouldInterceptRequest", WebView.class, second).getDeclaringClass() != WebViewClient.class)
                    return true;
            } catch (NoSuchMethodException e) {
                return true;
            }
        }
        return false;
    }

    static void ask(byte[] payload, final int port, final Reply reply) {
        final String[] parts = new String(payload, StandardCharsets.UTF_8).split("\0", 4);
        final boolean worker = parts.length == 4 && Workers.KEY.equals(parts[0]);
        final Provider p = parts.length == 4 && !worker ? view(parts[0]) : null;
        if (p == null && !worker) {
            reply.give(-NOT_MINE);
            return;
        }
        WORKERS.execute(new Runnable() {
            @Override
            public void run() {
                if (worker)
                    Workers.answer(request(parts, false), port, reply);
                else
                    answer(p, request(parts, port != 0), reply);
            }
        });
    }

    private static Request request(String[] parts, boolean main) {
        TreeMap<String, String> headers = new TreeMap<>(String.CASE_INSENSITIVE_ORDER);
        for (String line : parts[3].split("\n")) {
            int cut = line.indexOf(": ");
            if (cut > 0) headers.put(line.substring(0, cut), line.substring(cut + 2));
        }
        return new Request(parts[1], parts[2], main, headers);
    }

    private static void answer(Provider p, Request r, final Reply reply) {
        Uri u = r.getUrl();
        String scheme = String.valueOf(u.getScheme()), path = u.getPath() == null ? "" : u.getPath();
        boolean file = scheme.equals("file"), content = scheme.equals("content");
        boolean own = file && (path.startsWith(ASSETS) || path.startsWith(RESOURCES));
        if (file && !own && !p.settings().getAllowFileAccess() || content && !p.settings().getAllowContentAccess()) {
            reply.give(-DENIED);
            return;
        }
        WebResourceResponse a = own || content ? open(p, u, path) : null;
        final boolean fixed = own && a != null;
        if (a == null) a = p.intercept(r);
        if (a == null) p.loads(r.getUrl().toString());
        if (a == null && file && !own) a = open(p, u, path);
        if (a == null) {
            reply.give(file || content ? -MISSING : -NOTHING);
            return;
        }
        if (a.getData() == null) {
            if (a.getStatusCode() != 0 && document(r)) {
                reply.give(-EMPTY);
                return;
            }
            if (!file && !content) p.nothingRead(r);
        }
        stream(a, r, fixed, reply);
    }

    static void stream(final WebResourceResponse a, WebResourceRequest r, final boolean fixed, final Reply reply) {
        final String range = r.getRequestHeaders().get("Range");
        PIPES.execute(new Runnable() {
            @Override
            public void run() {
                send(a, range, fixed, reply);
            }
        });
    }

    private static boolean document(Request r) {
        String accept = r.getRequestHeaders().get("Accept");
        return r.isForMainFrame() || accept != null && accept.startsWith("text/html");
    }

    private static WebResourceResponse open(Provider p, Uri u, String path) {
        Context c = p.context();
        try {
            if ("content".equals(u.getScheme())) {
                ContentResolver from = c.getContentResolver();
                InputStream in = from.openInputStream(u);
                return in == null ? null : new WebResourceResponse(from.getType(u), null, in);
            }
            InputStream in;
            if (path.startsWith(ASSETS)) {
                in = c.getAssets().open(path.substring(ASSETS.length()));
            } else if (path.startsWith(RESOURCES)) {
                String[] name = path.substring(RESOURCES.length()).split("/", 2);
                int dot = name.length == 2 ? name[1].indexOf('.') : -1;
                String entry = name.length != 2 ? "" : dot < 0 ? name[1] : name[1].substring(0, dot);
                int id = c.getResources().getIdentifier(entry, name[0], c.getPackageName());
                if (id == 0) return null;
                in = c.getResources().openRawResource(id);
            } else {
                in = new FileInputStream(new File(path));
            }
            return new WebResourceResponse(null, null, in);
        } catch (IOException | RuntimeException e) {
            Log.w(Factory.TAG, "page content not opened: " + e.getClass().getSimpleName());
            return null;
        }
    }

    private static byte[] head(WebResourceResponse a, boolean fixed, long[] part) {
        int status = a.getStatusCode();
        boolean none = a.getData() == null;
        String reason = a.getReasonPhrase();
        if (status == 0 && !fixed) status = none ? 404 : 200;
        if (reason == null || reason.isEmpty()) reason = none ? "Not Found" : "OK";
        StringBuilder b = new StringBuilder().append(status).append('\0').append(clean(reason)).append('\0')
                .append(none ? "" : clean(a.getMimeType())).append('\0').append(none ? "" : clean(a.getEncoding())).append('\0');
        if (a.getResponseHeaders() != null)
            for (Map.Entry<String, String> e : a.getResponseHeaders().entrySet())
                if (e.getKey() != null && e.getValue() != null)
                    b.append(clean(e.getKey())).append(": ").append(clean(e.getValue())).append('\n');
        return b.append('\0').append(part[0]).append(' ').append(part[2]).toString().getBytes(StandardCharsets.UTF_8);
    }

    private static long number(String s) {
        return s.isEmpty() ? -1 : Long.parseLong(s);
    }

    // Apps answer a request for a part with the whole stream, because Chromium skips to the part by itself. Gives the
    // first byte, how many to send and the size of the whole, or -1 if the stream does not tell it.
    private static long[] part(InputStream in, String range) throws IOException {
        long whole = -1, first = 0, last = -1;
        try {
            if (in != null) whole = in.available();
        } catch (IOException | RuntimeException e) {
            Log.w(Factory.TAG, "page content without a size: " + e.getClass().getSimpleName());
        }
        if (whole <= 0 || whole == Integer.MAX_VALUE) whole = -1;
        Matcher m = RANGE.matcher(range == null ? "" : range);
        if (in != null && m.matches()) {
            long from = number(m.group(1)), to = number(m.group(2));
            if (from >= 0 && (to < 0 || to >= from)) {
                first = from;
                last = to;
            } else if (from < 0 && to > 0 && whole > 0) {
                first = Math.max(0, whole - to);
            }
        }
        if (whole > 0 && first >= whole) throw new IOException("the part begins after the end");
        for (long left = first, n; left > 0; left -= n)
            if ((n = in.skip(left)) <= 0) throw new IOException("the part was not reached");
        return new long[] {first, last < 0 ? Long.MAX_VALUE : last - first + 1, whole};
    }

    private static String clean(String s) {
        return s == null ? "" : s.replaceAll("[\\x00-\\x08\\x0a-\\x1f]+", " ").trim();
    }

    private static void frame(OutputStream out, byte[] b, int size) throws IOException {
        ByteBuffer.wrap(b).order(ByteOrder.nativeOrder()).putInt(0, size);
        out.write(b, 0, HEAD + size);
    }

    static void frames(OutputStream out, InputStream in) throws IOException {
        byte[] b = new byte[HEAD + PIECE];
        for (int n; (n = in.read(b, HEAD, PIECE)) >= 0; ) if (n > 0) frame(out, b, n);
        frame(out, b, 0);
    }

    private static void send(WebResourceResponse a, String range, boolean fixed, Reply reply) {
        ParcelFileDescriptor[] pipe;
        try {
            pipe = ParcelFileDescriptor.createPipe();
        } catch (IOException e) {
            Log.w(Factory.TAG, "page content: " + e.getClass().getSimpleName());
            reply.give(-FAILED);
            return;
        }
        reply.give(pipe[0].detachFd());
        InputStream in = a.getData();
        try (OutputStream out = new ParcelFileDescriptor.AutoCloseOutputStream(pipe[1])) {
            long[] part = part(in, range);
            byte[] first = head(a, fixed, part), b = new byte[HEAD + Math.max(PIECE, first.length)];
            System.arraycopy(first, 0, b, HEAD, first.length);
            frame(out, b, first.length);
            long left = part[1];
            for (int n; in != null && left > 0 && (n = in.read(b, HEAD, (int) Math.min(PIECE, left))) >= 0; left -= n)
                if (n > 0) frame(out, b, n);
            frame(out, b, 0);
        } catch (IOException | RuntimeException e) {
            Log.w(Factory.TAG, "page content cut: " + e.getClass().getSimpleName());
        } finally {
            try {
                if (in != null) in.close();
            } catch (IOException | RuntimeException e) {
                Log.w(Factory.TAG, "page content not closed: " + e.getClass().getSimpleName());
            }
        }
    }
}
