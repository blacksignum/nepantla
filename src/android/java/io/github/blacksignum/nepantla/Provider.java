// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Context;
import android.content.ContextWrapper;
import android.content.Intent;
import android.content.res.Resources;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.net.http.SslCertificate;
import android.net.Uri;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.Message;
import android.os.SystemClock;
import android.provider.Browser;
import android.util.Base64;
import android.util.Log;
import android.util.SparseArray;
import android.util.SparseBooleanArray;
import android.view.InputDevice;
import android.view.KeyCharacterMap;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.textclassifier.TextClassifier;
import android.webkit.ConsoleMessage;
import android.webkit.DownloadListener;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.ValueCallback;
import android.webkit.WebBackForwardList;
import android.webkit.WebChromeClient;
import android.webkit.WebMessage;
import android.webkit.WebResourceError;
import android.webkit.WebResourceResponse;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;
import java.io.ByteArrayOutputStream;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.lang.reflect.Proxy;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.util.ArrayDeque;
import java.util.Arrays;
import java.util.HashMap;
import java.util.Map;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.regex.Pattern;

final class Provider implements InvocationHandler, Bridge.Guard, Dialogs.Answer, Press.Page, Place.Page,
        FullScreen.Page, ZoomButtons.Page, Strip.Page {
    private static final Class<?> PROVIDER = Factory.type("android.webkit.WebViewProvider");
    private static final Class<?> VIEW = Factory.type("android.webkit.WebViewProvider$ViewDelegate");
    private static final Class<?> SCROLL = Factory.type("android.webkit.WebViewProvider$ScrollDelegate");
    private static final WebViewClient DEFAULT_CLIENT = new WebViewClient();
    private static final int EV_STARTED = 1, EV_COMMITTED = 2, EV_FINISHED = 3, EV_PROGRESS = 4, EV_TITLE = 5,
            EV_URI = 6, EV_ERROR = 7, EV_NAV = 8, EV_IME = 9, EV_SURROUNDING = 10, EV_CARET = 11, EV_KEY_UNHANDLED = 12,
            EV_EVAL_LOST = 13, EV_SAME = 14, EV_ENTRY = 15, EV_HISTORY = 16, EV_WINDOW = 17, EV_CLOSE = 18,
            EV_DIALOG = 19, EV_CONSOLE = 20, EV_RESOURCE = 21, EV_RESOURCE_ERROR = 22, EV_DOWNLOAD = 23, EV_GONE = 24,
            EV_FOUND = 25, EV_STATE = 26, EV_PART = 27, EV_HTTP_ERROR = 28, EV_TLS = 29, EV_AUTH = 30,
            EV_CERTIFICATE = 31, EV_VIEW = 32, EV_FULL_SCREEN = 33, EV_BEYOND = 34, EV_DRAWN = 37, EV_CLIENT_CERTIFICATE = 48,
            EV_PICK = 96, EV_PAGE = 128, EV_ICON = 160, EV_TOUCH_ICON = 161;
    private static final int CMD_GO = 1, CMD_CLEAR_HISTORY = 2, CMD_ANSWER = 3, CMD_ADOPT = 4, CMD_REFUSE = 5,
            CMD_FIND = 6, CMD_FIND_NEXT = 7, CMD_SAVE = 8, CMD_RESTORE = 9, CMD_END_PROCESS = 10,
            CMD_TRUST = 11, CMD_PASSWORD = 12, CMD_CLEAR_CACHE = 13, CMD_FORGET_TRUST = 14,
            CMD_LEAVE_FULL_SCREEN = 17, CMD_LONG_PRESS = 18, CMD_EDIT = 19, CMD_PART = 20,
            CMD_CLIENT_CERTIFICATE = 48, CMD_PICKED = 96;
    private static final int NAVF_GESTURE = 1, NAVF_REDIRECT = 2, NAVF_FRAME = 8, NAVF_RESEND = 32;
    private static final int WINDOWF_DIALOG = 1, WINDOWF_GESTURE = 2, FINISHED_DROPPED = 2;
    private static final int DIALOG_LEAVE = 3, EV_HIT = 192, EV_HELD = 193;
    private static final int AWAY = -10000; // NEPANTLA_PTR_AWAY
    private static final int NAV_RELOAD = 3, NAV_STOP = 4;
    private static final int STATE_WAIT_MS = 500, PORTS_DRAIN_MS = 5000, GONE_SPAN_MS = 30000, MAX_GONE = 3, MAX_ICON = 192;
    private static final int LEAST_HEIGHT = 16, REPORT = 32;
    private static final float ZOOM_IN = 1.25f, ZOOM_OUT = 0.8f;
    private static final ConsoleMessage.MessageLevel[] LEVELS = {ConsoleMessage.MessageLevel.LOG,
        ConsoleMessage.MessageLevel.LOG, ConsoleMessage.MessageLevel.WARNING, ConsoleMessage.MessageLevel.ERROR,
        ConsoleMessage.MessageLevel.TIP};
    private static final int SET_JS = 1, SET_DOM_STORAGE = 2, SET_DATABASE = 4, SET_IMAGES = 8,
            SET_MEDIA_GESTURE = 16, SET_JS_WINDOWS = 32, SET_MULTIPLE_WINDOWS = 64, SET_BLOCK_LOADS = 128,
            SET_OFFLINE = 256, SET_ASKS = 512, SET_FILE_FROM_FILE = 1024, SET_ALL_FROM_FILE = 2048,
            SET_THIRD_PARTY = 4096, SET_WIDE = 1 << 13, SET_OVERVIEW = 1 << 14, SET_PINCH = 1 << 15,
            SET_HIDDEN = 1 << 17, SET_FULL_SCREEN = 1 << 18, SET_NATURAL = 1 << 19,
            SET_WORKERS = 1 << 24,
            SET_GUARDED = 1 << 26;
    private static final Pattern BAD_HEADER = Pattern.compile("[\0\r\n]");
    private static final int INTENT_FLAGS = Intent.FLAG_EXCLUDE_STOPPED_PACKAGES | Intent.FLAG_ACTIVITY_CLEAR_TOP
            | Intent.FLAG_ACTIVITY_SINGLE_TOP | Intent.FLAG_ACTIVITY_MATCH_EXTERNAL | Intent.FLAG_ACTIVITY_NEW_TASK
            | Intent.FLAG_ACTIVITY_MULTIPLE_TASK | Intent.FLAG_ACTIVITY_NEW_DOCUMENT
            | Intent.FLAG_ACTIVITY_RETAIN_IN_RECENTS | Intent.FLAG_ACTIVITY_LAUNCH_ADJACENT;

    private final Factory factory;
    private final WebView view;
    private final Object access;
    private final Object viewDelegate, scrollDelegate;
    private final Settings settings;
    private final float density;
    private final Map<String, Method> supers = new HashMap<>();
    private final Handler ui;
    private final SparseArray<Uri[]> picks = new SparseArray<>();
    private Releaser releaser;
    private volatile long handle;
    private int functor;
    private final Pages pages = new Pages();
    private final Permission permission = new Permission(new Permission.Answer() {
        @Override
        public void give(int id, int types) {
            command(Permission.CMD, id, types, null);
        }
    });
    private final Hit hit = new Hit();
    private final Press press;
    private final Place place;
    private final Strip strip;
    private final ZoomButtons buttons;
    private final Clip clip;
    private FullScreen full;
    private boolean fullFocus;
    private byte[] late;
    private int lateX, lateY;
    private boolean attached, everAttached, natural;
    private int startPercent;
    private boolean held;
    private String pending, first, title, visible, toldTitle;
    private Bitmap favicon;
    private int progress = 100;
    private boolean reloading, again, syncing;
    private final ByteArrayOutputStream parts = new ByteArrayOutputStream();
    private DownloadListener downloads;
    private WebView.FindListener finds;
    private int matches, match;
    private long firstGone;
    private int timesGone;
    private int stateId;
    private ByteArrayOutputStream state;
    private CountDownLatch stateWait;
    private int sentFlags = -1, sentFonts = -1;
    private String sentAgent, sentMore;
    private boolean online = true;
    private SslCertificate certificate;
    private volatile WebViewClient client;
    private volatile boolean asks;
    private final String key = Supply.enter(this);
    private WebChromeClient chrome;
    private boolean paused;
    private final Keys keys = new Keys();
    private final Ime ime;
    private final Bridge bridge;
    private final Ports.Sender sender = new Ports.Sender() {
        @Override
        public boolean command(int kind, int a, int b, byte[] bytes) {
            return Provider.this.command(kind, a, b, bytes);
        }
    };
    private final Ports ports = new Ports(sender);
    private final Compat compat;
    private final Drawn drawn;
    private final Capture capture;
    private Integer background;
    private boolean viewFocused, windowFocused, sentFocus;
    private final ArrayDeque<Pressed> downs = new ArrayDeque<>();
    private final SparseArray<KeyEvent> ups = new SparseArray<>();
    private final SparseBooleanArray waitingUp = new SparseBooleanArray();
    private final SparseBooleanArray swallowed = new SparseBooleanArray();
    private int accent;

    private static final class Pressed {
        final int code;
        final KeyEvent down;
        final long at;

        Pressed(int code, KeyEvent down, long at) {
            this.code = code;
            this.down = down;
            this.at = at;
        }
    }

    private Provider(Factory factory, WebView view, Object access) {
        this.factory = factory;
        this.view = view;
        this.access = access;
        settings = new Settings(factory.userAgent);
        density = view.getResources().getDisplayMetrics().density;
        Looper looper = Looper.myLooper();
        ui = new Handler(looper != null ? looper : Looper.getMainLooper());
        press = new Press(view, ui, this);
        place = new Place(view, this, density);
        strip = new Strip(view, this);
        buttons = new ZoomButtons(view, place, this);
        clip = new Clip(view.getContext(), new Clip.Page() {
            @Override
            public void offers(int kinds) {
                if (handle != 0) Native.clip(handle, kinds);
            }
        });
        ime = new Ime(view, this, ui);
        bridge = new Bridge(ui, this);
        compat = new Compat(view, ui, sender);
        drawn = new Drawn(ui, sender);
        capture = new Capture(sender, place);
        settings.listen(new Runnable() {
            @Override
            public void run() {
                settingsChanged();
            }
        });
        viewDelegate = Proxy.newProxyInstance(Factory.LOADER, new Class<?>[] {VIEW}, this);
        scrollDelegate = Proxy.newProxyInstance(Factory.LOADER, new Class<?>[] {SCROLL}, this);
    }

    static Object create(Factory factory, WebView view, Object access) {
        return Proxy.newProxyInstance(Factory.LOADER, new Class<?>[] {PROVIDER}, new Provider(factory, view, access));
    }

    @Override
    public Object invoke(Object proxy, Method m, Object[] a) throws Throwable {
        Class<?> c = m.getDeclaringClass();
        if (c == Object.class) return Values.object(proxy, m, a);
        if (c == VIEW) return view(m, a);
        if (c == SCROLL) return scroll(m, a);
        return provider(m, a);
    }

    @SuppressWarnings("unchecked")
    private Object provider(Method m, Object[] a) {
        switch (m.getName()) {
            case "init":
                init();
                return null;
            case "getSettings":
                return settings;
            case "getViewDelegate":
                return viewDelegate;
            case "getScrollDelegate":
                return scrollDelegate;
            case "loadUrl":
                String u = (String) a[0];
                if ("chrome://crash".equals(u) || "chrome://kill".equals(u))
                    command(CMD_END_PROCESS, "chrome://crash".equals(u) ? 1 : 0, 0, null);
                else if (!script(u))
                    load(u, a.length > 1 ? (Map<String, String>) a[1] : null);
                return null;
            case "postUrl":
                load((String) a[0], a[1] == null ? new byte[0] : (byte[]) a[1], "\0POST\n", (String) a[0]);
                return null;
            case "loadData":
                load(dataUrl((String) a[0], (String) a[1], (String) a[2]));
                return null;
            case "loadDataWithBaseURL":
                loadWithBase((String) a[0], (String) a[1], (String) a[2], (String) a[3], (String) a[4]);
                return null;
            case "reload":
                reloading = true;
                nav(NAV_RELOAD);
                return null;
            case "stopLoading":
                pending = null;
                pages.settled();
                nav(NAV_STOP);
                return null;
            case "goBack":
                go(-1);
                return null;
            case "goForward":
                go(1);
                return null;
            case "canGoBack":
                return pages.target(-1) >= 0;
            case "canGoForward":
                return pages.target(1) >= 0;
            case "canGoBackOrForward":
                return (Integer) a[0] == 0 || pages.target((Integer) a[0]) >= 0;
            case "goBackOrForward":
                if ((Integer) a[0] != 0) go((Integer) a[0]);
                return null;
            case "clearHistory":
                if (pages.clear()) command(CMD_CLEAR_HISTORY, 0, 0, null);
                return null;
            case "copyBackForwardList":
                return pages.copy();
            case "saveState":
                return save((Bundle) a[0]);
            case "restoreState":
                return restore((Bundle) a[0]);
            case "getUrl":
                return address();
            case "getOriginalUrl":
                return pages.current() != null ? pages.current().original : null;
            case "getFavicon":
                return favicon;
            case "getTitle":
                Pages.Item now = pages.current();
                if (now == null && (title != null && !title.isEmpty() || pending != null || first == null)) return title == null ? "" : title;
                if (now == null) return Pages.plain(first);
                return now.title.isEmpty() ? Pages.plain(now.shown) : now.title;
            case "setDownloadListener":
                downloads = (DownloadListener) a[0];
                return null;
            case "setFindListener":
                finds = (WebView.FindListener) a[0];
                return null;
            case "findAll":
            case "findAllAsync":
                find((String) a[0]);
                return Values.neutral(m.getReturnType());
            case "findNext":
                findNext((Boolean) a[0]);
                return null;
            case "clearMatches":
                matches = match = 0;
                command(CMD_FIND, 0, 0, null);
                return null;
            case "clearCache":
                command(CMD_CLEAR_CACHE, (Boolean) a[0] ? 1 : 0, 0, null);
                return null;
            case "clearSslPreferences":
                command(CMD_FORGET_TRUST, 0, 0, null);
                return null;
            case "setNetworkAvailable":
                online = (Boolean) a[0];
                if (handle != 0) sync();
                return null;
            case "getCertificate":
                return certificate;
            case "setCertificate":
                certificate = (SslCertificate) a[0];
                return null;
            case "setHttpAuthUsernamePassword":
                Singletons.DATABASE.setHttpAuthUsernamePassword((String) a[0], (String) a[1], (String) a[2], (String) a[3]);
                return null;
            case "getHttpAuthUsernamePassword":
                return Singletons.DATABASE.getHttpAuthUsernamePassword((String) a[0], (String) a[1]);
            case "documentHasImages":
                hasImages((Message) a[0]);
                return null;
            case "getProgress":
                return progress;
            case "getScale":
                return place.scale();
            case "getContentWidth":
                return place.wide();
            case "getContentHeight":
                return place.tall();
            case "canZoomIn":
                return place.enlarges();
            case "canZoomOut":
                return place.reduces();
            case "zoomIn":
                return place.enlarges() && place.zoom(ZOOM_IN);
            case "zoomOut":
                return place.reduces() && place.zoom(ZOOM_OUT);
            case "zoomBy":
                return place.zoom((Float) a[0]);
            case "setInitialScale":
                startPercent = Math.max(0, (Integer) a[0]);
                if (handle != 0) sync();
                return null;
            case "invokeZoomPicker":
                pick();
                return null;
            case "getZoomControls":
                return settings.getBuiltInZoomControls() ? buttons.view() : null;
            case "pageUp":
                return place.turn(-1, (Boolean) a[0]);
            case "pageDown":
                return place.turn(1, (Boolean) a[0]);
            case "flingScroll":
                place.fling((Integer) a[0], (Integer) a[1]);
                return null;
            case "setWebViewClient":
                client = (WebViewClient) a[0];
                asks = Supply.intercepts(client);
                if (handle != 0) sync();
                return null;
            case "getWebViewClient":
                return client != null ? client : DEFAULT_CLIENT;
            case "setWebChromeClient":
                chrome = (WebChromeClient) a[0];
                if (handle != 0) sync();
                return null;
            case "getWebChromeClient":
                return chrome;
            case "getHitTestResult":
                return hit.result();
            case "evaluateJavaScript":
                evaluate((String) a[0], (ValueCallback<String>) a[1]);
                return null;
            case "addJavascriptInterface":
                interfaces(bridge.add(a[0], (String) a[1]));
                return null;
            case "removeJavascriptInterface":
                interfaces(bridge.remove((String) a[0]));
                return null;
            case "createWebMessageChannel":
                return ports.channel();
            case "postMessageToMainFrame":
                ports.post((WebMessage) a[0], (Uri) a[1]);
                return null;
            case "capturePicture":
                return capture.picture(view, handle, color());
            case "saveWebArchive":
                if (a.length == 3) Factory.reply((ValueCallback<String>) a[2], null);
                return null;
            case "insertVisualStateCallback":
                final long id = (Long) a[0];
                final WebView.VisualStateCallback callback = (WebView.VisualStateCallback) a[1];
                if (callback != null && handle != 0) {
                    drawn.next(new Runnable() {
                        @Override
                        public void run() {
                            callback.onComplete(id);
                        }
                    });
                }
                return null;
            case "getTextClassifier":
                return TextClassifier.NO_OP;
            case "getRendererRequestedPriority":
                return WebView.RENDERER_PRIORITY_IMPORTANT;
            case "onPause":
                paused = true;
                if (handle != 0) sync();
                return null;
            case "onResume":
                paused = false;
                if (handle != 0) sync();
                return null;
            case "isPaused":
                return paused;
            case "destroy":
                destroy();
                return null;
            default:
                return Values.neutral(m.getReturnType());
        }
    }

    private Object view(Method m, Object[] a) throws Throwable {
        switch (m.getName()) {
            case "onDraw":
                if (full != null) return null;
                place.follow();
                Canvas canvas = (Canvas) a[0];
                int saved = canvas.save();
                canvas.translate(view.getScrollX(), view.getScrollY());
                draw(canvas);
                canvas.restoreToCount(saved);
                return null;
            case "setBackgroundColor":
                background = (Integer) a[0];
                if (handle != 0) sync();
                view.invalidate();
                return null;
            case "onSizeChanged":
                if (full == null) resized();
                return null;
            case "onScrollChanged":
                if (full == null) place.follow();
                return null;
            case "onOverScrolled":
                place.overScrolled((Integer) a[0], (Integer) a[1]);
                return null;
            case "onTouchEvent":
                return full == null && touch((MotionEvent) a[0]);
            case "performLongClick":
                return view.getParent() != null ? callSuper(m, a) : Boolean.FALSE;
            case "onHoverEvent":
                return full == null && hover((MotionEvent) a[0]);
            case "onGenericMotionEvent":
                return full == null && wheel((MotionEvent) a[0]) ? Boolean.TRUE : callSuper(m, a);
            case "dispatchKeyEvent":
                Boolean used = full == null ? key((KeyEvent) a[0]) : null;
                return used != null ? used : callSuper(m, a);
            case "onCreateInputConnection":
                return full == null ? ime.create((EditorInfo) a[0]) : null;
            case "onCheckIsTextEditor":
                return full == null && ime.editing();
            case "onFocusChanged":
                viewFocused = (Boolean) a[0];
                windowFocused |= view.hasWindowFocus();
                focus();
                return null;
            case "onWindowFocusChanged":
                windowFocused = (Boolean) a[0];
                if (!windowFocused) press.cancel();
                focus();
                return null;
            case "onWindowVisibilityChanged":
                callSuper(m, a);
                if (handle != 0) sync();
                return null;
            case "onAttachedToWindow":
            case "onDetachedFromWindow":
                press.cancel();
                attached = m.getName().equals("onAttachedToWindow");
                everAttached |= attached;
                windowFocused = attached && view.hasWindowFocus();
                if (!attached) buttons.hide();
                callSuper(m, a);
                if (strip.on()) strip.listen(attached);
                focus();
                if (handle != 0) sync();
                return null;
            case "onMeasure":
                measure((Integer) a[0], (Integer) a[1]);
                return null;
            case "getHandler":
            case "findFocus":
                return a[0];
            case "isVisibleToUserForAutofill":
                return Boolean.TRUE;
            default:
                return callSuper(m, a);
        }
    }

    private void init() {
        view.setWillNotDraw(false);
        view.setDefaultFocusHighlightEnabled(false);
        view.setFocusable(true);
        view.setFocusableInTouchMode(true);
        if (factory.renderMode != 0) {
            Log.w(Factory.TAG, "nothing to draw with: render mode " + factory.renderMode);
            return;
        }
        handle = Native.create(view, this);
        functor = handle != 0 ? Native.functor(handle) : 0;
        if (handle != 0) NetLink.INSTANCE.view(true);
        compat.resend();
        releaser = new Releaser(handle);
    }

    private void destroy() {
        permission.cancelAll(chrome);
        press.cancel();
        buttons.hide();
        clip.watch(false);
        if (full != null) full.end();
        full = null;
        ports.close();
        compat.close();
        drawn.close();
        functor = 0;
        handle = 0;
        bridge.close();
        Supply.leave(key);
        if (releaser != null) releaser.release();
    }

    private void load(String u) {
        if (u != null) load(u, null, "", u);
    }

    private void load(String u, Map<String, String> headers) {
        StringBuilder b = new StringBuilder();
        if (headers != null) {
            for (Map.Entry<String, String> h : headers.entrySet()) {
                String name = h.getKey(), value = h.getValue();
                if (name == null || name.isEmpty()) continue;
                String bad = "HTTP headers must not contain null, CR, or NL characters. ";
                if (BAD_HEADER.matcher(name).find())
                    throw new IllegalArgumentException(bad + "Invalid header name '" + name + "'.");
                if (value != null && BAD_HEADER.matcher(value).find())
                    throw new IllegalArgumentException(bad + "Header '" + name + "' has invalid value '" + value + "'");
                b.append(name).append(": ").append(value == null ? "" : value).append('\n');
            }
        }
        if (u == null) return;
        Pages.Item now = pages.current();
        boolean same = pending == null && now != null && (now.url.equals(u) || now.url.equals(u + '/'));
        load(u, null, b.length() == 0 ? "" : "\0GET\n" + b, u);
        reloading = same;
    }

    private void load(String u, byte[] body, String extra, String shown) {
        pending = shown;
        reloading = false;
        if (handle == 0) return;
        sync();
        Cookies.INSTANCE.settle();
        Native.load(handle, u.getBytes(StandardCharsets.UTF_8), body, extra.getBytes(StandardCharsets.UTF_8));
    }

    private String address() {
        if (pending != null) return pending;
        Pages.Item now = pages.current();
        return now != null ? now.shown : first;
    }

    private String entry() {
        Pages.Item now = pages.current();
        return now != null ? now.url : first == null ? "" : first;
    }

    @Override
    public boolean command(int kind, int a, int b, byte[] bytes) {
        return handle != 0 && Native.command(handle, kind, a, b, bytes);
    }

    private void go(int steps) {
        int at = pages.target(steps);
        if (at < 0) return;
        pages.heads(at);
        pending = null;
        sync();
        Cookies.INSTANCE.settle();
        command(CMD_GO, at, 0, null);
    }

    private WebBackForwardList save(Bundle b) {
        if (b == null || pages.empty() || handle == 0) return null;
        CountDownLatch wait = new CountDownLatch(1);
        ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        synchronized (pages) {
            stateId++;
            state = bytes;
            stateWait = wait;
        }
        boolean whole = false;
        try {
            whole = command(CMD_SAVE, stateId, 0, null) && wait.await(STATE_WAIT_MS, TimeUnit.MILLISECONDS);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
        synchronized (pages) {
            state = null;
            stateWait = null;
            if (whole && pages.save(b, bytes.toByteArray())) return pages.copy();
        }
        Log.w(Factory.TAG, "page state not saved: " + (whole ? "too long" : "no answer"));
        return null;
    }

    private void keepState(int id, int left, byte[] part) {
        synchronized (pages) {
            if (stateWait == null || id != stateId) return;
            state.write(part, 0, part.length);
            if (left == 0) stateWait.countDown();
        }
    }

    private WebBackForwardList restore(Bundle b) {
        byte[] bytes = b == null || handle == 0 ? null : pages.restore(b);
        if (bytes == null) return null;
        pending = null;
        reloading = true;
        sync();
        Cookies.INSTANCE.settle();
        command(CMD_RESTORE, 0, 0, bytes);
        ui.post(new Runnable() {
            @Override
            public void run() {
                Pages.Item now = pages.current();
                if (now != null) retitle(now.title);
            }
        });
        return pages.copy();
    }

    private void find(String text) {
        if (text == null) throw new IllegalArgumentException("Search string shouldn't be null");
        matches = match = 0;
        command(CMD_FIND, 0, 0, text.getBytes(StandardCharsets.UTF_8));
        if (text.isEmpty()) found(0);
    }

    private void findNext(boolean forward) {
        if (matches == 0) return;
        match = (match + (forward ? 1 : matches - 1)) % matches;
        command(CMD_FIND_NEXT, forward ? 1 : 0, 0, null);
    }

    private void found(int count) {
        matches = count;
        if (match >= count) match = 0;
        if (finds != null) finds.onFindResultReceived(match, count, true);
    }

    private void hasImages(final Message answer) {
        if (answer == null) return;
        evaluate("document.images.length", new ValueCallback<String>() {
            @Override
            public void onReceiveValue(String count) {
                answer.arg1 = count == null || count.equals("null") || count.equals("0") ? 0 : 1;
                answer.sendToTarget();
            }
        });
    }

    private void window(final int id, int flags, final String u) {
        if (chrome == null) {
            command(CMD_REFUSE, id, 0, null);
            return;
        }
        final WebView.WebViewTransport transport = view.new WebViewTransport();
        Handler taker = new Handler(ui.getLooper()) {
            @Override
            public void handleMessage(Message m) {
                hand(id, transport.getWebView(), u);
            }
        };
        if (!chrome.onCreateWindow(view, (flags & WINDOWF_DIALOG) != 0, (flags & WINDOWF_GESTURE) != 0,
                taker.obtainMessage(0, transport)))
            command(CMD_REFUSE, id, 0, null);
    }

    private void hand(int id, WebView child, String u) {
        if (child == view)
            throw new IllegalArgumentException("Parent WebView cannot host its own popup window. Please use "
                    + "WebSettings.setSupportMultipleWindows(false)");
        Provider p = child == null ? null : of(child);
        if (p != null && (p.pending != null || !p.pages.empty()))
            throw new IllegalArgumentException("New WebView for popup window must not have been  previously navigated.");
        if (p == null || p.handle == 0) {
            command(CMD_REFUSE, id, 0, null);
            return;
        }
        p.first = u.isEmpty() || u.equals("about:blank") ? "about:blank" : null;
        p.sync();
        p.command(CMD_ADOPT, id, 0, null);
    }

    private static Provider of(WebView w) {
        try {
            InvocationHandler h = Proxy.getInvocationHandler(WebView.class.getMethod("getWebViewProvider").invoke(w));
            return h instanceof Provider ? (Provider) h : null;
        } catch (ReflectiveOperationException | IllegalArgumentException e) {
            Log.w(Factory.TAG, "no provider for the new window: " + e);
            return null;
        }
    }

    @Override
    public void give(int id, boolean accepted, byte[] text) {
        answer(CMD_ANSWER, id, accepted, text);
    }

    private void answer(final int kind, final int id, final boolean accepted, final byte[] text) {
        if (Looper.myLooper() == ui.getLooper()) {
            command(kind, id, accepted ? 1 : 0, text);
            return;
        }
        ui.post(new Runnable() {
            @Override
            public void run() {
                answer(kind, id, accepted, text);
            }
        });
    }

    void picked(final int id, final Uri[] files, final byte[] about) {
        ui.post(new Runnable() {
            @Override
            public void run() {
                synchronized (picks) {
                    if (picks.indexOfKey(id) < 0) return;
                    if (files != null) picks.put(id, files);
                    else picks.remove(id);
                }
                command(CMD_PICKED, id, files == null ? 0 : files.length, about);
            }
        });
    }

    Uri taken(int id, int index) {
        synchronized (picks) {
            Uri[] files = picks.get(id);
            if (files == null || index < 0 || index >= files.length) return null;
            Uri u = files[index];
            files[index] = null;
            for (Uri other : files) if (other != null) return u;
            picks.remove(id);
            return u;
        }
    }

    private void unpick() {
        synchronized (picks) {
            picks.clear();
        }
    }

    private Asks.Answer answer(final int kind, final int id) {
        return new Asks.Answer() {
            @Override
            public void give(boolean accepted, byte[] text) {
                answer(kind, id, accepted, text);
            }
        };
    }

    private void gone(final boolean crashed) {
        pages.settled();
        unpick();
        RenderProcessGoneDetail detail = new RenderProcessGoneDetail() {
            @Override
            public boolean didCrash() {
                return crashed;
            }

            @Override
            public int rendererPriorityAtExit() {
                return WebView.RENDERER_PRIORITY_IMPORTANT;
            }
        };
        if (client().onRenderProcessGone(view, detail) || handle == 0) return;
        long now = SystemClock.uptimeMillis();
        if (now - firstGone > GONE_SPAN_MS) {
            firstGone = now;
            timesGone = 0;
        }
        if (++timesGone > MAX_GONE) {
            Log.w(Factory.TAG, "page process ended " + timesGone + " times, not reloaded");
            return;
        }
        reloading = true;
        nav(NAV_RELOAD);
    }

    private void error(int code, String t, boolean main, boolean post) {
        int cut = t.indexOf('\n');
        String failed = cut < 0 ? t : t.substring(0, cut), description = cut < 0 ? "" : t.substring(cut + 1);
        if (description.equals("net::ERR_CACHE_MISS") && failed.startsWith("http:") && settings.getBlockNetworkLoads()
                && NetLink.refusesCleartext(String.valueOf(Uri.parse(failed).getHost())))
            description = "net::ERR_CLEARTEXT_NOT_PERMITTED";
        if (description.equals("net::ERR_INVALID_RESPONSE")) description = noAnswer();
        WebResourceError e = PageError.make(code, description);
        if (e != null)
            client().onReceivedError(view, new Request(failed, post ? "POST" : "GET", false, false, main), e);
        else if (main)
            oldError(code, description, failed);
    }

    @SuppressWarnings("deprecation")
    private void oldError(int code, String description, String failed) {
        client().onReceivedError(view, code, description, failed);
    }

    private void console(int level, int line, String t) {
        if (chrome == null || level < 0 || level >= LEVELS.length) return;
        int cut = t.indexOf('\0');
        chrome.onConsoleMessage(new ConsoleMessage(t.substring(cut + 1), cut < 0 ? "" : t.substring(0, cut), line,
                LEVELS[level]));
    }

    private void download(int low, int high, String t) {
        String[] parts = t.split("\0", -1);
        if (parts[0].equals(pending) && pages.current() != null) pending = null;
        if (downloads == null || parts.length < 3) return;
        long size = (long) high << 32 | low & 0xffffffffL;
        downloads.onDownloadStart(parts[0], settings.getUserAgentString(), parts[1], parts[2], Math.max(size, 0));
    }

    private void interfaces(byte[] list) {
        if (list != null && handle != 0) Native.interfaces(handle, list);
    }

    private void evaluate(String script, ValueCallback<String> callback) {
        if (script == null || handle == 0) return;
        sync();
        int id = bridge.expect(callback);
        if (!settings.getJavaScriptEnabled()
                || !Native.evaluate(handle, id, false, script.getBytes(StandardCharsets.UTF_8)))
            bridge.answer(id, "null");
    }

    private boolean script(String u) {
        String s = u == null ? "" : u.trim();
        if (!s.regionMatches(true, 0, "javascript:", 0, 11)) return false;
        if (handle == 0 || !settings.getJavaScriptEnabled()) return true;
        sync();
        byte[] raw = s.substring(11).replaceAll("[\t\r\n]", "").getBytes(StandardCharsets.UTF_8);
        byte[] plain = new byte[raw.length];
        int n = 0;
        for (int i = 0; i < raw.length; i++) {
            int high = i + 2 < raw.length && raw[i] == '%' ? Character.digit(raw[i + 1], 16) : -1;
            int low = high < 0 ? -1 : Character.digit(raw[i + 2], 16);
            plain[n++] = low < 0 ? raw[i] : (byte) (high << 4 | low);
            if (low >= 0) i += 2;
        }
        Native.evaluate(handle, 0, true, Arrays.copyOf(plain, n));
        return true;
    }

    void onPeer(int fd, int kind) {
        if (kind == Capture.PICTURE)
            capture.adopt(fd);
        else if (kind >= Clip.COPIED_HTML)
            clip.peer(fd, kind);
        else
            bridge.adopt(fd, kind);
    }

    private void nav(int command) {
        if (handle == 0) return;
        sync();
        Cookies.INSTANCE.settle();
        Native.nav(handle, command);
    }

    private synchronized void settingsChanged() {
        if (syncing) return;
        syncing = true;
        ui.post(new Runnable() {
            @Override
            public void run() {
                synchronized (Provider.this) {
                    syncing = false;
                }
                if (handle != 0) sync();
            }
        });
    }

    void workersChanged() {
        if (handle == 0) return;
        if (Looper.myLooper() == ui.getLooper())
            sync();
        else
            settingsChanged();
    }

    private void sync() {
        int flags = 0;
        if (settings.getJavaScriptEnabled()) flags |= SET_JS;
        if (settings.getDomStorageEnabled()) flags |= SET_DOM_STORAGE;
        if (settings.getDatabaseEnabled()) flags |= SET_DATABASE;
        if (settings.getLoadsImagesAutomatically() && !settings.getBlockNetworkImage()) flags |= SET_IMAGES;
        if (settings.getMediaPlaybackRequiresUserGesture()) flags |= SET_MEDIA_GESTURE;
        if (settings.getJavaScriptCanOpenWindowsAutomatically()) flags |= SET_JS_WINDOWS;
        if (settings.supportMultipleWindows()) flags |= SET_MULTIPLE_WINDOWS;
        if (settings.getBlockNetworkLoads() && NetLink.INSTANCE.permitted()) flags |= SET_BLOCK_LOADS;
        if (!online) flags |= SET_OFFLINE;
        if (asks) flags |= SET_ASKS;
        if (settings.getAllowFileAccessFromFileURLs()) flags |= SET_FILE_FROM_FILE;
        if (settings.getAllowUniversalAccessFromFileURLs()) flags |= SET_ALL_FROM_FILE;
        if (settings.getAcceptThirdPartyCookies()) flags |= SET_THIRD_PARTY;
        if (settings.getUseWideViewPort()) flags |= SET_WIDE;
        if (settings.getLoadWithOverviewMode()) flags |= SET_OVERVIEW;
        if (settings.supportZoom() && settings.getBuiltInZoomControls()) flags |= SET_PINCH;
        if (hidden()) flags |= SET_HIDDEN;
        if (FullScreen.supported(chrome)) flags |= SET_FULL_SCREEN;
        if (natural) flags |= SET_NATURAL;
        if (Workers.wanted()) flags |= SET_WORKERS;
        if (Trust.guarded()) flags |= SET_GUARDED;
        int fonts = (settings.getMinimumFontSize() & 0xffff) | (settings.getDefaultFontSize() << 16);
        String agent = settings.getUserAgentString();
        StringBuilder b = new StringBuilder().append(settings.getDefaultFixedFontSize());
        for (Object o : new Object[] {settings.getTextZoom(), settings.getDefaultTextEncodingName(),
                settings.getStandardFontFamily(), settings.getFixedFontFamily(), settings.getSansSerifFontFamily(),
                settings.getSerifFontFamily(), settings.getCursiveFontFamily(), settings.getFantasyFontFamily(),
                settings.getCacheMode(), key, settings.getMixedContentMode(),
                startPercent, background == null ? null : Integer.toUnsignedString(background)})
            b.append('\n').append(o == null ? "" : o.toString().replace('\n', ' '));
        String more = b.toString();
        if (flags == sentFlags && fonts == sentFonts && agent.equals(sentAgent) && more.equals(sentMore)) return;
        releaser.blocks((flags & SET_BLOCK_LOADS) != 0);
        if (Color.alpha(color()) < 255) Native.seeThrough(handle);
        sentFlags = flags;
        sentFonts = fonts;
        sentAgent = agent;
        sentMore = more;
        Native.settings(handle, flags, fonts, agent.getBytes(StandardCharsets.UTF_8), more.getBytes(StandardCharsets.UTF_8));
    }

    long handle() {
        return handle;
    }

    void onEvent(final int kind, final int a, final int b, final byte[] piece) {
        if (kind == EV_PART) {
            parts.write(piece, 0, piece.length);
            return;
        }
        if (parts.size() > 0) parts.write(piece, 0, piece.length);
        final byte[] text = parts.size() > 0 ? parts.toByteArray() : piece;
        parts.reset();
        if (kind == EV_STATE) {
            keepState(a, b, text);
            return;
        }
        final boolean plain = kind != EV_SURROUNDING && kind != EV_CARET && kind != EV_ICON && kind != EV_VIEW;
        final String t = plain ? new String(text, StandardCharsets.UTF_8) : "";
        ui.post(new Runnable() {
            @Override
            public void run() {
                if (handle != 0) event(kind, a, b, t, text);
            }
        });
    }

    private void commitVisible(final String u) {
        visible = u;
        drawn.next(new Runnable() {
            @Override
            public void run() {
                if (visible == u) client().onPageCommitVisible(view, u);
            }
        });
    }

    Settings settings() {
        return settings;
    }

    Context context() {
        return view.getContext();
    }

    WebResourceResponse intercept(Request r) {
        WebViewClient c = client;
        return asks && c != null ? c.shouldInterceptRequest(view, r) : null;
    }

    void loads(final String url) {
        ui.post(new Runnable() {
            @Override
            public void run() {
                if (handle != 0) client().onLoadResource(view, url);
            }
        });
    }

    void nothingRead(final Request r) {
        ui.post(new Runnable() {
            @Override
            public void run() {
                WebResourceError e = PageError.make(WebViewClient.ERROR_UNKNOWN, noAnswer());
                if (handle != 0 && e != null) client().onReceivedError(view, r, e);
            }
        });
    }

    private static String noAnswer() {
        Resources r = Resources.getSystem();
        int id = r.getIdentifier("httpError", "string", "android");
        return id == 0 ? "net::ERR_INVALID_RESPONSE" : r.getString(id);
    }

    private WebViewClient client() {
        return client != null ? client : DEFAULT_CLIENT;
    }

    private void event(int kind, int a, int b, String t, byte[] raw) {
        switch (kind) {
            case EV_STARTED:
                pending = null;
                client().onPageStarted(view, t, null);
                break;
            case EV_HELD:
                held = true;
                break;
            case EV_HIT:
                hit.at(a, t);
                break;
            case EV_PAGE:
                page(a, b != 0);
                break;
            case EV_COMMITTED:
                leaveFull();
                bridge.newPage();
                pages.document();
                pages.settled();
                unpick();
                boolean reload = again = reloading;
                reloading = false;
                client().doUpdateVisitedHistory(view, t, reload);
                if (handle != 0) commitVisible(t);
                break;
            case EV_FINISHED:
                int cut = (b & FINISHED_DROPPED) != 0 ? t.indexOf('\0') : -1;
                if (cut >= 0 && pages.current() != null && t.substring(cut + 1).equals(pending)) pending = null;
                client().onPageFinished(view, cut < 0 ? t : t.substring(0, cut));
                break;
            case EV_VIEW:
                if (raw.length < REPORT) break;
                lateX = a;
                lateY = b;
                late = raw;
                if (full == null) report();
                break;
            case EV_FULL_SCREEN:
                if (a != 0)
                    enterFull();
                else
                    leaveFull();
                break;
            case EV_BEYOND:
                if (full == null) place.beyond(a, b);
                break;
            case EV_PROGRESS:
                progress = a;
                if (chrome != null) chrome.onProgressChanged(view, a);
                break;
            case EV_ICON:
                icon(a, b, raw);
                break;
            case EV_TOUCH_ICON:
                if (chrome != null) chrome.onReceivedTouchIconUrl(view, t, a != 0);
                break;
            case EV_TITLE:
                retitle(t);
                break;
            case EV_URI:
                first = t;
                break;
            case EV_ERROR:
                error(a, t, true, b != 0);
                break;
            case EV_NAV:
                if ((b & NAVF_RESEND) != 0)
                    resend(a);
                else
                    decide(a, b, t);
                break;
            case EV_SAME:
                pending = null;
                if (b != 0) reloading = false;
                pages.same();
                client().doUpdateVisitedHistory(view, t, b != 0);
                client().onPageFinished(view, t);
                Pages.Item now = pages.current();
                if (a != 0 && now != null && !now.title.equals(title)) retitle(now.title);
                break;
            case EV_ENTRY:
                pages.entry(a, b, t);
                break;
            case EV_HISTORY:
                pages.placed(a, b);
                break;
            case EV_WINDOW:
                window(a, b, t);
                break;
            case EV_CLOSE:
                if (chrome != null) chrome.onCloseWindow(view);
                break;
            case EV_DIALOG:
                if (chrome == null)
                    give(a, false, null);
                else
                    Dialogs.show(view, chrome, this, a, b, t, b == DIALOG_LEAVE ? address() : entry());
                break;
            case EV_PICK:
                synchronized (picks) {
                    picks.put(a, null);
                }
                Chooser.show(this, view, chrome, a, b, t);
                break;
            case EV_CONSOLE:
                console(a, b, t);
                break;
            case EV_RESOURCE:
                client().onLoadResource(view, t);
                break;
            case EV_RESOURCE_ERROR:
                error(a, t, false, b != 0);
                break;
            case EV_HTTP_ERROR:
                Asks.failed(view, client(), a, b != 0, t);
                break;
            case EV_TLS:
                Asks.trust(view, client(), b, raw, answer(CMD_TRUST, a));
                break;
            case EV_AUTH:
                Asks.password(view, client(), b != 0, t, answer(CMD_PASSWORD, a));
                break;
            case EV_CLIENT_CERTIFICATE:
                Identities.ask(view, client(), b, raw, answer(CMD_CLIENT_CERTIFICATE, a));
                break;
            case EV_CERTIFICATE:
                certificate = Asks.certificate(raw);
                break;
            case EV_DOWNLOAD:
                download(a, b, t);
                break;
            case EV_GONE:
                permission.cancelAll(chrome);
                leaveFull();
                gone(a != 0);
                break;
            case EV_FOUND:
                found(a);
                break;
            case EV_IME:
                ime.state(a != 0, b);
                break;
            case EV_SURROUNDING:
                ime.surrounding(a, b, raw);
                break;
            case EV_CARET:
                if (raw.length >= 8) ime.caret(a, b + above(), word(raw, 0), word(raw, 4));
                break;
            case EV_KEY_UNHANDLED:
                unhandled(a);
                break;
            case Permission.EV_ASK:
                permission.ask(view, chrome, a, b, t);
                break;
            case Permission.EV_CANCELED:
                permission.cancel(chrome, a);
                break;
            case EV_EVAL_LOST:
                if (a != 0) {
                    bridge.answer(a, "null");
                } else {
                    bridge.lost(b);
                    drawn.again();
                }
                break;
            case EV_DRAWN:
                drawn.upTo(a);
                break;
            default:
                break;
        }
    }

    private void icon(int w, int h, byte[] pixels) {
        if (w <= 0 || h <= 0 || pixels.length != 4L * w * h) return;
        Bitmap b = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888);
        b.copyPixelsFromBuffer(ByteBuffer.wrap(pixels));
        int side = Math.max(w, h);
        if (side > MAX_ICON) b = Bitmap.createScaledBitmap(b, Math.max(1, w * MAX_ICON / side), Math.max(1, h * MAX_ICON / side), true);
        pages.icon(b);
        if (chrome != null) chrome.onReceivedIcon(view, b);
        favicon = b;
    }

    private void retitle(String t) {
        title = t;
        Pages.Item now = pages.current();
        String address = now != null ? now.shown : first, shown = t.isEmpty() && address != null ? Pages.plain(address) : t;
        boolean known = shown.equals(toldTitle);
        if (t.isEmpty() && address == null || known && (again || t.isEmpty() && now != null && !address.equals(now.url))) return;
        toldTitle = shown;
        if (chrome != null) chrome.onReceivedTitle(view, shown);
    }

    private void page(final int last, boolean shown) {
        if (!ports.page(last, shown)) return;
        ui.postDelayed(new Runnable() {
            @Override
            public void run() {
                ports.drained(last);
            }
        }, PORTS_DRAIN_MS);
    }

    @Override
    public void port(int document, ByteBuffer b) {
        ports.received(document, b);
    }

    @Override
    public void spoke() {
        ports.spoke();
    }

    @Override
    public void heard(int document, ByteBuffer b) {
        compat.heard(document, b);
    }

    @Override
    public boolean overrides(String u, int flags) {
        if (handle == 0) return true;
        boolean gesture = (flags & NAVF_GESTURE) != 0, redirect = (flags & NAVF_REDIRECT) != 0;
        return client != null
                ? client.shouldOverrideUrlLoading(view, new Request(u, "GET", redirect, gesture, (flags & NAVF_FRAME) == 0))
                : browse(u, gesture, redirect);
    }

    private void resend(final int id) {
        Asks.resend(view, client(), ui.getLooper(), new Asks.Answer() {
            @Override
            public void give(boolean accepted, byte[] text) {
                if (handle == 0) return;
                reloading = accepted;
                sync();
                Native.decide(handle, id, accepted);
            }
        });
    }

    private void decide(int id, int flags, String u) {
        boolean override = true;
        try {
            override = overrides(u, flags);
        } finally {
            if (handle != 0) {
                sync();
                Native.decide(handle, id, !override);
            }
        }
    }

    private boolean browse(String u, boolean gesture, boolean redirect) {
        if (!gesture && !redirect) {
            Log.w(Factory.TAG, "no WebViewClient: navigation without a user gesture dropped");
            return true;
        }
        if (u.startsWith("about:") || u.startsWith("file:///android_asset/") || u.startsWith("file:///android_res/"))
            return false;
        Intent intent;
        try {
            intent = Intent.parseUri(u, Intent.URI_INTENT_SCHEME);
        } catch (Exception e) {
            return false;
        }
        intent.setFlags(intent.getFlags() & INTENT_FLAGS);
        intent.addCategory(Intent.CATEGORY_BROWSABLE);
        intent.setComponent(null);
        intent.setSelector(null);
        Context context = view.getContext();
        intent.putExtra(Browser.EXTRA_APPLICATION_ID, context.getPackageName());
        if (activity(context) == null) return false;
        try {
            context.startActivity(intent);
            return true;
        } catch (ActivityNotFoundException | SecurityException e) {
            Log.w(Factory.TAG, "no WebViewClient and no activity for the link: " + e.getClass().getSimpleName());
            return false;
        }
    }

    static Activity activity(Context c) {
        while (c instanceof ContextWrapper) {
            if (c instanceof Activity) return (Activity) c;
            c = ((ContextWrapper) c).getBaseContext();
        }
        return null;
    }

    private void loadWithBase(String base, String data, String mime, String encoding, String history) {
        String type = mime == null || mime.isEmpty() ? "text/html" : mime, text = data == null ? "" : data;
        if (base != null && base.startsWith("data:")) {
            boolean plain = encoding != null && !encoding.isEmpty() && !encoding.equals("base64");
            load(dataUrl(data, plain ? type + ";charset=" + encoding : mime, encoding));
        } else if (type.equals("text/html") || type.equals("text/plain") || type.equals("application/xhtml+xml")) {
            String shown = history == null || history.isEmpty() ? "about:blank" : history;
            load(base == null ? "" : base, text.getBytes(StandardCharsets.UTF_8), type + '\n' + shown.replace('\n', ' '), shown);
        } else {
            load("data:" + type + ";charset=utf-8;base64,"
                    + Base64.encodeToString(text.getBytes(StandardCharsets.UTF_8), Base64.NO_WRAP));
        }
    }

    private static String dataUrl(String data, String mime, String encoding) {
        StringBuilder b = new StringBuilder("data:").append(mime == null || mime.isEmpty() ? "text/html" : mime);
        if ("base64".equalsIgnoreCase(encoding)) b.append(";base64");
        return b.append(',').append(data == null ? "" : data).toString();
    }

    private View front() {
        return full != null ? full : view;
    }

    private int above() {
        return full != null ? 0 : strip.top();
    }

    private boolean hidden() {
        if (full != null) return paused || full.away();
        return paused || everAttached && (!attached || view.getWindowVisibility() != View.VISIBLE);
    }

    private void resized() {
        if (handle == 0) return;
        int w = front().getWidth(), h = front().getHeight();
        if (full == null && natural) h = Math.max(h, LEAST_HEIGHT);
        if (w <= 0 || h <= 0 || full == null && strip.takes(w, h)) return;
        Native.resize(handle, w, h, Math.round(density * 1000));
    }

    @Override
    public void part(int height, int top) {
        if (full != null) return;
        place.above(top);
        Native.part(handle, height, height == 0 ? 0 : -1);
        command(CMD_PART, height, top, null);
        if (height != 0) Native.resize(handle, view.getWidth(), height, Math.round(density * 1000));
    }

    @Override
    public void placed(int height, int top) {
        Native.part(handle, height, top);
    }

    private void report() {
        ByteBuffer b = ByteBuffer.wrap(late).order(ByteOrder.LITTLE_ENDIAN);
        if (strip.on()) strip.report(lateY, b.getInt(REPORT - 4));
        place.report(lateX, strip.on() ? 0 : lateY, b);
    }

    private int color() {
        return background != null ? background : Color.WHITE;
    }

    @Override
    public void draw(Canvas canvas) {
        if (functor <= 0) return;
        if (!canvas.isHardwareAccelerated()) {
            capture.draw(canvas, front(), handle, full != null ? null : strip.part(), color());
            return;
        }
        if (background != null && !Native.ready(handle)) Capture.fill(canvas, front(), background);
        factory.delegate.drawWebViewFunctor(canvas, functor);
    }

    @Override
    public boolean touch(MotionEvent e) {
        int action = e.getActionMasked();
        if (action == MotionEvent.ACTION_DOWN) {
            if (!front().isFocused()) front().requestFocus();
            place.rest();
        }
        if (action == MotionEvent.ACTION_MOVE && full == null) pick();
        press.touch(e);
        return true;
    }

    @Override
    public boolean hover(MotionEvent e) {
        int action = e.getActionMasked();
        if (action == MotionEvent.ACTION_HOVER_ENTER || action == MotionEvent.ACTION_HOVER_MOVE)
            pointer(Math.round(e.getX()), Math.round(e.getY()), Press.MOTION);
        return true;
    }

    @Override
    public void pointer(int x, int y, int state) {
        if (handle == 0) return;
        if (state == Press.PRESS) held = false;
        y -= above();
        if (state == Press.CANCEL && !held) { // The page may have scripting disabled or may still be processing the press.
            Native.pointer(handle, AWAY, AWAY, Press.MOTION);
            Native.pointer(handle, AWAY, AWAY, Press.RELEASE);
            return;
        }
        Native.pointer(handle, x, y, state);
    }

    @Override
    public void touch(int action, int finger, int time, int[] fingers) {
        for (int i = 2; i < fingers.length; i += 3) fingers[i] -= above() * 256;
        if (handle != 0) Native.touch(handle, action, finger, time, fingers);
    }

    @Override
    public void longPress(boolean taken) {
        command(CMD_LONG_PRESS, taken ? 1 : 0, 0, null);
    }

    @Override
    public boolean wheel(MotionEvent e) {
        if (handle == 0 || e.getActionMasked() != MotionEvent.ACTION_SCROLL || !e.isFromSource(InputDevice.SOURCE_CLASS_POINTER))
            return false;
        int v = Math.round(-e.getAxisValue(MotionEvent.AXIS_VSCROLL) * 120);
        int h = Math.round(e.getAxisValue(MotionEvent.AXIS_HSCROLL) * 120);
        if (v == 0 && h == 0) return false;
        Native.scroll(handle, Math.round(e.getX()), Math.round(e.getY()) - above(), v, h);
        return true;
    }

    private void focus() {
        boolean here = full != null ? full.focused() : viewFocused && windowFocused && attached;
        boolean f = handle != 0 && here;
        if (f == sentFocus) return;
        sentFocus = f;
        if (f) {
            byte[] map = keys.first();
            if (map != null) Native.keymap(handle, map);
        }
        Native.focus(handle, f);
        clip.watch(f);
    }

    private Object scroll(Method m, Object[] a) throws Throwable {
        switch (m.getName()) {
            case "computeHorizontalScrollRange":
                return view.getWidth() + place.maxX();
            case "computeVerticalScrollRange":
                return view.getHeight() + place.maxY();
            case "computeHorizontalScrollOffset":
                return view.getScrollX();
            case "computeVerticalScrollOffset":
                return view.getScrollY();
            case "computeVerticalScrollExtent":
                return view.getHeight();
            case "computeScroll":
                place.step();
                return null;
            default:
                return callSuper(m, a);
        }
    }

    @Override
    public void scrollBy(int x, int y, int maxX, int maxY, boolean touch) {
        access("overScrollBy", new Class<?>[] {int.class, int.class, int.class, int.class, int.class, int.class, int.class,
                int.class, boolean.class}, x, y, view.getScrollX(), view.getScrollY(), maxX, maxY, 0, 0, touch);
    }

    @Override
    public void scrollTo(int x, int y) {
        access("super_scrollTo", new Class<?>[] {int.class, int.class}, x, y);
    }

    @Override
    public void sized() {
        if (place.resizes()) view.requestLayout();
        view.invalidate();
    }

    @Override
    public void scaled(float before, float now) {
        client().onScaleChanged(view, before, now);
        buttons.update();
    }

    @Override
    public void zoom(boolean in) {
        if (in ? place.enlarges() : place.reduces()) place.zoom(in ? ZOOM_IN : ZOOM_OUT);
    }

    private void pick() {
        if (settings.supportZoom() && settings.getBuiltInZoomControls() && settings.getDisplayZoomControls()) buttons.show();
    }

    boolean edit(int id) {
        String what = id == android.R.id.copy ? "Copy" : id == android.R.id.cut ? "Cut" : id == android.R.id.paste ? "Paste"
                : id == android.R.id.pasteAsPlainText ? "PasteAsPlainText" : id == android.R.id.selectAll ? "SelectAll" : null;
        if (what == null) return false;
        clip.refresh();
        return command(CMD_EDIT, 0, 0, what.getBytes(StandardCharsets.UTF_8));
    }

    private void enterFull() {
        if (full != null) return;
        if (!FullScreen.supported(chrome)) {
            command(CMD_LEAVE_FULL_SCREEN, 0, 0, null);
            return;
        }
        final FullScreen now = new FullScreen(view.getContext(), this);
        buttons.hide();
        fullFocus = view.isFocused();
        full = now;
        if (fullFocus) now.requestFocus();
        show(now);
        view.invalidate();
        FrameLayout whole = new FrameLayout(view.getContext());
        whole.addView(now);
        chrome.onShowCustomView(whole, new WebChromeClient.CustomViewCallback() {
            @Override
            public void onCustomViewHidden() {
                if (full == now) leave();
            }
        });
    }

    private void leaveFull() {
        if (full == null) return;
        full.end();
        full = null;
        show(view);
        strip.again();
        resized();
        view.invalidate();
        if (fullFocus) view.requestFocus();
        if (late != null) report();
        if (chrome != null) chrome.onHideCustomView();
    }

    private void show(View now) {
        press.on(now);
        ime.on(now);
        Native.target(handle, now);
        changed();
    }

    @Override
    public void changed() {
        if (handle == 0) return;
        focus();
        sync();
    }

    @Override
    public void size() {
        if (full != null) resized();
    }

    @Override
    public InputConnection input(EditorInfo out) {
        return ime.create(out);
    }

    @Override
    public boolean editing() {
        return ime.editing();
    }

    @Override
    public void leave() {
        command(CMD_LEAVE_FULL_SCREEN, 0, 0, null);
    }

    @Override
    public Boolean key(KeyEvent e) {
        if (handle == 0 || e.isSystem() || (client != null && client.shouldOverrideKeyEvent(view, e))) return null;
        int action = e.getAction();
        if (action == KeyEvent.ACTION_MULTIPLE && e.getKeyCode() == KeyEvent.KEYCODE_UNKNOWN)
            return ime.insert(e.getCharacters()) ? Boolean.TRUE : null;
        int code = keys.code(e);
        if (code == 0) return edited(e);
        windowFocused |= view.hasWindowFocus();
        viewFocused |= view.isFocused();
        focus();
        if (e.isCtrlPressed() || e.isShiftPressed()) clip.refresh();
        byte[] map = keys.keymap(e, code);
        if (map != null) Native.keymap(handle, map);
        int depressed = keys.depressed(e.getMetaState()), locked = Keys.locked(e.getMetaState());
        if (action == KeyEvent.ACTION_MULTIPLE) {
            for (int i = 0; i < e.getRepeatCount(); i++) {
                Native.key(handle, code, true, depressed, locked);
                Native.key(handle, code, false, depressed, locked);
            }
            return Boolean.TRUE;
        }
        boolean down = action == KeyEvent.ACTION_DOWN;
        if (!down && swallowed.get(code)) {
            swallowed.delete(code);
            return Boolean.TRUE;
        }
        if (down && dead(e, code)) return Boolean.TRUE;
        Native.key(handle, code, down, depressed, locked);
        track(e, code, down);
        return Boolean.TRUE;
    }

    private Boolean edited(KeyEvent e) {
        int k = e.getKeyCode(), id = k == KeyEvent.KEYCODE_COPY ? android.R.id.copy : k == KeyEvent.KEYCODE_CUT ? android.R.id.cut
                : k == KeyEvent.KEYCODE_PASTE ? android.R.id.paste : 0;
        if (id == 0) return null;
        if (e.getAction() == KeyEvent.ACTION_DOWN) edit(id);
        return Boolean.TRUE;
    }

    private boolean dead(KeyEvent e, int code) {
        if (!ime.editing()) {
            accent = 0;
            return false;
        }
        if (KeyEvent.isModifierKey(e.getKeyCode())) return false;
        int c = e.getUnicodeChar(e.getMetaState());
        if ((c & KeyCharacterMap.COMBINING_ACCENT) != 0) {
            swallowed.put(code, true);
            if (e.getRepeatCount() > 0) return true;
            int a = c & KeyCharacterMap.COMBINING_ACCENT_MASK;
            int before = accent;
            accent = before == a ? 0 : a;
            if (before != 0) ime.endAccent(String.valueOf((char) before));
            if (accent != 0) ime.showAccent(String.valueOf((char) accent));
            return true;
        }
        if (accent == 0) return false;
        int pending = accent;
        accent = 0;
        boolean del = e.getKeyCode() == KeyEvent.KEYCODE_DEL;
        int combined = c != 0 && !del ? KeyCharacterMap.getDeadChar(pending, c) : 0;
        ime.endAccent(del ? "" : String.valueOf((char) (combined != 0 ? combined : pending)));
        if (combined == 0 && !del) return false;
        swallowed.put(code, true);
        return true;
    }

    private void track(KeyEvent e, int code, boolean down) {
        long now = SystemClock.uptimeMillis();
        while (!downs.isEmpty() && (downs.size() > 32 || now - downs.peekFirst().at > 1000)) downs.removeFirst();
        if (down) {
            ups.remove(code);
            downs.addLast(new Pressed(code, new KeyEvent(e), now));
            return;
        }
        if (waitingUp.get(code)) {
            waitingUp.delete(code);
            client().onUnhandledKeyEvent(view, e);
            return;
        }
        for (Pressed p : downs) {
            if (p.code == code) {
                ups.put(code, new KeyEvent(e));
                return;
            }
        }
    }

    private void unhandled(int code) {
        Pressed found = null;
        for (Pressed p : downs) {
            if (p.code == code) {
                found = p;
                break;
            }
        }
        if (found == null) return;
        downs.remove(found);
        client().onUnhandledKeyEvent(view, found.down);
        KeyEvent up = ups.get(code);
        if (up != null) {
            ups.remove(code);
            client().onUnhandledKeyEvent(view, up);
        } else {
            waitingUp.put(code, true);
        }
    }

    private static int word(byte[] b, int i) {
        return (b[i] & 0xff) | (b[i + 1] & 0xff) << 8 | (b[i + 2] & 0xff) << 16 | (b[i + 3] & 0xff) << 24;
    }

    private void measure(int widthSpec, int heightSpec) {
        ViewGroup.LayoutParams wanted = view.getLayoutParams();
        boolean now = wanted != null && wanted.height == ViewGroup.LayoutParams.WRAP_CONTENT;
        if (now != natural) {
            natural = now;
            if (handle != 0) sync();
            if (full == null) resized();
        }
        int[] size = place.measure(widthSpec, heightSpec);
        access("setMeasuredDimension", new Class<?>[] {int.class, int.class}, size[0], size[1]);
    }

    private void access(String name, Class<?>[] types, Object... a) {
        try {
            access.getClass().getMethod(name, types).invoke(access, a);
        } catch (InvocationTargetException e) {
            throw e.getCause() instanceof RuntimeException ? (RuntimeException) e.getCause() : new IllegalStateException(e.getCause());
        } catch (ReflectiveOperationException e) {
            Log.w(Factory.TAG, "WebView without " + name, e);
        }
    }

    private Object callSuper(Method m, Object[] a) throws Throwable {
        Method s = superMethod(m);
        return s == null ? Values.neutral(m.getReturnType()) : invokeAccess(s, a);
    }

    private Object invokeAccess(Method s, Object... a) throws Throwable {
        try {
            return s.invoke(access, a);
        } catch (InvocationTargetException e) {
            throw e.getCause();
        }
    }

    private Method superMethod(Method m) {
        String key = m.getName() + Arrays.toString(m.getParameterTypes());
        synchronized (supers) {
            if (supers.containsKey(key)) return supers.get(key);
            Method s = null;
            try {
                s = access.getClass().getMethod("super_" + m.getName(), m.getParameterTypes());
                if (s.getReturnType() != m.getReturnType()) s = null;
            } catch (NoSuchMethodException e) {
                s = null;
            }
            supers.put(key, s);
            return s;
        }
    }

    private static final class Releaser {
        private long handle;
        private boolean blocking;

        Releaser(long handle) {
            this.handle = handle;
        }

        synchronized void blocks(boolean now) {
            if (handle == 0 || now == blocking) return;
            blocking = now;
            NetLink.INSTANCE.blocks(now);
        }

        synchronized void release() {
            if (handle == 0) return;
            Native.destroy(handle);
            blocks(false);
            NetLink.INSTANCE.view(false);
            handle = 0;
        }

        @Override
        protected void finalize() throws Throwable {
            try {
                release();
            } finally {
                super.finalize();
            }
        }
    }
}
