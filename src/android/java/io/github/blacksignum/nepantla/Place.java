// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.graphics.Rect;
import android.os.SystemClock;
import android.view.View;
import android.widget.OverScroller;
import java.nio.ByteBuffer;

final class Place {
    interface Page {
        boolean command(int kind, int a, int b, byte[] bytes);

        void scrollBy(int x, int y, int maxX, int maxY, boolean touch);

        void scrollTo(int x, int y);

        void sized();

        void scaled(float before, float now);
    }

    private static final int CMD_SCROLL = 15, CMD_SCALE = 16, REPORT = 32;
    private static final int OVERLAP = 24, SPEED = 480, MAX_MS = 750;
    private static final float ZOOM_ROOM = 0.007f, SAME = 0.002f;
    private static final int ANSWER_MS = 500, FREE = Integer.MAX_VALUE;

    private final View view;
    private final Page page;
    private final OverScroller scroller;
    private final float density;
    private int x, y, width, height, tall, serial;
    private float scale, least, most, next;
    private boolean told;
    private long ordered, zoomed;
    private int above;
    private int limit;
    private boolean freeWidth, fixed = true;

    Place(View view, Page page, float density) {
        this.view = view;
        this.page = page;
        this.density = density;
        scale = next = least = most = density;
        scroller = new OverScroller(view.getContext());
    }

    void report(int nowX, int nowY, ByteBuffer b) {
        int w = b.getInt(), h = b.getInt();
        tall = b.getInt();
        float before = scale;
        scale = b.getFloat();
        least = b.getFloat();
        most = b.getFloat();
        if (Math.abs(next - scale) < SAME * scale) zoomed = 0;
        boolean sized = w != width || h != height;
        boolean heard = b.getInt() == serial || SystemClock.uptimeMillis() - ordered > ANSWER_MS;
        width = w;
        height = h;
        if (sized) page.sized();
        if (heard && moved(nowX, nowY)) {
            told = false;
            x = nowX;
            y = nowY;
            page.scrollBy(x - view.getScrollX(), y - view.getScrollY(), maxX(), maxY(), false);
        }
        if (scale != before) page.scaled(before, scale);
    }

    private boolean moved(int nowX, int nowY) {
        int near = told ? (int) Math.ceil(scale) : 0;
        return Math.abs(nowX - x) > near || Math.abs(nowY - y) > near;
    }

    void beyond(int dx, int dy) {
        int sx = view.getScrollX(), sy = view.getScrollY();
        if (dx < 0 && sx <= 0 || dx > 0 && sx >= maxX() || dy < 0 && sy <= 0 || dy > 0 && sy >= maxY())
            page.scrollBy(dx, dy, maxX(), maxY(), true);
    }

    void overScrolled(int toX, int toY) {
        page.scrollTo(clamp(toX, maxX()), clamp(toY, maxY()));
        follow();
    }

    void follow() {
        int toX = clamp(view.getScrollX(), maxX()), toY = clamp(view.getScrollY(), maxY());
        if (toX == x && toY == y) return;
        x = toX;
        y = toY;
        told = true;
        ordered = SystemClock.uptimeMillis();
        serial++;
        page.command(CMD_SCROLL, x, y + above, new byte[] {(byte) serial, (byte) (serial >> 8), (byte) (serial >> 16), (byte) (serial >> 24)});
    }

    void step() {
        if (!scroller.computeScrollOffset()) return;
        int dx = scroller.getCurrX() - view.getScrollX(), dy = scroller.getCurrY() - view.getScrollY();
        if (dx != 0 || dy != 0) page.scrollBy(dx, dy, maxX(), maxY(), false);
        view.postInvalidateOnAnimation();
    }

    void rest() {
        scroller.abortAnimation();
    }

    void fling(int speedX, int speedY) {
        scroller.fling(view.getScrollX(), view.getScrollY(), speedX, speedY, 0, maxX(), 0, maxY());
        view.postInvalidateOnAnimation();
    }

    boolean turn(int way, boolean whole) {
        int size = view.getHeight(), step = size > 2 * OVERLAP ? size - OVERLAP : size / 2;
        int from = view.getScrollY(), to = whole ? way < 0 ? 0 : maxY() : clamp(from + way * step, maxY());
        if (to == from) return false;
        scroller.startScroll(view.getScrollX(), from, 0, to - from, Math.min(Math.abs(to - from) * 1000 / SPEED, MAX_MS));
        view.postInvalidateOnAnimation();
        return true;
    }

    void above(int hidden) {
        above = hidden;
    }

    boolean enlarges() {
        return (most - scale()) / density > ZOOM_ROOM;
    }

    boolean reduces() {
        return (scale() - least) / density > ZOOM_ROOM;
    }

    boolean zoom(float by) {
        next = Math.max(least, Math.min(scale() * by, most));
        zoomed = SystemClock.uptimeMillis();
        return page.command(CMD_SCALE, Float.floatToIntBits(by), 0, null);
    }

    int[] measure(int widthSpec, int heightSpec) {
        freeWidth = View.MeasureSpec.getMode(widthSpec) == View.MeasureSpec.UNSPECIFIED;
        int mode = View.MeasureSpec.getMode(heightSpec);
        limit = mode == View.MeasureSpec.UNSPECIFIED ? FREE : View.MeasureSpec.getSize(heightSpec);
        fixed = mode == View.MeasureSpec.EXACTLY;
        int w = freeWidth ? width : View.MeasureSpec.getSize(widthSpec), h = fixed ? limit : Math.min(height, limit);
        return new int[] {w < width ? w | View.MEASURED_STATE_TOO_SMALL : w, h < height ? h | View.MEASURED_STATE_TOO_SMALL : h};
    }

    boolean resizes() {
        return freeWidth && width != view.getWidth() || !fixed && Math.min(height, limit) != view.getHeight();
    }

    float scale() {
        return zoomed != 0 && SystemClock.uptimeMillis() - zoomed < ANSWER_MS ? next : scale;
    }

    int wide() {
        return Math.round(width / scale);
    }

    int tall() {
        return tall;
    }

    // The whole page, with the corner of what is seen of it at the origin.
    Rect page() {
        int left = -view.getScrollX(), top = -view.getScrollY();
        return new Rect(left, top, left + width, top + height);
    }

    int maxX() {
        return Math.max(0, width - view.getWidth());
    }

    int maxY() {
        return Math.max(0, height - view.getHeight());
    }

    private static int clamp(int at, int max) {
        return Math.max(0, Math.min(at, max));
    }
}
