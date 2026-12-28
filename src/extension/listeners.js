// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

((native, name) => {
'use strict';
const bound = Function.prototype.bind.bind(Function.prototype.call);
const describe = Object.getOwnPropertyDescriptor, apply = Reflect.apply, put = Reflect.set, isArray = Array.isArray;
const Fail = TypeError, Bytes = Uint8Array, View = DataView, fromCharCode = String.fromCharCode, global = globalThis;
const size = bound(describe(ArrayBuffer.prototype, 'byteLength').get);
const buffer = bound(describe(Object.getPrototypeOf(Bytes.prototype), 'buffer').get);
const setU16 = bound(View.prototype.setUint16), getU16 = bound(View.prototype.getUint16);
const charCodeAt = bound(String.prototype.charCodeAt);
const portOf = bound(describe(MessagePort.prototype, 'onmessage').get), close = bound(MessagePort.prototype.close);
const reportError = global.reportError;
const TEXT = 0;
const state = {listeners: [], handler: undefined, deliver: null};

const kind = v => v === undefined ? 'undefined' : v === null ? 'null' : '';
const few = () => new Fail('Insufficient number of arguments.');
const failed = (at, v) => new Fail('Error processing argument at index ' + at + ', conversion failure from ' + kind(v));
const is = (brand, v) => {
  try {
    brand(v);
    return true;
  } catch (e) {
    return false;
  }
};
const units = text => {
  const n = text.length, bytes = new Bytes(2 * n), view = new View(buffer(bytes));
  for (let i = 0; i < n; i++) setU16(view, 2 * i, charCodeAt(text, i), true);
  return buffer(bytes);
};
const text = data => {
  const view = new View(data), n = size(data) >> 1;
  let s = '';
  for (let at = 0; at < n; ) {
    const chunk = [];
    for (let k = 0; at < n && k < 8192; at++, k++) chunk[k] = getU16(view, 2 * at, true);
    s += apply(fromCharCode, null, chunk);
  }
  return s;
};
const raise = e => {
  try {
    apply(reportError, global, [e]);
  } catch (x) {}
};
const type = (a, then) => {
  if (a.length < 1) throw few();
  if (typeof a[0] !== 'string') throw failed(0, a[0]);
  if (a[0] !== 'message' || a.length < 2 || typeof a[1] !== 'function') return;
  if (a.length > 3) throw failed(1, a[1]);
  then(a[1]);
};

const object = {
  __proto__: {},
  postMessage(...a) {
    if (a.length < 1) throw few();
    const message = a[0];
    if (typeof message !== 'string') throw failed(0, message);
    const data = units(message);
    if (a.length >= 2) {
      const ports = a[1];
      if (!isArray(ports)) throw failed(1, ports);
      const n = ports.length, taken = [];
      for (let i = 0; i < n; i++) {
        if (!is(portOf, ports[i])) throw failed(1, ports);
        taken[i] = ports[i];
      }
      for (let i = 0; i < n; i++) close(taken[i]);
    }
    native(data, TEXT, size(data));
  },
  addEventListener(...a) {
    type(a, f => {
      const listeners = state.listeners;
      for (let i = 0; i < listeners.length; i++) if (listeners[i] === f) return;
      listeners[listeners.length] = f;
    });
  },
  removeEventListener(...a) {
    type(a, f => {
      const listeners = state.listeners;
      let at = 0;
      while (at < listeners.length && listeners[at] !== f) at++;
      if (at === listeners.length) return;
      for (; at + 1 < listeners.length; at++) listeners[at] = listeners[at + 1];
      listeners.length = at;
    });
  },
  get onmessage() {
    return state.handler;
  },
  set onmessage(v) {
    state.handler = typeof v === 'function' ? v : undefined;
  },
};
put(global, name, object);

state.deliver = (sort, bytes) => {
  const event = {data: sort === TEXT ? text(buffer(bytes)) : buffer(bytes)};
  const call = f => {
    try {
      apply(f, object, [event]);
    } catch (e) {
      raise(e);
    }
  };
  if (state.handler) call(state.handler);
  const listeners = state.listeners, now = [];
  for (let i = 0; i < listeners.length; i++) now[i] = listeners[i];
  for (let i = 0; i < now.length; i++) call(now[i]);
};
return state.deliver;
})
