// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.view.KeyCharacterMap;
import android.view.KeyEvent;

final class Keymap {
    static final int CODE = 0, KEY = 1, BASE = 2, SHIFT = 3, CAPS = 4, RALT = 5, SHIFT_RALT = 6, NUM = 7;
    static final int NOTHING = 0, LEVEL3_SHIFT = 0xfe03;
    private static final int[] FIXED = {
        KeyEvent.KEYCODE_ESCAPE, 0xff1b, KeyEvent.KEYCODE_DEL, 0xff08, KeyEvent.KEYCODE_ENTER, 0xff0d,
        KeyEvent.KEYCODE_CTRL_LEFT, 0xffe3, KeyEvent.KEYCODE_CTRL_RIGHT, 0xffe4, KeyEvent.KEYCODE_SHIFT_LEFT, 0xffe1,
        KeyEvent.KEYCODE_SHIFT_RIGHT, 0xffe2, KeyEvent.KEYCODE_ALT_LEFT, 0xffe9, KeyEvent.KEYCODE_ALT_RIGHT, 0xffea,
        KeyEvent.KEYCODE_META_LEFT, 0xffeb, KeyEvent.KEYCODE_META_RIGHT, 0xffec, KeyEvent.KEYCODE_CAPS_LOCK, 0xffe5,
        KeyEvent.KEYCODE_NUM_LOCK, 0xff7f, KeyEvent.KEYCODE_SCROLL_LOCK, 0xff14, KeyEvent.KEYCODE_F1, 0xffbe,
        KeyEvent.KEYCODE_F2, 0xffbf, KeyEvent.KEYCODE_F3, 0xffc0, KeyEvent.KEYCODE_F4, 0xffc1, KeyEvent.KEYCODE_F5, 0xffc2,
        KeyEvent.KEYCODE_F6, 0xffc3, KeyEvent.KEYCODE_F7, 0xffc4, KeyEvent.KEYCODE_F8, 0xffc5, KeyEvent.KEYCODE_F9, 0xffc6,
        KeyEvent.KEYCODE_F10, 0xffc7, KeyEvent.KEYCODE_F11, 0xffc8, KeyEvent.KEYCODE_F12, 0xffc9,
        KeyEvent.KEYCODE_SYSRQ, 0xff61, KeyEvent.KEYCODE_BREAK, 0xff13, KeyEvent.KEYCODE_MOVE_HOME, 0xff50,
        KeyEvent.KEYCODE_MOVE_END, 0xff57, KeyEvent.KEYCODE_DPAD_UP, 0xff52, KeyEvent.KEYCODE_DPAD_DOWN, 0xff54,
        KeyEvent.KEYCODE_DPAD_LEFT, 0xff51, KeyEvent.KEYCODE_DPAD_RIGHT, 0xff53, KeyEvent.KEYCODE_PAGE_UP, 0xff55,
        KeyEvent.KEYCODE_PAGE_DOWN, 0xff56, KeyEvent.KEYCODE_INSERT, 0xff63, KeyEvent.KEYCODE_FORWARD_DEL, 0xffff,
        KeyEvent.KEYCODE_MENU, 0xff67, KeyEvent.KEYCODE_NUMPAD_MULTIPLY, 0xffaa, KeyEvent.KEYCODE_NUMPAD_SUBTRACT, 0xffad,
        KeyEvent.KEYCODE_NUMPAD_ADD, 0xffab, KeyEvent.KEYCODE_NUMPAD_DIVIDE, 0xffaf, KeyEvent.KEYCODE_NUMPAD_ENTER, 0xff8d,
        KeyEvent.KEYCODE_NUMPAD_EQUALS, 0xffbd, KeyEvent.KEYCODE_ZENKAKU_HANKAKU, 0xff2a, KeyEvent.KEYCODE_HENKAN, 0xff23,
        KeyEvent.KEYCODE_MUHENKAN, 0xff22, KeyEvent.KEYCODE_KATAKANA_HIRAGANA, 0xff27, KeyEvent.KEYCODE_KANA, 0xff31,
        KeyEvent.KEYCODE_EISU, 0xff34,
    };
    private static final int[] KEYPAD = {
        KeyEvent.KEYCODE_NUMPAD_7, 0xff95, 0xffb7, KeyEvent.KEYCODE_NUMPAD_8, 0xff97, 0xffb8,
        KeyEvent.KEYCODE_NUMPAD_9, 0xff9a, 0xffb9, KeyEvent.KEYCODE_NUMPAD_4, 0xff96, 0xffb4,
        KeyEvent.KEYCODE_NUMPAD_5, 0xff9d, 0xffb5, KeyEvent.KEYCODE_NUMPAD_6, 0xff98, 0xffb6,
        KeyEvent.KEYCODE_NUMPAD_1, 0xff9c, 0xffb1, KeyEvent.KEYCODE_NUMPAD_2, 0xff99, 0xffb2,
        KeyEvent.KEYCODE_NUMPAD_3, 0xff9b, 0xffb3, KeyEvent.KEYCODE_NUMPAD_0, 0xff9e, 0xffb0,
        KeyEvent.KEYCODE_NUMPAD_DOT, 0xff9f, 0, KeyEvent.KEYCODE_NUMPAD_COMMA, 0xffac, 0,
    };
    private static final int[] DEAD = {
        0x300, 0xfe50, 0x2cb, 0xfe50, '`', 0xfe50, 0x301, 0xfe51, 0xb4, 0xfe51, 0x302, 0xfe52, 0x2c6, 0xfe52,
        '^', 0xfe52, 0x303, 0xfe53, 0x2dc, 0xfe53, '~', 0xfe53, 0x304, 0xfe54, 0xaf, 0xfe54, 0x306, 0xfe55,
        0x2d8, 0xfe55, 0x307, 0xfe56, 0x2d9, 0xfe56, 0x308, 0xfe57, 0xa8, 0xfe57, 0x30a, 0xfe58, 0x2da, 0xfe58,
        0x30b, 0xfe59, 0x2dd, 0xfe59, 0x30c, 0xfe5a, 0x2c7, 0xfe5a, 0x327, 0xfe5b, 0xb8, 0xfe5b, 0x328, 0xfe5c,
        0x2db, 0xfe5c, 0x323, 0xfe60, '.', 0xfe60, 0x309, 0xfe61, 0x2c0, 0xfe61, 0x31b, 0xfe62, '\'', 0xfe62,
        0x335, 0xfe63, '-', 0xfe63,
    };
    private static final int[][] MODIFIERS = {
        {KeyEvent.KEYCODE_SHIFT_LEFT, 0}, {KeyEvent.KEYCODE_SHIFT_RIGHT, 0}, {KeyEvent.KEYCODE_CAPS_LOCK, 1},
        {KeyEvent.KEYCODE_CTRL_LEFT, 2}, {KeyEvent.KEYCODE_CTRL_RIGHT, 2}, {KeyEvent.KEYCODE_ALT_LEFT, 3},
        {KeyEvent.KEYCODE_NUM_LOCK, 4}, {KeyEvent.KEYCODE_META_LEFT, 6}, {KeyEvent.KEYCODE_META_RIGHT, 6},
    };
    private static final String[] REAL = {"Shift", "Lock", "Control", "Mod1", "Mod2", "Mod3", "Mod4", "Mod5"};
    private static final String HEAD = "xkb_keymap {\n";
    private static final String TYPES = "xkb_types \"nepantla\" {\n"
            + "    virtual_modifiers NumLock,Alt,LevelThree,Super,Meta;\n"
            + "    type \"ONE_LEVEL\" { modifiers = none; level_name[Level1] = \"Any\"; };\n"
            + "    type \"TWO_LEVEL\" { modifiers = Shift; map[Shift] = Level2;"
            + " level_name[Level1] = \"Base\"; level_name[Level2] = \"Shift\"; };\n"
            + "    type \"ALPHABETIC\" { modifiers = Shift+Lock; map[Shift] = Level2; map[Lock] = Level2;"
            + " level_name[Level1] = \"Base\"; level_name[Level2] = \"Caps\"; };\n"
            + "    type \"KEYPAD\" { modifiers = Shift+NumLock; map[Shift] = Level2; map[NumLock] = Level2;"
            + " map[Shift+NumLock] = Level1; level_name[Level1] = \"Base\"; level_name[Level2] = \"Number\"; };\n"
            + "    type \"FOUR_LEVEL\" { modifiers = Shift+LevelThree; map[Shift] = Level2;"
            + " map[LevelThree] = Level3; map[Shift+LevelThree] = Level4; level_name[Level1] = \"Base\";"
            + " level_name[Level2] = \"Shift\"; level_name[Level3] = \"Alt Base\"; level_name[Level4] = \"Shift Alt\"; };\n"
            + "    type \"FOUR_LEVEL_SEMIALPHABETIC\" { modifiers = Shift+Lock+LevelThree; map[Shift] = Level2;"
            + " map[Lock] = Level2; map[LevelThree] = Level3; map[Shift+LevelThree] = Level4;"
            + " map[Lock+LevelThree] = Level3; map[Lock+Shift+LevelThree] = Level4;"
            + " level_name[Level1] = \"Base\"; level_name[Level2] = \"Shift\"; level_name[Level3] = \"Alt Base\";"
            + " level_name[Level4] = \"Shift Alt\"; };\n"
            + "};\n";
    private static final String COMPAT = "xkb_compat \"nepantla\" {\n"
            + "    virtual_modifiers NumLock,Alt,LevelThree,Super,Meta;\n"
            + "    interpret.useModMapMods = AnyLevel;\n"
            + "    interpret.repeat = False;\n"
            + "    interpret ISO_Level3_Shift+AnyOf(all) { virtualModifier = LevelThree; useModMapMods = level1;"
            + " action = SetMods(modifiers = LevelThree, clearLocks); };\n"
            + "    interpret Alt_L+AnyOf(all) { virtualModifier = Alt; action = SetMods(modifiers = modMapMods, clearLocks); };\n"
            + "    interpret Alt_R+AnyOf(all) { virtualModifier = Alt; action = SetMods(modifiers = modMapMods, clearLocks); };\n"
            + "    interpret Super_L+AnyOf(all) { virtualModifier = Super; action = SetMods(modifiers = modMapMods, clearLocks); };\n"
            + "    interpret Super_R+AnyOf(all) { virtualModifier = Super; action = SetMods(modifiers = modMapMods, clearLocks); };\n"
            + "    interpret Num_Lock+AnyOf(all) { virtualModifier = NumLock; action = LockMods(modifiers = NumLock); };\n"
            + "    interpret Caps_Lock+AnyOfOrNone(all) { action = LockMods(modifiers = Lock); };\n"
            + "    interpret Any+AnyOf(all) { action = SetMods(modifiers = modMapMods, clearLocks); };\n"
            + "};\n";

    private Keymap() {}

    static int symbol(int c) {
        if ((c & KeyCharacterMap.COMBINING_ACCENT) != 0) {
            c &= KeyCharacterMap.COMBINING_ACCENT_MASK;
            for (int i = 0; i < DEAD.length; i += 2) {
                if (DEAD[i] == c) return DEAD[i + 1];
            }
        }
        if (c < 0x20 || c == 0x7f) return NOTHING;
        return c <= 0x7e || (c >= 0xa0 && c <= 0xff) ? c : 0x1000000 | c;
    }

    static boolean level3(int[][] rows) {
        for (int[] r : rows) {
            if (fixed(r[KEY]) == NOTHING && keypad(r[KEY]) < 0 && (symbol(r[RALT]) != NOTHING
                    || symbol(r[SHIFT_RALT]) != NOTHING)) return true;
        }
        return false;
    }

    static String build(int[][] rows) {
        boolean third = level3(rows);
        StringBuilder codes = new StringBuilder("xkb_keycodes \"nepantla\" {\n    minimum = 8;\n    maximum = 255;\n");
        StringBuilder symbols = new StringBuilder("xkb_symbols \"nepantla\" {\n");
        StringBuilder[] mods = new StringBuilder[8];
        for (int[] r : rows) {
            int code = r[CODE];
            if (code <= 0 || code > 247) continue;
            String name = "<I" + (code + 8) + ">";
            String type;
            int[] levels;
            int k = r[KEY], f = fixed(k), p = keypad(k);
            if (f != NOTHING) {
                if (k == KeyEvent.KEYCODE_ALT_RIGHT && third) f = LEVEL3_SHIFT;
                type = "ONE_LEVEL";
                levels = new int[] {f};
                int m = modifier(k, third);
                if (m >= 0) {
                    if (mods[m] == null) mods[m] = new StringBuilder();
                    mods[m].append(mods[m].length() == 0 ? "" : ", ").append(name);
                }
            } else if (k == KeyEvent.KEYCODE_TAB) {
                type = "TWO_LEVEL";
                levels = new int[] {0xff09, 0xfe20};
            } else if (p >= 0) {
                int number = KEYPAD[p + 2];
                if (number == 0) {
                    int c = r[NUM] != 0 ? r[NUM] : r[BASE];
                    number = c == '.' ? 0xffae : c == ',' ? 0xffac : symbol(c);
                }
                type = number == NOTHING ? "ONE_LEVEL" : "KEYPAD";
                levels = number == NOTHING ? new int[] {KEYPAD[p + 1]} : new int[] {KEYPAD[p + 1], number};
            } else {
                int b = symbol(r[BASE]), s = symbol(r[SHIFT]), caps = symbol(r[CAPS]);
                int g = symbol(r[RALT]), gs = symbol(r[SHIFT_RALT]);
                if (b == NOTHING && s == NOTHING && g == NOTHING && gs == NOTHING) continue;
                if (s == NOTHING) s = b;
                boolean alpha = s != b && caps == s;
                if (third && (g != NOTHING || gs != NOTHING)) {
                    if (gs == NOTHING) gs = g;
                    type = alpha ? "FOUR_LEVEL_SEMIALPHABETIC" : "FOUR_LEVEL";
                    levels = new int[] {b, s, g, gs};
                } else if (s != b) {
                    type = alpha ? "ALPHABETIC" : "TWO_LEVEL";
                    levels = new int[] {b, s};
                } else {
                    type = "ONE_LEVEL";
                    levels = new int[] {b};
                }
            }
            codes.append("    ").append(name).append(" = ").append(code + 8).append(";\n");
            symbols.append("    key ").append(name).append(" { type = \"").append(type).append("\", symbols[Group1] = [ ");
            for (int i = 0; i < levels.length; i++) {
                if (i > 0) symbols.append(", ");
                symbols.append(levels[i] == NOTHING ? "NoSymbol" : "0x" + Integer.toHexString(levels[i]));
            }
            symbols.append(" ] };\n");
        }
        for (int m = 0; m < 8; m++) {
            if (mods[m] != null) symbols.append("    modifier_map ").append(REAL[m]).append(" { ").append(mods[m]).append(" };\n");
        }
        codes.append("};\n");
        symbols.append("};\n");
        return HEAD + codes + TYPES + COMPAT + symbols + "};\n";
    }

    private static int fixed(int key) {
        for (int i = 0; i < FIXED.length; i += 2) {
            if (FIXED[i] == key) return FIXED[i + 1];
        }
        return NOTHING;
    }

    private static int keypad(int key) {
        for (int i = 0; i < KEYPAD.length; i += 3) {
            if (KEYPAD[i] == key) return i;
        }
        return -1;
    }

    private static int modifier(int key, boolean third) {
        if (key == KeyEvent.KEYCODE_ALT_RIGHT) return third ? 7 : 3;
        for (int[] m : MODIFIERS) {
            if (m[0] == key) return m[1];
        }
        return -1;
    }
}
