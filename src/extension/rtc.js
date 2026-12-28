// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

(body => function (native) {
'use strict';
const g = globalThis, define = Object.defineProperty, describe = Object.getOwnPropertyDescriptor;
const names = ['RTCPeerConnection', 'RTCSessionDescription', 'RTCIceCandidate', 'RTCPeerConnectionIceEvent',
  'RTCPeerConnectionIceErrorEvent', 'RTCDataChannel', 'RTCDataChannelEvent', 'RTCRtpSender', 'RTCRtpReceiver',
  'RTCRtpTransceiver', 'RTCTrackEvent', 'RTCDtlsTransport', 'RTCIceTransport', 'RTCIceCandidatePair', 'RTCSctpTransport',
  'RTCDTMFSender', 'RTCDTMFToneChangeEvent', 'RTCStatsReport', 'RTCError', 'RTCErrorEvent', 'RTCCertificate',
  'webkitRTCPeerConnection'];
const A = Array.prototype, S = String.prototype, M = Map.prototype, T = EventTarget.prototype;
const kit = {
  __proto__: null, native, g, define, describe, names, getters: {__proto__: null}, bound: Function.prototype.bind.bind(Function.prototype.call),
  apply: Reflect.apply, ownKeys: Reflect.ownKeys, setProto: Object.setPrototypeOf, freeze: Object.freeze, isArray: Array.isArray,
  trunc: Math.trunc, now: Date.now, parse: JSON.parse, quote: JSON.stringify, wait: g.setTimeout,
  splice: A.splice, slice: A.slice, find: A.indexOf, charCodeAt: S.charCodeAt, indexOf: S.indexOf, cut: S.slice, lower: S.toLowerCase,
  upper: S.toUpperCase, split: S.split, wellFormed: S.toWellFormed, exec: RegExp.prototype.exec, Promise, then: Promise.prototype.then,
  Map, mapGet: M.get, mapSet: M.set, mapHas: M.has, mapDelete: M.delete, mapEach: M.forEach, WeakMap, weakGet: WeakMap.prototype.get,
  weakSet: WeakMap.prototype.set, WeakRef, FinalizationRegistry, Buffer: ArrayBuffer, Bytes: Uint8Array, TypeError, RangeError,
  DOMException, Event, EventTarget, MessageEvent, MessageChannel, add: T.addEventListener, remove: T.removeEventListener,
  dispatch: T.dispatchEvent, TextEncoder, TextDecoder, Blob, Media: g.MediaStream, Track: g.MediaStreamTrack,
  TrackEvent: g.MediaStreamTrackEvent, report: g.reportError, atob: g.atob, protoOf: Object.getPrototypeOf, isView: ArrayBuffer.isView,
  iterator: Symbol.iterator, tag: Symbol.toStringTag, AudioContext: g.AudioContext, document, parts: []
};
// Cache original methods and getters before page scripts run. Build their wrappers on first use.
const parts = [
  [M, ['keys', 'values', 'entries'], ['size']], [WeakRef.prototype, ['deref'], []], [FinalizationRegistry.prototype, ['register'], []],
  [ArrayBuffer.prototype, ['slice'], ['byteLength']], [kit.protoOf(Uint8Array.prototype), ['set', 'subarray'], ['buffer', 'byteLength', 'byteOffset']],
  [DataView.prototype, [], ['buffer', 'byteLength', 'byteOffset']], [Event.prototype, ['preventDefault'], []],
  [TextEncoder.prototype, ['encode'], []], [TextDecoder.prototype, ['decode'], []], [Blob.prototype, ['arrayBuffer'], ['size']],
  [kit.Media.prototype, ['addTrack', 'removeTrack', 'getTracks'], ['id']], [kit.Track.prototype, ['stop'], ['kind', 'id']],
  [MessagePort.prototype, ['postMessage', 'start'], []], [Document.prototype, ['createElement'], []]
];
for (let i = 0; i < parts.length; i++) {
  const [proto, methods, getters] = parts[i], own = kit.parts[i] = {__proto__: null};
  for (let k = 0; k < methods.length; k++) own[methods[k]] = proto[methods[k]];
  for (let k = 0; k < getters.length; k++) own[getters[k]] = describe(proto, getters[k]).get;
}
let table = null;
const build = () => table || (table = (body || native(5))(kit));
const place = name => {
  const get = () => build()[name];
  kit.getters[name] = get;
  define(g, name, {
    __proto__: null,
    configurable: true,
    enumerable: false,
    get,
    set: value => define(g, name, {__proto__: null, value, writable: true, enumerable: true, configurable: true})
  });
};
for (let i = 0; i < names.length; i++) place(names[i]);
// Some legacy libraries use this method to detect WebRTC support.
const N = Navigator.prototype;
if ('mediaDevices' in N && !('webkitGetUserMedia' in N)) {
  define(N, 'webkitGetUserMedia', {__proto__: null, writable: true, enumerable: true, configurable: true, value: {
    webkitGetUserMedia(constraints, success, failure) {
      build();
      kit.oldMedia(this, arguments.length, constraints, success, failure);
    }
  }.webkitGetUserMedia});
}
})(
//<body>
(kit => {
'use strict';
const {native, g, define, describe, bound, apply, ownKeys, setProto, freeze, isArray, trunc, now, parse, quote, TypeError, RangeError,
  DOMException, Event, EventTarget, MessageEvent, Map, WeakRef, Promise, Buffer, Bytes, Blob, Media} = kit;
const splice = bound(kit.splice), copy = bound(kit.slice), find = bound(kit.find);
const charCodeAt = bound(kit.charCodeAt), indexOf = bound(kit.indexOf), cut = bound(kit.cut), lower = bound(kit.lower);
const upper = bound(kit.upper), split = bound(kit.split), wellFormed = bound(kit.wellFormed), exec = bound(kit.exec);
const then = bound(kit.then), mapGet = bound(kit.mapGet), mapSet = bound(kit.mapSet), mapHas = bound(kit.mapHas);
const mapDelete = bound(kit.mapDelete), mapEach = bound(kit.mapEach), weakGet = bound(kit.weakGet), weakSet = bound(kit.weakSet);
const add = bound(kit.add), remove = bound(kit.remove), dispatch = bound(kit.dispatch);
const {iterator, tag, isView, protoOf, Track, TrackEvent, report, atob} = kit;
const own = i => {
  const from = kit.parts[i], o = {__proto__: null}, keys = ownKeys(from); // Preserve the originals in case the body runs again.
  for (let k = 0; k < keys.length; k++) o[keys[k]] = bound(from[keys[k]]);
  return o;
};
const {keys: mapKeys, values: mapValues, entries: mapEntries, size: mapSize} = own(0), {deref} = own(1), {register: watch} = own(2);
const {slice: bufferSlice, byteLength: bufferSize} = own(3);
const {set: put, subarray: part, buffer: arrayBuffer, byteLength: arraySize, byteOffset: arrayOffset} = own(4);
const {buffer: viewBuffer, byteLength: viewSize, byteOffset: viewOffset} = own(5), {preventDefault: prevent} = own(6);
const {encode} = own(7), {decode} = own(8), {arrayBuffer: blobBuffer, size: blobSize} = own(9);
const {addTrack: streamAdd, removeTrack: streamDrop, getTracks: streamTracks, id: nativeStreamId} = own(10);
const {stop: trackStop, kind: trackKind, id: nativeTrackId} = own(11), {postMessage: post, start} = own(12), {createElement} = own(13);
const wait = (f, ms) => apply(kit.wait, g, [f, ms]);
const encoder = new kit.TextEncoder(), decoder = new kit.TextDecoder('utf-8', {__proto__: null, ignoreBOM: true});
const KEY = {__proto__: null}, slots = new kit.WeakMap(), PACKET = 61440, MAX_JSON = 1048576, MAX_BUFFERED = 16777216, MAX_QUEUED = 262144, MAX_MESSAGE = 262144, ACK = 262144;

// Prevent page-defined accessors on Array.prototype or Object.prototype from intercepting internal data.
const push = (list, v) => define(list, list.length, {__proto__: null, value: v, writable: true, enumerable: true, configurable: true});
const has = (list, v) => find(list, v) >= 0;
const drop = (list, v) => {
  const i = find(list, v);
  if (i >= 0) splice(list, i, 1);
};
const failure = (name, message) => new DOMException(message, name);
const closed = () => failure('InvalidStateError', "The RTCPeerConnection's signalingState is 'closed'.");

// Web IDL conversions

const slot = (self, brand) => {
  const s = typeof self === 'object' && self !== null ? weakGet(slots, self) : undefined;
  if (s === undefined || s.brand !== brand) throw new TypeError('Can only be used on instances of ' + brand);
  return s;
};
const is = (v, brand) => {
  const s = typeof v === 'object' && v !== null ? weakGet(slots, v) : undefined;
  return s !== undefined && s.brand === brand ? s : null;
};
const stamp = (self, s) => {
  s.self = self;
  weakSet(slots, self, s);
};
const need = (list, n) => {
  if (list.length < n) throw new TypeError('Not enough arguments');
};
const isObject = v => typeof v === 'object' && v !== null || typeof v === 'function';
const string = v => `${v}`;
const usv = v => wellFormed(`${v}`);
const orNull = convert => v => v === undefined || v === null ? null : convert(v);
const wrap = size => v => {
  v = +v;
  if (v - v !== 0) return 0;
  v = trunc(v) % size;
  return v < 0 ? v + size : v + 0;
};
const u16 = wrap(65536), u32 = wrap(4294967296);
const i32 = v => {
  v = u32(v);
  return v > 2147483647 ? v - 4294967296 : v;
};
const enforce = (max, what) => v => {
  v = +v;
  if (v - v !== 0) throw new TypeError(what + ' is not a finite number');
  v = trunc(v);
  if (v < 0 || v > max) throw new TypeError(what + ' is out of range');
  return v + 0;
};
const double = v => {
  v = +v;
  if (v - v !== 0) throw new TypeError('The value is not a finite number');
  return v;
};
const boolean = v => !!v;
const choice = (values, what) => v => {
  v = string(v);
  if (!has(values, v)) throw new TypeError(`'${v}' is not a valid ${what}`);
  return v;
};
const sequence = convert => v => {
  if (!isObject(v)) throw new TypeError('The value is not a sequence');
  const method = v[iterator];
  if (typeof method !== 'function') throw new TypeError('The value is not iterable');
  const out = [], walk = apply(method, v, []);
  if (!isObject(walk)) throw new TypeError('The iterator is not an object');
  const {next} = walk;
  for (;;) {
    const r = apply(next, walk, []);
    if (!isObject(r)) throw new TypeError('The iterator result is not an object');
    if (r.done) return out;
    push(out, convert(r.value));
  }
};
const instance = brand => v => {
  const s = is(v, brand);
  if (!s) throw new TypeError('The value is not of type ' + brand);
  return s;
};
// Read dictionary members in declaration order. Each entry pairs a converter with a default value. KEY marks a
// required member.
const dictionary = (members, what) => {
  const keys = ownKeys(members);
  return v => {
    if (v !== undefined && v !== null && !isObject(v)) throw new TypeError('The value is not of type ' + what);
    const out = {__proto__: null};
    for (let i = 0; i < keys.length; i++) {
      const name = keys[i], rule = members[name], other = rule.length > 1 ? rule[1] : undefined, value = v === undefined || v === null ? undefined : v[name];
      if (value !== undefined) out[name] = rule[0](value);
      else if (other === KEY) throw new TypeError(`The required member ${name} of ${what} is undefined`);
      else if (other !== undefined) out[name] = other;
    }
    return out;
  };
};
const plain = from => {
  const out = {}, keys = ownKeys(from);
  for (let i = 0; i < keys.length; i++) {
    if (from[keys[i]] !== undefined) {
      define(out, keys[i], {__proto__: null, value: from[keys[i]], writable: true, enumerable: true, configurable: true});
    }
  }
  return out;
};
const plains = list => {
  const out = [];
  for (let i = 0; i < list.length; i++) push(out, plain(list[i]));
  return out;
};
const selves = list => {
  const out = [];
  for (let i = 0; i < list.length; i++) push(out, list[i].self);
  return out;
};

const ready = new Promise(resolve => resolve()), refuse = e => new Promise((resolve, reject) => reject(e)), soon = f => then(ready, f);
const defer = () => {
  const d = {__proto__: null, promise: null, resolve: null, reject: null};
  d.promise = new Promise((resolve, reject) => {
    d.resolve = resolve;
    d.reject = reject;
  });
  return d;
};
const call = (f, v) => {
  try {
    apply(f, undefined, v === KEY ? [] : [v]);
  } catch (e) {
    report(e);
  }
};

// An interface: get = [slot => value] or a list of slot fields, set = [(slot, value)], on = events with a handler
// attribute, method = [required arguments, (slot, arguments)], promise = the same, with throws as rejections.
const mould = (C, name, value, how) => define(C, name, {
  __proto__: null, value, writable: how !== 'constant', enumerable: how === 'method', configurable: true
});
const attribute = (C, brand, name, read, write) => {
  const d = describe({
    get [name]() {
      return read(slot(this, brand));
    },
    set [name](v) {
      const s = slot(this, brand);
      if (arguments.length < 1) throw new TypeError('Not enough arguments');
      write(s, v);
    }
  }, name);
  define(C.prototype, name, {__proto__: null, get: d.get, set: write ? d.set : undefined, enumerable: true, configurable: true});
};
const handler = (C, brand, type) => attribute(C, brand, 'on' + type, s => s.on && s.on[type] ? s.on[type].value : null, (s, v) => {
  const value = isObject(v) ? v : null, on = s.on || (s.on = {__proto__: null}), old = on[type];
  if (value && old) {
    old.value = value;
  } else if (value) {
    const h = on[type] = {__proto__: null, value, run: e => {
      if (typeof h.value === 'function' && apply(h.value, s.self, [e]) === false) prevent(e);
    }};
    add(s.self, type, h.run);
  } else if (old) {
    remove(s.self, type, old.run);
    on[type] = undefined;
  }
});
const face = (C, spec) => {
  setProto(spec, null);
  if (spec.set) setProto(spec.set, null);
  const {name} = C, proto = C.prototype, {fields, get, set, on, method, promise, still} = spec;
  mould(C, 'length', spec.length || 0, 'constant');
  mould(proto, tag, name, 'constant');
  const list = fields ? split(fields, ' ') : [];
  for (let i = 0; i < list.length; i++) attribute(C, name, list[i], s => s[list[i]], set && set[list[i]]);
  const keys = get ? ownKeys(get) : [];
  for (let i = 0; i < keys.length; i++) attribute(C, name, keys[i], get[keys[i]], set && set[keys[i]]);
  const types = on ? split(on, ' ') : [];
  for (let i = 0; i < types.length; i++) handler(C, name, types[i]);
  const attach = (target, group, make) => {
    const own = group ? ownKeys(group) : [];
    for (let i = 0; i < own.length; i++) {
      const rule = group[own[i]], f = make(own[i], rule[0], rule[1])[own[i]];
      mould(f, 'length', rule[0], 'constant');
      mould(target, own[i], f, 'method');
    }
  };
  attach(proto, method, (key, n, run) => ({[key](...list) {
    const s = slot(this, name);
    need(list, n);
    return run(s, list);
  }}));
  attach(proto, promise, (key, n, run) => ({[key](...list) {
    try {
      const s = slot(this, name);
      need(list, n);
      return run(s, list);
    } catch (e) {
      return refuse(e);
    }
  }}));
  attach(C, still, (key, n, run) => ({[key](...list) {
    if (key !== 'generateCertificate') need(list, n);
    return run(list);
  }}));
  define(C, 'prototype', {__proto__: null, writable: false});
  kit.table[name] = C;
  return C;
};
kit.table = {__proto__: null};
const illegal = () => new TypeError('Illegal constructor');
// Internal callers pass (KEY, slot). For public constructor calls, build(arguments) creates the slot.
const simple = (name, n, build) => ({[name]: class {
  constructor(...list) {
    const ours = list[0] === KEY;
    if (!ours) {
      if (!build) throw illegal();
      need(list, n);
    }
    stamp(this, ours ? list[1] : build(list));
  }
}})[name];
const target = (name, n, build) => ({[name]: class extends EventTarget {
  constructor(...list) {
    if (list[0] !== KEY && !build) throw illegal();
    super();
    const ours = list[0] === KEY;
    if (!ours) need(list, n);
    stamp(this, ours ? list[1] : build(list));
  }
}})[name];
const event = (name, n, build) => ({[name]: class extends Event {
  constructor(...list) {
    let s;
    if (list[0] === KEY) {
      super(list[2]);
      s = setProto(list[1], null);
    } else {
      need(list, n);
      super(list[0], list[1]);
      s = build(list[1]);
    }
    s.brand = name;
    stamp(this, s);
  }
}})[name];

// Task scheduling
// Each MessagePort message schedules one task. Run successive steps in separate listeners so page microtasks can run
// between events in the same task.

const channel = new kit.MessageChannel(), {port1, port2} = channel, STEPS = 8;
const tasks = [];
let first = 0, steps = null, at = 0;
const task = f => {
  push(tasks, f);
  post(port2, 0);
};
const step = f => push(steps, f);
const turn = place => {
  if (!steps) {
    if (place || first === tasks.length) return;
    steps = [tasks[first]];
    at = 0;
    tasks[first++] = undefined;
    if (first === tasks.length) tasks.length = first = 0;
  }
  const run = steps[at++];
  try {
    run();
  } finally {
    if (at === steps.length) steps = null;
    else if (place === STEPS - 1) post(port2, 0);
  }
};
for (let i = 0; i < STEPS; i++) add(port1, 'message', () => turn(i));
start(port1);
const fire = (s, e) => {
  dispatch(s.self, e);
};
const notify = (s, type) => fire(s, new Event(type));

// Engine communication

const connections = new Map(), channels = new Map(), waits = new Map();
const scratch = new Buffer(PACKET + 8), scratchBytes = new Bytes(scratch);
let live = false, era = 0, lastRequestId = 0, numbers = 0, sent = 0, taken = 0, pieces = [];
// The engine accepts object IDs below one million. Requests use a separate counter.
const number = () => {
  if (numbers >= 999999) throw failure('OperationError', 'The document has made too many WebRTC objects');
  return ++numbers;
};

const text = v => {
  switch (typeof v) {
    case 'string':
      return quote(wellFormed(v));
    case 'number':
      return v - v === 0 ? `${v}` : 'null';
    case 'boolean':
      return v ? 'true' : 'false';
    case 'object':
      break;
    default:
      return 'null';
  }
  if (v === null) return 'null';
  let out = '';
  if (isArray(v)) {
    for (let i = 0; i < v.length; i++) out += (i ? ',' : '') + text(v[i]);
    return `[${out}]`;
  }
  const keys = ownKeys(v);
  for (let i = 0; i < keys.length; i++) {
    if (v[keys[i]] !== undefined) out += (out ? ',' : '') + quote(keys[i]) + ':' + text(v[keys[i]]);
  }
  return `{${out}}`;
};
// Keep inherited page properties out of engine messages. Statistics objects belong to the page.
const bare = v => {
  if (typeof v !== 'object' || v === null) return v;
  if (isArray(v)) {
    for (let i = 0; i < v.length; i++) bare(v[i]);
    return v;
  }
  setProto(v, null);
  const keys = ownKeys(v);
  for (let i = 0; i < keys.length; i++) if (keys[i] !== 'stats') bare(v[keys[i]]);
  return v;
};
const transmit = (kind, id, body) => {
  const total = body.length;
  let from = 0;
  do {
    const n = total - from > PACKET ? PACKET : total - from;
    scratchBytes[0] = kind;
    scratchBytes[1] = from + n < total ? 1 : 0;
    for (let i = 0; i < 4; i++) scratchBytes[4 + i] = id >>> 8 * i;
    put(scratchBytes, part(body, from, from + n), 8);
    if (!native(2, scratch, n + 8)) return false;
    from += n;
  } while (from < total);
  return true;
};
const say = message => {
  const body = encode(encoder, text(message));
  sent++;
  return body.length <= MAX_JSON && live && transmit(0, 0, body);
};
const tell = (P, op, fields) => {
  const m = fields || {__proto__: null};
  m.pc = P.id;
  m.op = op;
  if (m.n === undefined) P.changes++;
  return !P.lost && say(m);
};
const lost = () => failure('OperationError', 'The WebRTC engine is gone');
// Dispatch each reply in a separate task. Pass the result to the success callback or the error and engine state to
// the failure callback.
const ask = (P, op, fields, resolve, reject) => {
  const m = fields || {__proto__: null}, n = m.n = ++lastRequestId;
  let good;
  if (P) {
    good = tell(P, op, m);
  } else {
    m.op = op;
    good = say(m);
  }
  if (good) mapSet(waits, n, {__proto__: null, resolve, reject});
  else task(() => reject(lost()));
};
const wrong = e => {
  const message = string(e.message || 'The operation failed');
  if (e.detail) return new RTCError(KEY, {__proto__: null, brand: 'RTCError', errorDetail: e.detail, sdpLineNumber: e.line ?? null,
    sctpCauseCode: e.sctpCauseCode ?? null, receivedAlert: null, sentAlert: null}, message);
  switch (e.name) {
    case 'TypeError':
      return new TypeError(message);
    case 'RangeError':
      return new RangeError(message);
    default:
      return failure(string(e.name || 'OperationError'), message);
  }
};
const known = id => {
  const P = mapGet(connections, id);
  return P && P.brand ? P : P && deref(P);
};
const received = m => {
  if (m.n !== undefined) {
    const w = mapGet(waits, m.n);
    mapDelete(waits, m.n);
    if (!w) return;
    if (m.error) w.reject(wrong(m.error), m.error.state);
    else w.resolve(m.ok || {__proto__: null});
    return;
  }
  const P = known(m.pc), f = notices[m.ev];
  if (P && f && !P.closed) f(P, m);
};
const consumed = n => {
  taken += n;
  if (taken < ACK) return;
  say({__proto__: null, op: 'consumed', bytes: taken});
  taken = 0;
};
const give = packet => {
  if (packet === null) {
    live = false;
    pieces = [];
    // Only clean up objects owned by the old engine. The page may have created new ones before this task runs.
    const asks = [], open = [];
    mapEach(waits, (w, n) => push(asks, n));
    mapEach(connections, (P, id) => {
      P = known(id);
      if (!P || P.lost) return;
      P.lost = true;
      push(open, P);
    });
    task(() => {
      const list = [];
      for (let i = 0; i < asks.length; i++) {
        const w = mapGet(waits, asks[i]);
        if (w) push(list, w);
        mapDelete(waits, asks[i]);
      }
      for (let i = 0; i < open.length; i++) collapse(open[i]);
      for (let i = 0; i < list.length; i++) step(() => list[i].reject(lost()));
    });
    return;
  }
  const kind = packet[0], more = packet[1] & 1, id = (packet[4] | packet[5] << 8 | packet[6] << 16 | packet[7] << 24) >>> 0;
  let body = part(packet, 8);
  if (more || pieces.length) {
    push(pieces, body);
    if (more) return;
    let size = 0;
    for (let i = 0; i < pieces.length; i++) size += pieces[i].length;
    body = new Bytes(size);
    size = 0;
    for (let i = 0; i < pieces.length; i++) {
      put(body, pieces[i], size);
      size += pieces[i].length;
    }
    pieces = [];
  }
  switch (kind) {
    case 0:
      task(() => received(bare(parse(decode(decoder, body)))));
      break;
    case 1:
    case 2:
      task(() => {
        consumed(body.length);
        const C = mapGet(channels, id);
        if (C && C.state === 'open') deliver(C, kind === 1, body);
      });
      break;
    case 4:
      media.frame(id, body);
      consumed(body.length);
      break;
  }
};
const engine = () => {
  if (live) return;
  live = native(1, give) === true;
  if (live) era++;
  if (live && !engine.watching) {
    engine.watching = true;
    add(g, 'pagehide', e => {
      if (e.persisted) return;
      // The next document can reuse the initial empty document's window. Close only the old connections.
      mapEach(connections, (P, id) => {
        P = known(id);
        if (P) shut(P);
      });
      native(3);
      live = false;
      pieces = [];
      mapEach(waits, (w, n) => mapDelete(waits, n));
    });
  }
};
const unreachable = new kit.FinalizationRegistry(id => {
  if (mapDelete(connections, id)) say({__proto__: null, pc: id, op: 'close'});
});

// Errors and events

const DETAILS = ['data-channel-failure', 'dtls-failure', 'fingerprint-failure', 'sctp-failure', 'sdp-syntax-error',
  'hardware-encoder-not-available', 'hardware-encoder-error'];
const errorInit = dictionary({errorDetail: [choice(DETAILS, 'RTCErrorDetailType'), KEY], receivedAlert: [u32, null],
  sctpCauseCode: [i32, null], sdpLineNumber: [i32, null], sentAlert: [u32, null]}, 'RTCErrorInit');
const RTCError = face({RTCError: class extends DOMException {
  constructor(...list) {
    const own = list[0] === KEY;
    if (!own) {
      need(list, 1);
      list = [KEY, errorInit(list[0]), list[1] === undefined ? '' : string(list[1])];
      list[1].brand = 'RTCError';
    }
    super(list[2], 'OperationError');
    stamp(this, list[1]);
  }
}}.RTCError, {length: 1, fields: 'errorDetail sdpLineNumber sctpCauseCode receivedAlert sentAlert'});
const rtcError = (detail, message, cause) => new RTCError(KEY, {__proto__: null, brand: 'RTCError', errorDetail: detail, sdpLineNumber: null,
  sctpCauseCode: cause ?? null, receivedAlert: null, sentAlert: null}, message);

const RTCErrorEvent = face(event('RTCErrorEvent', 2, dictionary({error: [v => instance('RTCError')(v).self, KEY]},
  'RTCErrorEventInit')), {length: 2, fields: 'error'});
const RTCPeerConnectionIceEvent = face(event('RTCPeerConnectionIceEvent', 1, dictionary({
  candidate: [orNull(v => instance('RTCIceCandidate')(v).self), null], url: [orNull(usv), null]
}, 'RTCPeerConnectionIceEventInit')), {length: 1, fields: 'candidate url'});
const RTCPeerConnectionIceErrorEvent = face(event('RTCPeerConnectionIceErrorEvent', 2, dictionary({
  address: [orNull(string), null], errorCode: [u16, KEY], errorText: [usv, ''], port: [orNull(u16), null], url: [usv, '']
}, 'RTCPeerConnectionIceErrorEventInit')), {length: 2, fields: 'address port url errorCode errorText'});
const RTCDataChannelEvent = face(event('RTCDataChannelEvent', 2, dictionary({
  channel: [v => instance('RTCDataChannel')(v).self, KEY]
}, 'RTCDataChannelEventInit')), {length: 2, fields: 'channel'});
const RTCDTMFToneChangeEvent = face(event('RTCDTMFToneChangeEvent', 1, dictionary({tone: [string, '']},
  'RTCDTMFToneChangeEventInit')), {length: 1, fields: 'tone'});
const trackInit = dictionary({receiver: [v => instance('RTCRtpReceiver')(v).self, KEY],
  streams: [v => sequence(aStream)(v), KEY], track: [v => aTrack(v), KEY],
  transceiver: [v => instance('RTCRtpTransceiver')(v).self, KEY]}, 'RTCTrackEventInit');
const RTCTrackEvent = face(event('RTCTrackEvent', 2, v => {
  const init = {__proto__: null};
  if (isObject(v)) {
    const {receiver, streams, track, transceiver} = v;
    init.receiver = receiver;
    init.streams = streams === undefined ? [] : streams;
    init.track = track;
    init.transceiver = transceiver;
  }
  const s = trackInit(init);
  freeze(s.streams);
  return s;
}), {length: 2, fields: 'receiver track streams transceiver'});

// Tracks and streams

// Preserve the peer's stream and track IDs instead of exposing locally generated IDs.
const renamed = new kit.WeakMap();
const aTrack = v => {
  if (!isObject(v)) throw new TypeError('The value is not of type MediaStreamTrack');
  trackKind(v);
  return v;
};
const aStream = v => {
  if (!isObject(v)) throw new TypeError('The value is not of type MediaStream');
  nativeStreamId(v);
  return v;
};
const isTrack = v => {
  try {
    return !!aTrack(v);
  } catch (e) {
    return false;
  }
};
const trackId = v => weakGet(renamed, v) ?? nativeTrackId(v);
const streamId = v => weakGet(renamed, v) ?? nativeStreamId(v);
const streamIds = list => {
  const out = [];
  for (let i = 0; i < list.length; i++) {
    const id = streamId(list[i]);
    if (!has(out, id)) push(out, id);
  }
  return out;
};
const constant = (o, name, get) => define(o, name, {__proto__: null, get, enumerable: false, configurable: true});

// rtc-media.js attaches and detaches senders and receivers as each transceiver starts or stops carrying media.
// Incoming frames include the type 4 packet header. The engine can also request keyframes, bitrate changes and codec
// changes.
const VIDEO = 90000, media = {
  __proto__: null,
  audio: [
    {mimeType: 'audio/opus', clockRate: 48000, channels: 2, sdpFmtpLine: 'minptime=10;useinbandfec=1'},
    {mimeType: 'audio/PCMU', clockRate: 8000, channels: 1, sdpFmtpLine: undefined},
    {mimeType: 'audio/PCMA', clockRate: 8000, channels: 1, sdpFmtpLine: undefined},
    {mimeType: 'audio/telephone-event', clockRate: 8000, channels: 1, sdpFmtpLine: undefined}
  ],
  video: [
    {mimeType: 'video/VP8', clockRate: VIDEO, channels: undefined, sdpFmtpLine: undefined},
    {mimeType: 'video/rtx', clockRate: VIDEO, channels: undefined, sdpFmtpLine: undefined},
    {mimeType: 'video/VP9', clockRate: VIDEO, channels: undefined, sdpFmtpLine: 'profile-id=0'}
  ],
  extensions: {
    __proto__: null,
    audio: ['urn:ietf:params:rtp-hdrext:sdes:mid'],
    video: ['urn:ietf:params:rtp-hdrext:sdes:mid', 'urn:ietf:params:rtp-hdrext:sdes:rtp-stream-id']
  },
  // Load rtc-media.js only for documents with media tracks.
  real: null,
  load: () => media.real || (media.real = native(6)(kit, {__proto__: null, transmit, say, made: receiverTrack,
    codecs: T => codecsOf(agreed(T).here, T.sender.kind, true)})),
  empty: (kind, R) => media.load().empty(kind, R),
  // Wait for the negotiated tracks before firing ontrack. The page may already have requested a receiver track.
  ready(P, text, go) {
    let want = 0;
    const parts = text ? sections({__proto__: null, text, parts: null}) : [];
    for (let i = 0; i < parts.length; i++) if (parts[i].kind === 'video' && parts[i].port && sends(parts[i].direction)) want++;
    for (let i = 0; i < P.transceivers.length; i++) {
      const {receiver: R, current} = P.transceivers[i];
      if (R.kind === 'video' && R.track && (current || !P.remote.current)) want--;
    }
    if (want > 0) media.load().ready(want, go);
    else go();
  },
  attach: (side, T) => media.load().attach(side, T),
  detach: (side, T) => media.real && media.real.detach(side, T),
  change: T => media.real && media.real.change(T),
  frame: (t, bytes) => media.real && media.real.frame(t, bytes),
  keyframe: (T, i) => media.real && media.real.keyframe(T, i),
  bitrate: (T, bps, i) => media.real && media.real.bitrate(T, bps, i),
  codec(T, codec) {
    T.sender.codec = codec;
    if (media.real) media.real.codec(T);
  },
  hint: T => media.real && media.real.hint(T),
  sources: T => media.real ? media.real.sources(T) : [],
  merge(list) {
    if (media.real) return media.real.merge(list);
    for (let i = 0; i < list.length; i++) {
      delete list[i].t;
      delete list[i].side;
      delete list[i].encoding;
    }
    return list;
  }
};
// Some WebKit builds can decode H.264 but cannot encode it. Offer receive-only support until the encoder check
// completes.
if (g.VideoEncoder && g.VideoDecoder) {
  const profiles = ['42e01f', '42001f', '4d001f', '64001f'], video = createElement(kit.document, 'video');
  for (let i = 0; i < profiles.length; i++) {
    if (video.canPlayType(`video/mp4; codecs="avc1.${profiles[i]}"`) !== 'probably') continue;
    const c = {__proto__: null, mimeType: 'video/H264', clockRate: VIDEO, channels: undefined,
      sdpFmtpLine: 'level-asymmetry-allowed=1;packetization-mode=1;profile-level-id=' + profiles[i], receiveOnly: true};
    push(media.video, c);
    if (i) continue;
    try {
      then(g.VideoEncoder.isConfigSupported({codec: 'avc1.' + profiles[i], width: 640, height: 360}), r => { c.receiveOnly = !r.supported; }, () => {});
    } catch (e) {} // Keep H.264 receive-only if the encoder probe throws.
  }
}
const flow = T => {
  const {sender: S, receiver: R} = T, on = !T.stopping && !T.P.closed && T.current;
  const sending = !!(on && S.track && (on === 'sendrecv' || on === 'sendonly'));
  const receiving = !!(on && (on === 'sendrecv' || on === 'recvonly'));
  if (sending !== S.live) {
    S.live = sending;
    media[sending ? 'attach' : 'detach']('send', T);
  }
  if (receiving !== R.live) {
    R.live = receiving;
    media[receiving ? 'attach' : 'detach']('receive', T);
  }
};
const receiverTrack = R => {
  if (R.track) return R.track;
  const track = R.track = media.empty(R.kind, R), id = R.trackId || nativeTrackId(track);
  weakSet(renamed, track, id);
  constant(track, 'id', () => id);
  constant(track, 'label', () => id);
  constant(track, 'muted', () => R.muted);
  if (R.ended) trackStop(track);
  return track;
};
const endTrack = (R, say) => {
  if (R.ended) return;
  R.ended = true;
  if (!R.track) return;
  trackStop(R.track);
  if (say) (steps ? step : task)(() => dispatch(R.track, new Event('ended')));
};
const setMuted = (R, muted) => {
  if (R.muted === muted) return;
  R.muted = muted;
  if (R.track) dispatch(R.track, new Event(muted ? 'mute' : 'unmute'));
};

// SDP parsing and comparison

const DIRECTIONS = ['sendrecv', 'sendonly', 'recvonly', 'inactive'];
const reverse = d => d === 'sendonly' ? 'recvonly' : d === 'recvonly' ? 'sendonly' : d;
const sends = d => d === 'sendrecv' || d === 'sendonly';
const receives = d => d === 'sendrecv' || d === 'recvonly';
const direct = (send, receive) => send ? receive ? 'sendrecv' : 'sendonly' : receive ? 'recvonly' : 'inactive';
const section = kind => ({__proto__: null, kind, port: 1, mid: null, direction: 'sendrecv', streams: [], tracks: [], msid: false, mux: false, ufrag: null,
  pwd: null, setup: null, cname: null, simulcast: false, reduced: false, payloads: [], codecs: new Map(), extensions: []});
const before = (s, mark) => {
  const i = indexOf(s, mark);
  return i < 0 ? s : cut(s, 0, i);
};
const after = (s, mark) => {
  const i = indexOf(s, mark);
  return i < 0 ? '' : cut(s, i + mark.length);
};
const sections = D => {
  if (D.parts) return D.parts;
  const session = section('session'), parts = D.parts = [], lines = split(D.text, '\n');
  let m = session;
  for (let i = 0; i < lines.length; i++) {
    let line = lines[i];
    if (charCodeAt(line, line.length - 1) === 13) line = cut(line, 0, -1);
    const type = cut(line, 0, 2);
    if (type === 'm=') {
      const words = split(cut(line, 2), ' ');
      m = section(words[0]);
      m.port = +before(words[1] || '0', '/');
      m.payloads = copy(words, 3);
      m.ufrag = session.ufrag;
      m.pwd = session.pwd;
      m.setup = session.setup;
      m.direction = session.direction;
      push(parts, m);
    }
    if (type !== 'a=') continue;
    line = cut(line, 2);
    const key = before(line, ':'), value = after(line, ':');
    switch (key) {
      case 'mid':
        m.mid = value;
        break;
      case 'sendrecv':
      case 'sendonly':
      case 'recvonly':
      case 'inactive':
        m.direction = key;
        break;
      case 'msid': {
        const id = before(value, ' ');
        m.msid = true;
        if (id !== '-' && !has(m.streams, id)) push(m.streams, id);
        if (indexOf(value, ' ') > 0) push(m.tracks, value);
        break;
      }
      case 'rtcp-mux':
        m.mux = true;
        break;
      case 'bundle-only':
        m.port = m.port || 9; // not a rejection
        break;
      case 'ice-ufrag':
        m.ufrag = value;
        break;
      case 'ice-pwd':
        m.pwd = value;
        break;
      case 'setup':
        m.setup = value;
        break;
      case 'simulcast':
        m.simulcast = true;
        break;
      case 'rtcp-rsize':
        m.reduced = true;
        break;
      case 'ssrc':
        if (!m.cname && indexOf(value, ' cname:') > 0) m.cname = after(value, ' cname:');
        break;
      case 'rtpmap': {
        const words = split(after(value, ' '), '/');
        mapSet(m.codecs, before(value, ' '), {__proto__: null, payloadType: +before(value, ' '), mimeType: `${m.kind}/${words[0]}`,
          clockRate: +words[1], channels: m.kind === 'audio' ? +(words[2] || 1) : undefined, sdpFmtpLine: undefined});
        break;
      }
      case 'fmtp': {
        const codec = mapGet(m.codecs, before(value, ' '));
        if (codec) codec.sdpFmtpLine = after(value, ' ');
        else push(m.extensions, {__proto__: null, late: before(value, ' '), line: after(value, ' ')});
        break;
      }
      case 'extmap':
        push(m.extensions, {__proto__: null, uri: before(after(value, ' '), ' '), id: +before(before(value, ' '), '/'), encrypted: false});
        break;
    }
  }
  const FIXED = {__proto__: null, 0: ['PCMU', 8000], 8: ['PCMA', 8000], 9: ['G722', 8000]};
  for (let i = 0; i < parts.length; i++) {
    const list = parts[i].extensions, own = parts[i].extensions = [];
    for (let k = 0; k < list.length; k++) {
      const codec = list[k].late && mapGet(parts[i].codecs, list[k].late);
      if (codec) codec.sdpFmtpLine = list[k].line; // an fmtp line above its rtpmap
      else if (list[k].uri) push(own, list[k]);
    }
    for (let k = 0; k < parts[i].payloads.length; k++) {
      const pt = parts[i].payloads[k], fixed = parts[i].kind === 'audio' && FIXED[pt];
      if (fixed && !mapHas(parts[i].codecs, pt)) {
        mapSet(parts[i].codecs, pt, {__proto__: null, payloadType: +pt, mimeType: 'audio/' + fixed[0], clockRate: fixed[1], channels: 1,
          sdpFmtpLine: undefined});
      }
    }
  }
  return parts;
};
const sectionOf = (D, mid) => {
  const parts = D && mid !== null ? sections(D) : [];
  for (let i = 0; i < parts.length; i++) if (parts[i].mid === mid) return parts[i];
  return null;
};
const leading = D => {
  const parts = D ? sections(D) : [];
  for (let i = 0; i < parts.length; i++) if (parts[i].port && parts[i].ufrag) return parts[i];
  return null;
};

// Session descriptions and ICE candidates

const TYPES = ['offer', 'pranswer', 'answer', 'rollback'], sdpType = choice(TYPES, 'RTCSdpType');
const descriptionInit = dictionary({sdp: [string, ''], type: [sdpType, KEY]}, 'RTCSessionDescriptionInit');
const localInit = dictionary({sdp: [string, ''], type: [sdpType]}, 'RTCLocalSessionDescriptionInit');
const description = (type, sdp) => ({__proto__: null, brand: 'RTCSessionDescription', type, sdp, text: sdp, parts: null});
// Keep the description writable for pages that edit SDP in place, as Chromium does.
const RTCSessionDescription = face(simple('RTCSessionDescription', 1, list => {
  const init = descriptionInit(list[0]);
  return description(init.type, init.sdp);
}), {length: 1, fields: 'type sdp', set: {
  type(s, v) {
    v = string(v);
    if (has(TYPES, v)) s.type = v;
  },
  sdp(s, v) {
    s.sdp = string(v);
  }
}, method: {toJSON: [0, s => ({type: s.type, sdp: s.sdp})]}});

const LINE = /^(?:candidate:)?([A-Za-z0-9+\/]{1,32}) ([0-9]{1,5}) ([A-Za-z0-9]+) ([0-9]{1,10}) ([^ ]+) ([0-9]{1,5}) typ (host|srflx|prflx|relay)(?: (.*))?$/i;
const parseCandidate = line => {
  const out = {__proto__: null, foundation: null, component: null, priority: null, address: null, protocol: null, port: null,
    type: null, tcpType: null, relatedAddress: null, relatedPort: null};
  const m = exec(LINE, line);
  if (!m) return out;
  const component = +m[2], priority = +m[4], port = +m[6], protocol = lower(m[3]), type = lower(m[7]);
  if (component < 1 || component > 256 || priority < 1 || priority > 2147483647 || port > 65535) return out;
  if (protocol !== 'udp' && protocol !== 'tcp') return out;
  const words = m[8] ? split(m[8], ' ') : [];
  let i = 0, relatedAddress = null, relatedPort = null, tcpType = null;
  if (type !== 'host') {
    if (lower(words[0] || '') !== 'raddr' || lower(words[2] || '') !== 'rport' || !exec(/^[0-9]{1,5}$/, words[3] || '')) return out;
    relatedAddress = words[1];
    relatedPort = +words[3];
    if (relatedPort > 65535) return out;
    i = 4;
  }
  if (protocol === 'tcp' && type !== 'relay') {
    tcpType = lower(words[i + 1] || '');
    if (lower(words[i] || '') !== 'tcptype' || !has(['active', 'passive', 'so'], tcpType)) return out;
  }
  out.foundation = m[1];
  out.component = component === 1 ? 'rtp' : component === 2 ? 'rtcp' : null;
  out.priority = priority;
  out.address = m[5];
  out.protocol = protocol;
  out.port = port;
  out.type = type;
  out.tcpType = tcpType;
  out.relatedAddress = relatedAddress;
  out.relatedPort = relatedPort;
  return out;
};
const candidateRules = {candidate: [string, ''], sdpMLineIndex: [orNull(u16), null], sdpMid: [orNull(string), null],
  usernameFragment: [orNull(string), null]};
const candidateInit = dictionary(candidateRules, 'RTCIceCandidateInit');
const fullInit = dictionary({candidate: candidateRules.candidate, sdpMLineIndex: candidateRules.sdpMLineIndex,
  sdpMid: candidateRules.sdpMid, usernameFragment: candidateRules.usernameFragment,
  relayProtocol: [orNull(choice(['udp', 'tcp', 'tls'], 'RTCIceServerTransportProtocol')), null], url: [orNull(usv), null]
}, 'RTCLocalIceCandidateInit');
const candidate = init => {
  const s = parseCandidate(init.candidate);
  s.brand = 'RTCIceCandidate';
  s.candidate = init.candidate;
  s.sdpMid = init.sdpMid ?? null;
  s.sdpMLineIndex = init.sdpMLineIndex ?? null;
  s.usernameFragment = init.usernameFragment ?? null;
  s.relayProtocol = init.relayProtocol ?? null;
  s.url = init.url ?? null;
  return s;
};
const NOWHERE = 'sdpMid and sdpMLineIndex are both null';
const RTCIceCandidate = face(simple('RTCIceCandidate', 0, list => {
  const init = fullInit(list[0]);
  if (init.sdpMid === null && init.sdpMLineIndex === null) throw new TypeError(NOWHERE);
  return candidate(init);
}), {fields: 'candidate sdpMid sdpMLineIndex foundation component priority address protocol port type tcpType ' +
  'relatedAddress relatedPort usernameFragment relayProtocol url',
method: {toJSON: [0, s => ({candidate: s.candidate, sdpMid: s.sdpMid, sdpMLineIndex: s.sdpMLineIndex,
  usernameFragment: s.usernameFragment})]}});
const RTCIceCandidatePair = face(simple('RTCIceCandidatePair', 0), {fields: 'local remote'});

// Certificates and configuration

const RTCCertificate = face(simple('RTCCertificate', 0), {fields: 'expires', method: {
  getFingerprints: [0, s => plains(s.fingerprints)]
}});
const MONTH = 2592000000, YEAR = 31536000000;
const algorithmInit = dictionary({name: [string, KEY]}, 'Algorithm');
const expiration = dictionary({expires: [enforce(9007199254740991, 'expires')]}, 'RTCCertificateExpiration');
const generateCertificate = list => {
  need(list, 1);
  const v = list[0], object = isObject(v), name = upper(object ? algorithmInit(v).name : string(v));
  const {expires = MONTH} = expiration(object ? v : undefined);
  const unsupported = () => failure('NotSupportedError', 'The algorithm is not supported');
  let algorithm = null;
  if (name === 'ECDSA') {
    if (!object || string(v.namedCurve) !== 'P-256') throw unsupported();
    algorithm = 'ECDSA';
  } else if (name === 'RSASSA-PKCS1-V1_5') {
    const {hash, modulusLength, publicExponent} = object ? v : {};
    const digest = upper(isObject(hash) ? string(hash.name) : string(hash)), bits = +modulusLength;
    if (digest !== 'SHA-256' || !(bits >= 1024 && bits <= 8192) || !isView(publicExponent)) throw unsupported();
    let exponent = 0;
    for (let i = 0; i < publicExponent.length; i++) exponent = exponent * 256 + publicExponent[i];
    if (exponent !== 65537 && exponent !== 3) throw unsupported();
    algorithm = 'RSA';
  } else {
    throw unsupported();
  }
  engine();
  const d = defer(), cert = number(), ends = now() + (expires > YEAR ? YEAR : expires);
  const made = r => d.resolve(new RTCCertificate(KEY, {__proto__: null, brand: 'RTCCertificate', cert, era, expires: r.expires, fingerprints: r.fingerprints}));
  const order = () => ({__proto__: null, cert, algorithm, expires: ends});
  ask(null, 'certificate', order(), made, e => {
    if (algorithm !== 'RSA') return d.reject(e);
    // The page cannot inspect the key algorithm. Fall back to the default certificate when the engine cannot
    // generate RSA keys.
    algorithm = 'ECDSA';
    ask(null, 'certificate', order(), made, d.reject);
  });
  return d.promise;
};

const STUN = /^stuns?:(?:\[[0-9a-f:.]+\]|[^\[\]:\/?#@\\\s]+)(?::([0-9]{1,5}))?$/i;
const TURN = /^turns?:(?:\[[0-9a-f:.]+\]|[^\[\]:\/?#@\\\s]+)(?::([0-9]{1,5}))?(?:\?transport=(udp|tcp))?$/i;
const serverInit = dictionary({credential: [string], urls: [v => {
  if (isObject(v) && v[iterator] !== undefined && v[iterator] !== null) return sequence(usv)(v);
  return [usv(v)];
}, KEY], username: [string]}, 'RTCIceServer');
const configurationInit = dictionary({
  bundlePolicy: [choice(['balanced', 'max-compat', 'max-bundle'], 'RTCBundlePolicy'), 'balanced'],
  certificates: [sequence(instance('RTCCertificate'))],
  iceCandidatePoolSize: [enforce(255, 'iceCandidatePoolSize'), 0],
  iceServers: [sequence(serverInit)],
  iceTransportPolicy: [choice(['relay', 'all'], 'RTCIceTransportPolicy'), 'all'],
  rtcpMuxPolicy: [choice(['require'], 'RTCRtcpMuxPolicy'), 'require']
}, 'RTCConfiguration');
const checkServers = servers => {
  for (let i = 0; i < servers.length; i++) {
    const {urls, username, credential} = servers[i];
    if (!urls.length) throw failure('SyntaxError', 'An ICE server has no URLs');
    for (let k = 0; k < urls.length; k++) {
      const turn = exec(/^turns?:/i, urls[k]), m = exec(turn ? TURN : STUN, urls[k]);
      if (!m || +m[1] > 65535) throw failure('SyntaxError', `'${urls[k]}' is not a valid STUN or TURN URL`);
      if (!turn) continue;
      if (username === undefined || !credential) throw failure('InvalidAccessError', 'A TURN server needs a username and a credential');
      if (encode(encoder, username).length > 509) throw failure('InvalidAccessError', 'The TURN username is too long');
    }
  }
};
const configuration = v => {
  const from = {__proto__: null};
  if (v !== undefined && v !== null) {
    if (!isObject(v)) throw new TypeError('The value is not of type RTCConfiguration');
    const {bundlePolicy, certificates, iceCandidatePoolSize, iceServers, iceTransportPolicy, rtcpMuxPolicy} = v;
    from.bundlePolicy = bundlePolicy;
    from.certificates = certificates;
    from.iceCandidatePoolSize = iceCandidatePoolSize;
    from.iceServers = iceServers;
    from.iceTransportPolicy = iceTransportPolicy;
    from.rtcpMuxPolicy = rtcpMuxPolicy;
  }
  const c = configurationInit(from);
  if (c.certificates === undefined) c.certificates = [];
  if (c.iceServers === undefined) c.iceServers = [];
  checkServers(c.iceServers);
  for (let i = 0; i < c.certificates.length; i++) {
    if (c.certificates[i].expires <= now()) throw failure('InvalidAccessError', 'A certificate has expired');
  }
  return c;
};
const forEngine = c => {
  const certs = [], out = {__proto__: null, bundlePolicy: c.bundlePolicy, iceCandidatePoolSize: c.iceCandidatePoolSize,
    iceServers: c.iceServers, iceTransportPolicy: c.iceTransportPolicy, rtcpMuxPolicy: c.rtcpMuxPolicy, certs};
  for (let i = 0; i < c.certificates.length; i++) push(certs, c.certificates[i].cert);
  return out;
};
const configured = c => {
  const servers = [];
  for (let i = 0; i < c.iceServers.length; i++) {
    const {credential, urls, username} = c.iceServers[i];
    push(servers, plain({__proto__: null, credential, urls: copy(urls, 0), username}));
  }
  return {bundlePolicy: c.bundlePolicy, certificates: selves(c.certificates), iceCandidatePoolSize: c.iceCandidatePoolSize,
    iceServers: servers, iceTransportPolicy: c.iceTransportPolicy, rtcpMuxPolicy: c.rtcpMuxPolicy};
};

// ICE and DTLS transports
// The engine requires BUNDLE, so each connection has at most one ICE transport and one DTLS transport.

const RTCIceTransport = face(target('RTCIceTransport', 0), {
  get: {role: s => s.role, component: s => 'rtp', state: s => s.state, gatheringState: s => s.gathering},
  on: 'statechange gatheringstatechange selectedcandidatepairchange',
  method: {
    getLocalCandidates: [0, s => selves(s.here)],
    getRemoteCandidates: [0, s => selves(s.there)],
    getSelectedCandidatePair: [0, s => s.pair && s.pair.self],
    getLocalParameters: [0, s => parameters(s.P.local)],
    getRemoteParameters: [0, s => parameters(s.P.remote)]
  }
});
const parameters = side => {
  const m = leading(side.pending) || leading(side.current);
  return m && m.pwd ? {usernameFragment: m.ufrag, password: m.pwd} : null;
};
const RTCDtlsTransport = face(target('RTCDtlsTransport', 0), {
  get: {iceTransport: s => s.P.ice.self, state: s => s.state},
  on: 'statechange error',
  method: {getRemoteCertificates: [0, s => {
    const out = [];
    for (let i = 0; i < s.certificates.length; i++) push(out, bufferSlice(s.certificates[i], 0));
    return out;
  }]}
});
const RTCSctpTransport = face(target('RTCSctpTransport', 0), {
  get: {transport: s => s.P.dtls.self},
  fields: 'state maxMessageSize maxChannels',
  on: 'statechange'
});
const transport = P => {
  if (P.dtls) return P.dtls;
  P.ice = {__proto__: null, brand: 'RTCIceTransport', P, role: 'unknown', state: 'new', gathering: 'new', here: [], there: [], pair: null, self: null, on: null};
  P.dtls = {__proto__: null, brand: 'RTCDtlsTransport', P, state: 'new', certificates: [], self: null, on: null};
  new RTCIceTransport(KEY, P.ice);
  new RTCDtlsTransport(KEY, P.dtls);
  return P.dtls;
};

// Statistics

const RTCStatsReport = face(simple('RTCStatsReport', 0), {
  get: {size: s => mapSize(s.map)},
  method: {
    entries: [0, s => mapEntries(s.map)],
    forEach: [1, (s, list) => {
      const f = list[0];
      if (typeof f !== 'function') throw new TypeError('The callback is not a function');
      mapEach(s.map, (value, key) => apply(f, list[1], [value, key, s.self]));
    }],
    get: [1, (s, list) => mapGet(s.map, string(list[0]))],
    has: [1, (s, list) => mapHas(s.map, string(list[0]))],
    keys: [0, s => mapKeys(s.map)],
    values: [0, s => mapValues(s.map)]
  }
});
define(RTCStatsReport.prototype, iterator, {__proto__: null, value: RTCStatsReport.prototype.entries, writable: true,
  enumerable: false, configurable: true});
const statsReport = list => {
  const map = new Map();
  for (let i = 0; i < list.length; i++) mapSet(map, list[i].id, list[i]);
  return new RTCStatsReport(KEY, {__proto__: null, brand: 'RTCStatsReport', map});
};
const statistics = (P, T, side) => {
  const d = defer();
  if (P.closed) {
    // Return the final statistics asynchronously, even after the connection closes.
    if (P.last) then(P.last, list => task(() => d.resolve(statsReport(narrow(list, T, side)))));
    else task(() => d.resolve(statsReport([])));
    return d.promise;
  }
  ask(P, 'stats', T ? {__proto__: null, t: T.t, side} : null, r => d.resolve(statsReport(media.merge(r.stats || []))), d.reject);
  return d.promise;
};
const narrow = (list, T, side) => {
  if (!T) return list;
  const out = [], kinds = side === 'send' ? ['outbound-rtp', 'remote-inbound-rtp', 'media-source'] : ['inbound-rtp', 'remote-outbound-rtp'];
  for (let i = 0; i < list.length; i++) if (has(kinds, list[i].type) && list[i].mid === T.mid) push(out, list[i]);
  return out;
};

// DTMF scheduling and playback

const RTCDTMFSender = face(target('RTCDTMFSender', 0), {
  get: {canInsertDTMF: s => canInsert(s.T), toneBuffer: s => s.tones},
  on: 'tonechange',
  method: {insertDTMF: [1, (s, list) => {
    const tones = upper(string(list[0]));
    let duration = list[1] === undefined ? 100 : u32(list[1]), gap = list[2] === undefined ? 70 : u32(list[2]);
    if (!canInsert(s.T)) throw failure('InvalidStateError', 'The sender cannot send DTMF now');
    if (!exec(/^[0-9A-D#*,]*$/, tones)) throw failure('InvalidCharacterError', 'The tones have an invalid character');
    duration = duration < 40 ? 40 : duration > 6000 ? 6000 : duration;
    gap = gap < 30 ? 30 : gap > 6000 ? 6000 : gap;
    s.tones = tones;
    s.duration = duration;
    s.gap = gap;
    if (!tones || s.playing) return;
    s.playing = true;
    task(() => playout(s));
  }]}
});
const canInsert = T => !T.stopping && !T.P.closed && T.sender.kind === 'audio' && sends(T.current) && !!T.sender.track;
const playout = s => {
  s.playing = false;
  if (!canInsert(s.T)) return;
  const tone = s.tones ? s.tones[0] : '';
  if (tone) {
    s.tones = cut(s.tones, 1);
    s.playing = true;
    if (tone !== ',') say({__proto__: null, pc: s.T.P.id, op: 'dtmf', t: s.T.t, tones: tone, duration: s.duration, gap: s.gap});
    wait(() => playout(s), tone === ',' ? 2000 : s.duration + s.gap);
  }
  fire(s, new RTCDTMFToneChangeEvent(KEY, {tone}, 'tonechange'));
};

// Senders, receivers and transceivers

const codecRules = {channels: [u16], clockRate: [u32, KEY], mimeType: [string, KEY], sdpFmtpLine: [string]};
const codecInit = dictionary(codecRules, 'RTCRtpCodec');
const PRIORITIES = choice(['very-low', 'low', 'medium', 'high'], 'RTCPriorityType');
const encodingInit = dictionary({active: [boolean, true], codec: [codecInit], maxBitrate: [u32], maxFramerate: [double],
  networkPriority: [PRIORITIES], priority: [PRIORITIES, 'low'], rid: [string], scalabilityMode: [string],
  scaleResolutionDownBy: [double]}, 'RTCRtpEncodingParameters');
const encodingsInit = sequence(encodingInit);
const sameCodec = (a, b) => lower(a.mimeType) === lower(b.mimeType) && a.clockRate === b.clockRate &&
  (a.channels ?? 1) === (b.channels ?? 1) && (a.sdpFmtpLine ?? '') === (b.sdpFmtpLine ?? '');
const offered = (kind, codec) => {
  const list = media[kind];
  for (let i = 0; i < list.length; i++) if (sameCodec(list[i], codec)) return list[i];
  return null;
};
const capabilities = sending => list => {
  const kind = string(list[0]);
  if (kind !== 'audio' && kind !== 'video') return null;
  const headerExtensions = [], uris = media.extensions[kind];
  for (let i = 0; i < uris.length; i++) push(headerExtensions, {uri: uris[i]});
  const codecs = [];
  for (let i = 0; i < media[kind].length; i++) {
    const {receiveOnly, ...codec} = media[kind][i];
    if (!sending || !receiveOnly) push(codecs, plain(codec));
  }
  return {codecs, headerExtensions};
};
const MODES = /^L1T[1-3]$/;
const checkEncodings = (list, kind) => {
  let scaled = false;
  for (let i = 0; i < list.length; i++) {
    const e = list[i];
    const codec = e.codec && offered(kind, e.codec);
    if (e.codec && (!codec || codec.receiveOnly)) throw failure('OperationError', 'The codec of an encoding is not supported');
    if (kind === 'audio') {
      delete e.scaleResolutionDownBy;
      delete e.maxFramerate;
      delete e.scalabilityMode;
      continue;
    }
    if (e.scaleResolutionDownBy !== undefined) {
      scaled = true;
      if (e.scaleResolutionDownBy < 1) throw new RangeError('scaleResolutionDownBy must be at least 1');
    }
    if (e.maxFramerate !== undefined && e.maxFramerate < 0) throw new RangeError('maxFramerate must not be negative');
    if (e.scalabilityMode !== undefined && !exec(MODES, e.scalabilityMode)) {
      throw failure('OperationError', 'The scalabilityMode is not supported');
    }
  }
  return scaled;
};
const scale = (list, kind, scaled) => {
  if (kind === 'audio') return;
  for (let i = 0; i < list.length; i++) {
    if (list[i].scaleResolutionDownBy === undefined) list[i].scaleResolutionDownBy = scaled ? 1 : 1 << list.length - i - 1;
  }
};
const firstEncodings = (list, kind) => {
  const rids = [];
  for (let i = 0; i < list.length; i++) {
    const {rid} = list[i];
    if (rid === undefined ? list.length > 1 : !exec(/^[A-Za-z0-9]{1,16}$/, rid) || has(rids, rid)) throw new TypeError('Invalid RID');
    push(rids, rid);
  }
  const scaled = checkEncodings(list, kind), most = kind === 'audio' ? 1 : 3;
  if (list.length > most) list.length = most;
  if (!list.length) push(list, encodingInit(undefined));
  if (list.length === 1) delete list[0].rid;
  for (let i = 0; i < list.length; i++) if (list[i].networkPriority === undefined) list[i].networkPriority = list[i].priority;
  scale(list, kind, scaled);
  return list;
};
const encodingOut = e => plain({__proto__: null, active: e.active, codec: e.codec && plain(e.codec), maxBitrate: e.maxBitrate,
  maxFramerate: e.maxFramerate, networkPriority: e.networkPriority, priority: e.priority, rid: e.rid,
  scalabilityMode: e.scalabilityMode, scaleResolutionDownBy: e.scaleResolutionDownBy});
const encodingsOut = list => {
  const out = [];
  for (let i = 0; i < list.length; i++) push(out, encodingOut(list[i]));
  return out;
};
// List negotiated codecs in SDP order. For a remote description, keep only codecs supported locally.
const codecsOf = (m, kind, all) => {
  const out = [], kept = [];
  for (let round = 0; m && round < 2; round++) {
    for (let i = 0; !round && i < m.payloads.length; i++) {
      const c = mapGet(m.codecs, m.payloads[i]);
      if (!c) continue;
      let ours = all;
      for (let k = 0; !ours && k < media[kind].length; k++) ours = !media[kind][k].receiveOnly && lower(media[kind][k].mimeType) === lower(c.mimeType);
      if (ours) push(kept, c);
    }
    for (let i = 0; round && i < kept.length; i++) {
      const apt = exec(/\/rtx$/i, kept[i].mimeType) && exec(/(?:^|;) *apt=([0-9]+)/, kept[i].sdpFmtpLine || '');
      let whole = !apt;
      for (let k = 0; !whole && k < kept.length; k++) whole = kept[k].payloadType === +apt[1];
      if (whole) {
        const {channels, clockRate, mimeType, payloadType, sdpFmtpLine} = kept[i];
        push(out, plain({__proto__: null, channels, clockRate, mimeType, payloadType, sdpFmtpLine}));
      }
    }
  }
  return out;
};
const extensionsOf = (a, b) => {
  const out = [];
  for (let i = 0; a && b && i < a.extensions.length; i++) {
    for (let k = 0; k < b.extensions.length; k++) {
      if (a.extensions[i].uri === b.extensions[k].uri) push(out, plain(a.extensions[i]));
    }
  }
  return out;
};
const agreed = T => {
  const {P} = T, done = P.local.current && P.remote.current;
  return {here: done && sectionOf(P.local.current, T.mid), there: done && sectionOf(P.remote.current, T.mid)};
};

let transactions = 0;
const describeSender = S => {
  const {here, there} = agreed(S.T), {local} = S.T.P, own = sectionOf(local.pending || local.current, S.T.mid);
  return {
    codecs: codecsOf(there, S.kind, false),
    encodings: encodingsOut(S.encodings),
    headerExtensions: extensionsOf(here, there),
    rtcp: plain({__proto__: null, cname: own && own.cname || '', reducedSize: !!(there && there.reduced)}),
    transactionId: ''
  };
};
const sendParameters = S => {
  if (S.given) return S.given;
  const given = S.given = describeSender(S);
  S.transaction = given.transactionId = `${now()}-${++transactions}`;
  task(() => {
    if (S.given === given) S.given = null;
  });
  return given;
};
const settersInit = dictionary({codecs: [v => v], encodings: [encodingsInit, KEY], headerExtensions: [v => v], rtcp: [v => v],
  transactionId: [string, KEY]}, 'RTCRtpSendParameters');
const codecParameters = sequence(dictionary({channels: codecRules.channels, clockRate: codecRules.clockRate,
  mimeType: codecRules.mimeType, payloadType: [v => u32(v) % 256, KEY], sdpFmtpLine: codecRules.sdpFmtpLine}, 'RTCRtpCodecParameters'));
const extensionParameters = sequence(dictionary({encrypted: [boolean, false], id: [u16, KEY], uri: [string, KEY]},
  'RTCRtpHeaderExtensionParameters'));
const rtcpParameters = dictionary({cname: [string], reducedSize: [boolean]}, 'RTCRtcpParameters');
const setParameters = (S, list) => {
  const p = settersInit(list[0]), {T} = S;
  const changed = () => failure('InvalidModificationError', 'A read-only parameter was changed');
  if (T.stopping || T.P.closed) throw failure('InvalidStateError', 'The transceiver is stopped');
  if (!S.given) throw failure('InvalidStateError', 'getParameters() was not called in this task');
  if (p.codecs === undefined || p.headerExtensions === undefined || p.rtcp === undefined) throw changed();
  const real = describeSender(S); // Read fresh parameters because the page may have modified its copy.
  if (p.transactionId !== S.transaction || p.encodings.length !== S.encodings.length ||
    text(codecParameters(p.codecs)) !== text(codecParameters(real.codecs)) ||
    text(extensionParameters(p.headerExtensions)) !== text(extensionParameters(real.headerExtensions)) ||
    text(rtcpParameters(p.rtcp)) !== text(rtcpParameters(real.rtcp))) throw changed();
  for (let i = 0; i < p.encodings.length; i++) if (p.encodings[i].rid !== S.encodings[i].rid) throw changed();
  const scaled = checkEncodings(p.encodings, S.kind), d = defer(), next = p.encodings;
  for (let i = 0; i < next.length; i++) if (next[i].networkPriority === undefined) next[i].networkPriority = next[i].priority;
  scale(next, S.kind, scaled || next.length === 1);
  tell(T.P, 'encodings', {__proto__: null, t: T.t, encodings: next});
  task(() => {
    if (T.P.closed) return;
    S.encodings = next;
    media.change(T);
    S.given = null;
    d.resolve(undefined);
  });
  return d.promise;
};
const RTCRtpSender = face(simple('RTCRtpSender', 0), {
  get: {track: s => s.track, transport: s => s.dtls && s.dtls.self, rtcpTransport: s => null, dtmf: s => {
    if (s.kind !== 'audio') return null;
    if (!s.dtmf) new RTCDTMFSender(KEY, s.dtmf = {__proto__: null, brand: 'RTCDTMFSender', T: s.T, tones: '', duration: 100, gap: 70, playing: false});
    return s.dtmf.self;
  }},
  method: {
    getParameters: [0, s => sendParameters(s)],
    setStreams: [0, (s, list) => {
      const {T} = s, streams = [];
      for (let i = 0; i < list.length; i++) {
        aStream(list[i]);
        if (!has(streams, list[i])) push(streams, list[i]);
      }
      if (T.P.closed) throw closed();
      s.streams = streams;
      tell(T.P, 'track', {__proto__: null, t: T.t, track: s.track && trackId(s.track), streams: streamIds(streams)});
      renegotiate(T.P);
    }]
  },
  promise: {
    getStats: [0, s => statistics(s.T.P, s.T, 'send')],
    replaceTrack: [1, (s, list) => {
      const {T} = s, track = list[0] === null || list[0] === undefined ? null : aTrack(list[0]);
      if (track && trackKind(track) !== s.kind) throw new TypeError('The track is of another kind');
      return chain(T.P, (resolve, reject) => {
        if (T.stopping) return reject(failure('InvalidStateError', 'The transceiver is stopped'));
        tell(T.P, 'track', {__proto__: null, t: T.t, track: track && trackId(track), streams: streamIds(s.streams)});
        task(() => {
          if (T.P.closed) return;
          s.track = track;
          flow(T);
          media.change(T);
          resolve(undefined);
        });
      });
    }],
    setParameters: [1, setParameters]
  },
  still: {getCapabilities: [1, capabilities(true)]}
});
const hint = (name, limit, scale) => (s, v) => {
  const value = v === null || v === undefined ? null : double(v);
  if (value !== null && (value < 0 || value > limit)) throw new RangeError(name + ' is out of range');
  s.target = value === null ? null : value * scale;
  media.hint(s.T);
};
const RTCRtpReceiver = face(simple('RTCRtpReceiver', 0), {
  get: {track: s => receiverTrack(s), transport: s => s.dtls && s.dtls.self, rtcpTransport: s => null,
    playoutDelayHint: s => s.target === null ? null : s.target / 1000, jitterBufferTarget: s => s.target},
  set: {playoutDelayHint: hint('playoutDelayHint', 10, 1000), jitterBufferTarget: hint('jitterBufferTarget', 4000, 1)},
  method: {
    getContributingSources: [0, s => []],
    getParameters: [0, s => {
      const {here, there} = agreed(s.T);
      return {codecs: codecsOf(here, s.kind, true), headerExtensions: extensionsOf(here, there),
        rtcp: plain({__proto__: null, reducedSize: !!(there && there.reduced)})};
    }],
    getSynchronizationSources: [0, s => media.sources(s.T)]
  },
  promise: {getStats: [0, s => statistics(s.T.P, s.T, 'receive')]},
  still: {getCapabilities: [1, capabilities(false)]}
});
const DIRECTION = choice(['sendrecv', 'sendonly', 'recvonly', 'inactive', 'stopped'], 'RTCRtpTransceiverDirection');
const turnTo = (T, direction) => {
  if (T.direction === direction) return;
  T.direction = direction;
  T.only = false;
  tell(T.P, 'direction', {__proto__: null, t: T.t, direction});
  T.turned = sent;
};
const RTCRtpTransceiver = face(simple('RTCRtpTransceiver', 0), {
  get: {
    mid: s => s.mid, sender: s => s.sender.self, receiver: s => s.receiver.self, stopped: s => s.stopped,
    direction: s => s.stopping ? 'stopped' : s.direction, currentDirection: s => s.stopped ? 'stopped' : s.current
  },
  set: {direction(s, v) {
    v = string(v);
    if (v !== 'stopped' && !has(DIRECTIONS, v)) return;
    if (s.P.closed) throw closed();
    if (s.stopping) throw failure('InvalidStateError', 'The transceiver is stopped');
    if (v === s.direction) return;
    if (v === 'stopped') throw new TypeError("The direction cannot be set to 'stopped'");
    turnTo(s, v);
    renegotiate(s.P);
  }},
  method: {
    stop: [0, s => {
      if (s.P.closed) throw closed();
      if (s.stopping) return;
      tell(s.P, 'stop', {__proto__: null, t: s.t});
      s.stopping = true;
      flow(s);
      endTrack(s.receiver, true);
      renegotiate(s.P);
    }],
    setCodecPreferences: [1, (s, list) => {
      const {kind} = s.sender, wanted = sequence(codecInit)(list[0]), codecs = [];
      let real = !wanted.length;
      for (let i = 0; i < wanted.length; i++) {
        const c = offered(kind, wanted[i]);
        if (!c) throw failure('InvalidModificationError', 'A codec is not among the capabilities');
        if (!exec(/\/(?:rtx|red|ulpfec|flexfec-03|telephone-event|CN)$/i, c.mimeType)) real = true;
        if (!has(codecs, c)) push(codecs, c);
      }
      if (!real) throw failure('InvalidModificationError', 'There is no media codec in the list');
      tell(s.P, 'preferCodecs', {__proto__: null, t: s.t, codecs});
    }]
  }
});
const transceiver = (P, t, kind, direction, track, streams, encodings) => {
  const T = {__proto__: null, brand: 'RTCRtpTransceiver', self: null, P, t, mid: null, direction, current: null, stopping: false,
    only: false, stopped: false, sender: null, receiver: null, sentBefore: false, turned: 0, since: 0};
  const S = T.sender = {__proto__: null, brand: 'RTCRtpSender', self: null, T, kind, track, streams, encodings, given: null, transaction: '', dtls: null,
    dtmf: null, codec: null, live: false};
  const R = T.receiver = {__proto__: null, brand: 'RTCRtpReceiver', self: null, T, kind, track: null, trackId: null, streams: [],
    receiving: false, muted: true, ended: false, target: null, dtls: null, live: false};
  new RTCRtpTransceiver(KEY, T);
  new RTCRtpSender(KEY, S);
  new RTCRtpReceiver(KEY, R);
  mapSet(P.byNumber, t, T);
  return T;
};

// Data channels

const channelInit = dictionary({id: [enforce(65535, 'id')], maxPacketLifeTime: [enforce(65535, 'maxPacketLifeTime')],
  maxRetransmits: [enforce(65535, 'maxRetransmits')], negotiated: [boolean, false], ordered: [boolean, true], priority: [PRIORITIES, 'low'],
  protocol: [usv, '']}, 'RTCDataChannelInit');
const length = s => encode(encoder, s).length;
const RTCDataChannel = face(target('RTCDataChannel', 0), {
  fields: 'label ordered maxPacketLifeTime maxRetransmits protocol negotiated id priority',
  get: {readyState: s => s.state, bufferedAmount: s => s.buffered, bufferedAmountLowThreshold: s => s.low, binaryType: s => s.binary,
    reliable: s => s.maxPacketLifeTime === null && s.maxRetransmits === null},
  set: {
    bufferedAmountLowThreshold(s, v) {
      s.low = enforce(4294967295, 'bufferedAmountLowThreshold')(v);
    },
    binaryType(s, v) {
      v = string(v);
      if (v === 'blob' || v === 'arraybuffer') s.binary = v;
    }
  },
  on: 'open bufferedamountlow error closing close message',
  method: {
    close: [0, s => {
      if (s.state === 'closing' || s.state === 'closed') return;
      s.state = 'closing';
      if (!s.waiting.length) finish(s);
    }],
    send: [1, (s, list) => transfer(s, list[0])]
  }
});
const finish = C => {
  tell(C.P, 'closeChannel', {__proto__: null, c: C.c});
};
const attempt = (f, v) => {
  try {
    return f(v);
  } catch (e) {
    return null;
  }
};
// Return the bytes of an ArrayBuffer or view, or null for other inputs.
const bytesOf = v => {
  if (!isView(v)) {
    const n = attempt(bufferSize, v);
    return n === null ? null : n ? new Bytes(v) : new Bytes(0);
  }
  const typed = attempt(arrayBuffer, v), buffer = typed || viewBuffer(v);
  bufferSize(buffer); // Throws for SharedArrayBuffer.
  return new Bytes(buffer, typed ? arrayOffset(v) : viewOffset(v), typed ? arraySize(v) : viewSize(v));
};
const transfer = (C, v) => {
  const object = typeof v === 'object' && v !== null;
  let body = object ? bytesOf(v) : null, size = object && !body ? attempt(blobSize, v) : null, kind = 2;
  if (!body && size === null) {
    kind = 1;
    body = encode(encoder, string(v));
  }
  if (C.state !== 'open') throw failure('InvalidStateError', "RTCDataChannel.readyState is not 'open'");
  if (body) size = body.length;
  const {sctp} = C.P, most = sctp && sctp.maxMessageSize !== null ? sctp.maxMessageSize : 65536;
  if (size > most || size > MAX_MESSAGE) throw new TypeError(`The message is larger than ${most < MAX_MESSAGE ? most : MAX_MESSAGE} bytes`);
  const full = () => failure('OperationError', 'RTCDataChannel send queue is full');
  if (C.buffered + size > MAX_BUFFERED || C.sizes.length - C.gone >= MAX_QUEUED) throw full();
  const straight = body && !C.waiting.length;
  if (straight && !C.P.lost && !transmit(kind, C.c, body)) throw full();
  C.buffered += size;
  push(C.sizes, size);
  if (straight) return;
  const entry = {__proto__: null, kind, body: body && kind === 2 ? copyBytes(body) : body};
  push(C.waiting, entry);
  if (!body) {
    then(blobBuffer(v), buffer => {
      entry.body = new Bytes(buffer);
      drain(C);
    }, () => broken(C, 'The Blob could not be read'));
  }
};
const broken = (C, message) => {
  C.waiting = [];
  if (C.state === 'open') C.state = 'closing';
  C.error = {__proto__: null, detail: 'data-channel-failure', message};
  finish(C);
};
const copyBytes = b => {
  const out = new Bytes(b.length);
  put(out, b);
  return out;
};
const drain = C => {
  const {waiting} = C;
  while (waiting.length && waiting[0].body) {
    if (C.state !== 'closed' && !C.P.lost && !transmit(waiting[0].kind, C.c, waiting[0].body)) return broken(C, 'The send queue is full');
    splice(waiting, 0, 1);
  }
  if (!waiting.length && C.state === 'closing') finish(C);
};
const deliver = (C, isText, body) => {
  const data = isText ? decode(decoder, body) :
    C.binary === 'blob' ? new Blob([body]) : bufferSlice(arrayBuffer(body), arrayOffset(body), arrayOffset(body) + body.length);
  fire(C, new MessageEvent('message', {__proto__: null, data}));
};
const dataChannel = (P, c, init, id, state) => {
  const C = {__proto__: null, brand: 'RTCDataChannel', self: null, on: null, P, c, label: init.label, ordered: init.ordered !== false,
    maxPacketLifeTime: init.maxPacketLifeTime ?? null, maxRetransmits: init.maxRetransmits ?? null, protocol: init.protocol || '',
    negotiated: !!init.negotiated, id, priority: init.priority || 'low', state, buffered: 0, low: 0, binary: 'arraybuffer', waiting: [],
    sizes: [], gone: 0, error: null}; // Pending SCTP message sizes start at index gone.
  new RTCDataChannel(KEY, C);
  if (P.strong) mapSet(channels, c, C);
  push(P.channels, C);
  return C;
};
const ended = (C, error) => {
  if (C.state === 'closed') return;
  mapDelete(channels, C.c);
  drop(C.P.channels, C);
  const e = error || C.error;
  if (e && C.state === 'open') { // cut off by the other side: Chromium tells of the closing too
    C.state = 'closing';
    step(() => notify(C, 'closing'));
    step(() => {
      C.state = 'closed';
    });
  } else {
    C.state = 'closed';
  }
  if (e) step(() => fire(C, new RTCErrorEvent(KEY, {error: rtcError(e.detail || 'data-channel-failure',
    e.message || '', e.sctpCauseCode)}, 'error')));
  step(() => notify(C, 'close'));
};

// The DTLS client uses even stream IDs and the server uses odd IDs (RFC 8832). Assign IDs as soon as the role is
// known so the page can read them, then notify the engine.
const client = P => {
  if (P.client !== null) return P.client;
  const {local, remote} = P, answer = has(['answer', 'pranswer'], (local.pending || local.current || {}).type);
  const m = leading(answer ? local.pending || local.current : remote.pending || remote.current);
  const type = answer || has(['answer', 'pranswer'], (remote.pending || remote.current || {}).type);
  if (!type || !m || m.setup !== 'active' && m.setup !== 'passive') return null;
  return P.client = answer === (m.setup === 'active');
};
const freeId = P => {
  const used = new Map(), {channels: list} = P;
  for (let i = 0; i < list.length; i++) if (list[i].id !== null) mapSet(used, list[i].id, true);
  for (let id = P.client ? 0 : 1; id < 65535; id += 2) if (!mapHas(used, id)) return id;
  return null;
};
const giveIds = (P, ids) => {
  if (client(P) === null) return;
  const list = copy(P.channels, 0);
  for (let i = 0; i < list.length; i++) {
    const C = list[i];
    if (C.id !== null) continue;
    C.id = ids && ids[C.c] !== undefined ? ids[C.c] : freeId(P);
    if (C.id === null) ended(C, {__proto__: null, detail: 'data-channel-failure', message: 'There is no stream left'});
  }
};
const createDataChannel = (P, list) => {
  const label = usv(list[0]), init = channelInit(list[1]);
  if (P.closed) throw closed();
  if (length(label) > 65535 || length(init.protocol) > 65535) throw new TypeError('The label or the protocol is too long');
  if (init.maxPacketLifeTime !== undefined && init.maxRetransmits !== undefined) {
    throw new TypeError('maxPacketLifeTime and maxRetransmits cannot be together');
  }
  let id = null;
  if (init.negotiated) {
    if (init.id === undefined) throw new TypeError('A negotiated channel needs an id');
    if (init.id === 65535) throw new TypeError('The id is out of range');
    ({id} = init);
    for (let i = 0; i < P.channels.length; i++) {
      if (P.channels[i].id === id) throw failure('OperationError', 'The id is in use');
    }
  } else if (P.sctp && client(P) !== null) {
    id = freeId(P);
    if (id === null) throw failure('OperationError', 'There is no stream left');
  }
  init.label = label;
  const c = number(), C = dataChannel(P, c, init, id, 'connecting');
  tell(P, 'createChannel', {__proto__: null, c, label, ordered: C.ordered, maxPacketLifeTime: C.maxPacketLifeTime,
    maxRetransmits: C.maxRetransmits, protocol: C.protocol, negotiated: C.negotiated, id});
  if (!P.hasData) {
    P.hasData = true;
    renegotiate(P);
  }
  return C.self;
};

// Peer connection lifecycle

// Run operations in order. Once the connection closes, leave pending promises unsettled.
const chain = (P, run) => {
  if (P.closed) return refuse(closed());
  const d = defer();
  let over = false, inside = true;
  const settle = f => v => {
    if (over) return;
    over = true;
    const go = () => {
      if (P.closed) return;
      f(v);
      splice(P.chain, 0, 1);
      if (P.chain.length) P.chain[0]();
      else if (P.again) {
        P.again = false;
        renegotiate(P);
      }
    };
    if (inside) soon(go);
    else go();
  };
  push(P.chain, () => {
    const reject = settle(d.reject);
    inside = true;
    try {
      run(settle(d.resolve), reject);
    } catch (e) {
      reject(e);
    }
    inside = false;
  });
  if (P.chain.length === 1) P.chain[0]();
  return d.promise;
};

const needed = P => {
  if (P.replace.length) return true;
  const local = P.local.current, parts = local ? sections(local) : [];
  if (P.hasData) {
    let found = false;
    for (let i = 0; i < parts.length; i++) if (parts[i].kind === 'application' && parts[i].port) found = true;
    if (!found) return true;
  }
  for (let i = 0; i < P.transceivers.length; i++) {
    const T = P.transceivers[i];
    if (T.stopped) continue;
    const m = sectionOf(local, T.mid);
    if (T.stopping || !m) return true;
    // If no common codec can be encoded locally, the section can only receive. Retrying negotiation would yield the
    // same result.
    const direction = direct(sends(T.direction) && !T.only, receives(T.direction));
    if (sends(direction)) {
      const ids = streamIds(T.sender.streams);
      if (!m.msid || ids.length !== m.streams.length) return true;
      for (let k = 0; k < ids.length; k++) if (!has(m.streams, ids[k])) return true;
    }
    const there = sectionOf(P.remote.current, T.mid), offered = there ? reverse(there.direction) : null;
    if (local.originalType === 'offer') {
      if (m.direction !== direction && offered !== direction) return true;
    } else {
      const most = offered || 'sendrecv';
      const answer = direct(sends(direction) && sends(most), receives(direction) && receives(most));
      if (m.direction !== answer) return true;
    }
  }
  return false;
};
const renegotiate = P => {
  if (P.chain.length) {
    P.again = true;
    return;
  }
  // Continue in the current task when possible to prevent page timers from running between steps.
  (steps ? step : task)(() => {
    if (P.closed) return;
    if (P.chain.length) {
      P.again = true;
      return;
    }
    if (P.signaling !== 'stable') return;
    if (!needed(P)) {
      P.needs = false;
    } else if (!P.needs) {
      P.needs = true;
      notify(P, 'negotiationneeded');
    }
  });
};

const adopt = (side, news) => {
  const make = (d, others) => {
    if (!d) return null;
    for (let i = 0; i < others.length; i++) if (others[i] && others[i].originalType === d.type && others[i].text === d.sdp) return others[i];
    const s = description(d.type, d.sdp);
    s.originalType = d.type;
    new RTCSessionDescription(KEY, s);
    return s;
  };
  const old = [side.pending, side.current];
  side.current = make(news.current, old);
  side.pending = make(news.pending, old);
};
const localText = (P, news) => {
  if (news === undefined || news === null) return;
  if (typeof news === 'object') return adopt(P.local, news);
  const {local} = P, which = local.pending ? 'pending' : 'current';
  if (!local[which]) return;
  const {originalType} = local[which], pair = {__proto__: null, current: null, pending: null};
  adopt(pair, {__proto__: null, current: {type: originalType, sdp: news}, pending: null});
  if (local[which].text !== news) local[which] = pair.current;
};
const stopped = (T, say) => {
  if (T.stopped) return;
  T.stopping = T.stopped = true;
  T.current = null;
  endTrack(T.receiver, say);
  flow(T);
};
const remoteStream = (P, id) => {
  let stream = mapGet(P.streams, id);
  if (!stream) {
    stream = new Media();
    weakSet(renamed, stream, id);
    constant(stream, 'id', () => id);
    mapSet(P.streams, id, stream);
  }
  return stream;
};
const remoteStreams = P => {
  const out = [];
  mapEach(P.streams, stream => {
    if (streamTracks(stream).length) push(out, stream);
  });
  return out;
};
// Apply the engine state before dispatching change events. Run each event in a separate step, then call done.
const update = (P, news, since, done) => {
  if (P.closed) return;
  try {
    settle(P, news, since, done);
  } catch (e) { // Finish the operation even if a page modification, such as replacing a canvas method, causes an exception.
    report(e);
    step(done);
  }
};
const settle = (P, news, since, done) => {
  const was = P.signaling, before = remoteStreams(P), list = [], muted = [], dropped = [], added = [], tracks = [];
  const {current} = P.remote;
  P.signaling = news.signaling;
  adopt(P.local, news.local);
  adopt(P.remote, news.remote);
  P.canTrickle = news.canTrickle ?? null;
  const associate = (R, ids, on) => {
    const next = [];
    for (let i = 0; on && i < ids.length; i++) if (!has(next, ids[i])) push(next, ids[i]);
    for (let i = 0; i < R.streams.length; i++) if (!has(next, R.streams[i])) push(dropped, [remoteStream(P, R.streams[i]), R]);
    const were = added.length;
    for (let i = 0; i < next.length; i++) if (!has(R.streams, next[i])) push(added, [remoteStream(P, next[i]), R]);
    R.streams = next;
    if (on && (!R.receiving || added.length > were)) push(tracks, R);
    if (!on && R.receiving) push(muted, R);
    R.receiving = on;
  };
  const seen = new Map();
  for (let i = 0; i < news.transceivers.length; i++) {
    const x = news.transceivers[i];
    let T = mapGet(P.byNumber, x.t);
    if (!T) {
      T = transceiver(P, x.t, x.kind, x.direction, null, [], firstEncodings([], x.kind));
      T.remote = true;
    }
    mapSet(seen, x.t, true);
    push(list, T);
    const {sender: S, receiver: R} = T;
    T.mid = x.mid ?? null;
    if (!T.stopping && T.turned <= since) {
      T.direction = x.direction;
      T.only = !!x.only;
    }
    if (!R.track && x.track) R.trackId = x.track;
    const ids = x.streams || [], from = sectionOf(P.remote.pending || P.remote.current, T.mid);
    if (from && !from.msid && !ids.length) push(ids, 'default'); // Use the default stream ID when the peer omits stream identifiers.
    if (from && !from.port && P.signaling === 'have-remote-offer' && !x.stopped) {
      x.stopped = true; // Stopping a transceiver persists across offer rollback.
      tell(P, 'stop', {__proto__: null, t: T.t});
    }
    S.dtls = R.dtls = T.mid !== null && !x.stopped ? transport(P) : null;
    associate(R, ids, !!x.receiving && !x.stopped);
    if (x.stopped) {
      stopped(T, true);
    } else {
      T.current = x.current ?? null;
      if (sends(T.current)) T.sentBefore = true;
      flow(T);
    }
    const there = S.encodings.length > 1 && P.signaling === 'stable' && sectionOf(P.remote.current, T.mid);
    if (there && !there.simulcast) {
      S.encodings.length = 1;
      delete S.encodings[0].rid;
      media.change(T);
    }
  }
  for (let i = 0; i < P.transceivers.length; i++) {
    const T = P.transceivers[i];
    if (mapHas(seen, T.t)) continue;
    if (T.since > since) {
      push(list, T); // made after the engine took this picture
      continue;
    }
    associate(T.receiver, [], false);
    stopped(T, true);
    T.mid = null;
    mapDelete(P.byNumber, T.t);
  }
  P.transceivers = list;
  if (P.signaling === 'stable' && P.remote.current !== current) { // an answer, not a rollback
    P.transceivers = [];
    for (let i = 0; i < list.length; i++) {
      if (list[i].stopped) {
        mapDelete(P.byNumber, list[i].t);
        list[i].mid = null;
      } else push(P.transceivers, list[i]);
    }
  }
  if (!news.sctp && P.local.pending) {
    const parts = sections(P.local.pending);
    for (let i = 0; i < parts.length; i++) {
      if (parts[i].kind === 'application' && parts[i].port) news.sctp = {__proto__: null, state: 'connecting', maxMessageSize: null};
    }
  }
  if (news.sctp && !P.sctp) {
    transport(P);
    P.sctp = {__proto__: null, brand: 'RTCSctpTransport', self: null, on: null, P, state: 'connecting', maxMessageSize: null, maxChannels: null};
    new RTCSctpTransport(KEY, P.sctp);
  } else if (!news.sctp) {
    P.sctp = null;
  }
  if (news.sctp) {
    P.sctp.maxMessageSize = news.sctp.maxMessageSize || Infinity;
    if (typeof news.sctp.client === 'boolean') P.client = news.sctp.client;
    giveIds(P, news.sctp.ids);
  }
  const m = leading(P.local.current), n = leading(P.local.pending);
  if (P.signaling === 'stable') {
    if (!m || !has(P.replace, `${m.ufrag} ${m.pwd}`)) P.replace = [];
    if (was !== 'stable') {
      P.needs = false;
      renegotiate(P);
    }
  }
  // Rejecting every section removes the transport. Restart gathering when a transport becomes available again.
  if (P.signaling === 'stable' && was !== 'stable' && !m && P.gathering !== 'new') step(() => gathering(P, 'new'));
  P.credentials = [];
  if (m) push(P.credentials, `${m.ufrag} ${m.pwd}`);
  if (n) push(P.credentials, `${n.ufrag} ${n.pwd}`);

  const each = (items, f) => {
    for (let i = 0; i < items.length; i++) {
      step(() => {
        if (!P.closed) f(items[i]);
      });
    }
  };
  if (P.signaling !== was) each([P], () => notify(P, 'signalingstatechange'));
  each(muted, R => setMuted(R, true));
  const change = (type, act) => pair => {
    const track = receiverTrack(pair[1]);
    act(pair[0], track);
    dispatch(pair[0], new TrackEvent(type, {__proto__: null, track}));
  };
  // Update every stream before dispatching the first event.
  for (let i = 0; i < dropped.length; i++) streamDrop(dropped[i][0], receiverTrack(dropped[i][1]));
  for (let i = 0; i < added.length; i++) streamAdd(added[i][0], receiverTrack(added[i][1]));
  each(dropped, change('removetrack', () => {}));
  each(added, change('addtrack', () => {}));
  const present = remoteStreams(P), legacy = (type, one, other) => {
    for (let i = 0; i < one.length; i++) {
      if (has(other, one[i])) continue;
      each([one[i]], stream => {
        const e = new Event(type);
        constant(e, 'stream', () => stream);
        fire(P, e);
      });
    }
  };
  legacy('removestream', before, present);
  legacy('addstream', present, before);
  each(tracks, R => {
    const streams = [];
    for (let i = 0; i < R.streams.length; i++) push(streams, remoteStream(P, R.streams[i]));
    fire(P, new RTCTrackEvent(KEY, {receiver: R.self, track: receiverTrack(R), streams: freeze(streams),
      transceiver: R.T.self}, 'track'));
  });
  step(done);
};
// An operation whose answer carries the state.
const operate = (P, op, fields, resolve, reject) => {
  ask(P, op, fields, r => {
    if (r.state) update(P, r.state, since, () => resolve(r));
    else resolve(r);
  }, (e, state) => {
    if (state) update(P, state, since, () => reject(e));
    else reject(e);
  });
  const since = sent;
};
// Until a description is set, no remote events can arrive. Unreferenced connections and their channels can be
// collected together.
const strong = P => {
  if (P.strong) return;
  P.strong = true;
  mapSet(connections, P.id, P);
  for (let i = 0; i < P.channels.length; i++) mapSet(channels, P.channels[i].c, P.channels[i]);
};
const badState = (P, what) => failure('InvalidStateError', `${what} is not possible in signalingState '${P.signaling}'`);

// Preserve page changes made while the engine was generating the description.
const create = (P, type, op, iceRestart, resolve, reject) => {
  const {changes} = P;
  ask(P, op, {__proto__: null, iceRestart}, r => {
    if (P.changes === changes) resolve({sdp: r.sdp, type});
    else create(P, type, op, iceRestart, resolve, reject);
  }, reject);
};
const createOffer = (P, options) => chain(P, (resolve, reject) => {
  if (P.signaling !== 'stable' && P.signaling !== 'have-local-offer') return reject(badState(P, 'createOffer'));
  create(P, 'offer', 'createOffer', options.iceRestart, resolve, reject);
});
const createAnswer = P => chain(P, (resolve, reject) => {
  if (P.signaling !== 'have-remote-offer' && P.signaling !== 'have-local-pranswer') return reject(badState(P, 'createAnswer'));
  create(P, 'answer', 'createAnswer', undefined, resolve, reject);
});
const allowed = (P, type, side) => {
  const other = side === 'local' ? 'remote' : 'local', s = P.signaling;
  if (type === 'offer') return s === 'stable' || s === `have-${side}-offer`;
  if (type === 'rollback') return s === 'have-local-offer' || s === 'have-remote-offer';
  return s === `have-${other}-offer` || s === `have-${side}-pranswer`;
};
const setLocal = (P, init) => chain(P, (resolve, reject) => {
  const s = P.signaling;
  const type = init.type || (s === 'stable' || s === 'have-local-offer' || s === 'have-remote-pranswer' ? 'offer' : 'answer');
  if (!allowed(P, type, 'local')) return reject(badState(P, `setLocalDescription(${type})`));
  strong(P);
  operate(P, 'setLocal', {__proto__: null, type, sdp: type === 'rollback' || init.sdp === '' ? undefined : init.sdp},
    () => resolve(undefined), reject);
});
const faulty = parts => {
  const tracks = [];
  for (let i = 0; i < parts.length; i++) {
    const {kind, port, mux, tracks: own} = parts[i];
    if (kind !== 'audio' && kind !== 'video') continue;
    if (!port) continue;
    if (!mux) return failure('InvalidAccessError', 'An m= section has no a=rtcp-mux');
    for (let k = 0; k < own.length; k++) {
      if (has(tracks, own[k])) return failure('OperationError', 'Two m= sections have the same a=msid');
      push(tracks, own[k]);
    }
  }
  return null;
};
const setRemote = (P, init) => chain(P, (resolve, reject) => {
  // Defer offer creation so it includes tracks the page adds immediately after the call.
  const {type, sdp} = init, go = () => task(() => media.ready(P, type === 'rollback' ? null : sdp, () => {
    if (!P.closed) operate(P, 'setRemote', {__proto__: null, type, sdp: type === 'rollback' ? undefined : sdp}, () => resolve(undefined), reject);
  }));
  const glare = type === 'offer' && P.signaling === 'have-local-offer';
  if (!glare && !allowed(P, type, 'remote')) return reject(badState(P, `setRemoteDescription(${type})`));
  const bad = type !== 'rollback' && faulty(sections({__proto__: null, text: sdp, parts: null}));
  if (bad) return reject(bad);
  strong(P);
  // Two operations for the page to see both changes of state, and for the first to last when the offer is bad.
  if (glare) operate(P, 'setLocal', {__proto__: null, type: 'rollback'}, go, reject);
  else go();
});
const addCandidate = (P, v) => {
  const init = candidateInit(v);
  if (init.candidate !== '' && init.sdpMid === null && init.sdpMLineIndex === null) throw new TypeError(NOWHERE);
  return chain(P, (resolve, reject) => {
    if (!P.remote.pending && !P.remote.current) {
      return reject(failure('InvalidStateError', 'The remote description was null'));
    }
    const {candidate: line, sdpMid, sdpMLineIndex, usernameFragment} = init;
    operate(P, 'addCandidate', {__proto__: null, candidate: line, sdpMid, sdpMLineIndex, usernameFragment}, () => {
      if (line && P.ice) push(P.ice.there, made(init));
      resolve(undefined);
    }, reject);
  });
};
const made = init => {
  const s = candidate(init);
  new RTCIceCandidate(KEY, s);
  return s;
};
// Legacy callback overloads return undefined immediately and invoke their callbacks asynchronously.
const legacy = (promise, success, failed) => {
  then(promise, v => call(success, v === undefined ? KEY : v), e => {
    if (failed) call(failed, e);
  });
  return new Promise(resolve => resolve());
};
const callable = f => {
  if (typeof f !== 'function') throw new TypeError('The callback is not a function');
  return f;
};
const offerInit = dictionary({iceRestart: [boolean, false], offerToReceiveAudio: [boolean], offerToReceiveVideo: [boolean]}, 'RTCOfferOptions');
const offerOptions = (P, v) => {
  const o = offerInit(v), want = (kind, on) => {
    if (on === undefined || P.closed) return;
    let found = false;
    for (let i = 0; i < P.transceivers.length; i++) {
      const T = P.transceivers[i];
      if (T.sender.kind !== kind || T.stopping || T.stopped) continue;
      if (receives(T.direction)) found = true;
      if (!on && receives(T.direction)) turnTo(T, sends(T.direction) ? 'sendonly' : 'inactive');
    }
    if (on && !found) newTransceiver(P, kind, 'recvonly', null, [], firstEncodings([], kind), false);
  };
  want('audio', o.offerToReceiveAudio);
  want('video', o.offerToReceiveVideo);
  return o;
};

const newTransceiver = (P, kind, direction, track, streams, encodings, addTrack) => {
  const t = number(), T = transceiver(P, t, kind, direction, track, streams, encodings);
  push(P.transceivers, T);
  tell(P, 'addTransceiver', {__proto__: null, t, kind, direction, track: track && trackId(track), streams: streamIds(streams),
    encodings, addTrack: addTrack || undefined});
  T.since = T.turned = sent;
  return T;
};
const senderOf = (P, track) => {
  for (let i = 0; i < P.transceivers.length; i++) {
    const T = P.transceivers[i];
    if (!T.stopped && T.sender.track === track) return T;
  }
  return null;
};
const addTrack = (P, track, list) => {
  const kind = trackKind(aTrack(track)), streams = [];
  for (let i = 0; i < list.length; i++) {
    aStream(list[i]);
    if (!has(streams, list[i])) push(streams, list[i]);
  }
  if (P.closed) throw closed();
  if (senderOf(P, track)) throw failure('InvalidAccessError', 'A sender already exists for the track');
  let T = null;
  for (let i = 0; !T && i < P.transceivers.length; i++) {
    const x = P.transceivers[i];
    if (!x.sender.track && x.sender.kind === kind && !x.stopping && !x.stopped && !x.sentBefore) T = x;
  }
  if (T) {
    T.sender.track = track;
    T.sender.streams = streams;
    tell(P, 'track', {__proto__: null, t: T.t, track: trackId(track), streams: streamIds(streams),
      addTrack: T.remote || undefined});
    turnTo(T, direct(true, receives(T.direction)));
    flow(T);
  } else {
    T = newTransceiver(P, kind, 'sendrecv', track, streams, firstEncodings([], kind), true);
  }
  renegotiate(P);
  return T.sender.self;
};
const removeTrack = (P, S) => {
  if (P.closed) throw closed();
  const {T} = S;
  if (T.P !== P) throw failure('InvalidAccessError', 'The sender was not created by this connection');
  if (T.stopping || T.stopped || !S.track || !has(P.transceivers, T)) return;
  S.track = null;
  tell(P, 'track', {__proto__: null, t: T.t, track: null, streams: streamIds(S.streams)});
  turnTo(T, direct(false, receives(T.direction)));
  flow(T);
  renegotiate(P);
};
const transceiverInit = dictionary({direction: [DIRECTION, 'sendrecv'], sendEncodings: [encodingsInit], streams: [sequence(aStream)]},
  'RTCRtpTransceiverInit');
const addTransceiver = (P, what, options) => {
  const track = isTrack(what) ? what : null, kind = track ? trackKind(track) : string(what), init = transceiverInit(options);
  if (kind !== 'audio' && kind !== 'video') throw new TypeError(`'${kind}' is not a valid kind`);
  if (init.direction === 'stopped') throw new TypeError("The direction cannot be 'stopped'");
  const encodings = firstEncodings(init.sendEncodings || [], kind), streams = [], given = init.streams || [];
  for (let i = 0; i < given.length; i++) if (!has(streams, given[i])) push(streams, given[i]);
  if (P.closed) throw closed();
  const T = newTransceiver(P, kind, init.direction, track, streams, encodings, false);
  renegotiate(P);
  return T.self;
};
const parts = (P, name) => {
  const out = [];
  for (let i = 0; i < P.transceivers.length; i++) {
    const T = P.transceivers[i];
    if (!name) push(out, T.self);
    else if (!T.stopped) push(out, T[name].self);
  }
  return out;
};

// Clean up after close() without dispatching events.
const shut = P => {
  if (P.closed) return;
  const {transceivers, channels: list} = P;
  P.closed = true;
  P.signaling = P.iceState = P.state = 'closed';
  for (let i = 0; i < transceivers.length; i++) stopped(transceivers[i]);
  for (let i = 0; i < list.length; i++) {
    list[i].state = 'closed';
    mapDelete(channels, list[i].c);
  }
  P.channels = [];
  if (P.sctp) P.sctp.state = 'closed';
  if (P.dtls) P.dtls.state = P.ice.state = 'closed';
  mapDelete(connections, P.id);
  if (media.real) media.real.over();
};
const close = P => {
  if (P.closed) return;
  const d = defer();
  if (!P.lost) {
    ask(P, 'stats', null, r => d.resolve(media.merge(r.stats || [])), () => d.resolve([]));
    P.last = d.promise;
    tell(P, 'close');
  }
  shut(P);
};
// Handle engine termination while the connection is active.
const collapse = P => {
  if (P.closed) return;
  const list = copy(P.channels, 0);
  for (let i = 0; i < list.length; i++) ended(list[i], {__proto__: null, detail: 'sctp-failure', message: 'The connection was lost'});
  if (P.dtls && P.dtls.state !== 'new') dtls(P, 'failed', null);
  if (P.iceState !== 'new') iceState(P, 'failed');
  if (P.state !== 'new') connectionState(P, 'failed');
};

const gathering = (P, state) => {
  const {ice} = P;
  P.gathering = ice.gathering = state;
  step(() => {
    if (!P.closed) notify(ice, 'gatheringstatechange');
  });
  step(() => {
    if (!P.closed) notify(P, 'icegatheringstatechange');
  });
};
const connectionState = (P, state) => {
  // Preserve the connected state during a successful ICE restart, as Chromium does.
  if (P.state === state || state === 'connecting' && P.state === 'connected') return;
  P.state = state;
  step(() => {
    if (!P.closed) notify(P, 'connectionstatechange');
  });
};
const iceState = (P, state) => {
  const {ice} = P;
  // Keep using the current candidate pair until the restart selects a replacement.
  if (state === 'checking' && (P.iceState === 'connected' || P.iceState === 'completed')) return;
  if (ice && ice.state !== state) {
    ice.state = state;
    step(() => {
      if (!P.closed) notify(ice, 'statechange');
    });
  }
  if (P.iceState === state) return;
  P.iceState = state;
  step(() => {
    if (!P.closed) notify(P, 'iceconnectionstatechange');
  });
};
const dtls = (P, state, error) => {
  const D = transport(P);
  if (D.state === state) return;
  D.state = state;
  if (state === 'failed') {
    const e = rtcError(error && error.detail || 'dtls-failure', error && error.message || 'The DTLS transport failed');
    step(() => {
      if (!P.closed) fire(D, new RTCErrorEvent(KEY, {error: e}, 'error'));
    });
  }
  step(() => {
    if (!P.closed) notify(D, 'statechange');
  });
};
const inTransport = (list, line) => {
  for (let i = 0; i < list.length; i++) if (list[i].candidate === line) return list[i];
  return null;
};
const binary = s => {
  const raw = apply(atob, g, [s]), out = new Bytes(raw.length);
  for (let i = 0; i < raw.length; i++) out[i] = charCodeAt(raw, i);
  return arrayBuffer(out);
};
// Dispatch each engine notification as a separate task.
const notices = {
  __proto__: null,
  gathering(P, m) {
    const {ice} = transport(P) && P;
    localText(P, m.local);
    if (P.gathering === m.state) return;
    gathering(P, m.state);
    if (m.state !== 'complete') return;
    step(() => {
      if (!P.closed) fire(P, new RTCPeerConnectionIceEvent(KEY, {candidate: null, url: null}, 'icecandidate'));
    });
  },
  candidate(P, m) {
    transport(P);
    localText(P, m.local);
    const s = made(m);
    push(P.ice.here, s);
    fire(P, new RTCPeerConnectionIceEvent(KEY, {candidate: s.self, url: m.url ?? null}, 'icecandidate'));
  },
  candidateerror(P, m) {
    fire(P, new RTCPeerConnectionIceErrorEvent(KEY, {address: m.address ?? null,
      port: m.port ?? null, url: m.url || '', errorCode: m.errorCode, errorText: m.errorText || ''}, 'icecandidateerror'));
  },
  ice(P, m) {
    transport(P);
    if (m.role) P.ice.role = m.role;
    iceState(P, m.state);
  },
  pair(P, m) {
    const {ice} = transport(P) && P, side = (list, line, from) => {
      const s = inTransport(list, line);
      if (s) return s.self;
      const parts = from.pending || from.current ? sections(from.pending || from.current) : [];
      return made({__proto__: null, candidate: line, sdpMid: parts.length ? parts[0].mid : null, sdpMLineIndex: 0,
        usernameFragment: parts.length ? parts[0].ufrag : null}).self;
    };
    const pair = {__proto__: null, brand: 'RTCIceCandidatePair', local: side(ice.here, m.local, P.local), remote: side(ice.there, m.remote, P.remote)};
    if (ice.pair && ice.pair.local === pair.local && ice.pair.remote === pair.remote) return;
    new RTCIceCandidatePair(KEY, pair);
    ice.pair = pair;
    notify(ice, 'selectedcandidatepairchange');
  },
  dtls(P, m) {
    const D = transport(P);
    if (m.remoteCertificates) {
      D.certificates = [];
      for (let i = 0; i < m.remoteCertificates.length; i++) push(D.certificates, binary(m.remoteCertificates[i]));
    }
    dtls(P, m.state, m.error);
  },
  connection: (P, m) => connectionState(P, m.state),
  sctp(P, m) {
    const {sctp} = P;
    if (!sctp) return;
    if (m.maxMessageSize !== undefined && m.maxMessageSize !== null) sctp.maxMessageSize = m.maxMessageSize || Infinity;
    if (m.maxChannels) sctp.maxChannels = m.maxChannels;
    if (sctp.state === m.state) return;
    sctp.state = m.state;
    notify(sctp, 'statechange');
  },
  channel(P, m) {
    const C = dataChannel(P, m.c, m, m.id, 'open');
    fire(P, new RTCDataChannelEvent(KEY, {channel: C.self}, 'datachannel'));
    step(() => {
      if (C.state === 'open') notify(C, 'open');
    });
  },
  channelopen(P, m) {
    const C = mapGet(channels, m.c);
    if (!C) return;
    if (m.id !== undefined && m.id !== null) C.id = m.id;
    if (C.state !== 'connecting') return;
    C.state = 'open';
    notify(C, 'open');
  },
  channelclosing(P, m) {
    const C = channelOf(P, m.c);
    if (!C || C.state !== 'open' && C.state !== 'connecting') return;
    C.state = 'closing';
    notify(C, 'closing');
  },
  channelclosed(P, m) {
    const C = channelOf(P, m.c);
    if (C) ended(C, m.error);
  },
  channelsent(P, m) {
    const C = mapGet(channels, m.c);
    if (!C) return;
    const was = C.buffered;
    C.buffered = was > m.bytes ? was - m.bytes : 0;
    let left = m.bytes;
    while (C.gone < C.sizes.length && C.sizes[C.gone] <= left) left -= C.sizes[C.gone++];
    if (C.gone > 1023 && C.gone * 2 > C.sizes.length) {
      splice(C.sizes, 0, C.gone);
      C.gone = 0;
    }
    if (was > C.low && C.buffered <= C.low) notify(C, 'bufferedamountlow');
  },
  keyframe(P, m) {
    const T = mapGet(P.byNumber, m.t);
    if (T) media.keyframe(T, m.encoding);
  },
  bitrate(P, m) {
    const T = mapGet(P.byNumber, m.t);
    if (T) media.bitrate(T, m.bps, m.encoding);
  },
  sendcodec(P, m) {
    const T = mapGet(P.byNumber, m.t);
    if (T) media.codec(T, m.codec);
  },
  mute(P, m) {
    const T = mapGet(P.byNumber, m.t);
    if (T && !T.stopped) setMuted(T.receiver, !!m.muted);
  },
  error: P => connectionState(P, 'failed')
};

const channelOf = (P, c) => { // the map has only those of a connection with a description
  for (let i = 0; i < P.channels.length; i++) if (P.channels[i].c === c) return P.channels[i];
};
const RTCPeerConnection = face(target('RTCPeerConnection', 0, list => {
  const config = configuration(list[0]), P = {
    __proto__: null, brand: 'RTCPeerConnection', self: null, on: null, id: number(), config, closed: false, lost: false, last: null,
    signaling: 'stable', iceState: 'new', state: 'new', gathering: 'new', canTrickle: null, local: {__proto__: null, current: null, pending: null},
    remote: {__proto__: null, current: null, pending: null}, transceivers: [], byNumber: new Map(), channels: [], streams: new Map(),
    strong: false, changes: 0, sctp: null, dtls: null, ice: null, client: null, hasData: false, chain: [], again: false, needs: false, replace: [], credentials: []
  };
  engine();
  for (let i = 0; i < config.certificates.length; i++) {
    if (config.certificates[i].era !== era) throw failure('InvalidAccessError', 'A certificate went with the engine that had it');
  }
  const strip = list => {
    const out = [];
    for (let i = 0; i < list.length; i++) if (lower(list[i].mimeType) !== 'video/rtx') push(out, list[i]);
    return out;
  };
  mapSet(connections, P.id, new WeakRef(P));
  watch(unreachable, P, P.id);
  if (!tell(P, 'new', {__proto__: null, config: forEngine(config), codecs: {__proto__: null, audio: media.audio, video: strip(media.video)}})) {
    P.lost = true;
  }
  return P;
}), {
  get: {
    localDescription: s => self(s.local.pending || s.local.current), currentLocalDescription: s => self(s.local.current),
    pendingLocalDescription: s => self(s.local.pending), remoteDescription: s => self(s.remote.pending || s.remote.current),
    currentRemoteDescription: s => self(s.remote.current), pendingRemoteDescription: s => self(s.remote.pending),
    signalingState: s => s.signaling, iceGatheringState: s => s.gathering, iceConnectionState: s => s.iceState, connectionState: s => s.state,
    canTrickleIceCandidates: s => s.canTrickle, sctp: s => self(s.sctp)
  },
  on: 'negotiationneeded icecandidate icecandidateerror signalingstatechange iceconnectionstatechange icegatheringstatechange ' +
    'connectionstatechange track datachannel addstream removestream',
  promise: {
    createOffer: [0, (s, list) => {
      if (list.length < 2) return createOffer(s, offerOptions(s, list[0]));
      callable(list[0]);
      callable(list[1]);
      return legacy(createOffer(s, offerOptions(s, list[2])), list[0], list[1]);
    }],
    createAnswer: [0, (s, list) => {
      if (list.length < 2) {
        if (list[0] !== undefined && list[0] !== null && !isObject(list[0])) throw new TypeError('The options are not an object');
        return createAnswer(s);
      }
      callable(list[0]);
      callable(list[1]);
      return legacy(createAnswer(s), list[0], list[1]);
    }],
    setLocalDescription: [0, (s, list) => {
      const init = localInit(list[0]);
      return list.length < 2 ? setLocal(s, init) : legacy(setLocal(s, init), callable(list[1]), list[2] ? callable(list[2]) : null);
    }],
    setRemoteDescription: [1, (s, list) => {
      const init = descriptionInit(list[0]);
      return list.length < 2 ? setRemote(s, init) : legacy(setRemote(s, init), callable(list[1]), list[2] ? callable(list[2]) : null);
    }],
    addIceCandidate: [0, (s, list) => {
      if (list.length < 2) return addCandidate(s, list[0]);
      callable(list[1]);
      return legacy(addCandidate(s, list[0]), list[1], list[2] ? callable(list[2]) : null);
    }],
    getStats: [0, (s, list) => {
      if (list[0] === undefined || list[0] === null) return statistics(s);
      const track = aTrack(list[0]);
      let T = null, side = '', found = 0;
      for (let i = 0; i < s.transceivers.length; i++) {
        const x = s.transceivers[i];
        if (x.sender.track === track) {
          T = x;
          side = 'send';
          found++;
        }
        if (x.receiver.track === track) {
          T = x;
          side = 'receive';
          found++;
        }
      }
      if (found !== 1) throw failure('InvalidAccessError', found ? 'More than one sender or receiver has the track' : 'No sender or receiver has the track');
      return statistics(s, T, side);
    }]
  },
  method: {
    restartIce: [0, s => {
      if (s.closed) return;
      s.replace = copy(s.credentials, 0);
      tell(s, 'restartIce');
      renegotiate(s);
    }],
    getConfiguration: [0, s => configured(s.config)],
    setConfiguration: [0, (s, list) => {
      const c = configuration(list[0]), old = s.config;
      if (s.closed) throw closed();
      const fixed = what => failure('InvalidModificationError', `The ${what} cannot be changed`);
      if (c.certificates.length) {
        if (c.certificates.length !== old.certificates.length) throw fixed('certificates');
        for (let i = 0; i < c.certificates.length; i++) if (c.certificates[i] !== old.certificates[i]) throw fixed('certificates');
      }
      if (c.bundlePolicy !== old.bundlePolicy) throw fixed('bundlePolicy');
      if (c.rtcpMuxPolicy !== old.rtcpMuxPolicy) throw fixed('rtcpMuxPolicy');
      if (c.iceCandidatePoolSize !== old.iceCandidatePoolSize && (s.local.current || s.local.pending)) throw fixed('iceCandidatePoolSize');
      c.certificates = old.certificates;
      s.config = c;
      tell(s, 'configure', {__proto__: null, config: forEngine(c)});
    }],
    close: [0, close],
    getSenders: [0, s => parts(s, 'sender')],
    getReceivers: [0, s => parts(s, 'receiver')],
    getTransceivers: [0, s => parts(s, null)],
    addTrack: [1, (s, list) => addTrack(s, list[0], copy(list, 1))],
    removeTrack: [1, (s, list) => removeTrack(s, instance('RTCRtpSender')(list[0]))],
    addTransceiver: [1, (s, list) => addTransceiver(s, list[0], list[1])],
    createDataChannel: [1, createDataChannel],
    getLocalStreams: [0, s => {
      const out = [];
      for (let i = 0; i < s.transceivers.length; i++) {
        const {sender: S} = s.transceivers[i];
        for (let k = 0; S.track && k < S.streams.length; k++) if (!has(out, S.streams[k])) push(out, S.streams[k]);
      }
      return out;
    }],
    getRemoteStreams: [0, remoteStreams],
    addStream: [1, (s, list) => {
      const tracks = streamTracks(aStream(list[0]));
      if (s.closed) throw closed();
      for (let i = 0; i < tracks.length; i++) if (!senderOf(s, tracks[i])) addTrack(s, tracks[i], [list[0]]);
    }],
    removeStream: [1, (s, list) => {
      const tracks = streamTracks(aStream(list[0]));
      if (s.closed) throw closed();
      for (let i = 0; i < tracks.length; i++) {
        const T = senderOf(s, tracks[i]);
        if (T) removeTrack(s, T.sender);
      }
    }]
  },
  still: {generateCertificate: [1, list => {
    try {
      return generateCertificate(list);
    } catch (e) {
      return refuse(e);
    }
  }]}
});
const self = s => s && s.self;

kit.oldMedia = (self, n, constraints, success, failed) => {
  if (self !== navigator) throw new TypeError('Can only call Navigator.webkitGetUserMedia on instances of Navigator');
  if (n < 3) throw new TypeError('Not enough arguments');
  callable(success);
  callable(failed);
  const {mediaDevices} = navigator;
  legacy(apply(g.MediaDevices.prototype.getUserMedia, mediaDevices, [constraints]), success, failed);
};
const {table} = kit;
table.webkitRTCPeerConnection = RTCPeerConnection;
// Replace lazy getters with ordinary interface properties unless the page already redefined them.
for (let i = 0; i < kit.names.length; i++) {
  const name = kit.names[i], d = describe(g, name);
  if (d && d.get && d.get === kit.getters[name]) {
    define(g, name, {__proto__: null, value: table[name], writable: true, enumerable: false, configurable: true});
  }
}
return table;
})
//</body>
)
