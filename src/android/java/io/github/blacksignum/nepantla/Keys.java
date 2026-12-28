// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.util.SparseArray;
import android.util.SparseIntArray;
import android.view.InputDevice;
import android.view.KeyCharacterMap;
import android.view.KeyEvent;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;

final class Keys {
    static final int MOD_SHIFT = 1, MOD_LOCK = 2, MOD_CTRL = 4, MOD_ALT = 8, MOD_NUM = 16, MOD_SUPER = 64,
            MOD_LEVEL3 = 128;
    private static final int RALT = KeyEvent.META_ALT_ON | KeyEvent.META_ALT_RIGHT_ON;
    private static final int[] GENERIC = {
        1, KeyEvent.KEYCODE_ESCAPE, 2, KeyEvent.KEYCODE_1, 3, KeyEvent.KEYCODE_2, 4, KeyEvent.KEYCODE_3,
        5, KeyEvent.KEYCODE_4, 6, KeyEvent.KEYCODE_5, 7, KeyEvent.KEYCODE_6, 8, KeyEvent.KEYCODE_7,
        9, KeyEvent.KEYCODE_8, 10, KeyEvent.KEYCODE_9, 11, KeyEvent.KEYCODE_0, 12, KeyEvent.KEYCODE_MINUS,
        13, KeyEvent.KEYCODE_EQUALS, 14, KeyEvent.KEYCODE_DEL, 15, KeyEvent.KEYCODE_TAB, 16, KeyEvent.KEYCODE_Q,
        17, KeyEvent.KEYCODE_W, 18, KeyEvent.KEYCODE_E, 19, KeyEvent.KEYCODE_R, 20, KeyEvent.KEYCODE_T,
        21, KeyEvent.KEYCODE_Y, 22, KeyEvent.KEYCODE_U, 23, KeyEvent.KEYCODE_I, 24, KeyEvent.KEYCODE_O,
        25, KeyEvent.KEYCODE_P, 26, KeyEvent.KEYCODE_LEFT_BRACKET, 27, KeyEvent.KEYCODE_RIGHT_BRACKET,
        28, KeyEvent.KEYCODE_ENTER, 29, KeyEvent.KEYCODE_CTRL_LEFT, 30, KeyEvent.KEYCODE_A, 31, KeyEvent.KEYCODE_S,
        32, KeyEvent.KEYCODE_D, 33, KeyEvent.KEYCODE_F, 34, KeyEvent.KEYCODE_G, 35, KeyEvent.KEYCODE_H,
        36, KeyEvent.KEYCODE_J, 37, KeyEvent.KEYCODE_K, 38, KeyEvent.KEYCODE_L, 39, KeyEvent.KEYCODE_SEMICOLON,
        40, KeyEvent.KEYCODE_APOSTROPHE, 41, KeyEvent.KEYCODE_GRAVE, 42, KeyEvent.KEYCODE_SHIFT_LEFT,
        43, KeyEvent.KEYCODE_BACKSLASH, 44, KeyEvent.KEYCODE_Z, 45, KeyEvent.KEYCODE_X, 46, KeyEvent.KEYCODE_C,
        47, KeyEvent.KEYCODE_V, 48, KeyEvent.KEYCODE_B, 49, KeyEvent.KEYCODE_N, 50, KeyEvent.KEYCODE_M,
        51, KeyEvent.KEYCODE_COMMA, 52, KeyEvent.KEYCODE_PERIOD, 53, KeyEvent.KEYCODE_SLASH,
        54, KeyEvent.KEYCODE_SHIFT_RIGHT, 55, KeyEvent.KEYCODE_NUMPAD_MULTIPLY, 56, KeyEvent.KEYCODE_ALT_LEFT,
        57, KeyEvent.KEYCODE_SPACE, 58, KeyEvent.KEYCODE_CAPS_LOCK, 59, KeyEvent.KEYCODE_F1, 60, KeyEvent.KEYCODE_F2,
        61, KeyEvent.KEYCODE_F3, 62, KeyEvent.KEYCODE_F4, 63, KeyEvent.KEYCODE_F5, 64, KeyEvent.KEYCODE_F6,
        65, KeyEvent.KEYCODE_F7, 66, KeyEvent.KEYCODE_F8, 67, KeyEvent.KEYCODE_F9, 68, KeyEvent.KEYCODE_F10,
        69, KeyEvent.KEYCODE_NUM_LOCK, 70, KeyEvent.KEYCODE_SCROLL_LOCK, 71, KeyEvent.KEYCODE_NUMPAD_7,
        72, KeyEvent.KEYCODE_NUMPAD_8, 73, KeyEvent.KEYCODE_NUMPAD_9, 74, KeyEvent.KEYCODE_NUMPAD_SUBTRACT,
        75, KeyEvent.KEYCODE_NUMPAD_4, 76, KeyEvent.KEYCODE_NUMPAD_5, 77, KeyEvent.KEYCODE_NUMPAD_6,
        78, KeyEvent.KEYCODE_NUMPAD_ADD, 79, KeyEvent.KEYCODE_NUMPAD_1, 80, KeyEvent.KEYCODE_NUMPAD_2,
        81, KeyEvent.KEYCODE_NUMPAD_3, 82, KeyEvent.KEYCODE_NUMPAD_0, 83, KeyEvent.KEYCODE_NUMPAD_DOT,
        85, KeyEvent.KEYCODE_ZENKAKU_HANKAKU, 86, KeyEvent.KEYCODE_BACKSLASH, 87, KeyEvent.KEYCODE_F11,
        88, KeyEvent.KEYCODE_F12, 89, KeyEvent.KEYCODE_RO, 92, KeyEvent.KEYCODE_HENKAN,
        93, KeyEvent.KEYCODE_KATAKANA_HIRAGANA, 94, KeyEvent.KEYCODE_MUHENKAN, 95, KeyEvent.KEYCODE_NUMPAD_COMMA,
        96, KeyEvent.KEYCODE_NUMPAD_ENTER, 97, KeyEvent.KEYCODE_CTRL_RIGHT, 98, KeyEvent.KEYCODE_NUMPAD_DIVIDE,
        99, KeyEvent.KEYCODE_SYSRQ, 100, KeyEvent.KEYCODE_ALT_RIGHT, 102, KeyEvent.KEYCODE_MOVE_HOME,
        103, KeyEvent.KEYCODE_DPAD_UP, 104, KeyEvent.KEYCODE_PAGE_UP, 105, KeyEvent.KEYCODE_DPAD_LEFT,
        106, KeyEvent.KEYCODE_DPAD_RIGHT, 107, KeyEvent.KEYCODE_MOVE_END, 108, KeyEvent.KEYCODE_DPAD_DOWN,
        109, KeyEvent.KEYCODE_PAGE_DOWN, 110, KeyEvent.KEYCODE_INSERT, 111, KeyEvent.KEYCODE_FORWARD_DEL,
        117, KeyEvent.KEYCODE_NUMPAD_EQUALS, 119, KeyEvent.KEYCODE_BREAK, 121, KeyEvent.KEYCODE_NUMPAD_COMMA,
        122, KeyEvent.KEYCODE_KANA, 123, KeyEvent.KEYCODE_EISU, 124, KeyEvent.KEYCODE_YEN,
        125, KeyEvent.KEYCODE_META_LEFT, 126, KeyEvent.KEYCODE_META_RIGHT, 127, KeyEvent.KEYCODE_MENU,
    };
    private static final int[] SECOND = {86, 121};

    private static final class Board {
        final SparseIntArray android = new SparseIntArray();
        byte[] keymap;
        boolean level3, stale = true;
    }

    private final SparseArray<Board> boards = new SparseArray<>();
    private Board board;
    private byte[] sent;

    int code(KeyEvent e) {
        board = board(e.getDeviceId());
        int scan = e.getScanCode();
        if (scan > 0) return scan <= 247 ? scan : 0;
        int i = board.android.indexOfValue(e.getKeyCode());
        if (i >= 0) return board.android.keyAt(i);
        for (int j = 0; j < GENERIC.length; j += 2) {
            if (GENERIC[j + 1] == e.getKeyCode()) return GENERIC[j];
        }
        return 0;
    }

    byte[] keymap(KeyEvent e, int code) {
        int key = e.getKeyCode();
        if (e.getScanCode() > 0 && key != KeyEvent.KEYCODE_UNKNOWN && board.android.get(code, -1) != key) {
            board.android.put(code, key);
            board.stale = true;
        }
        return send(e.getKeyCharacterMap());
    }

    byte[] first() {
        if (sent != null) return null;
        board = board(KeyCharacterMap.VIRTUAL_KEYBOARD);
        return send(KeyCharacterMap.load(KeyCharacterMap.VIRTUAL_KEYBOARD));
    }

    int depressed(int meta) {
        int m = 0;
        if ((meta & KeyEvent.META_SHIFT_ON) != 0) m |= MOD_SHIFT;
        if ((meta & KeyEvent.META_CTRL_ON) != 0) m |= MOD_CTRL;
        if ((meta & KeyEvent.META_META_ON) != 0) m |= MOD_SUPER;
        boolean right = (meta & KeyEvent.META_ALT_RIGHT_ON) != 0;
        if (right) m |= board != null && board.level3 ? MOD_LEVEL3 : MOD_ALT;
        if ((meta & KeyEvent.META_ALT_LEFT_ON) != 0 || ((meta & KeyEvent.META_ALT_ON) != 0 && !right)) m |= MOD_ALT;
        return m;
    }

    static int locked(int meta) {
        int m = 0;
        if ((meta & KeyEvent.META_CAPS_LOCK_ON) != 0) m |= MOD_LOCK;
        if ((meta & KeyEvent.META_NUM_LOCK_ON) != 0) m |= MOD_NUM;
        return m;
    }

    private byte[] send(KeyCharacterMap kcm) {
        if (board.stale && kcm != null) {
            board.keymap = build(board, kcm);
            board.stale = false;
        }
        if (board.keymap == null || Arrays.equals(board.keymap, sent)) return null;
        sent = board.keymap;
        return sent;
    }

    private Board board(int id) {
        Board b = boards.get(id);
        if (b != null) return b;
        if (boards.size() >= 8) boards.clear();
        b = new Board();
        InputDevice device = InputDevice.getDevice(id);
        for (int i = 0; i < GENERIC.length; i += 2) {
            int code = GENERIC[i], key = GENERIC[i + 1];
            if (device != null && Arrays.binarySearch(SECOND, code) < 0) {
                try {
                    int moved = device.getKeyCodeForKeyLocation(key);
                    if (moved != KeyEvent.KEYCODE_UNKNOWN) key = moved;
                } catch (RuntimeException e) {
                    device = null;
                }
            }
            b.android.put(code, key);
        }
        boards.put(id, b);
        return b;
    }

    private static byte[] build(Board b, KeyCharacterMap kcm) {
        int[][] rows = new int[b.android.size()][];
        for (int i = 0; i < rows.length; i++) {
            int k = b.android.valueAt(i);
            rows[i] = new int[] {b.android.keyAt(i), k, kcm.get(k, 0), kcm.get(k, KeyEvent.META_SHIFT_ON),
                kcm.get(k, KeyEvent.META_CAPS_LOCK_ON), kcm.get(k, RALT), kcm.get(k, KeyEvent.META_SHIFT_ON | RALT),
                kcm.get(k, KeyEvent.META_NUM_LOCK_ON)};
        }
        b.level3 = Keymap.level3(rows);
        return Keymap.build(rows).getBytes(StandardCharsets.UTF_8);
    }
}
