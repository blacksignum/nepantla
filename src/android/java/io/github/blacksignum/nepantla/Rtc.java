// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import java.util.concurrent.Callable;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.FutureTask;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.ThreadFactory;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;

final class Rtc {
    private static final int UDP = 1 << 16, ADDRESSES = 1 << 17, RESOLVE = 1 << 18;
    static final int FLAGS = UDP | ADDRESSES | RESOLVE;
    private static final int NAME = 1, TIMEOUT = 3, FAILED = 7;
    // Time out before the worker's 10-second deadline so it can distinguish slow DNS lookups from missing replies.
    private static final int DEADLINE_MS = 8000;
    // Twice the worker's per-document request limit.
    private static final int MAX_LOOKUPS = 16, REST_S = 10;

    // A timed-out getaddrinfo call still occupies its thread until it returns. Queued lookups must meet the same
    // deadline even when all threads are busy.
    private static final ThreadPoolExecutor LOOKUPS = new ThreadPoolExecutor(MAX_LOOKUPS, MAX_LOOKUPS, REST_S,
            TimeUnit.SECONDS, new LinkedBlockingQueue<Runnable>(), new ThreadFactory() {
                @Override
                public Thread newThread(Runnable r) {
                    Thread t = new Thread(r, "NepantlaLookup");
                    t.setDaemon(true);
                    return t;
                }
            });

    static {
        LOOKUPS.allowCoreThreadTimeOut(true);
    }

    private Rtc() {}

    // Returns a caller-owned file descriptor or a negative NEPANTLA_NET_* error code.
    static int open(byte[] text, int port, int flags) {
        switch (flags & FLAGS) {
            case UDP:
                return udp(text, port);
            case ADDRESSES:
                return addresses();
            case RESOLVE:
                return resolve(text);
            default:
                return -FAILED;
        }
    }

    private static int resolve(final byte[] name) {
        FutureTask<byte[]> found = new FutureTask<>(new Callable<byte[]>() {
            @Override
            public byte[] call() {
                return lookup(name);
            }
        });
        LOOKUPS.execute(found);
        try {
            byte[] lines = found.get(DEADLINE_MS, TimeUnit.MILLISECONDS);
            return lines == null ? -NAME : pipe(lines);
        } catch (TimeoutException e) {
            LOOKUPS.remove(found);
            return -TIMEOUT;
        } catch (ExecutionException e) {
            return -FAILED;
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            return -FAILED;
        }
    }

    private static native int udp(byte[] address, int port);

    private static native int addresses();

    private static native byte[] lookup(byte[] name);

    private static native int pipe(byte[] lines);
}
