// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.app.Application;
import android.content.pm.ApplicationInfo;
import android.content.res.AssetManager;
import android.content.res.Resources;
import android.content.res.XmlResourceParser;
import android.net.http.X509TrustManagerExtensions;
import android.os.StrictMode;
import android.util.Log;
import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.security.KeyStore;
import java.security.cert.CertificateException;
import java.security.cert.CertificateExpiredException;
import java.security.cert.CertificateFactory;
import java.security.cert.CertificateNotYetValidException;
import java.security.cert.X509Certificate;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import javax.net.ssl.TrustManager;
import javax.net.ssl.TrustManagerFactory;
import javax.net.ssl.X509TrustManager;
import org.xmlpull.v1.XmlPullParser;
import org.xmlpull.v1.XmlPullParserException;

final class Trust {
    private static final int TRUSTED = 30, UNTRUSTED = 31, EXPIRED = 32, NOT_YET_VALID = 33, INVALID = 34;
    private static final int MAX_COOKIES = 64;
    private static final String STOCK = "android.security.net.config.RootTrustManager";
    private static final List<String> SERVER_USES = Arrays.asList("1.3.6.1.5.5.7.3.1", "2.5.29.37.0",
            "2.16.840.1.113730.4.1", "1.3.6.1.4.1.311.10.3.3");
    private static Boolean guarded;
    private static X509TrustManager manager;

    private Trust() {}

    private static synchronized X509TrustManager manager() throws GeneralSecurityException {
        if (manager != null) return manager;
        TrustManagerFactory f = TrustManagerFactory.getInstance(TrustManagerFactory.getDefaultAlgorithm());
        f.init((KeyStore) null);
        for (TrustManager m : f.getTrustManagers()) {
            if (m instanceof X509TrustManager) return manager = (X509TrustManager) m;
        }
        throw new GeneralSecurityException("no TrustManager");
    }

    static int judge(byte[] question) {
        try {
            int cut = 0;
            while (question[cut] != 0) cut++;
            String host = new String(question, 0, cut, StandardCharsets.UTF_8);
            ByteBuffer b = ByteBuffer.wrap(question, cut + 1, question.length - cut - 1).order(ByteOrder.LITTLE_ENDIAN);
            CertificateFactory factory = CertificateFactory.getInstance("X.509");
            List<X509Certificate> chain = new ArrayList<>();
            while (b.hasRemaining()) {
                byte[] der = new byte[Math.min(b.getInt(), b.remaining())];
                b.get(der);
                try {
                    chain.add((X509Certificate) factory.generateCertificate(new ByteArrayInputStream(der)));
                } catch (CertificateException e) {
                    if (chain.isEmpty()) return INVALID;
                }
            }
            return judge(host, chain.toArray(new X509Certificate[0]));
        } catch (GeneralSecurityException | RuntimeException e) {
            Log.w(Factory.TAG, "certificate not judged: " + e.getClass().getSimpleName());
            return UNTRUSTED;
        }
    }

    private static int judge(String host, X509Certificate[] chain) throws GeneralSecurityException {
        try {
            chain[0].checkValidity();
        } catch (CertificateExpiredException e) {
            return EXPIRED;
        } catch (CertificateNotYetValidException e) {
            return NOT_YET_VALID;
        }
        List<String> uses = chain[0].getExtendedKeyUsage();
        if (uses != null && Collections.disjoint(uses, SERVER_USES)) return INVALID;
        try {
            new X509TrustManagerExtensions(manager()).checkServerTrusted(chain, "RSA", host);
            return TRUSTED;
        } catch (CertificateException e) {
            Log.i(Factory.TAG, "certificate refused by the app's rules");
            return UNTRUSTED;
        }
    }

    static synchronized boolean guarded() {
        if (guarded == null) {
            StrictMode.ThreadPolicy rules = StrictMode.allowThreadDiskReads();
            try {
                guarded = !manager().getClass().getName().equals(STOCK) || strict(NetLink.INSTANCE.app());
            } catch (GeneralSecurityException | IOException | XmlPullParserException | RuntimeException e) {
                Log.w(Factory.TAG, "network security configuration not read, every server is judged: " + e.getClass().getSimpleName());
                guarded = true;
            } finally {
                StrictMode.setThreadPolicy(rules);
            }
        }
        return guarded;
    }

    private static boolean strict(Application app) throws IOException, XmlPullParserException, GeneralSecurityException {
        int id = configuration(app);
        if (id == 0) return false;
        boolean debuggable = (app.getApplicationInfo().flags & ApplicationInfo.FLAG_DEBUGGABLE) != 0;
        boolean extra = false, system = false, user = false;
        try (XmlResourceParser x = app.getResources().getXml(id)) {
            for (int e = x.next(); e != XmlPullParser.END_DOCUMENT; e = x.next()) {
                String tag = x.getName();
                if (e == XmlPullParser.START_TAG && tag.equals("debug-overrides") && !debuggable) {
                    for (int depth = x.getDepth(); e != XmlPullParser.END_TAG || x.getDepth() > depth; ) e = x.next();
                } else if (tag != null && tag.equals("debug-overrides")) {
                    extra = e == XmlPullParser.START_TAG;
                } else if (e == XmlPullParser.START_TAG && tag.equals("pin-set")) {
                    return true;
                } else if (e == XmlPullParser.START_TAG && tag.equals("trust-anchors")) {
                    system = false;
                } else if (e == XmlPullParser.START_TAG && tag.equals("certificates")) {
                    String src = x.getAttributeValue(null, "src");
                    system |= "system".equals(src);
                    user |= "user".equals(src);
                    if (!"system".equals(src) && !"user".equals(src)) return true;
                } else if (e == XmlPullParser.END_TAG && tag.equals("trust-anchors") && !extra && !system) {
                    return true;
                }
            }
        }
        return user && userAuthorities();
    }

    private static int configuration(Application app) throws IOException, XmlPullParserException {
        AssetManager assets = app.getAssets();
        for (int cookie = 1; cookie < MAX_COOKIES; cookie++) {
            try (XmlResourceParser x = assets.openXmlResourceParser(cookie, "AndroidManifest.xml")) {
                boolean mine = false;
                for (int e = x.next(); e != XmlPullParser.END_DOCUMENT; e = x.next()) {
                    if (e != XmlPullParser.START_TAG) continue;
                    if (x.getName().equals("manifest")) {
                        mine = app.getPackageName().equals(x.getAttributeValue(null, "package"))
                                && x.getAttributeValue(null, "split") == null;
                        if (!mine) break;
                    } else if (mine && x.getName().equals("application")) {
                        for (int i = 0; i < x.getAttributeCount(); i++)
                            if (x.getAttributeNameResource(i) == android.R.attr.networkSecurityConfig) return x.getAttributeResourceValue(i, 0);
                        return 0;
                    }
                }
            } catch (IOException e) {
                continue;
            }
        }
        throw new Resources.NotFoundException("manifest of " + app.getPackageName());
    }

    private static boolean userAuthorities() throws GeneralSecurityException, IOException {
        KeyStore store = KeyStore.getInstance("AndroidCAStore");
        store.load(null, null);
        for (String alias : Collections.list(store.aliases())) if (alias.startsWith("user:")) return true;
        return false;
    }
}
