// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

(function (native, level) {
'use strict';
const g = globalThis, define = Object.defineProperty, describe = Object.getOwnPropertyDescriptor, N = Navigator.prototype;
const D = g.MediaDevices && MediaDevices.prototype, devices = describe(N, 'mediaDevices');
if (!D || !devices) return;
delete D.getDisplayMedia;

const {apply} = Reflect, {bind, call} = Function.prototype, bound = apply(bind, bind, [call]);
const {parse, stringify: quote} = JSON, {isArray} = Array, {create, keys} = Object;
const {TypeError: Wrong, DOMException: Failure, OverconstrainedError: Over, Event: Event_, Promise: Promise_, WeakMap: Weak, WeakRef: Ref} = g;
const Track = MediaStreamTrack.prototype, Stream = MediaStream.prototype;
const then = bound(Promise_.prototype.then), weakGet = bound(Weak.prototype.get), weakSet = bound(Weak.prototype.set);
const deref = bound(Ref.prototype.deref), dispatch = bound(EventTarget.prototype.dispatchEvent), indexOf = bound(String.prototype.indexOf);
const split = bound(String.prototype.split), tracksOf = bound(Stream.getTracks), stop = bound(Track.stop), stream_ = bound(Stream.clone);
const kindOf = bound(describe(Track, 'kind').get), stateOf = bound(describe(Track, 'readyState').get);
const labelOf = bound(describe(Track, 'label').get), nativeDevices = bound(D.enumerateDevices), nativeGet = bound(D.getUserMedia);
const infoKind = bound(describe(MediaDeviceInfo.prototype, 'kind').get), infoId = bound(describe(MediaDeviceInfo.prototype, 'deviceId').get);
const infoLabel = bound(describe(MediaDeviceInfo.prototype, 'label').get), listen = g.addEventListener, wait = g.setTimeout, report = g.reportError;
const trusted = bound(describe(new Event_('a'), 'isTrusted').get);
const nav = g.navigator, mediaDevices = () => apply(devices.get, nav, []);
const EFFECTS = {__proto__: null, echoCancellation: 4, noiseSuppression: 8, autoGainControl: 16};
const facings = {__proto__: null, front: 'user', back: 'environment'};
const Status = g.PermissionStatus && PermissionStatus.prototype, state = Status && describe(Status, 'state');
const permissions = (describe(N, 'permissions') || {}).get, queryPermission = permissions && state && bound(g.Permissions.prototype.query);
const stateNow = state && bound(state.get);
const known = new Weak();
let last = 0, waiting = {__proto__: null}, open = false, watching = false, deviceChangeSeen = false, list = null, listing = null, missed = false, live = [];

// Worker communication

// Ignore camera resolutions when comparing device lists. Rotating the display can change them.
const names = all => {
  let text = '';
  for (let i = 0; i < all.length; i++) {
    const w = split(all[i], '\t', 3);
    text += `${w[0]}\t${w[1]}\t${w[2]}\n`;
  }
  return text;
};
const heard = text => {
  if (text === null) {
    const old = waiting;
    waiting = {__proto__: null};
    open = false;
    list = null;
    for (const n in old) old[n]({__proto__: null, kinds: 0});
    return;
  }
  const m = parse(text);
  if (m.devices) {
    const now = names(m.devices), before = list ? names(list) : missed ? '' : null; // A timeout may have left the page with an empty list.
    list = m.devices;
    missed = false;
    if (before !== null && before !== now) { // Give WebKit time to dispatch its own devicechange event.
      deviceChangeSeen = false;
      apply(wait, g, [() => deviceChangeSeen || dispatch(mediaDevices(), new Event_('devicechange')), 600]);
    }
  }
  if (m.ended) end(m.ended, m.camera);
  const f = m.n && waiting[m.n];
  if (f) {
    delete waiting[m.n];
    f(m);
  }
};
const start = () => {
  if (open) return true;
  open = native(heard);
  if (open && !watching) {
    watching = true;
    apply(listen, g, ['pagehide', e => {
      if (!trusted(e)) return;
      native(null);
      heard(null);
    }, true]);
    apply(listen, mediaDevices(), ['devicechange', e => {
      if (trusted(e)) deviceChangeSeen = true;
    }]);
  }
  return open;
};
const say = m => new Promise_(done => {
  m.n = ++last;
  waiting[last] = done;
  if (!start() || !native(quote(m))) {
    delete waiting[m.n];
    done({__proto__: null, kinds: 0});
  }
});
// Retry on the next request if the worker timed out. Cache an explicit empty list.
const known_devices = async () => {
  if (list) return list;
  const mine = listing = listing || say({__proto__: null, op: 'devices'}), all = (await mine).devices;
  if (listing === mine) listing = null;
  if (!all) missed = true;
  return all || [];
};

// Track lifecycle

// The camera's number is in its label, "camera2 0, facing back".
const camera = label => {
  const w = split(label, ' ', 4);
  return w[0] === 'camera2' ? {__proto__: null, id: +split(w[1], ',', 1)[0], facing: facings[w[3]]} : {__proto__: null};
};
const keep = (track, more) => {
  const old = live;
  live = [];
  for (let i = 0; i < old.length; i++) {
    const t = deref(old[i]);
    if (t && stateOf(t) === 'live') live[live.length] = old[i];
  }
  weakSet(known, track, more);
  live[live.length] = new Ref(track);
};
const end = (kind, id) => {
  const old = live;
  live = [];
  for (let i = 0; i < old.length; i++) {
    const t = deref(old[i]), k = t && weakGet(known, t);
    if (!t || stateOf(t) !== 'live') continue;
    if (kindOf(t) === (kind === 2 ? 'video' : 'audio') && (kind === 1 || k.camera.id === id)) {
      stop(t);
      dispatch(t, new Event_('ended'));
    } else {
      live[live.length] = old[i];
    }
  }
};

// Media constraints

// Read each constraint once because page-defined getters can return different values on successive calls.
const copy = (v, deep) => {
  if (typeof v !== 'object' || v === null || deep > 4) return v;
  if (isArray(v)) {
    const a = [];
    for (let i = 0; i < v.length && i < 256; i++) define(a, i, {__proto__: null, value: copy(v[i], deep + 1), writable: true, enumerable: true, configurable: true});
    return a;
  }
  const o = {__proto__: null}, k = keys(v);
  for (let i = 0; i < k.length; i++) o[k[i]] = copy(v[k[i]], deep + 1);
  return o;
};
const object = v => typeof v === 'object' && v !== null && !isArray(v);
const flag = (v, otherwise) => {
  if (object(v)) v = v.exact !== undefined ? v.exact : v.ideal;
  return v === undefined ? otherwise : !!v;
};
const effects = (c, now) => {
  for (const k in EFFECTS) now = flag(c[k], (now & EFFECTS[k]) !== 0) ? now | EFFECTS[k] : now & ~EFFECTS[k];
  return now;
};
const words = v => {
  const from = v === undefined ? [] : isArray(v) ? v : [v], a = [];
  for (let i = 0; i < from.length; i++) a[i] = `${from[i]}`;
  return a;
};
const wanted = v => object(v) ? {__proto__: null, exact: v.exact === undefined ? null : words(v.exact), ideal: words(v.ideal)}
  : {__proto__: null, exact: null, ideal: words(v)};
const among = (a, v) => {
  for (let i = 0; i < a.length; i++) if (a[i] === v) return true;
  return false;
};
// Strip facingMode and audio effects before passing constraints to WebKit. We handle them locally.
const plain = c => {
  const o = {__proto__: null};
  for (const k in c) {
    if (k === 'facingMode' || k in EFFECTS) continue;
    o[k] = c[k];
    if (k !== 'advanced' || !isArray(c.advanced)) continue;
    o.advanced = [];
    for (let i = 0; i < c.advanced.length; i++) if (object(c.advanced[i])) o.advanced[o.advanced.length] = plain(c.advanced[i]);
    if (!o.advanced.length) delete o.advanced;
  }
  return o;
};
const facing = c => {
  const w = wanted(c.facingMode);
  for (let i = 0; !w.exact && !w.ideal.length && isArray(c.advanced) && i < c.advanced.length; i++)
    if (object(c.advanced[i])) w.ideal = wanted(c.advanced[i].facingMode).exact || wanted(c.advanced[i].facingMode).ideal;
  return w;
};
const lines = (all, kind) => {
  const a = [];
  for (let i = 0; i < all.length; i++) {
    const w = split(all[i], '\t', 3);
    if (w[0] === kind) a[a.length] = {__proto__: null, id: +w[1], facing: facings[w[2]]};
  }
  return a;
};
const denied = () => new Failure('Permission denied', 'NotAllowedError');
// Check the frame's permission policy before prompting the app.
const barred = async name => {
  if (!queryPermission) return false;
  try {
    return stateNow(await queryPermission(apply(permissions, nav, []), {__proto__: null, name})) === 'denied';
  } catch {
    return false;
  }
};

const capture = async given => {
  let audio = given.audio === undefined ? false : copy(given.audio, 0), video = given.video === undefined ? false : copy(given.video, 0);
  if (!object(audio)) audio = !!audio;
  if (!object(video)) video = !!video;
  if (!audio && !video) throw new Wrong("At least one of audio and video must be requested");
  if (level < 2) throw denied();
  const kinds = (audio ? 1 : 0) | (video ? 2 : 0), all = await known_devices(), cameras = lines(all, 'camera');
  if (audio && !lines(all, 'microphone').length || video && !cameras.length) throw new Failure('Requested device not found', 'NotFoundError');
  if (audio && await barred('microphone') || video && await barred('camera')) throw denied();
  let choice = null;
  if (object(video)) {
    const w = facing(video), side = w.exact || w.ideal;
    for (let i = 0; !choice && i < cameras.length; i++) if (among(side, cameras[i].facing)) choice = cameras[i];
    if (w.exact && !choice) throw new Over('facingMode', '');
    if (!w.exact && video.deviceId !== undefined) choice = null;
  }
  const on = audio ? effects(object(audio) ? audio : {__proto__: null}, 28) : 0;
  const approval = await say({__proto__: null, op: 'ask', kinds, effects: on});
  if (approval.none) throw new Failure('Requested device not found', 'NotFoundError');
  if (approval.kinds !== kinds) throw denied();
  const clean = {__proto__: null, audio: object(audio) ? plain(audio) : audio, video: object(video) ? plain(video) : video};
  let stream, failed;
  try {
    if (choice) {
      const infos = await nativeDevices(mediaDevices());
      for (let i = 0; i < infos.length; i++)
        if (infoKind(infos[i]) === 'videoinput' && camera(infoLabel(infos[i])).id === choice.id) clean.video.deviceId = {__proto__: null, exact: infoId(infos[i])};
    }
    stream = await nativeGet(mediaDevices(), clean);
  } finally {
    failed = (await say({__proto__: null, op: 'opened', of: approval.n, kinds: stream ? kinds : 0})).failed;
  }
  const tracks = tracksOf(stream);
  for (let i = 0; i < tracks.length; i++) {
    const sound = kindOf(tracks[i]) === 'audio';
    if (failed) stop(tracks[i]);
    else keep(tracks[i], {__proto__: null, effects: on, camera: sound ? {__proto__: null} : camera(labelOf(tracks[i])), constraints: sound ? audio : video});
  }
  if (failed) throw new Failure(failed & 2 ? 'Could not start video source' : 'Could not start audio source', 'NotReadableError');
  return stream;
};

// Public media APIs

const put = (where, name, f, length) => {
  const b = apply(bind, f, [undefined]); // Preserve the native function's string representation.
  define(b, 'name', {__proto__: null, value: name, configurable: true});
  define(b, 'length', {__proto__: null, value: length, configurable: true});
  define(where, name, {__proto__: null, value: b, writable: true, enumerable: true, configurable: true});
};
const around = (where, name, f) => define(where, name, {__proto__: null, value: new Proxy(where[name], {__proto__: null, apply: f})});

put(D, 'getUserMedia', {async getUserMedia(constraints) {
  return capture(constraints === undefined || constraints === null ? {__proto__: null} : constraints);
}}.getUserMedia, 0);
put(D, 'enumerateDevices', {enumerateDevices() {
  if (level === 2 && start() && !list) known_devices(); // Watch for device changes from this point on.
  return nativeDevices(mediaDevices());
}}.enumerateDevices, 0);

const old = (name, given) => {
  const constraints = given[0], success = given[1], failure = given[2];
  if (given.length < 3) throw new Wrong(`Failed to execute '${name}' on 'Navigator': 3 arguments required, but only ${given.length} present.`);
  if (typeof success !== 'function' || typeof failure !== 'function')
    throw new Wrong(`Failed to execute '${name}' on 'Navigator': The callback provided as parameter ${typeof success === 'function' ? 3 : 2} is not a function.`);
  const tell = f => v => {
    try {
      apply(f, undefined, [v]);
    } catch (e) {
      apply(report, g, [e]);
    }
  };
  then(capture(object(constraints) ? constraints : {__proto__: null}), tell(success), tell(failure));
};
put(N, 'getUserMedia', {getUserMedia() {
  old('getUserMedia', arguments);
}}.getUserMedia, 3);
put(N, 'webkitGetUserMedia', {webkitGetUserMedia() {
  old('webkitGetUserMedia', arguments);
}}.webkitGetUserMedia, 3);

around(Track, 'clone', (f, self, given) => {
  const track = apply(f, self, given), k = weakGet(known, self);
  if (k) keep(track, {__proto__: null, ...k});
  return track;
});
around(Stream, 'clone', (f, self, given) => {
  const stream = apply(f, self, given), a = tracksOf(self), b = tracksOf(stream);
  for (let i = 0; i < a.length && a.length === b.length; i++) {
    const k = weakGet(known, a[i]);
    if (k && kindOf(a[i]) === kindOf(b[i])) keep(b[i], {__proto__: null, ...k});
  }
  return stream;
});
around(Track, 'getSettings', (f, self, given) => {
  const s = apply(f, self, given), k = weakGet(known, self);
  if (k && k.camera.facing) s.facingMode = k.camera.facing;
  else if (k && kindOf(self) === 'video') delete s.facingMode;
  if (k && kindOf(self) === 'audio') {
    for (const e in EFFECTS) s[e] = (k.effects & EFFECTS[e]) !== 0;
    s.sampleRate = 48000;
    s.sampleSize = 16;
    s.channelCount = 1;
  }
  return s;
});
around(Track, 'getCapabilities', (f, self, given) => {
  const s = apply(f, self, given), k = weakGet(known, self);
  if (k && kindOf(self) === 'video') s.facingMode = k.camera.facing ? [k.camera.facing] : [];
  if (k && kindOf(self) === 'audio') for (const e in EFFECTS) s[e] = [true, false];
  return s;
});
around(Track, 'getConstraints', (f, self, given) => {
  const c = apply(f, self, given), k = weakGet(known, self);
  return k ? {...(object(k.constraints) ? parse(quote(k.constraints)) : {})} : c;
});
around(Track, 'applyConstraints', (f, self, given) => {
  const k = weakGet(known, self);
  if (!k) return apply(f, self, given);
  return (async () => {
    const c = object(given[0]) ? copy(given[0], 0) : {__proto__: null}, sound = kindOf(self) === 'audio', w = wanted(c.facingMode);
    if (!sound && w.exact && !among(w.exact, k.camera.facing)) throw new Over('facingMode', '');
    await apply(f, self, [plain(c)]);
    k.constraints = c;
    if (!sound) return;
    const now = effects(c, 28);
    if (now !== k.effects) native(quote({__proto__: null, op: 'effects', effects: now}));
    k.effects = now;
  })();
});
around(D, 'getSupportedConstraints', (f, self, given) => {
  const s = apply(f, self, given);
  for (const e in EFFECTS) s[e] = true;
  return s;
});

// WebKit remembers previous grants and exposes device labels. Android WebView asks the app on every request.
if (state) {
  const nameOf = bound(describe(Status, 'name').get);
  define(Status, 'state', {__proto__: null, get: new Proxy(state.get, {__proto__: null, apply(f, self, given) {
    const s = apply(f, self, given), name = nameOf(self);
    return s === 'granted' && (name === 'camera' || name === 'microphone') ? 'prompt' : s;
  }})});
}
})
