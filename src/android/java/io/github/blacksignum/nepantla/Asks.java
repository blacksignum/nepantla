// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.net.http.SslCertificate;
import android.net.http.SslError;
import android.os.Handler;
import android.os.Looper;
import android.os.Message;
import android.util.Log;
import android.webkit.HttpAuthHandler;
import android.webkit.SslErrorHandler;
import android.webkit.WebResourceResponse;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import java.io.ByteArrayInputStream;
import java.nio.charset.StandardCharsets;
import java.security.cert.CertificateException;
import java.security.cert.CertificateFactory;
import java.security.cert.X509Certificate;
import java.util.Arrays;
import java.util.HashMap;
import java.util.Map;

final class Asks {
    interface Answer {
        void give(boolean accepted, byte[] text);
    }

    private static final class Once implements Answer {
        private Answer answer;

        Once(Answer answer) {
            this.answer = answer;
        }

        @Override
        public synchronized void give(boolean accepted, byte[] text) {
            if (answer != null) answer.give(accepted, text);
            answer = null;
        }
    }

    private Asks() {}

    static SslCertificate certificate(byte[] der) {
        if (der.length == 0) return null;
        try {
            return new SslCertificate((X509Certificate) CertificateFactory.getInstance("X.509")
                    .generateCertificate(new ByteArrayInputStream(der)));
        } catch (CertificateException e) {
            Log.w(Factory.TAG, "certificate not read: " + e.getClass().getSimpleName());
            return null;
        }
    }

    static void trust(WebView view, WebViewClient client, int error, byte[] text, Answer answer) {
        final Answer once = new Once(answer);
        int cut = 0;
        while (cut < text.length && text[cut] != 0) cut++;
        String url = new String(text, 0, cut, StandardCharsets.UTF_8);
        SslCertificate c = certificate(cut < text.length ? Arrays.copyOfRange(text, cut + 1, text.length) : new byte[0]);
        if (c == null) {
            once.give(false, null);
            return;
        }
        client.onReceivedSslError(view, new SslErrorHandler() {
            @Override
            public void proceed() {
                once.give(true, null);
            }

            @Override
            public void cancel() {
                once.give(false, null);
            }
        }, new SslError(error, c, url));
    }

    static void password(WebView view, WebViewClient client, final boolean first, String text, Answer answer) {
        final Answer once = new Once(answer);
        int cut = text.indexOf('\0');
        client.onReceivedHttpAuthRequest(view, new HttpAuthHandler() {
            @Override
            public boolean useHttpAuthUsernamePassword() {
                return first;
            }

            @Override
            public void proceed(String user, String password) {
                once.give(true, (plain(user) + '\0' + plain(password)).getBytes(StandardCharsets.UTF_8));
            }

            @Override
            public void cancel() {
                once.give(false, null);
            }
        }, text.substring(0, cut), text.substring(cut + 1));
    }

    private static String plain(String s) {
        return s == null ? "" : s;
    }

    static void resend(WebView view, WebViewClient client, Looper looper, Answer answer) {
        final Answer once = new Once(answer);
        Handler taker = new Handler(looper) {
            @Override
            public void handleMessage(Message m) {
                once.give(m.what == 1, null);
            }
        };
        client.onFormResubmission(view, taker.obtainMessage(0), taker.obtainMessage(1));
    }

    static void failed(WebView view, WebViewClient client, int status, boolean main, String text) {
        String[] parts = text.split("\0", 6);
        if (parts.length < 6) return;
        Map<String, String> headers = new HashMap<>();
        for (String line : parts[5].split("\n")) {
            int cut = line.indexOf(": ");
            if (cut > 0) headers.put(line.substring(0, cut), line.substring(cut + 2));
        }
        client.onReceivedHttpError(view, new Request(parts[0], parts[1], false, false, main), new WebResourceResponse(true,
                parts[3], parts[4], status, parts[2], headers, null));
    }
}
