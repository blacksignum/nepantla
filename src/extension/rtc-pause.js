// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

(() => {
'use strict';
const g = globalThis, define = Object.defineProperty, describe = Object.getOwnPropertyDescriptor, E = HTMLMediaElement.prototype;
const {apply} = Reflect, {bind, call} = Function.prototype, bound = apply(bind, bind, [call]), {WeakRef: Ref, WeakSet: Weak} = g;
const read = (from, name) => {
  const d = from && describe(from, name);
  return d && d.get ? bound(d.get) : () => undefined;
};
const deref = bound(Ref.prototype.deref), has = bound(Weak.prototype.has), add = bound(Weak.prototype.add), pause = bound(E.pause);
const paused = read(E, 'paused'), muted = read(E, 'muted'), volume = read(E, 'volume'), source = read(E, 'srcObject'), tracks = read(E, 'audioTracks'), ready = read(E, 'readyState');
const count = read(g.AudioTrackList && AudioTrackList.prototype, 'length'), stream = read(g.MediaStream && MediaStream.prototype, 'id');
const all = read(NodeList.prototype, 'length'), shadow = read(Element.prototype, 'shadowRoot'), inDocument = bound(Document.prototype.querySelectorAll);
const inShadow = bound(DocumentFragment.prototype.querySelectorAll), page = document, known = new Weak();
let seen = [];
const calls = e => {
  try {
    return stream(source(e)) !== undefined;
  } catch {
    return false; // not a MediaStream
  }
};
const quiet = e => {
  try {
    const t = tracks(e);
    if (!paused(e) && !muted(e) && volume(e) > 0 && !calls(e) && (!t || count(t) !== 0 || ready(e) === 0)) pause(e);
  } catch {
    // A failure in one element must not prevent the others from pausing.
  }
};
const media = e => {
  try {
    paused(e);
    return true;
  } catch {
    return false;
  }
};
const within = (query, root) => {
  const heard = query(root, 'audio,video'), every = query(root, '*');
  for (let i = 0, n = all(heard); i < n; i++) quiet(heard[i]);
  for (let i = 0, n = all(every); i < n; i++) {
    const s = shadow(every[i]);
    if (s) within(inShadow, s);
  }
};
const live = () => {
  const old = seen;
  seen = [];
  for (let i = 0; i < old.length; i++) if (deref(old[i])) define(seen, seen.length, {__proto__: null, value: old[i], writable: true, enumerable: true, configurable: true});
};
let room = 32;
const silence = () => {
  for (let i = 0; i < seen.length; i++) {
    const e = deref(seen[i]);
    if (e) quiet(e);
  }
  within(inDocument, page);
};
define(E, 'play', {__proto__: null, value: new Proxy(E.play, {__proto__: null, apply(f, self, given) {
  const r = apply(f, self, given);
  if (media(self) && !has(known, self)) {
    add(known, self);
    if (seen.length >= room) {
      live();
      room = seen.length * 2 + 32;
    }
    define(seen, seen.length, {__proto__: null, value: new Ref(self), writable: true, enumerable: true, configurable: true});
  }
  return r;
}}), writable: true, enumerable: true, configurable: true});
return silence;
})()
