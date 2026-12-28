// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.os.Handler;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;

final class Press implements Runnable {
    interface Page {
        void pointer(int x, int y, int state);

        void touch(int action, int finger, int time, int[] fingers);

        void longPress(boolean taken);
    }

    static final int MOTION = 0, PRESS = 1, RELEASE = 2, CANCEL = 3;
    private static final int DOWN = 0, MOVE = 1, UP = 2, LOST = 3;
    private static final int LATE_MS = 50;

    private View view;
    private final Handler ui;
    private final Page page;
    private final int slop;
    private boolean pressed, mouse, still;
    private float downX, downY;
    private int lastX, lastY;
    private long held;

    Press(View view, Handler ui, Page page) {
        this.view = view;
        this.ui = ui;
        this.page = page;
        slop = ViewConfiguration.get(view.getContext()).getScaledTouchSlop();
    }

    void on(View now) {
        cancel();
        view = now;
    }

    void touch(MotionEvent e) {
        int action = e.getActionMasked();
        if (action == MotionEvent.ACTION_CANCEL) {
            cancel();
            return;
        }
        if (action == MotionEvent.ACTION_DOWN) {
            cancel();
            pressed = still = true;
            mouse = e.getToolType(0) == MotionEvent.TOOL_TYPE_MOUSE;
            held = 0;
            downX = e.getX();
            downY = e.getY();
            if (!mouse) ui.postDelayed(this, ViewConfiguration.getLongPressTimeout() + ViewConfiguration.getTapTimeout());
        }
        if (!pressed) return;
        if (mouse)
            point(e, action);
        else
            fingers(e, action);
    }

    private void point(MotionEvent e, int action) {
        lastX = Math.round(e.getX());
        lastY = Math.round(e.getY());
        if (action == MotionEvent.ACTION_DOWN || action == MotionEvent.ACTION_MOVE) page.pointer(lastX, lastY, MOTION);
        if (action == MotionEvent.ACTION_DOWN) page.pointer(lastX, lastY, PRESS);
        if (action != MotionEvent.ACTION_UP) return;
        pressed = false;
        page.pointer(lastX, lastY, RELEASE);
    }

    private void fingers(MotionEvent e, int action) {
        switch (action) {
            case MotionEvent.ACTION_DOWN:
                send(DOWN, e);
                break;
            case MotionEvent.ACTION_POINTER_DOWN:
                move();
                send(DOWN, e);
                break;
            case MotionEvent.ACTION_MOVE:
                if (still && Math.hypot(e.getX() - downX, e.getY() - downY) <= slop) break;
                move();
                send(MOVE, e);
                break;
            case MotionEvent.ACTION_POINTER_UP:
                send(UP, e);
                break;
            case MotionEvent.ACTION_UP:
                ui.removeCallbacks(this);
                pressed = false;
                send(held != 0 && e.getEventTime() - held < LATE_MS ? LOST : UP, e);
                break;
            default:
                break;
        }
    }

    private void move() {
        still = false;
        ui.removeCallbacks(this);
    }

    private void send(int action, MotionEvent e) {
        int[] fingers = new int[e.getPointerCount() * 3];
        for (int i = 0; i < e.getPointerCount(); i++) {
            fingers[i * 3] = e.getPointerId(i);
            fingers[i * 3 + 1] = Math.round(e.getX(i) * 256);
            fingers[i * 3 + 2] = Math.round(e.getY(i) * 256);
        }
        page.touch(action, e.getPointerId(e.getActionIndex()), (int) e.getEventTime(), fingers);
    }

    void cancel() {
        ui.removeCallbacks(this);
        if (!pressed) return;
        pressed = false;
        if (mouse)
            page.pointer(lastX, lastY, CANCEL);
        else
            page.touch(LOST, 0, 0, new int[0]);
    }

    @Override
    public void run() {
        if (!pressed || !view.isAttachedToWindow()) return;
        held = android.os.SystemClock.uptimeMillis();
        boolean taken = view.performLongClick();
        if (pressed) page.longPress(taken);
    }
}
