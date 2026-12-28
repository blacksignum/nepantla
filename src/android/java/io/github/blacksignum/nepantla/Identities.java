// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.util.Base64;
import android.util.Log;
import android.webkit.ClientCertRequest;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import java.nio.BufferUnderflowException;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.security.Principal;
import java.security.PrivateKey;
import java.security.cert.CertificateEncodingException;
import java.security.cert.X509Certificate;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import javax.security.auth.x500.X500Principal;

final class Identities {
    private static final Map<String, byte[]> CHOSEN = new HashMap<>();
    private static final int REMEMBERED = 1 << 16;
    private static final byte[] NONE = {};
    private static final String[] KINDS = {"RSA", "EC"};

    private static int generation;

    private Identities() {}

    static void forget(Runnable done) {
        synchronized (CHOSEN) {
            generation++;
            CHOSEN.clear();
            NetLink.INSTANCE.forgetIdentities(done);
        }
    }

    private static final class Request extends ClientCertRequest {
        private final String host;
        private final int port;
        private final Principal[] principals;
        private final int issued;
        private Asks.Answer answer;

        Request(String host, int port, Principal[] principals, Asks.Answer answer, int issued) {
            this.issued = issued;
            this.host = host;
            this.port = port;
            this.principals = principals;
            this.answer = answer;
        }

        @Override
        public String[] getKeyTypes() {
            return KINDS.clone();
        }

        @Override
        public Principal[] getPrincipals() {
            return principals;
        }

        @Override
        public String getHost() {
            return host;
        }

        @Override
        public int getPort() {
            return port;
        }

        @Override
        public void proceed(PrivateKey key, X509Certificate[] chain) {
            Asks.Answer a = taken();
            byte[] pem = NONE;
            if (key == null || chain == null || chain.length == 0) {
                Log.w(Factory.TAG, "empty client certificate");
            } else {
                pem = pem(key, chain);
                if (!choose(pem)) pem = NONE;
            }
            a.give(pem.length > 0, pem);
        }

        @Override
        public void ignore() {
            taken().give(false, null);
        }

        @Override
        public void cancel() {
            Asks.Answer a = taken();
            choose(NONE);
            a.give(false, null);
        }

        private boolean choose(byte[] pem) {
            synchronized (CHOSEN) {
                if (issued != generation) return false;
                CHOSEN.put(host + ':' + port, pem);
                return true;
            }
        }

        private synchronized Asks.Answer taken() {
            if (answer == null) throw new IllegalStateException("The callback was already called.");
            Asks.Answer a = answer;
            answer = null;
            return a;
        }
    }

    static void ask(WebView view, WebViewClient client, int place, byte[] text, Asks.Answer answer) {
        int port = place & 0xffff;
        int cut = 0;
        while (cut < text.length && text[cut] != 0) cut++;
        if (cut == text.length) {
            answer.give(false, null);
            return;
        }
        String host = new String(text, 0, cut, StandardCharsets.UTF_8);
        byte[] pem;
        int issued;
        synchronized (CHOSEN) {
            issued = generation;
            pem = CHOSEN.get(host + ':' + port);
        }
        if (pem != null || (place & REMEMBERED) != 0) {
            answer.give(pem != null && pem.length > 0, pem);
            return;
        }
        ByteBuffer b = ByteBuffer.wrap(text, cut + 1, text.length - cut - 1).order(ByteOrder.LITTLE_ENDIAN);
        List<Principal> principals = new ArrayList<>();
        while (b.hasRemaining()) {
            try {
                byte[] name = new byte[Math.min(b.getInt(), b.remaining())];
                b.get(name);
                principals.add(new X500Principal(name));
            } catch (IllegalArgumentException | NegativeArraySizeException | BufferUnderflowException e) {
                Log.w(Factory.TAG, "issuer not read: " + e.getClass().getSimpleName());
                answer.give(false, null);
                return;
            }
        }
        client.onReceivedClientCertRequest(view, new Request(host, port,
                principals.isEmpty() ? null : principals.toArray(new Principal[0]), answer, issued));
    }

    private static byte[] pem(PrivateKey key, X509Certificate[] chain) {
        byte[] secret = key.getEncoded();
        if (secret == null || !"PKCS#8".equals(key.getFormat())) {
            Log.w(Factory.TAG, "client certificate not sent: Android does not let its key out (" + key.getClass().getName() + ")");
            return NONE;
        }
        StringBuilder b = new StringBuilder();
        block(b, "PRIVATE KEY", secret);
        try {
            for (X509Certificate c : chain) block(b, "CERTIFICATE", c.getEncoded());
        } catch (CertificateEncodingException e) {
            Log.w(Factory.TAG, "client certificate not encoded: " + e.getClass().getSimpleName());
            return NONE;
        }
        return b.toString().getBytes(StandardCharsets.US_ASCII);
    }

    private static void block(StringBuilder b, String kind, byte[] der) {
        b.append("-----BEGIN ").append(kind).append("-----\n").append(Base64.encodeToString(der, Base64.DEFAULT))
                .append("-----END ").append(kind).append("-----\n");
    }
}
