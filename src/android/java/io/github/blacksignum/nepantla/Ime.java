// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.graphics.Matrix;
import android.os.Handler;
import android.text.InputType;
import android.text.Spanned;
import android.text.TextUtils;
import android.text.style.BackgroundColorSpan;
import android.view.View;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.CursorAnchorInfo;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.ExtractedText;
import android.view.inputmethod.ExtractedTextRequest;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;
import android.view.inputmethod.SurroundingText;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;

final class Ime {
    static final int PREEDIT = 1, COMMIT = 2, DELETE = 3, DONE = 4;
    private static final int DIGITS = 2, NUMBER = 3, PHONE = 4, URL = 5, EMAIL = 6, NAME = 7, PASSWORD = 8, PIN = 9,
            DATE = 10, TIME = 11, DATETIME = 12;
    private static final int AUTO_CAPITALIZATION = 4, UPPERCASE = 0x10, TITLECASE = 0x20, HIDDEN = 0x40,
            SENSITIVE = 0x80, LATIN = 0x100, MULTILINE = 0x200;

    private View view;
    private final Provider owner;
    private final Handler ui;
    private final Runnable apply = new Runnable() {
        @Override
        public void run() {
            apply();
        }
    };
    private boolean enabled, appliedEnabled, posted, monitor, pending;
    private int type, appliedType, fields, appliedFields, depth;
    private String text = "", composing = "";
    private int selStart, selEnd, composingFrom = -1, composingTo = -1;
    private int[] caret, reported, anchored;
    private Connection connection;
    private int delBefore, delAfter, from = -1, to = -1;
    private boolean atStart;
    private StringBuilder commit;
    private String preedit;

    Ime(View view, Provider owner, Handler ui) {
        this.view = view;
        this.owner = owner;
        this.ui = ui;
    }

    boolean editing() {
        return enabled;
    }

    void on(View now) {
        view = now;
        connection = null;
        appliedEnabled = false;
    }

    void state(boolean on, int contentType) {
        if (on && (!enabled || contentType != type)) {
            fields++;
            forget();
        }
        enabled = on;
        type = contentType;
        if (!on) forget();
        if (!posted) {
            posted = true;
            ui.post(apply);
        }
    }

    void surrounding(int cursor, int anchor, byte[] utf8) {
        if (!enabled) return;
        int c = chars(utf8, cursor), a = chars(utf8, anchor);
        text = new String(utf8, StandardCharsets.UTF_8);
        selStart = Math.min(Math.min(c, a), text.length());
        selEnd = Math.min(Math.max(c, a), text.length());
        changed();
    }

    void caret(int x, int y, int w, int h) {
        if (!enabled) return;
        caret = new int[] {x, y, w, h};
        if (monitor) anchor();
    }

    boolean insert(String characters) {
        if (!enabled || characters == null || characters.isEmpty()) return false;
        commit(characters);
        return true;
    }

    void showAccent(String accent) {
        compose(accent, 1);
    }

    void endAccent(String text) {
        if (text.isEmpty()) compose("", 1);
        else commit(text);
    }

    InputConnection create(EditorInfo out) {
        connection = null;
        depth = 0;
        clearRecord();
        composing = "";
        composingFrom = composingTo = -1;
        if (!enabled) return null;
        fill(out);
        monitor = false;
        reported = null;
        anchored = null;
        connection = new Connection();
        return connection;
    }

    private void forget() {
        text = "";
        composing = "";
        selStart = selEnd = 0;
        composingFrom = composingTo = -1;
        caret = null;
        depth = 0;
        clearRecord();
    }

    private void apply() {
        posted = false;
        boolean restart = enabled != appliedEnabled || (enabled && (type != appliedType || fields != appliedFields));
        appliedEnabled = enabled;
        appliedType = type;
        appliedFields = fields;
        if (!restart || !view.isFocused() || !view.hasWindowFocus()) return;
        InputMethodManager imm = imm();
        if (imm == null) return;
        connection = null;
        imm.restartInput(view);
        if (enabled) imm.showSoftInput(view, 0);
    }

    private boolean secret() {
        int purpose = type & 0xff, hint = type >>> 8;
        return purpose == PASSWORD || purpose == PIN || (hint & HIDDEN) != 0;
    }

    private void fill(EditorInfo out) {
        int purpose = type & 0xff, hint = type >>> 8, kind;
        switch (purpose) {
            case DIGITS:
                kind = InputType.TYPE_CLASS_NUMBER;
                break;
            case NUMBER:
                kind = InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_FLAG_DECIMAL | InputType.TYPE_NUMBER_FLAG_SIGNED;
                break;
            case PHONE:
                kind = InputType.TYPE_CLASS_PHONE;
                break;
            case URL:
                kind = InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI;
                break;
            case EMAIL:
                kind = InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS;
                break;
            case NAME:
                kind = InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PERSON_NAME;
                break;
            case PIN:
                kind = InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_VARIATION_PASSWORD;
                break;
            case DATE:
                kind = InputType.TYPE_CLASS_DATETIME | InputType.TYPE_DATETIME_VARIATION_DATE;
                break;
            case TIME:
                kind = InputType.TYPE_CLASS_DATETIME | InputType.TYPE_DATETIME_VARIATION_TIME;
                break;
            case DATETIME:
                kind = InputType.TYPE_CLASS_DATETIME;
                break;
            default:
                kind = InputType.TYPE_CLASS_TEXT;
                break;
        }
        if ((kind & InputType.TYPE_MASK_CLASS) == InputType.TYPE_CLASS_TEXT) {
            if (purpose == PASSWORD || (hint & HIDDEN) != 0)
                kind = InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD;
            if ((hint & MULTILINE) != 0) kind |= InputType.TYPE_TEXT_FLAG_MULTI_LINE;
            if ((hint & UPPERCASE) != 0) kind |= InputType.TYPE_TEXT_FLAG_CAP_CHARACTERS;
            else if ((hint & TITLECASE) != 0) kind |= InputType.TYPE_TEXT_FLAG_CAP_WORDS;
            else if ((hint & AUTO_CAPITALIZATION) != 0) kind |= InputType.TYPE_TEXT_FLAG_CAP_SENTENCES;
        }
        out.inputType = kind;
        int options = EditorInfo.IME_FLAG_NO_FULLSCREEN | EditorInfo.IME_FLAG_NO_EXTRACT_UI;
        options |= (hint & MULTILINE) != 0 ? EditorInfo.IME_ACTION_NONE | EditorInfo.IME_FLAG_NO_ENTER_ACTION
                                           : EditorInfo.IME_ACTION_GO;
        if ((hint & SENSITIVE) != 0 || secret()) options |= EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING;
        if ((hint & LATIN) != 0) options |= EditorInfo.IME_FLAG_FORCE_ASCII;
        out.imeOptions = options;
        int[] s = selection();
        out.initialSelStart = s[0];
        out.initialSelEnd = s[1];
        if (!secret() && composing.isEmpty() && !text.isEmpty()) out.setInitialSurroundingText(text);
    }

    private String before() {
        return text.substring(0, selStart) + composing;
    }

    private String selected() {
        return composing.isEmpty() ? text.substring(selStart, selEnd) : "";
    }

    private String after() {
        return text.substring(selEnd);
    }

    private int[] selection() {
        if (composing.isEmpty()) return new int[] {selStart, selEnd, -1, -1};
        int end = selStart + composing.length();
        return new int[] {end, end, selStart, end};
    }

    private void compose(CharSequence t, int position) {
        preedit = t == null ? "" : t.toString();
        from = to = -1;
        atStart = position <= 0;
        if (t instanceof Spanned) {
            Spanned s = (Spanned) t;
            BackgroundColorSpan[] marks = s.getSpans(0, s.length(), BackgroundColorSpan.class);
            if (marks.length > 0 && s.getSpanStart(marks[0]) < s.getSpanEnd(marks[0])) {
                from = s.getSpanStart(marks[0]);
                to = s.getSpanEnd(marks[0]);
            }
        }
        pending = true;
        if (depth == 0) flush();
    }

    private void commit(CharSequence t) {
        if (preedit != null) flush();
        if (commit == null) commit = new StringBuilder();
        commit.append(t);
        pending = true;
        if (depth == 0) flush();
    }

    private void delete(int before, int after) {
        if (commit != null || preedit != null) flush();
        delBefore += Math.max(0, before);
        delAfter += Math.max(0, after);
        pending = true;
        if (depth == 0) flush();
    }

    private void finish() {
        if (preedit != null) flush();
        if (!composing.isEmpty()) commit(composing);
    }

    private void region(int start, int end) {
        finish();
        flush();
        int a = Math.max(0, Math.min(start, end)), b = Math.min(text.length(), Math.max(start, end));
        if (a > selStart || b < selStart || a == b) return;
        String part = text.substring(a, b);
        delete(selStart - a, b - selStart);
        compose(part, 1);
    }

    private void flush() {
        if (!pending) return;
        pending = false;
        String c = commit == null ? "" : commit.toString();
        String pe = preedit != null ? preedit : commit == null ? composing : "";
        int hiFrom = preedit != null ? from : commit == null ? composingFrom : -1;
        int hiTo = preedit != null ? to : commit == null ? composingTo : -1;
        String left = text.substring(0, selStart), right = text.substring(selEnd);
        int db = bytes(left, delBefore, true), da = bytes(right, delAfter, false);
        long h = owner.handle();
        if (h != 0) {
            if (db > 0 || da > 0) Native.ime(h, DELETE, db, da, null);
            if (!c.isEmpty()) Native.ime(h, COMMIT, 0, 0, c.getBytes(StandardCharsets.UTF_8));
            if (!pe.isEmpty()) {
                int begin, end;
                if (hiFrom >= 0 && hiTo > hiFrom) {
                    begin = utf8(pe.substring(0, hiFrom));
                    end = utf8(pe.substring(0, hiTo));
                } else {
                    begin = end = preedit != null && atStart ? 0 : utf8(pe);
                }
                Native.ime(h, PREEDIT, begin, end, pe.getBytes(StandardCharsets.UTF_8));
            }
            Native.ime(h, DONE, 0, 0, null);
        }
        int cut = selStart - Math.min(delBefore, left.length());
        int end = selEnd + Math.min(delAfter, right.length());
        text = text.substring(0, cut) + c + text.substring(end);
        selStart = selEnd = cut + c.length();
        composing = pe;
        composingFrom = pe.isEmpty() ? -1 : hiFrom;
        composingTo = pe.isEmpty() ? -1 : hiTo;
        clearRecord();
        changed();
    }

    private void clearRecord() {
        pending = false;
        delBefore = delAfter = 0;
        commit = null;
        preedit = null;
        from = to = -1;
        atStart = false;
    }

    private void changed() {
        if (connection == null) return;
        InputMethodManager imm = imm();
        if (imm == null) return;
        int[] s = selection();
        if (!Arrays.equals(s, reported)) {
            reported = s;
            imm.updateSelection(view, s[0], s[1], s[2], s[3]);
        }
        if (monitor) anchor();
    }

    private void anchor() {
        InputMethodManager imm = imm();
        if (connection == null || caret == null || imm == null) return;
        int[] at = new int[2];
        view.getLocationOnScreen(at);
        int[] s = selection();
        int[] now = {s[0], s[1], s[2], s[3], caret[0], caret[1], caret[2], caret[3], at[0], at[1], composing.hashCode()};
        if (Arrays.equals(now, anchored)) return;
        anchored = now;
        CursorAnchorInfo.Builder b = new CursorAnchorInfo.Builder();
        b.setSelectionRange(s[0], s[1]);
        if (s[2] >= 0) b.setComposingText(s[2], composing);
        float bottom = caret[1] + caret[3];
        b.setInsertionMarkerLocation(caret[0], caret[1], bottom, bottom, CursorAnchorInfo.FLAG_HAS_VISIBLE_REGION);
        Matrix m = new Matrix();
        m.setTranslate(at[0], at[1]);
        b.setMatrix(m);
        imm.updateCursorAnchorInfo(view, b.build());
    }

    private InputMethodManager imm() {
        return view.getContext().getSystemService(InputMethodManager.class);
    }

    private static int chars(byte[] utf8, int bytes) {
        int n = Math.max(0, Math.min(bytes, utf8.length));
        return new String(utf8, 0, n, StandardCharsets.UTF_8).length();
    }

    private static int utf8(String s) {
        return s.getBytes(StandardCharsets.UTF_8).length;
    }

    private static int bytes(String s, int units, boolean fromEnd) {
        int n = Math.min(units, s.length()), extra = units - n;
        int at = fromEnd ? s.length() - n : n;
        if (at > 0 && at < s.length() && Character.isLowSurrogate(s.charAt(at)) && Character.isHighSurrogate(s.charAt(at - 1)))
            at += fromEnd ? -1 : 1;
        return utf8(fromEnd ? s.substring(at) : s.substring(0, at)) + extra;
    }

    private static int units(String s, int points, boolean fromEnd) {
        int n = Math.max(0, points);
        try {
            return fromEnd ? s.length() - s.offsetByCodePoints(s.length(), -Math.min(n, s.codePointCount(0, s.length())))
                           : s.offsetByCodePoints(0, Math.min(n, s.codePointCount(0, s.length())));
        } catch (IndexOutOfBoundsException e) {
            return 0;
        }
    }

    private final class Connection extends BaseInputConnection {
        Connection() {
            super(view, false);
        }

        private boolean live() {
            return connection == this && enabled;
        }

        @Override
        public CharSequence getTextBeforeCursor(int n, int flags) {
            if (!live()) return null;
            String b = before();
            int at = Math.max(0, b.length() - Math.max(0, n));
            if (at > 0 && at < b.length() && Character.isLowSurrogate(b.charAt(at))) at++;
            return b.substring(at);
        }

        @Override
        public CharSequence getTextAfterCursor(int n, int flags) {
            if (!live()) return null;
            String a = after();
            int at = Math.min(a.length(), Math.max(0, n));
            if (at > 0 && at < a.length() && Character.isHighSurrogate(a.charAt(at - 1))) at--;
            return a.substring(0, at);
        }

        @Override
        public CharSequence getSelectedText(int flags) {
            if (!live()) return null;
            String s = selected();
            return s.isEmpty() ? null : s;
        }

        @Override
        public SurroundingText getSurroundingText(int beforeLength, int afterLength, int flags) {
            if (!live()) return null;
            String b = getTextBeforeCursor(beforeLength, flags).toString(), s = selected();
            String a = getTextAfterCursor(afterLength, flags).toString();
            int start = selection()[0] - b.length();
            return new SurroundingText(b + s + a, b.length(), b.length() + s.length(), Math.max(0, start));
        }

        @Override
        public int getCursorCapsMode(int reqModes) {
            if (!live()) return 0;
            String b = before();
            return TextUtils.getCapsMode(b, b.length(), reqModes);
        }

        @Override
        public ExtractedText getExtractedText(ExtractedTextRequest request, int flags) {
            return null;
        }

        @Override
        public boolean beginBatchEdit() {
            if (!live()) return false;
            depth++;
            return true;
        }

        @Override
        public boolean endBatchEdit() {
            if (!live()) return false;
            if (depth > 0 && --depth == 0) flush();
            return depth > 0;
        }

        @Override
        public boolean setComposingText(CharSequence t, int newCursorPosition) {
            if (!live()) return false;
            compose(t, newCursorPosition);
            return true;
        }

        @Override
        public boolean setComposingRegion(int start, int end) {
            if (!live()) return false;
            region(start, end);
            return true;
        }

        @Override
        public boolean finishComposingText() {
            if (!live()) return false;
            finish();
            return true;
        }

        @Override
        public boolean commitText(CharSequence t, int newCursorPosition) {
            if (!live()) return false;
            commit(t == null ? "" : t);
            return true;
        }

        @Override
        public boolean deleteSurroundingText(int beforeLength, int afterLength) {
            if (!live()) return false;
            delete(beforeLength, afterLength);
            return true;
        }

        @Override
        public boolean deleteSurroundingTextInCodePoints(int beforeLength, int afterLength) {
            if (!live()) return false;
            delete(units(text.substring(0, selStart), beforeLength, true), units(after(), afterLength, false));
            return true;
        }

        @Override
        public boolean setSelection(int start, int end) {
            return false;
        }

        @Override
        public boolean performContextMenuAction(int id) {
            return live() && owner.edit(id);
        }

        @Override
        public boolean requestCursorUpdates(int cursorUpdateMode) {
            if (!live()) return false;
            monitor = (cursorUpdateMode & InputConnection.CURSOR_UPDATE_MONITOR) != 0;
            anchored = null;
            if ((cursorUpdateMode & InputConnection.CURSOR_UPDATE_IMMEDIATE) != 0) anchor();
            return true;
        }

        @Override
        public void closeConnection() {
            if (connection != this) return;
            connection = null;
            monitor = false;
            depth = 0;
            clearRecord();
            composing = "";
            composingFrom = composingTo = -1;
        }
    }
}
