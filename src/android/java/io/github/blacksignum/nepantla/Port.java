// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.os.Handler;
import android.os.Looper;
import android.webkit.WebMessage;
import android.webkit.WebMessagePort;
import java.util.ArrayDeque;
import java.util.Arrays;

final class Port extends WebMessagePort {
    Port partner;
    Ports.End far;
    boolean started, closed, transferred;
    final ArrayDeque<Object[]> queue = new ArrayDeque<>();
    private boolean listening;
    private WebMessageCallback callback;
    private Handler handler;

    @Override
    public void postMessage(WebMessage message) {
        String data = message.getData();
        Port[] ports = Ports.ours(message.getPorts());
        synchronized (Ports.LOCK) {
            if (closed || transferred) throw new IllegalStateException("Port is already closed or transferred");
            for (int i = 0; i < ports.length; i++) {
                String refused = refusal(ports[i]);
                if (refused != null) {
                    Ports.lose(Arrays.copyOf(ports, i));
                    throw new IllegalStateException(refused);
                }
                ports[i].transferred = true;
            }
            started = true;
            Ports.send(this, Ports.TEXT, data == null ? "" : data, ports);
        }
    }

    private String refusal(Port p) {
        if (p == this) return "Source port cannot be transferred";
        if (p.closed || p.transferred) return "Port is already closed or transferred";
        return p.started ? "Port is already started" : null;
    }

    @Override
    public void close() {
        synchronized (Ports.LOCK) {
            if (transferred) throw new IllegalStateException("Port is already transferred");
            if (closed) return;
            closed = true;
            Ports.shut(this);
        }
    }

    @Override
    public void setWebMessageCallback(WebMessageCallback callback) {
        setWebMessageCallback(callback, null);
    }

    @Override
    public void setWebMessageCallback(WebMessageCallback callback, Handler handler) {
        synchronized (Ports.LOCK) {
            if (closed || transferred) throw new IllegalStateException("Port is already closed or transferred");
            this.callback = callback;
            this.handler = new Handler(handler != null ? handler.getLooper() : Looper.getMainLooper());
            listening = started = true;
            while (!queue.isEmpty()) {
                Object[] m = queue.poll();
                deliver((Integer) m[0], m[1], (Port[]) m[2]);
            }
        }
    }

    void receive(int kind, Object data, Port[] ports) {
        if (closed) {
            Ports.lose(ports);
        } else if (listening) {
            deliver(kind, data, ports);
        } else {
            queue.add(new Object[] {kind, data, ports});
        }
    }

    private void deliver(final int kind, final Object data, final Port[] ports) {
        final WebMessageCallback to = callback;
        handler.post(new Runnable() {
            @Override
            public void run() {
                synchronized (Ports.LOCK) {
                    if (closed) {
                        Ports.lose(ports);
                        return;
                    }
                }
                if (kind != Ports.TEXT) throw new IllegalStateException("Expected String, but type is ArrayBuffer");
                to.onMessage(Port.this, new WebMessage((String) data, ports));
            }
        });
    }
}
