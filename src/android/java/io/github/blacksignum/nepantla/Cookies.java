// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;
import android.webkit.CookieManager;
import android.webkit.ValueCallback;
import android.webkit.WebView;
import java.net.URISyntaxException;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.regex.Pattern;

final class Cookies extends CookieManager {
    static final Cookies INSTANCE = new Cookies();
    private static final Pattern DOMAIN = Pattern.compile(";[\\t ]*domain[\\t ]*=", Pattern.CASE_INSENSITIVE);
    private static final String[] SCHEMES = {"http", "https", "file"};
    private static final int MAX_LINE = 1024 * 1024;
    private static final byte[] NOTHING = {};
    static volatile int targetSdk = Build.VERSION.SDK_INT;

    private final CookieLink link = new CookieLink();
    private boolean accept = true;

    void settle() {
        link.settle();
    }

    void wake() {
        link.wake();
    }

    void removeStorage() {
        link.send(CookieLink.REMOVE_STORAGE, NOTHING, new CookieLink.Reply(null, null));
    }

    @Override
    public synchronized void setAcceptCookie(boolean accept) {
        if (this.accept == accept) return;
        this.accept = accept;
        link.policy(accept ? 1 : 0);
    }

    @Override
    public synchronized boolean acceptCookie() {
        return accept;
    }

    @Override
    public void setAcceptThirdPartyCookies(WebView webview, boolean accept) {
        ((Settings) webview.getSettings()).setAcceptThirdPartyCookies(accept);
    }

    @Override
    public boolean acceptThirdPartyCookies(WebView webview) {
        return ((Settings) webview.getSettings()).getAcceptThirdPartyCookies();
    }

    @Override
    public void setCookie(String url, String value) {
        byte[] data = request(url, value);
        if (data != null) link.call(CookieLink.SET, data);
    }

    @Override
    public void setCookie(String url, String value, ValueCallback<Boolean> callback) {
        byte[] data = request(url, value);
        if (data != null) link.send(CookieLink.SET, data, reply(callback, "SetCookie"));
    }

    @Override
    public String getCookie(String url) {
        String fixed;
        try {
            fixed = address(url);
        } catch (URISyntaxException e) {
            Log.e(Factory.TAG, "cookies not read, address not understood");
            return null;
        }
        byte[] data = Bridge.utf8(fixed);
        if (data.length > MAX_LINE) return null;
        String text = link.call(CookieLink.GET, data).text;
        return text == null || text.trim().isEmpty() ? null : text;
    }

    @SuppressWarnings("unused")
    public String getCookie(String url, boolean privateBrowsing) {
        return getCookie(url);
    }

    @Override
    public void removeSessionCookie() {
        link.call(CookieLink.REMOVE_SESSION, NOTHING);
    }

    @Override
    public void removeSessionCookies(ValueCallback<Boolean> callback) {
        link.send(CookieLink.REMOVE_SESSION, NOTHING, reply(callback, "removeSessionCookies"));
    }

    @Override
    public void removeAllCookie() {
        link.call(CookieLink.REMOVE_ALL, NOTHING);
    }

    @Override
    public void removeAllCookies(ValueCallback<Boolean> callback) {
        link.send(CookieLink.REMOVE_ALL, NOTHING, reply(callback, "removeAllCookies"));
    }

    @Override
    public boolean hasCookies() {
        return link.call(CookieLink.HAS, NOTHING).result != 0;
    }

    @SuppressWarnings("unused")
    public boolean hasCookies(boolean privateBrowsing) {
        return hasCookies();
    }

    @Override
    public void removeExpiredCookie() {}

    @Override
    public void flush() {
        link.call(CookieLink.FLUSH, NOTHING);
    }

    protected boolean allowFileSchemeCookiesImpl() {
        return false;
    }

    protected void setAcceptFileSchemeCookiesImpl(boolean accept) {
        if (accept) Log.w(Factory.TAG, "cookies for file: pages are not supported");
    }

    private static CookieLink.Reply reply(ValueCallback<Boolean> callback, String what) {
        if (callback == null) return new CookieLink.Reply(null, null);
        if (Looper.myLooper() == null)
            throw new IllegalStateException(what + " must be called on a thread with a running Looper.");
        return new CookieLink.Reply(callback, new Handler());
    }

    private static byte[] request(String url, String value) {
        if (value == null) {
            Log.e(Factory.TAG, "cookie not set, no value");
            return null;
        }
        try {
            url = address(url);
        } catch (URISyntaxException e) {
            Log.e(Factory.TAG, "cookie not set, address not understood");
            return null;
        }
        if (url.startsWith("http:///.")) {
            String domain = url.substring(8);
            url = "http://" + domain.substring(1);
            if (!DOMAIN.matcher(value).find()) value += (value.trim().endsWith(";") ? " Domain=" : "; Domain=") + domain;
        }
        byte[] u = Bridge.utf8(url), v = Bridge.utf8(value);
        if (u.length + v.length > MAX_LINE) u = v = NOTHING;
        return ByteBuffer.allocate(8 + u.length + v.length).order(ByteOrder.LITTLE_ENDIAN)
                .putInt((targetSdk < Build.VERSION_CODES.R ? 1 : 0) | (targetSdk >= Build.VERSION_CODES.S ? 2 : 0)).putInt(u.length).put(u).put(v).array();
    }

    private static String address(String text) throws URISyntaxException {
        int n = text.length(), at = 0;
        String scheme = "";
        for (String s : SCHEMES) {
            if (!text.regionMatches(true, 0, s + "://", 0, s.length() + 3)) continue;
            scheme = s;
            at = s.length() + 3;
        }
        int stop = at;
        while (stop < n && "/?#".indexOf(text.charAt(stop)) < 0) stop++;
        String user = "";
        int mark = text.lastIndexOf('@', stop - 1);
        if (mark > at && text.charAt(at) != ':') {
            user = text.substring(at, mark + 1);
            at = mark + 1;
        }
        int end = at;
        if (end < n && text.charAt(end) == '[') {
            while (++end < n && "0123456789abcdefABCDEF:.".indexOf(text.charAt(end)) >= 0) {}
            end = end < n && end > at + 1 && text.charAt(end) == ']' ? end + 1 : at;
        } else {
            while (end < n && (named(text.charAt(end)) || end > at && text.charAt(end) == '.')) end++;
        }
        String host = text.substring(at, end);
        int port = -1;
        if (end < n && text.charAt(end) == ':') {
            int from = ++end;
            while (end < n && text.charAt(end) >= '0' && text.charAt(end) <= '9') end++;
            if (end == from && scheme.isEmpty()) throw new URISyntaxException(text, "Bad port");
            try {
                if (end > from) port = Integer.parseInt(text.substring(from, end));
            } catch (NumberFormatException e) {
                throw new URISyntaxException(text, "Bad port");
            }
        }
        int hash = text.indexOf('#', end);
        for (int i = hash; i >= 0 && i < n; i++)
            if ("\n\r\u0085\u2028\u2029".indexOf(text.charAt(i)) >= 0) throw new URISyntaxException(text, "Bad address");
        String path = text.substring(end, hash < 0 ? n : hash);
        if (!path.startsWith("/")) path = "/" + path;
        if (scheme.isEmpty()) scheme = port == 443 ? "https" : "http";
        boolean plain = port == -1 || scheme.equals("file") || port == (scheme.equals("https") ? 443 : 80);
        return scheme + "://" + user + host + (plain ? "" : ":" + port) + path;
    }

    private static boolean named(char c) {
        return c < 0x80 ? c >= 'a' && c <= 'z' || c >= 'A' && c <= 'Z' || c >= '0' && c <= '9' || c == '%' || c == '_' || c == '-'
                : c >= 0xa0 && c <= 0xd7ff || c >= 0xf900 && c <= 0xfdcf || c >= 0xfdf0 && c <= 0xffef;
    }
}
