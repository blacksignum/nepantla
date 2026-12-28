// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.os.Handler;
import java.util.ArrayDeque;

final class Drawn {
    private static final int CMD_DRAWN = 21, LIMIT_MS = 10000;

    private final Handler ui;
    private final Ports.Sender sender;
    private final ArrayDeque<Wait> waiting = new ArrayDeque<>();
    private int last;

    Drawn(Handler ui, Ports.Sender sender) {
        this.ui = ui;
        this.sender = sender;
    }

    private final class Wait implements Runnable {
        final int id = ++last;
        final Runnable then;

        Wait(Runnable then) {
            this.then = then;
        }

        @Override
        public void run() {
            upTo(id);
        }
    }

    // Runs it once a frame has all the page has now, or at the limit: an app may show the page only then.
    void next(Runnable then) {
        Wait w = new Wait(then);
        waiting.add(w);
        sender.command(CMD_DRAWN, w.id, 0, null);
        ui.postDelayed(w, LIMIT_MS);
    }

    void upTo(int id) {
        while (!waiting.isEmpty() && waiting.peek().id <= id) {
            Wait w = waiting.remove();
            ui.removeCallbacks(w);
            w.then.run();
        }
    }

    // The Linux side fell and starts again with the same page.
    void again() {
        if (!waiting.isEmpty()) sender.command(CMD_DRAWN, last, 0, null);
    }

    void close() {
        for (Wait w : waiting) ui.removeCallbacks(w);
        waiting.clear();
    }
}
