// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.app.Activity;
import android.content.ContentResolver;
import android.content.Intent;
import android.content.res.AssetFileDescriptor;
import android.database.Cursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.DocumentsContract;
import android.provider.OpenableColumns;
import android.system.ErrnoException;
import android.system.Os;
import android.system.OsConstants;
import android.util.Log;
import android.webkit.MimeTypeMap;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebView;
import java.io.File;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;

final class Chooser extends WebChromeClient.FileChooserParams implements ValueCallback<Uri[]> {
    private static final int MULTIPLE = 1, CAPTURE = 2, FOLDER = 4;
    private static final int NOT_MINE = 9, MISSING = 11;
    private static final String ANY = "*/*";
    private final Provider provider;
    private final int id, flags;
    private final String accept;
    private boolean answered;

    private Chooser(Provider provider, int id, int flags, String accept) {
        this.provider = provider;
        this.id = id;
        this.flags = flags;
        this.accept = accept;
    }

    static void show(Provider provider, WebView view, WebChromeClient chrome, int id, int flags, String accept) {
        Chooser c = new Chooser(provider, id, flags, accept);
        if (chrome == null || !chrome.onShowFileChooser(view, c, c)) c.settle(null);
    }

    static Uri[] parse(int result, Intent data) {
        Uri u = result == Activity.RESULT_OK && data != null ? data.getData() : null;
        return u == null ? null : new Uri[] {u};
    }

    @Override
    public int getMode() {
        return (flags & (MULTIPLE | FOLDER)) != 0 ? MODE_OPEN_MULTIPLE : MODE_OPEN;
    }

    @Override
    public String[] getAcceptTypes() {
        return accept.split(",");
    }

    @Override
    public boolean isCaptureEnabled() {
        return (flags & CAPTURE) != 0;
    }

    @Override
    public CharSequence getTitle() {
        return null;
    }

    @Override
    public String getFilenameHint() {
        return null;
    }

    @Override
    public Intent createIntent() {
        ArrayList<String> types = new ArrayList<>();
        for (String a : getAcceptTypes()) {
            String type = a.equals(".csv") ? "text/csv"
                    : a.startsWith(".") ? MimeTypeMap.getSingleton().getMimeTypeFromExtension(a.substring(1)) : a;
            if (type != null && !type.isEmpty() && !type.equals(ANY)) types.add(type);
        }
        Intent i = new Intent(Intent.ACTION_GET_CONTENT).addCategory(Intent.CATEGORY_OPENABLE).setType(types.isEmpty() ? ANY : types.get(0));
        if (!types.isEmpty()) i.putExtra(Intent.EXTRA_MIME_TYPES, types.toArray(new String[0]));
        if (getMode() == MODE_OPEN_MULTIPLE) i.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
        return i;
    }

    @Override
    public void onReceiveValue(Uri[] picked) {
        synchronized (this) {
            if (answered) throw new IllegalStateException("The file chooser was already answered");
        }
        settle(picked);
    }

    private void settle(final Uri[] picked) {
        synchronized (this) {
            if (answered) return;
            answered = true;
        }
        ArrayList<Uri> named = new ArrayList<>();
        boolean missing = false;
        for (Uri u : picked == null ? new Uri[0] : picked) {
            missing |= u == null;
            if (u != null && u.getScheme() != null) named.add(u);
        }
        if (named.isEmpty() || missing) provider.picked(id, null, null);
        if (missing) throw new NullPointerException("The file chooser was answered with a null address");
        if (named.isEmpty()) return;
        final Uri[] own = named.toArray(new Uri[0]);
        Supply.run(new Runnable() {
            @Override
            public void run() {
                StringBuilder b = new StringBuilder();
                for (Uri u : own) describe(u, b);
                provider.picked(id, own, b.toString().getBytes(StandardCharsets.UTF_8));
            }
        });
    }

    private void describe(Uri u, StringBuilder b) {
        String name = null, size = "", changed = "";
        if (ContentResolver.SCHEME_CONTENT.equals(u.getScheme())) {
            try (Cursor c = provider.context().getContentResolver().query(u, null, null, null, null)) {
                if (c != null && c.moveToFirst()) {
                    name = column(c, OpenableColumns.DISPLAY_NAME);
                    size = column(c, OpenableColumns.SIZE);
                    changed = column(c, DocumentsContract.Document.COLUMN_LAST_MODIFIED);
                }
            } catch (RuntimeException e) {
                Log.w(Factory.TAG, "picked file not described: " + e.getClass().getSimpleName());
            }
        } else if (u.getPath() != null) {
            File f = new File(u.getPath());
            size = String.valueOf(f.length());
            changed = String.valueOf(f.lastModified());
        }
        if (name == null || name.isEmpty()) name = u.getLastPathSegment() == null ? "" : u.getLastPathSegment();
        b.append(name.replace('\0', ' ')).append('\0').append(size).append('\0').append(changed).append('\0');
    }

    private static String column(Cursor c, String name) {
        int at = c.getColumnIndex(name);
        String s = at < 0 || c.isNull(at) ? null : c.getString(at);
        return s == null ? "" : s.replace('\0', ' ');
    }

    static void ask(byte[] payload, final int index, final Supply.Reply reply) {
        String[] parts = new String(payload, StandardCharsets.UTF_8).split("\0", 2);
        final Provider p = parts.length == 2 && parts[1].matches("[0-9]{1,9}") ? Supply.view(parts[0]) : null;
        final Uri picked = p == null ? null : p.taken(Integer.parseInt(parts[1]), index);
        if (picked == null) {
            reply.give(-NOT_MINE);
            return;
        }
        Supply.run(new Runnable() {
            @Override
            public void run() {
                try {
                    send(p.context().getContentResolver(), picked, reply);
                } catch (IOException | RuntimeException e) {
                    Log.w(Factory.TAG, "picked file not read: " + e.getClass().getSimpleName());
                }
            }
        });
    }

    private static AssetFileDescriptor open(ContentResolver from, Uri u) throws IOException {
        try {
            return from.openAssetFileDescriptor(u, "r");
        } catch (FileNotFoundException e) {
            String[] others = from.getStreamTypes(u, ANY);
            if (others == null || others.length == 0) throw e;
            return from.openTypedAssetFileDescriptor(u, others[0], null);
        }
    }

    private static boolean whole(AssetFileDescriptor a) {
        try {
            long size = Os.fstat(a.getFileDescriptor()).st_size;
            return OsConstants.S_ISREG(Os.fstat(a.getFileDescriptor()).st_mode) && a.getStartOffset() == 0
                    && (a.getDeclaredLength() == AssetFileDescriptor.UNKNOWN_LENGTH || a.getDeclaredLength() == size)
                    && (Os.fcntlInt(a.getFileDescriptor(), OsConstants.F_GETFL, 0) & OsConstants.O_ACCMODE) == OsConstants.O_RDONLY
                    && Os.lseek(a.getFileDescriptor(), 0, OsConstants.SEEK_CUR) == 0;
        } catch (ErrnoException e) {
            return false;
        }
    }

    private static void send(ContentResolver from, Uri u, Supply.Reply reply) throws IOException {
        boolean told = false;
        try (AssetFileDescriptor a = open(from, u)) {
            if (a == null) return;
            if (whole(a)) {
                int fd = a.getParcelFileDescriptor().dup().detachFd();
                told = true;
                reply.give(fd);
                return;
            }
            ParcelFileDescriptor[] pipe = ParcelFileDescriptor.createPipe();
            try (ParcelFileDescriptor theirs = pipe[0]; OutputStream out = new ParcelFileDescriptor.AutoCloseOutputStream(pipe[1]);
                    InputStream in = a.createInputStream()) {
                told = true;
                reply.give(theirs.detachFd());
                Supply.frames(out, in);
            }
        } finally {
            if (!told) reply.give(-MISSING);
        }
    }
}
