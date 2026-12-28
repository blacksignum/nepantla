// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.graphics.Rect;
import android.os.SystemClock;
import android.view.View;
import android.view.ViewTreeObserver;

final class Strip implements ViewTreeObserver.OnPreDrawListener {
    interface Page {
        void part(int height, int top);

        void placed(int height, int top);
    }

    private static final int TALL = 4096, MOST = 8192, STEP = 64, KINDS = 4, ANSWER_MS = 500;

    private final View view;
    private final Page page;
    private final Rect seen = new Rect();
    private ViewTreeObserver tree;
    private int whole, wide, height, top, now, kind;
    private long asked;

    Strip(View view, Page page) {
        this.view = view;
        this.page = page;
    }

    boolean takes(int w, int h) {
        if (h <= TALL) {
            if (height == 0) return false;
            height = top = now = 0;
            listen(false);
            page.part(0, 0);
            return false;
        }
        boolean fresh = height == 0;
        if (!fresh && h == whole && w == wide) return true;
        whole = h;
        wide = w;
        if (fresh) listen(true);
        look();
        move(0);
        return true;
    }

    void again() {
        whole = 0;
    }

    boolean on() {
        return height != 0;
    }

    int top() {
        return now;
    }

    // Where the newest picture goes in the view.
    Rect part() {
        int from = on() ? now : 0;
        return new Rect(0, from, view.getWidth(), from + (on() ? height : view.getHeight()));
    }

    void listen(boolean on) {
        if (tree != null && tree.isAlive()) tree.removeOnPreDrawListener(this);
        tree = on ? view.getViewTreeObserver() : null;
        if (tree != null) tree.addOnPreDrawListener(this);
    }

    void report(int y, int part) {
        now = y;
        if (part != height) return;
        asked = 0;
        page.placed(height, y);
    }

    private void look() {
        if (!view.getLocalVisibleRect(seen)) seen.set(0, Math.min(seen.top, whole), 0, Math.min(seen.bottom, whole));
    }

    private void move(int way) {
        kind = (kind + 1) % KINDS;
        height = Math.min(MOST, Math.max(TALL, 3 * seen.height()) + KINDS * STEP) - kind * STEP;
        height = Math.min(height, whole);
        int ahead = way * (height - seen.height()) / 8;
        top = Math.max(0, Math.min(seen.centerY() - height / 2 + ahead, whole - height));
        asked = SystemClock.uptimeMillis();
        page.part(height, top);
    }

    @Override
    public boolean onPreDraw() {
        if (height == 0 || asked != 0 && SystemClock.uptimeMillis() - asked < ANSWER_MS) return true;
        look();
        int room = (height - seen.height()) / 3;
        if (seen.top < top + room && top > 0)
            move(-1);
        else if (seen.bottom > top + height - room && top + height < whole)
            move(1);
        return true;
    }
}
