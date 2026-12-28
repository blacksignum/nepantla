// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Picture;
import android.graphics.Rect;
import android.os.ParcelFileDescriptor;
import android.os.SystemClock;
import android.util.Log;
import android.view.View;
import java.io.IOException;
import java.util.concurrent.SynchronousQueue;
import java.util.concurrent.TimeUnit;

final class Capture {
    static final int PICTURE = 6;
    private static final int CMD_PICTURE = 22, TRIES = 3, WAIT_MS = 3000, LATE_MS = 100;
    private static final long MOST = 1 << 26;

    private final Ports.Sender sender;
    private final Place place;
    private final SynchronousQueue<ParcelFileDescriptor> answers = new SynchronousQueue<>();
    private final Paint smooth = new Paint(Paint.FILTER_BITMAP_FLAG);
    private Bitmap kept;
    private int asked;

    Capture(Ports.Sender sender, Place place) {
        this.sender = sender;
        this.place = place;
    }

    static void fill(Canvas canvas, View on, int color) {
        Paint p = new Paint();
        p.setColor(color);
        canvas.drawRect(0, 0, on.getWidth(), on.getHeight(), p);
    }

    // The view has its corner at the origin and the newest picture is part of it, or all of it with null.
    void draw(Canvas canvas, View on, long handle, Rect part, int color) {
        boolean ready = Native.ready(handle);
        if (!ready || Color.alpha(color) == 255) fill(canvas, on, color);
        if (!ready) return;
        Bitmap all = part != null && beyond(canvas, on, part) ? whole() : null;
        if (all != null) {
            canvas.drawBitmap(all, place.page().left, place.page().top, smooth);
            return;
        }
        int[] size = new int[3];
        Bitmap into = kept;
        boolean done = false;
        for (int i = 0; i < TRIES && !(done = Native.picture(handle, into, size)) && size[0] > 0; i++)
            into = Bitmap.createBitmap(size[0], size[1], Bitmap.Config.ARGB_8888);
        if (done) canvas.drawBitmap(into, 0, size[2], smooth);
        kept = done && always(on) ? into : null;
    }

    Picture picture(View view, long handle, int color) {
        Picture picture = new Picture();
        if (handle == 0 || !Native.ready(handle)) return picture;
        Bitmap all = whole();
        Rect page = place.page();
        int w = all != null ? all.getWidth() : page.width(), h = all != null ? all.getHeight() : page.height();
        if (w <= 0 || h <= 0) return picture;
        Canvas canvas = picture.beginRecording(w, h);
        if (all != null) {
            canvas.drawBitmap(all, 0, 0, smooth);
        } else {
            canvas.translate(-page.left, -page.top);
            draw(canvas, view, handle, null, color);
            kept = null; // It is the picture's now.
        }
        picture.endRecording();
        return picture;
    }

    // Android itself draws the view on a bitmap, at each new picture.
    private static boolean always(View on) {
        return on.getLayerType() == View.LAYER_TYPE_SOFTWARE || on.isAttachedToWindow() && !on.isHardwareAccelerated();
    }

    private boolean beyond(Canvas canvas, View on, Rect part) {
        Rect wanted = new Rect();
        return (!on.isAttachedToWindow() || on.isHardwareAccelerated()) && canvas.getClipBounds(wanted)
                && wanted.intersect(place.page()) && !part.contains(wanted);
    }

    private Bitmap whole() {
        Rect page = place.page();
        if ((long) page.width() * page.height() > MOST) {
            Log.w(Factory.TAG, "page of " + page.width() + "x" + page.height() + " too large for one picture");
            return null;
        }
        if (!sender.command(CMD_PICTURE, ++asked, 0, null)) return null;
        long end = SystemClock.uptimeMillis() + WAIT_MS;
        try {
            for (long left; (left = end - SystemClock.uptimeMillis()) > 0;) {
                ParcelFileDescriptor answer = answers.poll(left, TimeUnit.MILLISECONDS);
                if (answer == null) break;
                int[] head = new int[4];
                boolean heard = Native.pictureHead(answer.getFd(), head);
                Bitmap all = heard && head[0] == asked ? rows(answer.getFd(), head[1], head[2]) : null;
                close(answer);
                if (!heard || head[0] == asked) return all;
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
        Log.w(Factory.TAG, "no picture of the whole page in " + WAIT_MS + " ms");
        return null;
    }

    private static Bitmap rows(int socket, int w, int h) {
        if (w <= 0 || h <= 0 || (long) w * h > MOST) return null;
        Bitmap all = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888);
        return Native.pictureRows(socket, all, w, h) ? all : null;
    }

    // In the thread of the view's connection; whoever asked waits in its own.
    void adopt(int fd) {
        ParcelFileDescriptor answer = ParcelFileDescriptor.adoptFd(fd);
        try {
            if (answers.offer(answer, LATE_MS, TimeUnit.MILLISECONDS)) return;
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
        close(answer);
    }

    private static void close(ParcelFileDescriptor answer) {
        try {
            answer.close();
        } catch (IOException e) {
            Log.w(Factory.TAG, "picture not closed");
        }
    }
}
