// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.app.Activity;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Rect;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.webkit.WebChromeClient;
import android.window.OnBackInvokedCallback;
import android.window.OnBackInvokedDispatcher;

final class FullScreen extends View {
    interface Page {
        void draw(Canvas canvas);

        void size();

        boolean touch(MotionEvent e);

        boolean hover(MotionEvent e);

        boolean wheel(MotionEvent e);

        Boolean key(KeyEvent e);

        void changed();

        InputConnection input(EditorInfo out);

        boolean editing();

        void leave();
    }

    private final OnBackInvokedCallback back = new OnBackInvokedCallback() {
        @Override
        public void onBackInvoked() {
            if (page != null) page.leave();
        }
    };
    private Page page;
    private Activity activity;
    private boolean attached, everAttached;

    FullScreen(Context context, Page page) {
        super(context);
        this.page = page;
        setWillNotDraw(false);
        setDefaultFocusHighlightEnabled(false);
        setFocusable(true);
        setFocusableInTouchMode(true);
    }

    void end() {
        page = null;
        listen(null);
    }

    boolean away() {
        return everAttached && (!attached || getWindowVisibility() != VISIBLE);
    }

    boolean focused() {
        return attached && isFocused() && hasWindowFocus();
    }

    private void listen(Activity now) {
        if (activity != null) activity.getOnBackInvokedDispatcher().unregisterOnBackInvokedCallback(back);
        activity = now;
        if (now != null) now.getOnBackInvokedDispatcher().registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, back);
    }

    private void changed() {
        if (page != null) page.changed();
    }

    static boolean supported(WebChromeClient client) {
        boolean shows = false, hides = false;
        for (Class<?> c = client == null ? null : client.getClass(); c != null && c != WebChromeClient.class; c = c.getSuperclass()) {
            shows |= declares(c, "onShowCustomView", View.class, WebChromeClient.CustomViewCallback.class);
            hides |= declares(c, "onHideCustomView");
        }
        return shows && hides;
    }

    private static boolean declares(Class<?> c, String name, Class<?>... types) {
        try {
            return c.getDeclaredMethod(name, types) != null;
        } catch (NoSuchMethodException | LinkageError e) {
            return false;
        }
    }

    @Override
    protected void onDraw(Canvas canvas) {
        if (page != null) page.draw(canvas);
    }

    @Override
    protected void onSizeChanged(int w, int h, int oldW, int oldH) {
        super.onSizeChanged(w, h, oldW, oldH);
        if (page != null) page.size();
    }

    @Override
    public boolean onTouchEvent(MotionEvent e) {
        return page != null && page.touch(e);
    }

    @Override
    public boolean onHoverEvent(MotionEvent e) {
        return page != null && page.hover(e);
    }

    @Override
    public boolean onGenericMotionEvent(MotionEvent e) {
        return page != null && page.wheel(e) || super.onGenericMotionEvent(e);
    }

    @Override
    public boolean dispatchKeyEvent(KeyEvent e) {
        if (page == null) return super.dispatchKeyEvent(e);
        if (e.getKeyCode() == KeyEvent.KEYCODE_BACK && e.getAction() == KeyEvent.ACTION_UP) {
            page.leave();
            return true;
        }
        Boolean used = page.key(e);
        return used != null ? used : super.dispatchKeyEvent(e);
    }

    @Override
    public InputConnection onCreateInputConnection(EditorInfo out) {
        return page != null ? page.input(out) : null;
    }

    @Override
    public boolean onCheckIsTextEditor() {
        return page != null && page.editing();
    }

    @Override
    protected void onFocusChanged(boolean focused, int direction, Rect from) {
        super.onFocusChanged(focused, direction, from);
        changed();
    }

    @Override
    public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        changed();
    }

    @Override
    protected void onWindowVisibilityChanged(int visibility) {
        super.onWindowVisibilityChanged(visibility);
        changed();
    }

    @Override
    protected void onAttachedToWindow() {
        super.onAttachedToWindow();
        attached = everAttached = true;
        listen(page == null ? null : Provider.activity(getContext()));
        changed();
    }

    @Override
    protected void onDetachedFromWindow() {
        super.onDetachedFromWindow();
        attached = false;
        listen(null);
        changed();
    }
}
