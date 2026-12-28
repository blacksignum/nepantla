// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package android.webkit;

import android.os.Handler;

public class SslErrorHandler extends Handler {
    public SslErrorHandler() {
        throw new RuntimeException();
    }

    public void proceed() {}

    public void cancel() {}
}
