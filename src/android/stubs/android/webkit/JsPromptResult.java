// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package android.webkit;

public class JsPromptResult extends JsResult {
    public JsPromptResult(ResultReceiver receiver) {
        super(receiver);
    }

    public void confirm(String result) {}

    public String getStringResult() {
        return null;
    }
}
