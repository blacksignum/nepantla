// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.app.Application;
import android.content.Context;
import android.os.StrictMode;
import android.util.Log;
import java.io.File;
import java.io.IOException;
import java.io.RandomAccessFile;
import java.nio.ByteBuffer;
import java.nio.channels.FileLock;
import java.nio.charset.StandardCharsets;
import java.security.SecureRandom;

final class Profile {
    private static final byte[] MAGIC = {'N', 'P', 'T', 3};
    static final int SECRET = 32, NAME = 480;
    static volatile byte[] hello;

    private Profile() {}

    static void load(Application app, String suffix) {
        StrictMode.ThreadPolicy rules = StrictMode.allowThreadDiskWrites();
        boolean interrupted = Thread.interrupted();
        try {
            byte[] name = (app.getPackageName() + (suffix == null ? "" : ":" + suffix)).getBytes(StandardCharsets.UTF_8);
            if (name.length > NAME) throw new IOException("name of " + name.length + " bytes");
            File dir = app.getDir("nepantla" + (suffix == null ? "" : "_" + suffix), Context.MODE_PRIVATE);
            ByteBuffer b = ByteBuffer.allocate(MAGIC.length + SECRET + NAME);
            hello = b.put(MAGIC).put(secret(new File(dir, "secret"))).put(name).array();
        } catch (IOException | RuntimeException e) {
            Log.e(Factory.TAG, "no profile, the Linux WebView stays closed to this app: " + e.getClass().getSimpleName());
        } finally {
            StrictMode.setThreadPolicy(rules);
            if (interrupted) Thread.currentThread().interrupt();
        }
    }

    private static byte[] secret(File file) throws IOException {
        byte[] s = new byte[SECRET];
        try (RandomAccessFile f = new RandomAccessFile(file, "rw"); FileLock lock = f.getChannel().lock()) {
            if (f.length() == SECRET) {
                f.readFully(s);
                return s;
            }
            new SecureRandom().nextBytes(s);
            f.setLength(0);
            f.write(s);
            f.getFD().sync();
        }
        return s;
    }
}
