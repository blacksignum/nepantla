// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

((native, list) => {
'use strict';
const bound = Function.prototype.bind.bind(Function.prototype.call);
const define = Object.defineProperty, isArray = Array.isArray, isView = ArrayBuffer.isView, trunc = Math.trunc;
const Buffer = ArrayBuffer, Bytes = Uint8Array, Words = Uint32Array, Floats = [Float32Array, Float64Array], View = DataView, Fail = Error, Weak = WeakRef;
const put = bound(Bytes.prototype.set), part = bound(Bytes.prototype.subarray);
const setU8 = bound(View.prototype.setUint8), setU32 = bound(View.prototype.setUint32);
const setF64 = bound(View.prototype.setFloat64), getU8 = bound(View.prototype.getUint8);
const getU32 = bound(View.prototype.getUint32), getF64 = bound(View.prototype.getFloat64);
const encoder = new TextEncoder(), encode = bound(encoder.encode);
const decoder = new TextDecoder('utf-8', {ignoreBOM: true}), decode = bound(decoder.decode);
const mapGet = bound(Map.prototype.get), mapSet = bound(Map.prototype.set), mapDelete = bound(Map.prototype.delete);
const idGet = bound(WeakMap.prototype.get), idSet = bound(WeakMap.prototype.set);
const deref = bound(Weak.prototype.deref), watch = bound(FinalizationRegistry.prototype.register);
const CALL = 1, RELEASE = 2, KNOWN = 0xffffffff, MAX_LIST = 0x7fffffff;
const REASONS = ['', 'Java exception was raised during method invocation', 'Method not found', 'Java object is gone',
  "The type of the object passed to the method is incompatible with the type of method's argument"];
const ids = new WeakMap(), cache = new Map(), classes = new Map();

const writer = () => {
  const buffer = new Buffer(256);
  return {buffer, bytes: new Bytes(buffer), view: new View(buffer), size: 256, at: 0};
};
const room = (w, n) => {
  const need = w.at + n;
  if (need <= w.size) return;
  const size = need > w.size * 2 ? need : w.size * 2, buffer = new Buffer(size), bytes = new Bytes(buffer);
  put(bytes, part(w.bytes, 0, w.at));
  w.buffer = buffer;
  w.bytes = bytes;
  w.view = new View(buffer);
  w.size = size;
};
const u8 = (w, v) => {
  room(w, 1);
  setU8(w.view, w.at, v);
  w.at += 1;
};
const u32 = (w, v) => {
  room(w, 4);
  setU32(w.view, w.at, v, true);
  w.at += 4;
};
const number = (w, v, tag) => {
  room(w, 9);
  setU8(w.view, w.at, tag);
  setF64(w.view, w.at + 1, v, true);
  w.at += 9;
};
const string = (w, s) => {
  const b = encode(encoder, s), n = b.length;
  u32(w, n);
  room(w, n);
  put(w.bytes, b, w.at);
  w.at += n;
};
const elements = (w, v, n) => {
  u8(w, 5);
  u32(w, n);
  for (let i = 0; i < n; i++) {
    let e = null;
    try {
      e = v[i];
      if (e === undefined && !(i in v)) e = null;
    } catch (x) {}
    argument(w, e, false);
  }
};
const typed = (w, v) => {
  const n = v.length;
  if (!n) return u8(w, 0);
  u8(w, 5);
  u32(w, n);
  const words = v instanceof Words, tag = v instanceof Floats[0] || v instanceof Floats[1] ? 9 : 3;
  for (let i = 0; i < n; i++) {
    const e = v[i];
    if (words) {
      u8(w, 8);
      u32(w, e);
    } else {
      number(w, typeof e === 'number' && e - e === 0 ? e : 0, tag);
    }
  }
};
const argument = (w, v, top) => {
  switch (typeof v) {
    case 'undefined':
      return u8(w, 0);
    case 'boolean':
      u8(w, 2);
      return u8(w, v ? 1 : 0);
    case 'number':
      return number(w, v, 3);
    case 'string':
      u8(w, 4);
      return string(w, v);
    case 'object':
      break;
    case 'function':
      return u8(w, 7);
    default:
      return u8(w, 1);
  }
  if (v === null) return u8(w, 1);
  const id = idGet(ids, v);
  if (id !== undefined) {
    u8(w, 6);
    return u32(w, id);
  }
  if (!top) return u8(w, 7);
  if (isArray(v)) return elements(w, v, v.length);
  if (isView(v)) return typed(w, v);
  if (v instanceof Buffer) return u8(w, 0);
  let n;
  try {
    n = v.length;
  } catch (x) {}
  if (typeof n === 'number' && n >= 0 && n <= MAX_LIST) return elements(w, v, trunc(n));
  u8(w, 7);
};

const released = new FinalizationRegistry(entry => {
  if (mapGet(cache, entry.id) === entry) mapDelete(cache, entry.id);
  const w = writer();
  u32(w, entry.id);
  u32(w, entry.count);
  native(RELEASE, w.buffer, w.at);
});
const text = r => {
  const n = getU32(r.view, r.at, true), s = decode(decoder, part(r.bytes, r.at + 4, r.at + 4 + n));
  r.at += 4 + n;
  return s;
};
const result = r => {
  const at = r.at + 1;
  switch (getU8(r.view, r.at)) {
    case 1:
      return null;
    case 2:
      return getU8(r.view, at) !== 0;
    case 3:
      return getF64(r.view, at, true);
    case 4:
      r.at = at;
      return text(r);
    case 6: {
      const id = getU32(r.view, at, true), kind = getU32(r.view, at + 4, true), n = getU32(r.view, at + 8, true);
      if (n !== KNOWN) {
        r.at = at + 12;
        const names = {__proto__: null, n};
        for (let i = 0; i < n; i++) names[i] = text(r);
        mapSet(classes, kind, names);
      }
      const old = mapGet(cache, id), alive = old && (old.object || deref(old.ref));
      if (alive) {
        old.count++;
        return alive;
      }
      const object = wrap(id, mapGet(classes, kind)), entry = {id, count: 1, object: null, ref: new Weak(object)};
      mapSet(cache, id, entry);
      watch(released, object, entry);
      return object;
    }
    default:
      return undefined;
  }
};
const fail = (name, reason) => new Fail('Error invoking ' + name + ': ' + reason);
const method = name => ({
  call(...values) {
    const id = this !== null && typeof this === 'object' ? idGet(ids, this) : undefined;
    if (id === undefined) throw fail(name, "Java bridge method can't be invoked on a non-injected object");
    const w = writer(), n = values.length;
    u32(w, id);
    string(w, name);
    u32(w, n);
    for (let i = 0; i < n; i++) argument(w, values[i], true);
    const reply = native(CALL, w.buffer, w.at);
    if (!reply) throw fail(name, REASONS[3]);
    const r = {view: new View(reply.buffer), bytes: reply, at: 1}, state = getU8(r.view, 0);
    if (state) throw fail(name, REASONS[state]);
    return result(r);
  }
}).call;
const wrap = (id, names) => {
  const object = {};
  for (let i = 0; i < names.n; i++) {
    const name = names[i];
    let f;
    define(object, name, {
      __proto__: null,
      enumerable: true,
      configurable: false,
      get: () => {
        if (!f) {
          f = method(name);
          define(f, 'name', {__proto__: null, value: '', configurable: true});
        }
        return f;
      },
      set: () => {}
    });
  }
  idSet(ids, object, id);
  return object;
};

const entries = JSON.parse(list);
for (let i = 0; i < entries.length; i++) {
  const [name, id, methods] = entries[i], names = {__proto__: null, n: methods.length};
  for (let k = 0; k < methods.length; k++) names[k] = methods[k];
  const old = mapGet(cache, id), object = old ? old.object : wrap(id, names);
  if (!old) mapSet(cache, id, {id, count: 0, object, ref: null});
  try {
    define(globalThis, name, {__proto__: null, value: object, writable: true, enumerable: true, configurable: true});
  } catch (e) {}
}
})
