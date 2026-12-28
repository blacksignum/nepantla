// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.content.ClipData;
import android.content.ClipDescription;
import android.content.ClipboardManager;
import android.content.Context;
import android.os.ParcelFileDescriptor;
import android.text.Html;
import android.text.Spanned;
import android.text.style.CharacterStyle;
import android.text.style.ParagraphStyle;
import android.text.style.UpdateAppearance;
import android.util.Log;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;

final class Clip implements ClipboardManager.OnPrimaryClipChangedListener {
    interface Page {
        void offers(int kinds);
    }

    static final int COPIED_HTML = 2, COPIED_TEXT = 3, WANTS_HTML = 4, WANTS_TEXT = 5;
    private static final int TEXT = 1, HTML = 2, MAX = 16 * 1024 * 1024;
    private static final String[] KINDS = {ClipDescription.MIMETYPE_TEXT_HTML, ClipDescription.MIMETYPE_TEXT_PLAIN};
    private static long seen;

    private final Context context;
    private final Page page;
    private final ClipboardManager manager;
    private boolean watching;
    private ParcelFileDescriptor html;

    Clip(Context context, Page page) {
        this.context = context;
        this.page = page;
        manager = (ClipboardManager) context.getSystemService(Context.CLIPBOARD_SERVICE);
    }

    void watch(boolean on) {
        if (manager == null || on == watching) return;
        watching = on;
        if (on)
            manager.addPrimaryClipChangedListener(this);
        else
            manager.removePrimaryClipChangedListener(this);
        refresh();
    }

    @Override
    public void onPrimaryClipChanged() {
        refresh();
    }

    void refresh() {
        if (!watching) return;
        ClipDescription d = manager.getPrimaryClipDescription();
        synchronized (Clip.class) {
            long at = d == null ? 0 : d.getTimestamp();
            if (at != 0 && at == seen) return;
            seen = at;
        }
        page.offers(kinds(d));
    }

    private static int kinds(ClipDescription d) {
        if (d == null) return 0;
        boolean rich = d.hasMimeType(ClipDescription.MIMETYPE_TEXT_HTML) || d.isStyledText();
        return rich ? TEXT | HTML : d.hasMimeType("text/*") ? TEXT : 0;
    }

    void peer(int fd, final int kind) {
        final ParcelFileDescriptor pipe = ParcelFileDescriptor.adoptFd(fd);
        if (kind == COPIED_HTML) {
            close(html);
            html = pipe;
            return;
        }
        final ParcelFileDescriptor rich = kind == COPIED_TEXT ? html : null;
        if (kind == COPIED_TEXT) html = null;
        new Thread("NepantlaClip") {
            @Override
            public void run() {
                if (kind == COPIED_TEXT)
                    take(rich, pipe);
                else
                    give(pipe, kind == WANTS_HTML);
            }
        }.start();
    }

    private void take(ParcelFileDescriptor rich, ParcelFileDescriptor plain) {
        String markup = rich == null ? null : read(rich), text = read(plain);
        if (text == null || manager == null) return;
        try {
            boolean both = markup != null && !markup.isEmpty();
            ClipData clip = both ? new ClipData(null, KINDS, new ClipData.Item(text, markup)) : ClipData.newPlainText(null, text);
            synchronized (Clip.class) {
                manager.setPrimaryClip(clip);
                ClipDescription d = manager.getPrimaryClipDescription();
                if (d != null) seen = d.getTimestamp();
                Native.clip(0, kinds(d));
            }
        } catch (RuntimeException e) {
            Log.w(Factory.TAG, "copy refused by Android: " + e.getClass().getSimpleName());
        }
    }

    private void give(ParcelFileDescriptor pipe, boolean rich) {
        String text = "";
        try {
            ClipData clip = manager == null ? null : manager.getPrimaryClip();
            if (clip != null && clip.getItemCount() > 0) text = rich ? markup(clip.getItemAt(0)) : plain(clip.getItemAt(0));
        } catch (RuntimeException e) {
            Log.w(Factory.TAG, "paste refused by Android: " + e.getClass().getSimpleName());
        }
        try (OutputStream out = new ParcelFileDescriptor.AutoCloseOutputStream(pipe)) {
            out.write(text.getBytes(StandardCharsets.UTF_8));
        } catch (IOException e) {
            Log.w(Factory.TAG, "the page left before the end of the paste");
        }
    }

    private String plain(ClipData.Item item) {
        CharSequence text = item.coerceToText(context);
        return text == null ? "" : text.toString();
    }

    private static String markup(ClipData.Item item) {
        if (item.getHtmlText() != null) return item.getHtmlText();
        CharSequence text = item.getText();
        return text instanceof Spanned && styled((Spanned) text)
                ? Html.toHtml((Spanned) text, Html.TO_HTML_PARAGRAPH_LINES_CONSECUTIVE) : "";
    }

    private static boolean styled(Spanned text) {
        for (Class<?> kind : new Class<?>[] {CharacterStyle.class, ParagraphStyle.class, UpdateAppearance.class})
            if (text.nextSpanTransition(-1, text.length(), kind) < text.length()) return true;
        return false;
    }

    private static String read(ParcelFileDescriptor pipe) {
        ByteArrayOutputStream all = new ByteArrayOutputStream();
        byte[] part = new byte[65536];
        try (InputStream in = new ParcelFileDescriptor.AutoCloseInputStream(pipe)) {
            for (int n; (n = in.read(part)) > 0;) {
                if (all.size() + n > MAX) return null;
                all.write(part, 0, n);
            }
        } catch (IOException e) {
            return null;
        }
        return new String(all.toByteArray(), StandardCharsets.UTF_8);
    }

    private static void close(ParcelFileDescriptor pipe) {
        try {
            if (pipe != null) pipe.close();
        } catch (IOException e) {
            Log.w(Factory.TAG, "copy pipe not closed");
        }
    }
}
