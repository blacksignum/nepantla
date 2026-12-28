// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.webkit.JsDialogHelper;
import android.webkit.JsPromptResult;
import android.webkit.JsResult;
import android.webkit.WebChromeClient;
import android.webkit.WebView;
import java.nio.charset.StandardCharsets;
import java.util.Locale;

final class Dialogs {
    interface Answer {
        void give(int id, boolean accepted, byte[] text);
    }

    private static final int ALERT = 0, CONFIRM = 1, PROMPT = 2, LEAVE = 3;

    private Dialogs() {}

    static void show(WebView view, WebChromeClient client, final Answer answer, final int id, final int kind, String text,
            String url) {
        int cut = text.indexOf('\0');
        String message = cut < 0 ? text : text.substring(0, cut), first = cut < 0 ? "" : text.substring(cut + 1);
        if (kind == LEAVE) message = leaving();
        JsPromptResult result = new JsPromptResult(new JsResult.ResultReceiver() {
            @Override
            public void onJsResultComplete(JsResult r) {
                String s = kind == PROMPT && r.getResult() ? ((JsPromptResult) r).getStringResult() : null;
                answer.give(id, r.getResult(), s == null ? null : s.getBytes(StandardCharsets.UTF_8));
            }
        });
        boolean taken;
        switch (kind) {
            case ALERT:
                taken = client.onJsAlert(view, url, message, result);
                break;
            case CONFIRM:
                taken = client.onJsConfirm(view, url, message, result);
                break;
            case PROMPT:
                taken = client.onJsPrompt(view, url, message, first, result);
                break;
            default:
                taken = client.onJsBeforeUnload(view, url, message, result);
                break;
        }
        if (!taken)
            new JsDialogHelper(result, kind + 1, kind == PROMPT ? first : null, message, url).showDialog(view.getContext());
    }

    private static String leaving() {
        return Locale.getDefault().getLanguage().equals("pt") ? "É possível que as alterações feitas não sejam salvas."
                : "Changes you made may not be saved.";
    }
}
