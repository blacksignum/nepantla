// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package android.webkit;

import android.os.Handler;

public class HttpAuthHandler extends Handler {
    public HttpAuthHandler() {
        throw new RuntimeException();
    }

    public boolean useHttpAuthUsernamePassword() {
        throw new RuntimeException();
    }

    public void cancel() {}

    public void proceed(String username, String password) {}
}
