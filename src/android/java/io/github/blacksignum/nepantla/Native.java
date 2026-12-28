// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

final class Native {
    private Native() {}

    static native int init(long drawFunctorTable);

    static native void profile(byte[] hello);

    static native long create(Object view, Object listener);

    static native int functor(long handle);

    static native void target(long handle, Object view);

    static native void part(long handle, int height, int top);

    static native void seeThrough(long handle);

    static native boolean ready(long handle);

    static native boolean picture(long handle, Object bitmap, int[] size);

    static native boolean pictureHead(int socket, int[] head);

    static native boolean pictureRows(int socket, Object bitmap, int width, int height);

    static native void load(long handle, byte[] url, byte[] html, byte[] extra);

    static native void settings(long handle, int flags, int fonts, byte[] userAgent, byte[] more);

    static native void decide(long handle, int id, boolean allow);

    static native void nav(long handle, int command);

    static native void resize(long handle, int width, int height, int densityMilli);

    static native void pointer(long handle, int x, int y, int state);

    static native void touch(long handle, int action, int finger, int time, int[] fingers);

    static native void keymap(long handle, byte[] text);

    static native void key(long handle, int code, boolean pressed, int depressed, int locked);

    static native void focus(long handle, boolean focused);

    static native void clip(long handle, int kinds);

    static native void scroll(long handle, int x, int y, int vertical, int horizontal);

    static native void ime(long handle, int op, int a, int b, byte[] text);

    static native void interfaces(long handle, byte[] list);

    static native boolean evaluate(long handle, int id, boolean replace, byte[] script);

    static native boolean command(long handle, int kind, int a, int b, byte[] bytes);

    static native void destroy(long handle);

    static native int openRequests(byte[] hello);

    static native byte[] nextRequest(int channel, int[] head);

    static native int dial(byte[] host, int port, java.nio.ByteBuffer cancelled);

    static native void answerRequest(int channel, int id, int result);

    static native void closeRequests(int channel);
}
