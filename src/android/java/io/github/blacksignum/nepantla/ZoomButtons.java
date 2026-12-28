// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.ZoomButtonsController;

@SuppressWarnings("deprecation")
final class ZoomButtons implements ZoomButtonsController.OnZoomListener {
    interface Page {
        void zoom(boolean in);
    }

    private final View view;
    private final Place place;
    private final Page page;
    private ZoomButtonsController buttons;

    ZoomButtons(View view, Place place, Page page) {
        this.view = view;
        this.place = place;
        this.page = page;
    }

    View view() {
        if (buttons == null) {
            buttons = new ZoomButtonsController(view);
            buttons.setOnZoomListener(this);
            ViewGroup.LayoutParams where = buttons.getZoomControls().getLayoutParams();
            if (where instanceof FrameLayout.LayoutParams) ((FrameLayout.LayoutParams) where).gravity = Gravity.BOTTOM | Gravity.RIGHT;
        }
        return buttons.getZoomControls();
    }

    void show() {
        if (!view.isAttachedToWindow() || !place.enlarges() && !place.reduces()) return;
        view();
        buttons.setVisible(true);
        update();
    }

    void hide() {
        if (buttons != null) buttons.setVisible(false);
    }

    void update() {
        if (buttons == null) return;
        boolean in = place.enlarges(), out = place.reduces();
        buttons.getZoomControls().setVisibility(in || out ? View.VISIBLE : View.GONE);
        buttons.setZoomInEnabled(in);
        buttons.setZoomOutEnabled(out);
    }

    @Override
    public void onVisibilityChanged(boolean visible) {
        if (visible) update();
    }

    @Override
    public void onZoom(boolean in) {
        page.zoom(in);
    }
}
