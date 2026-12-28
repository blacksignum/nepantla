// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

(native => {
'use strict';
const POST = 1, MESSAGE = 2, CLOSE = 3;
const TEXT = 0, BYTES = 1, NONE = 3;
const FROM_PAGE = 1, DROPPED = 2, APP = 0x80000000;
const ends = new Map();
let last = 0;

const units = text => {
  const bytes = new Uint8Array(2 * text.length), view = new DataView(bytes.buffer);
  for (let i = 0; i < text.length; i++) view.setUint16(2 * i, text.charCodeAt(i), true);
  return bytes;
};
const text = bytes => {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.length), parts = [];
  for (let at = 0; at + 1 < bytes.length; ) {
    const chunk = [];
    for (; at + 1 < bytes.length && chunk.length < 8192; at += 2) chunk.push(view.getUint16(at, true));
    parts.push(String.fromCharCode.apply(null, chunk));
  }
  return parts.join('');
};
const tell = (op, id, kind, data, ids) => {
  const bytes = kind === TEXT ? units(data) : kind === BYTES ? new Uint8Array(data) : new Uint8Array(0);
  const n = ids.length, size = 20 + bytes.length + 4 * n, buffer = new ArrayBuffer(size), view = new DataView(buffer);
  view.setUint32(0, op, true);
  view.setUint32(4, id, true);
  view.setUint32(8, kind, true);
  view.setUint32(12, bytes.length, true);
  new Uint8Array(buffer, 16, bytes.length).set(bytes);
  view.setUint32(16 + bytes.length, n, true);
  for (let i = 0; i < n; i++) view.setUint32(20 + bytes.length + 4 * i, ids[i], true);
  return native(buffer, size);
};
const hold = (id, port) => {
  ends.set(id, port);
  port.addEventListener('message', e => {
    const data = e.data, kind = typeof data === 'string' ? TEXT : data instanceof ArrayBuffer ? BYTES : NONE;
    if (kind === NONE) {
      for (const p of e.ports) p.close();
      return;
    }
    const ids = [];
    for (const p of e.ports) {
      if (last < APP - 1) ids.push(hold(++last, p));
      else p.close();
    }
    if (tell(FROM_PAGE, id, kind, data, ids)) return;
    for (const k of ids) {
      ends.get(k).close();
      ends.delete(k);
    }
  });
  port.start();
  return id;
};
const given = ids => {
  const theirs = [];
  for (const id of ids) {
    if (id < APP || ends.has(id)) continue;
    const c = new MessageChannel();
    hold(id, c.port1);
    theirs.push(c.port2);
  }
  return theirs;
};
const serialized = target => {
  try {
    const url = new URL(target);
    return url.protocol === 'file:' ? 'file://' : url.origin;
  } catch (e) {
    return 'null';
  }
};
const matches = target => target === '*' || target === '' || self.origin !== 'null' && serialized(target) === self.origin;

return (op, id, kind, target, bytes, list) => {
  const ids = [];
  for (let i = 0; i + 4 <= list.length; i += 4) ids.push(new DataView(list.buffer, list.byteOffset + i, 4).getUint32(0, true));
  switch (op) {
    case POST:
      if (!matches(target)) {
        tell(DROPPED, 0, NONE, null, ids);
        return "Failed to execute 'postMessage' on 'DOMWindow': The target origin provided ('" + serialized(target) +
               "') does not match the recipient window's origin ('" + self.origin + "').";
      }
      dispatchEvent(new MessageEvent('message', {data: kind === TEXT ? text(bytes) : '', origin: '', ports: given(ids)}));
      return;
    case MESSAGE: {
      const port = ends.get(id);
      if (!port) return tell(DROPPED, id, NONE, null, ids);
      port.postMessage(kind === TEXT ? text(bytes) : kind === BYTES ? bytes.slice().buffer : '', given(ids));
      return;
    }
    case CLOSE: {
      const port = ends.get(id);
      ends.delete(id);
      if (port) port.close();
    }
  }
};
})
