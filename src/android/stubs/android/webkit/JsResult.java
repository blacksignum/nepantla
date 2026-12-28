// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package android.webkit;

public class JsResult {
    public interface ResultReceiver {
        void onJsResultComplete(JsResult result);
    }

    public JsResult(ResultReceiver receiver) {}

    public final void cancel() {}

    public final void confirm() {}

    public final boolean getResult() {
        return false;
    }
}
