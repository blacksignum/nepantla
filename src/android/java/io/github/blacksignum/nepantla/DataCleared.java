// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.net.LocalSocket;
import android.net.LocalSocketAddress;
import android.net.Uri;
import android.os.SystemClock;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;

public final class DataCleared extends BroadcastReceiver {
    private static final byte[] MAGIC = {'N', 'P', 'C', 2};
    private static final int WAIT_MS = 3000, RETRY_MS = 500, ANSWER_MS = 2000, DONE = 1;

    @Override
    public void onReceive(final Context context, Intent intent) {
        Uri data = intent.getData();
        final String name = data == null ? null : data.getSchemeSpecificPart();
        final int uid = intent.getIntExtra(Intent.EXTRA_UID, -1);
        if (!Intent.ACTION_PACKAGE_DATA_CLEARED.equals(intent.getAction()) || name == null || uid < 0) return;
        final long when = System.currentTimeMillis();
        final PendingResult result = goAsync();
        new Thread("NepantlaCleared") {
            @Override
            public void run() {
                try {
                    DataClearedAgain.plan(context, uid, name, when);
                    if (reported(uid, name, when)) DataClearedAgain.cancel(context, uid, name, when);
                } finally {
                    result.finish();
                }
            }
        }.start();
    }

    static boolean reported(int uid, String name, long when) {
        byte[] packageName = name.getBytes(StandardCharsets.UTF_8);
        if (packageName.length == 0 || packageName.length > Profile.NAME) return true;
        ByteBuffer b = ByteBuffer.allocate(MAGIC.length + Profile.SECRET + Profile.NAME).order(ByteOrder.LITTLE_ENDIAN);
        b.put(MAGIC).putInt(uid).putLong(when);
        b.position(MAGIC.length + Profile.SECRET);
        b.put(packageName);
        long end = SystemClock.uptimeMillis() + WAIT_MS;
        while (!sent(b.array())) {
            if (SystemClock.uptimeMillis() >= end) return false;
            SystemClock.sleep(RETRY_MS);
        }
        return true;
    }

    private static boolean sent(byte[] report) {
        for (String path : CookieLink.PATHS) {
            try (LocalSocket s = new LocalSocket(LocalSocket.SOCKET_STREAM)) {
                s.connect(new LocalSocketAddress(path, LocalSocketAddress.Namespace.FILESYSTEM));
                s.setSoTimeout(ANSWER_MS);
                s.getOutputStream().write(report);
                if (s.getInputStream().read() == DONE) return true;
            } catch (IOException e) {
                continue;
            }
        }
        return false;
    }
}
