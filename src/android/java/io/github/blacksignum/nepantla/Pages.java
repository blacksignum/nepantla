// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.net.Uri;
import android.graphics.Bitmap;
import android.os.Bundle;
import android.webkit.WebBackForwardList;
import android.webkit.WebHistoryItem;
import java.util.ArrayList;
import java.util.List;

final class Pages {
    private static final int SKIP = 1, SHOWN = 2, ORIGINAL = 4;
    private static final String STATE = "NEPANTLA_STATE", TEXTS = "NEPANTLA_ENTRIES",
            INDEX = "NEPANTLA_INDEX";
    private static final int MAX_ENTRIES = 1000, MAX_STATE = 512 * 1024;

    private final List<Item> reported = new ArrayList<>();
    private List<Item> items = new ArrayList<>();
    private int index = -1, heading = -1;
    private Bitmap own;

    void entry(int i, int flags, String text) {
        if (i < 0 || i > reported.size() || i >= MAX_ENTRIES) return;
        String[] parts = text.split("\0", -1);
        int at = 0;
        String url = parts[at++];
        String shown = (flags & SHOWN) != 0 || at >= parts.length ? url : parts[at++];
        String original = (flags & ORIGINAL) != 0 || at >= parts.length ? url : parts[at++];
        Bitmap kept = i < reported.size() && reported.get(i).url.equals(url) ? reported.get(i).icon : null;
        Item item = new Item(url, shown, original, at < parts.length ? parts[at] : "", (flags & SKIP) != 0, kept);
        if (i == reported.size())
            reported.add(item);
        else
            reported.set(i, item);
    }

    void placed(int current, int count) {
        reported.subList(Math.min(Math.max(count, 0), reported.size()), reported.size()).clear();
        items = new ArrayList<>(reported);
        index = Math.min(current, items.size() - 1);
        if (heading == index || heading >= items.size()) heading = -1;
    }

    void settled() {
        heading = -1;
    }

    void document() {
        own = null;
    }

    void icon(Bitmap b) {
        own = b;
        if (index < 0) return;
        Item old = items.get(index), now = old.with(b);
        items.set(index, now);
        if (index < reported.size() && reported.get(index) == old) reported.set(index, now);
    }

    void same() {
        if (own != null && index >= 0 && items.get(index).icon == null) icon(own);
    }

    Item current() {
        return index < 0 ? null : items.get(index);
    }

    static String plain(String url) {
        if (url.startsWith("file://")) {
            String name = Uri.parse(url).getLastPathSegment();
            return name == null ? url : name;
        }
        boolean open = url.startsWith("http://");
        if (!open && !url.startsWith("https://")) return url;
        int path = url.indexOf('/', open ? 7 : 8);
        return url.substring(open ? 7 : 0, path == url.length() - 1 ? path : url.length());
    }

    boolean empty() {
        return items.isEmpty();
    }

    int target(int steps) {
        int at = heading >= 0 ? heading : index, step = steps < 0 ? -1 : 1;
        if (at < 0) return -1;
        for (int left = Math.abs(steps); left > 0; left--) {
            int next = at + step;
            while (next >= 0 && next < items.size() && items.get(next).skip) next += step;
            if (next >= items.size() && step > 0 && at < items.size() - 1) next = items.size() - 1;
            if (next < 0 || next >= items.size()) return -1;
            at = next;
        }
        return at;
    }

    void heads(int to) {
        heading = to;
    }

    boolean clear() {
        heading = -1;
        if (index < 0) return false;
        Item kept = items.get(index);
        items = new ArrayList<>();
        items.add(kept);
        index = 0;
        return true;
    }

    WebBackForwardList copy() {
        return new Copy(new ArrayList<>(items), index);
    }

    boolean save(Bundle b, byte[] state) {
        String[] texts = new String[4 * items.size()];
        long size = state.length;
        for (int i = 0; i < items.size(); i++) {
            Item e = items.get(i);
            texts[4 * i] = e.url;
            texts[4 * i + 1] = e.url.equals(e.shown) ? null : e.shown;
            texts[4 * i + 2] = e.url.equals(e.original) ? null : e.original;
            texts[4 * i + 3] = e.title;
            for (int k = 0; k < 4; k++) if (texts[4 * i + k] != null) size += 2L * texts[4 * i + k].length();
        }
        if (state.length == 0 || size > MAX_STATE) return false;
        b.putByteArray(STATE, state);
        b.putStringArray(TEXTS, texts);
        b.putInt(INDEX, index);
        return true;
    }

    byte[] restore(Bundle b) {
        byte[] state = b.getByteArray(STATE);
        String[] texts = b.getStringArray(TEXTS);
        int at = b.getInt(INDEX, -1);
        if (state == null || texts == null || texts.length % 4 != 0 || at < 0 || at >= texts.length / 4) return null;
        List<Item> kept = new ArrayList<>();
        for (int i = 0; i < texts.length; i += 4) {
            String url = texts[i], shown = texts[i + 1], original = texts[i + 2], title = texts[i + 3];
            if (url == null || title == null) return null;
            kept.add(new Item(url, shown == null ? url : shown, original == null ? url : original, title, false, null));
        }
        items = kept;
        index = at;
        heading = -1;
        return state;
    }

    static final class Item extends WebHistoryItem {
        final String url, shown, original, title;
        final boolean skip;
        final Bitmap icon;

        Item(String url, String shown, String original, String title, boolean skip, Bitmap icon) {
            this.url = url;
            this.shown = shown;
            this.original = original;
            this.title = title;
            this.skip = skip;
            this.icon = icon;
        }

        Item with(Bitmap b) {
            return new Item(url, shown, original, title, skip, b);
        }

        public int getId() {
            return -1;
        }

        @Override
        public String getUrl() {
            return url;
        }

        @Override
        public String getOriginalUrl() {
            return original;
        }

        @Override
        public String getTitle() {
            return title;
        }

        @Override
        public Bitmap getFavicon() {
            return icon;
        }

        @Override
        protected WebHistoryItem clone() {
            return new Item(url, shown, original, title, skip, icon);
        }
    }

    private static final class Copy extends WebBackForwardList {
        private final transient List<Item> items;
        private final int index;

        Copy(List<Item> items, int index) {
            this.items = items;
            this.index = index;
        }

        @Override
        public WebHistoryItem getCurrentItem() {
            return getItemAtIndex(index);
        }

        @Override
        public int getCurrentIndex() {
            return index;
        }

        @Override
        public WebHistoryItem getItemAtIndex(int i) {
            return i < 0 || i >= getSize() ? null : items.get(i);
        }

        @Override
        public int getSize() {
            return items == null ? 0 : items.size();
        }

        @Override
        protected WebBackForwardList clone() {
            return new Copy(items, index);
        }
    }
}
