// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

((kit, tools) => {
'use strict';
const {transmit, say, codecs, made: track} = tools;
const {g, define, Track, setProto, wait: later} = kit, {document, performance: perf} = g;
const HEAD = 16, HEAD_IN = 24, RATE = 48000, BLOCK = 960, TWO32 = 4294967296;
const clock = () => Math.round((perf.timeOrigin + perf.now()) * 1000);
const after = (f, ms) => kit.apply(later, g, [f, ms]);

// The video worker runs in a separate scope. Keep all its dependencies inside this function.
const videoWorker = post => {
  const sends = new Map(), gets = new Map(), spare = new Map(), STEPS = [1, 4 / 3, 2, 8 / 3, 4], WINDOW = 5000000;
  const clock = () => Math.round((performance.timeOrigin + performance.now()) * 1000);
  const quiet = f => { try { f(); } catch (e) {} };
  // Map capture timestamps to the shared audio and video clock. Track the minimum observed delay and adjust
  // gradually as it increases.
  const follow = () => {
    let delay = null, last = 0;
    return t => {
      const d = clock() - t;
      delay = delay === null || d < delay || d - delay > 500000 ? d : delay + (d - delay) / 500;
      return last = Math.max(last + 1, Math.round(t + delay));
    };
  };
  const even = v => Math.max(2, Math.round(v / 2) * 2);
  // Minimum bitrate in bits per second for this resolution at 30 fps.
  const least = (w, h) => w * h * 0.6;

  const encoder = (s, e, i) => {
    const {pt, name} = s.codec, stamps = new Map(), one = e.encoder = {name, stamps, failed: false, config: '', bps: 0, changed: 0, real: null};
    one.real = new VideoEncoder({
      output(chunk) {
        const b = new ArrayBuffer(16 + chunk.byteLength), v = new DataView(b), key = chunk.type === 'key';
        const [stamp, began, black] = stamps.get(chunk.timestamp) || [clock(), clock(), true];
        stamps.delete(chunk.timestamp);
        v.setUint32(0, stamp % 4294967296, true);
        v.setUint32(4, stamp / 4294967296, true);
        v.setUint32(8, (key ? 1 : 0) | i << 8 | 255 << 16, true);
        v.setUint32(12, pt, true);
        chunk.copyTo(new Uint8Array(b, 16));
        post({is: 'out', t: s.t, i, key, black, w: e.w, h: e.h, ms: (clock() - began) / 1000, limit: e.limit, b}, [b]);
      },
      error() {
        if (e.encoder !== one) return;
        e.encoder = null;
        e.key = true;
        if (++e.errors > 5) post({is: 'broken', t: s.t, i});
      }
    });
    return one;
  };
  const drop = e => {
    const one = e.encoder;
    e.encoder = null;
    if (one) quiet(() => one.real.close());
  };
  const CODEC = {VP8: 'vp8', VP9: 'vp09.00.10.08', H264: 'avc1.42e01f'};
  const encode = (s, e, i, frame, stamp, again, black) => {
    if (!e.active || e.bps === 0 || e.errors > 5) return;
    const top = Math.min(e.bps ?? 1500000, e.maxBitrate || Infinity), scale = e.scaleResolutionDownBy || 1;
    const {displayWidth, displayHeight} = frame, w0 = displayWidth / scale, h0 = displayHeight / scale;
    let step = 0, rate = e.maxFramerate || Infinity;
    const enough = k => top >= least(w0 / STEPS[k], h0 / STEPS[k]) * (k < e.step ? 1.4 : 1);
    if (s.encodings.length === 1 && s.sharp) rate = Math.min(rate, Math.max(2, 30 * top / least(w0, h0)));
    else if (s.encodings.length === 1) while (step < STEPS.length - 1 && !enough(step)) step++;
    e.step = step;
    if (step === STEPS.length - 1 && !enough(step)) rate = Math.min(rate, 15);
    step = Math.min(STEPS.length - 1, step + e.slow);
    e.limit = e.slow ? 'cpu' : e.step ? 'bandwidth' : 'none';
    if (!again && !black && rate < 1000) {
      if (stamp < e.next - 5000) return;
      e.next = Math.max(e.next + 1000000 / rate, stamp);
    }
    const busy = e.encoder && e.encoder.real.encodeQueueSize > 1;
    if (!again && !black) load(e, stamp, busy);
    if (busy) return;
    const w = even(w0 / STEPS[step]), h = even(h0 / STEPS[step]);
    if (e.encoder && e.encoder.name !== s.codec.name) drop(e);
    const one = e.encoder || encoder(s, e, i);
    // Reconfigure for resolution changes or significant bitrate changes. Small bitrate changes can wait a second.
    const config = `${w} ${h}`, moved = Math.abs(top - one.bps) / (one.bps || 1);
    if (config !== one.config || moved > 0.15 || moved > 0.03 && stamp - one.changed > 1000000) {
      const c = {codec: CODEC[one.name], width: w, height: h, bitrate: Math.max(30000, Math.round(top)), latencyMode: 'realtime'};
      if (one.name === 'H264') c.avc = {format: 'annexb'};
      one.config = config;
      one.bps = top;
      one.changed = stamp;
      e.w = w;
      e.h = h;
      one.real.configure(c);
    }
    if (one.stamps.size > 60) one.stamps.clear();
    one.stamps.set(frame.timestamp, [stamp, clock(), black]);
    const key = e.key;
    e.key = false;
    one.real.encode(frame, {keyFrame: key});
  };
  // Reduce resolution when the encoder falls behind. Restore it gradually after sustained low frame loss.
  const load = (e, stamp, busy) => {
    e.seen++;
    if (busy) e.lost++;
    if (stamp - e.since < 2000000) return;
    const bad = e.lost / e.seen;
    if (e.seen > 5 && bad > 0.25 && e.slow < 3) {
      e.slow++;
      e.good = 0;
      e.recoveryWindows = Math.min(60, e.recoveryWindows * 2);
    } else if (bad < 0.02 && e.slow && ++e.good >= e.recoveryWindows) {
      e.slow--;
      e.good = 0;
    }
    e.seen = e.lost = 0;
    e.since = stamp;
  };
  const all = (s, frame, stamp, again, black) => {
    if (!s.codec) return;
    for (let i = 0; i < s.encodings.length; i++) {
      const e = s.encodings[i];
      if (again && !e.key) continue;
      try {
        encode(s, e, i, frame, stamp, again, black);
      } catch (x) {
        e.errors++;
        drop(e);
      }
    }
  };
  const take = (s, frame) => {
    if (!s.on || s.over) return frame.close();
    const stamp = s.follow(frame.timestamp ?? clock());
    s.w = frame.displayWidth;
    s.h = frame.displayHeight;
    s.at = stamp;
    all(s, frame, stamp, false, false);
    if (s.last) s.last.close();
    s.last = frame;
  };
  // A static source still needs to respond to keyframe requests.
  const again = s => {
    if (s.repeat || !s.on) return;
    s.repeat = setTimeout(() => {
      s.repeat = 0;
      if (s.over || !s.on || !s.last || !s.encodings.some(e => e.key)) return;
      const f = s.last.clone();
      all(s, f, Math.max(clock(), s.at + 1), true, false);
      f.close();
    }, 120);
  };
  // Send one black frame per second while the track is disabled.
  const dark = s => {
    clearTimeout(s.black);
    s.black = 0;
    if (s.on || s.over) return;
    quiet(() => {
      const canvas = new OffscreenCanvas(even(s.w || 320), even(s.h || 180)), t = clock();
      canvas.getContext('2d').fillRect(0, 0, canvas.width, canvas.height);
      const frame = new VideoFrame(canvas, {timestamp: t, alpha: 'discard'});
      all(s, frame, t, false, true);
      frame.close();
    });
    s.black = setTimeout(dark, 1000, s);
  };
  const read = async (s, track) => {
    let reader = null;
    try {
      reader = s.reader = new MediaStreamTrackProcessor({track}).readable.getReader();
      for (;;) {
        const {done, value} = await reader.read();
        if (done) break;
        if (s.reader !== reader || s.over) {
          value.close();
          break;
        }
        take(s, value);
      }
    } catch (e) {}
    if (s.reader === reader) s.reader = null;
    quiet(() => reader.cancel().catch(() => {}));
    quiet(() => track.stop());
  };
  const fresh = () => ({active: true, encoder: null, key: true, bps: null, step: 0, slow: 0, next: 0, seen: 0, lost: 0, since: 0, good: 0, recoveryWindows: 5,
    errors: 0, w: 0, h: 0, limit: 'none'});

  // Incoming video
  const need = r => {
    r.waiting = true;
    const n = clock();
    if (n - r.lastKeyframeRequest < 500000) return;
    r.lastKeyframeRequest = n;
    post({is: 'need', t: r.t});
  };
  const endDecoder = r => {
    const {decoder} = r;
    r.decoder = null;
    r.began.clear();
    if (decoder) quiet(() => decoder.close());
  };
  const hex = v => v.toString(16).padStart(2, '0');
  // Read the codec and dimensions from the keyframe. Recreate the decoder if the frame size changes.
  const describe = (name, b) => {
    if (name === 'VP8') return ['vp8', b.length > 9 ? [(b[6] | b[7] << 8) & 16383, (b[8] | b[9] << 8) & 16383] : []];
    if (name === 'VP9') {
      return ['vp09.00.10.08', b.length > 8 && !(b[0] & 4)
        ? [((b[4] & 15) << 12 | b[5] << 4 | b[6] >> 4) + 1, ((b[6] & 15) << 12 | b[7] << 4 | b[8] >> 4) + 1] : []];
    }
    for (let i = 0; i + 7 < b.length; i++) {
      if (b[i] || b[i + 1] || b[i + 2] !== 1 || (b[i + 3] & 31) !== 7) continue;
      let end = i + 4;
      while (end + 2 < b.length && (b[end] || b[end + 1] || b[end + 2] > 1)) end++;
      return [`avc1.${hex(b[i + 4])}${hex(b[i + 5])}${hex(b[i + 6])}`, [], String(b.subarray(i + 3, end))];
    }
    return ['avc1.42e01f', []];
  };
  const input = (r, name, b) => {
    const v = new DataView(b), stamp = v.getUint32(0, true) + v.getUint32(4, true) * 4294967296, flags = v.getUint32(8, true), key = !!(flags & 1);
    const data = new Uint8Array(b, 24), n = clock(), transit = n - stamp;
    r.bytes += data.length;
    r.received++;
    if (r.first === null || Math.abs(transit - r.base) > 10000000) {
      r.first = stamp - 1000000;
      r.base = r.low = transit;
      r.turn = n;
      r.mean = r.off = r.late = 0;
      r.delay = r.alone = transit;
      r.last = 0;
      if (r.coded.splice(0).length) r.waiting = true;
    }
    if (n - r.turn > WINDOW) {
      r.base = Math.min(r.low, transit);
      r.low = transit;
      r.turn = n;
    }
    r.low = Math.min(r.low, transit);
    r.base = Math.min(r.base, transit);
    // Estimate playout delay from the mean and twice the mean absolute deviation. Cap it at 300 ms.
    const over = Math.min(300000, transit - r.base);
    r.mean += (over - r.mean) / 16;
    r.off += (Math.abs(over - r.mean) - r.off) / 16;
    r.late = Math.min(300000, r.mean + 2 * r.off);
    r.common = !!(flags & 4);
    if (r.dead) return;
    const timestamp = r.last = Math.max(r.last + 1, stamp - r.first);
    r.coded.push({name, key, data, timestamp, arrived: n});
    const [old] = r.coded;
    if (n - Math.max(old.arrived, old.timestamp + r.first + r.delay) > 1000000) { // The decoder is over a second behind.
      r.dropped += r.coded.splice(0).length;
      endDecoder(r);
      return need(r);
    }
    feed(r);
  };
  // Keep frames compressed until they are close to display. A long playout delay would otherwise fill memory with
  // decoded pictures. An H.264 decoder may hold up to 16 of them, so one with nothing left to do gets more.
  const feed = r => {
    while (r.coded.length && (r.queue.length + r.began.size < 12 || !r.queue.length && !r.decoder?.decodeQueueSize && r.began.size < 24)) {
      const {name, key, data, timestamp, arrived} = r.coded.shift();
      if (r.waiting && !key) {
        r.dropped++;
        need(r);
        continue;
      }
      try {
        if (key) {
          const [codec, [codedWidth, codedHeight], set] = describe(name, data), size = set || `${codedWidth}x${codedHeight}`;
          if (!r.decoder || r.codec !== codec || size !== r.size) {
            endDecoder(r);
            const decoder = r.decoder = new VideoDecoder({output: f => shown(r, f), error() {
              if (r.decoder !== decoder) return;
              endDecoder(r);
              need(r);
            }});
            // Hardware decoders refuse a stream whose dimensions are missing.
            decoder.configure({codec, optimizeForLatency: true, ...codedWidth && codedHeight ? {codedWidth, codedHeight} : {}});
            r.codec = codec;
            r.size = size;
          }
          r.waiting = false;
          r.keys++;
        }
        r.began.set(timestamp, [arrived, clock()]);
        r.decoder.decode(new EncodedVideoChunk({type: key ? 'key' : 'delta', timestamp, data}));
      } catch (e) {
        endDecoder(r);
        need(r);
      }
    }
  };
  // Schedule frames using network delay and jitter, or synchronize them with audio when available.
  const shown = (r, frame) => {
    const n = clock(), [arrived, began] = r.began.get(frame.timestamp) || [n, n];
    // Some frames, such as VP8 reference frames, never leave the decoder.
    for (const t of r.began.keys()) if (t <= frame.timestamp) r.began.delete(t);
    if (r.dead || r.over) return frame.close();
    r.decoded++;
    r.spent += (n - began) / 1000;
    let delay = r.base + Math.max(r.late, r.least * 1000);
    r.alone += Math.max(-3000, Math.min(15000, delay - r.alone));
    if (r.common && r.sound !== null && r.sound > delay) delay = Math.min(r.sound, delay + 1000000);
    r.delay += Math.max(-3000, Math.min(15000, delay - r.delay));
    r.w = frame.displayWidth;
    r.h = frame.displayHeight;
    r.queue.push([frame, frame.timestamp + r.first + r.delay, arrived]);
    show(r);
  };
  const show = r => {
    if (r.timer) return;
    while (r.queue.length) {
      const [frame, due, arrived] = r.queue[0], left = (due - clock()) / 1000;
      if (left > 3) {
        r.timer = setTimeout(() => {
          r.timer = 0;
          show(r);
        }, left - 1);
        break;
      }
      r.queue.shift();
      r.waited += (clock() - arrived) / 1000;
      r.emitted++;
      if (r.writer) r.writer.write(frame).catch(() => dead(r));
      else post({is: 'frame', t: r.t, frame}, [frame]);
    }
    feed(r);
    const n = clock();
    if (n - r.lastStatsReport < 250000) return;
    r.lastStatsReport = n;
    const {t, decoded, dropped, keys, spent, waited, emitted, w, h, received, bytes, alone: delay, common} = r;
    post({is: 'seen', t, decoded, dropped, keys, spent, waited, emitted, w, h, received, bytes, delay, common});
  };
  // All clones have stopped. Release the video source.
  const dead = r => {
    r.dead = true;
    endDecoder(r);
    r.coded = [];
    r.queue.splice(0).forEach(([f]) => f.close());
  };

  return m => {
    const s = sends.get(m.t), r = gets.get(m.t);
    switch (m.do) {
      case 'send':
        sends.set(m.t, {t: m.t, on: false, over: false, follow: follow(), encodings: [], codec: null, last: null, reader: null, black: 0, repeat: 0, w: 0, h: 0, at: 0, sharp: false});
        break;
      case 'source': {
        if (!s) break;
        const {reader} = s;
        s.reader = null;
        if (reader) quiet(() => reader.cancel().catch(() => {}));
        if (s.last) s.last.close();
        s.last = null;
        s.follow = follow();
        for (const e of s.encodings) e.key = true;
        if (m.track) read(s, m.track);
        break;
      }
      case 'frame':
        if (s) take(s, m.frame);
        else m.frame.close();
        break;
      case 'set': {
        if (!s) break;
        const was = s.on;
        s.on = m.on;
        s.sharp = m.sharp;
        if (m.codec && (!s.codec || s.codec.pt !== m.codec.pt || s.codec.name !== m.codec.name)) {
          for (const e of s.encodings) {
            drop(e);
            e.key = true;
            e.errors = 0;
          }
          s.codec = m.codec;
        }
        while (s.encodings.length > m.encodings.length) drop(s.encodings.pop());
        for (let i = 0; i < m.encodings.length; i++) {
          const e = s.encodings[i] || (s.encodings[i] = fresh());
          if (m.encodings[i].active && !e.active) e.key = true;
          Object.assign(e, m.encodings[i]);
          // Restart the encoder when switching between live video and black frames.
          if (was !== s.on || !e.active) {
            drop(e);
            e.key = true;
          }
        }
        if (was && !s.on && s.last) {
          s.last.close();
          s.last = null;
        }
        if (!s.on && !s.black) dark(s);
        else if (s.on) again(s);
        break;
      }
      case 'rate':
        if (s && s.encodings[m.i]) {
          if (s.encodings[m.i].bps === 0 && m.bps) s.encodings[m.i].key = true;
          s.encodings[m.i].bps = m.bps;
          again(s);
        }
        break;
      case 'key':
        if (!s) break;
        for (let i = 0; i < s.encodings.length; i++) if (m.i === undefined || m.i === i) s.encodings[i].key = true;
        again(s);
        break;
      case 'end':
        if (!s) break;
        sends.delete(m.t);
        s.over = true;
        clearTimeout(s.black);
        clearTimeout(s.repeat);
        s.encodings.forEach(drop);
        if (s.last) s.last.close();
        if (s.reader) quiet(() => s.reader.cancel().catch(() => {}));
        break;
      case 'make': {
        const maker = new VideoTrackGenerator(), {track, writable} = maker;
        spare.set(m.id, {writable, writer: writable.getWriter()});
        post({is: 'made', id: m.id, track}, [track]);
        break;
      }
      case 'get': {
        const {writer, writable} = spare.get(m.id) || {writer: null, writable: null};
        spare.delete(m.id);
        // Keep the stream alive explicitly. The writer alone cannot prevent collection, which would hide the track's
        // end event.
        const one = {t: m.t, writer: writer || r && r.writer, writable: writable || r && r.writable, decoder: null, codec: '', size: '', waiting: true, lastKeyframeRequest: 0, first: null, base: 0, low: 0, turn: 0, late: 0, mean: 0, off: 0, least: 0,
          last: 0, delay: 0, alone: 0, common: false, sound: null, coded: [], began: new Map(), queue: [], timer: 0, lastStatsReport: 0, dead: false, over: false, decoded: 0, dropped: 0, keys: 0,
          spent: 0, waited: 0, emitted: 0, w: 0, h: 0, received: 0, bytes: 0};
        gets.set(m.t, one);
        if (writer) writer.closed.catch(() => {}).then(() => dead(one));
        break;
      }
      case 'in':
        if (r) input(r, m.name, m.b);
        break;
      case 'sound':
        if (r) r.sound = m.by;
        break;
      case 'least':
        if (r) r.least = m.ms;
        break;
      case 'pause':
        if (!r) break;
        r.waiting = true;
        endDecoder(r);
        r.coded = [];
        r.queue.splice(0).forEach(([f]) => f.close());
        break;
      case 'drop':
        if (!r) break;
        gets.delete(m.t);
        r.over = true;
        clearTimeout(r.timer);
        dead(r);
        if (r.writer) quiet(() => r.writer.close().catch(() => {}));
        break;
    }
  };
};

// Worker startup and main-thread fallback
const sends = new Map(), gets = new Map(), pool = [], makes = new Map();
let worker = null, inside = null, state = 'none', backlog = [], made = 0, whenReady = [];
const VIDEO_WORKER_SOURCE = `(${kit.apply(Function.prototype.toString, videoWorker, [])})`;
// Suppress the securitypolicyviolation event from the blob worker startup attempt.
const silence = e => {
  if (e.blockedURI === 'blob') e.stopImmediatePropagation();
};
let hushed = 0;
const hush = () => {
  if (!hushed++) g.addEventListener('securitypolicyviolation', silence, true);
  after(() => {
    if (!--hushed) g.removeEventListener('securitypolicyviolation', silence, true);
  }, 3000);
};
const settle = how => {
  if (state !== 'asked') return;
  state = how;
  if (how === 'here') {
    if (worker) worker.terminate();
    worker = null;
    inside = videoWorker((m, list) => heard(m));
  }
  const list = backlog, waiting = whenReady;
  backlog = [];
  whenReady = [];
  for (let i = 0; i < list.length; i++) toVideoWorker(list[i][0], list[i][1]);
  for (let i = 0; i < waiting.length; i++) waiting[i]();
};
const begin = () => {
  if (state !== 'none') return;
  state = 'asked';
  hush();
  try {
    const url = URL.createObjectURL(new Blob([`const h=${VIDEO_WORKER_SOURCE}((m,l)=>postMessage(m,l||[]));onmessage=e=>h(e.data);
postMessage({is:'hello',good:[typeof MediaStreamTrackProcessor,typeof VideoTrackGenerator,typeof VideoEncoder,typeof VideoDecoder].every(x=>x==='function')})`],
      {type: 'text/javascript'}));
    const one = worker = new Worker(url, {name: 'WebRTC'});
    one.onmessage = ({data}) => {
      if (worker !== one) return;
      if (data.is !== 'hello') return heard(data);
      URL.revokeObjectURL(url);
      settle(data.good ? 'there' : 'here');
    };
    one.onerror = e => {
      e.preventDefault();
      if (state === 'asked') settle('here');
    };
    after(() => settle('here'), 3000);
  } catch (e) {
    settle('here');
  }
};
const toVideoWorker = (m, list) => {
  if (state === 'there') worker.postMessage(m, list || []);
  else if (state === 'here') inside(m);
  else {
    backlog.push([m, list]);
    begin();
  }
};
const give = (t, buffer) => transmit(3, t, new Uint8Array(buffer));
const heard = m => {
  const s = sends.get(m.t), r = gets.get(m.t);
  switch (m.is) {
    case 'out': {
      if (!s) break;
      if (!m.black && !shows(s)) { // The track stopped or was disabled while the worker was processing the frame.
        refresh(s);
        break;
      }
      const c = s.counts[m.i] || (s.counts[m.i] = {frames: 0, keys: 0, spent: 0, w: 0, h: 0, limit: 'none', times: [],
        limits: {none: 0, cpu: 0, bandwidth: 0, other: 0}, at: perf.now(), turns: 0, bytes: 0, huge: 0});
      const n = perf.now(), size = m.b.byteLength - 16;
      c.limits[c.limit] += (n - c.at) / 1000;
      c.at = n;
      if (c.frames && size > 2.5 * c.bytes / c.frames) c.huge++;
      c.bytes += size;
      if (c.w && (c.w !== m.w || c.h !== m.h) && (c.limit !== 'none' || m.limit !== 'none')) c.turns++;
      c.frames++;
      if (m.key) c.keys++;
      c.spent += m.ms;
      c.w = m.w;
      c.h = m.h;
      c.limit = m.limit;
      c.times.push(perf.now());
      if (c.times.length > 120) c.times.splice(0, 60);
      give(m.t, m.b);
      break;
    }
    case 'need':
      if (r) say({__proto__: null, pc: r.pc, op: 'needkey', t: m.t});
      break;
    case 'seen':
      if (!r) break;
      r.times.push([perf.now(), m.decoded]);
      if (r.times.length > 5) r.times.shift();
      r.seen = m;
      if (m.common) for (const x of gets.values()) if (x.pc === r.pc && x.kind === 'audio') x.picture = m.delay;
      break;
    case 'made': {
      makes.delete(m.id);
      pool.push(m);
      const waiting = whenReady;
      whenReady = [];
      for (let i = 0; i < waiting.length; i++) waiting[i]();
      break;
    }
    case 'frame': {
      const sink = r && r.sink;
      if (sink && sink.canvas) {
        if (sink.canvas.width !== m.frame.displayWidth || sink.canvas.height !== m.frame.displayHeight) {
          sink.canvas.width = m.frame.displayWidth;
          sink.canvas.height = m.frame.displayHeight;
        }
        sink.paint.drawImage(m.frame, 0, 0);
      }
      m.frame.close();
      break;
    }
  }
};

// Local tracks
const enabledOf = kit.describe(Track.prototype, 'enabled'), stateOf = kit.describe(Track.prototype, 'readyState').get, watched = new WeakMap();
const isOn = track => kit.apply(enabledOf.get, track, []), isLive = track => kit.apply(stateOf, track, []) === 'live';
const shows = s => !!s.track && isOn(s.track) && isLive(s.track);
// Track changes to enabled and calls to stop() directly because neither triggers an event.
const watch = (track, s) => {
  let w = watched.get(track);
  if (!w) {
    const users = new Set(), {stop} = Track.prototype, news = () => users.forEach(refresh);
    w = {users, news};
    define(track, 'enabled', {__proto__: null, configurable: true, enumerable: true, get: () => isOn(track), set(v) {
      kit.apply(enabledOf.set, track, [v]);
      news();
    }});
    define(track, 'stop', {__proto__: null, configurable: true, writable: true, enumerable: false, value: {stop() {
      kit.apply(stop, track, []);
      news();
    }}.stop});
    track.addEventListener('ended', news);
    watched.set(track, w);
  }
  w.users.add(s);
};
const unwatch = (track, s) => {
  const w = watched.get(track);
  if (!w) return;
  w.users.delete(s);
  if (w.users.size) return;
  watched.delete(track);
  delete track.enabled;
  delete track.stop;
  track.removeEventListener('ended', w.news);
};
const nameOf = codec => codec && String(codec.mimeType).replace(/^.*\//, '').toUpperCase();
// Current sender configuration
const copy = (s, {sender: {codec, encodings}}) => {
  s.codec = codec && {__proto__: null, mimeType: codec.mimeType, payloadType: codec.payloadType, sdpFmtpLine: codec.sdpFmtpLine};
  s.encodings = [];
  for (let i = 0; i < encodings.length; i++) {
    const {active, maxBitrate, maxFramerate, scaleResolutionDownBy} = encodings[i];
    s.encodings[i] = {__proto__: null, active, maxBitrate, maxFramerate, scaleResolutionDownBy};
  }
};
const refresh = s => {
  if (s.over) return;
  if (s.kind === 'audio') return tune(s);
  const {encodings, codec} = s, name = nameOf(codec), hint = s.track.contentHint;
  toVideoWorker({do: 'set', t: s.t, on: shows(s), sharp: hint === 'detail' || hint === 'text', codec: codec && {pt: codec.payloadType || 0, name},
    encodings: encodings.map(e => ({active: e.active, maxBitrate: e.maxBitrate, maxFramerate: e.maxFramerate, scaleResolutionDownBy: e.scaleResolutionDownBy}))});
  if (!isLive(s.track)) unsource(s);
};
const unsource = s => {
  if (s.player) {
    s.player.over = true;
    s.player.video.srcObject = null;
    s.player.video.remove();
    s.player = null;
  }
  if (s.copy) toVideoWorker({do: 'source', t: s.t, track: null});
  s.copy = false;
};
// Without a worker reader, use a hidden video element as the frame source.
const play = s => {
  const video = document.createElement('video'), one = s.player = {video, over: false};
  video.muted = video.playsInline = true;
  video.srcObject = new kit.Media([s.track]);
  const next = () => video.requestVideoFrameCallback(() => {
    if (one.over || s.over) return;
    next();
    try {
      toVideoWorker({do: 'frame', t: s.t, frame: new VideoFrame(video, {timestamp: Math.round(perf.now() * 1000)})});
    } catch (e) {}
  });
  next();
  video.play().catch(() => {});
};
const source = s => {
  unsource(s);
  if (!isLive(s.track)) return;
  const {track} = s;
  // Wait for the worker's response before selecting the capture path.
  ready(() => {
    if (s.over || s.track !== track || s.copy || s.player) return;
    if (state !== 'there') return play(s);
    const copy = track.clone();
    s.copy = true;
    toVideoWorker({do: 'source', t: s.t, track: copy}, [copy]);
  });
};
const ready = f => {
  if (state === 'there' || state === 'here') return f();
  whenReady.push(f);
  begin();
};

// Audio
let context = null, module = null, sounds = 0;
const GESTURES = ['pointerup', 'touchend', 'click', 'keydown'];
// The audio context may remain suspended until the user interacts with the page.
const wake = () => {
  if (context && sounds && context.state !== 'running') context.resume().catch(() => {});
};
// A stopped context stops its clock too. Compare the clocks again after any change.
const changed = () => {
  for (const s of sends.values()) s.delay = null;
  wake();
};
const sound = () => {
  if (context) return context;
  context = new kit.AudioContext({sampleRate: RATE, latencyHint: 'interactive'});
  context.addEventListener('statechange', changed);
  for (let i = 0; i < GESTURES.length; i++) g.addEventListener(GESTURES[i], wake, true);
  return context;
};
const noise = by => {
  sounds += by;
  if (!context) return;
  if (sounds) wake();
  else context.suspend().catch(() => {});
};
const WORKLET = `registerProcessor('nepantla-capture',class extends AudioWorkletProcessor{constructor(){super();this.n=0;this.on=true;this.b=new Float32Array(1920);this.port.onmessage=()=>{this.on=false}}
process([i]){const l=i[0],r=i[1]||l;for(let k=0;k<128;k++){this.b[this.n]=l?l[k]:0;this.b[960+this.n]=r?r[k]:0;if(++this.n===960){this.port.postMessage([this.b,i.length>1,(currentFrame+k+1)/sampleRate],[this.b.buffer]);this.b=new Float32Array(1920);this.n=0}}return this.on}})`;
const loadCaptureWorklet = () => {
  if (module) return module;
  const c = sound();
  if (!c.audioWorklet) return module = Promise.reject(new TypeError('http'));
  hush();
  const url = URL.createObjectURL(new Blob([WORKLET], {type: 'text/javascript'}));
  return module = c.audioWorklet.addModule(url).finally(() => URL.revokeObjectURL(url));
};
const listen = s => {
  const c = sound(), {track} = s, input = s.input = c.createMediaStreamSource(new kit.Media([track]));
  s.delay = null;
  loadCaptureWorklet().then(() => {
    if (s.input !== input) return;
    const node = s.node = new AudioWorkletNode(c, 'nepantla-capture', {numberOfInputs: 1, numberOfOutputs: 1, channelCount: 2, channelCountMode: 'clamped-max'});
    node.port.onmessage = ({data: [b, two, end]}) => block(s, b.subarray(0, BLOCK), b.subarray(BLOCK), two, end);
    input.connect(node).connect(c.destination);
  }, () => {
    if (s.input !== input) return;
    const node = s.node = c.createScriptProcessor(2048, 2, 1);
    let b = new Float32Array(2 * BLOCK), n = 0, start = c.currentTime, least = 0, since = start;
    node.onaudioprocess = ({inputBuffer: i}) => {
      const l = i.getChannelData(0), r = i.numberOfChannels > 1 ? i.getChannelData(1) : l, size = l.length / RATE, now = c.currentTime;
      // The engine does not say when this buffer began. After a wait the last event is on time, so correct `start` once a second
      // by the smallest delay.
      if (now - since > 1) {
        start += least;
        since = now;
        least = Infinity;
      }
      const late = now - start - size;
      least = Math.min(least, late);
      // The engine has only two buffers and reuses this one after `size` seconds. Silence what it has already overwritten.
      const gone = (late - size) * RATE;
      for (let k = 0; k < l.length; k++) {
        b[n] = k < gone ? 0 : l[k];
        b[BLOCK + n] = k < gone ? 0 : r[k];
        if (++n < BLOCK) continue;
        block(s, b.subarray(0, BLOCK), b.subarray(BLOCK), true, start + (k + 1) / RATE);
        b = new Float32Array(2 * BLOCK);
        n = 0;
      }
      start += size;
    };
    input.connect(node).connect(c.destination);
  });
};
const deafen = s => {
  const {input, node} = s;
  s.input = s.node = null;
  if (input) input.disconnect();
  if (!node) return;
  node.disconnect();
  if (node.port) {
    node.port.onmessage = null;
    node.port.postMessage(0);
  } else node.onaudioprocess = null;
};
const parameter = (codec, name) => {
  const m = new RegExp(`(?:^|;)\\s*${name}=(\\d+)`, 'i').exec(codec && codec.sdpFmtpLine || '');
  return m ? +m[1] : null;
};
const ulaw = v => {
  const sign = v < 0 ? 0 : 128, x = Math.min(32635, Math.abs(v) * 32768 | 0) + 132, e = 24 - Math.clz32(x);
  return ~(sign ^ 128 | e << 4 | x >> e + 3 & 15) & 255;
};
const alaw = v => {
  const sign = v < 0 ? 0 : 128, x = Math.min(32767, Math.abs(v) * 32768 | 0) >> 4, e = x < 16 ? 0 : 28 - Math.clz32(x);
  return (sign | e << 4 | (e < 2 ? x : x >> e - 1) & 15) ^ 85;
};
const unlaw = (a, b) => {
  if (a) {
    b ^= 85;
    const e = b >> 4 & 7, m = (b & 15) << 4 | 8, v = e ? (m | 256) << e - 1 : m;
    return (b & 128 ? v : -v) / 32768;
  }
  b = ~b & 255;
  const v = ((b & 15) << 3 | 132) << (b >> 4 & 7);
  return (b & 128 ? 132 - v : v - 132) / 32768;
};
const packet = (s, bytes, stamp, level, pt) => {
  const b = new Uint8Array(HEAD + bytes.byteLength), v = new DataView(b.buffer);
  v.setUint32(0, stamp % TWO32, true);
  v.setUint32(4, stamp / TWO32, true);
  v.setUint32(8, 1 | (level < 50 ? 2 : 0) | level << 16, true);
  v.setUint32(12, pt, true);
  if (bytes.copyTo) bytes.copyTo(b.subarray(HEAD));
  else b.set(bytes, HEAD);
  transmit(3, s.t, b);
  s.packets++;
};
const tune = s => {
  const {codec, encodings: [e]} = s, name = nameOf(codec);
  if (s.encoder && (!codec || name !== 'OPUS')) closing(s);
  if (!codec || name !== 'OPUS' || !e.active) return;
  const two = parameter(codec, 'stereo') === 1, cap = Math.min(e.maxBitrate || Infinity, s.bps ?? Infinity, parameter(codec, 'maxaveragebitrate') || Infinity);
  const config = {codec: 'opus', sampleRate: RATE, numberOfChannels: two ? 2 : 1, bitrate: Math.min(510000, Math.max(6000, cap === Infinity ? two ? 64000 : 32000 : cap)),
    opus: {format: 'opus', frameDuration: BLOCK / RATE * 1000000, usedtx: parameter(codec, 'usedtx') === 1, useinbandfec: false, packetlossperc: 0}};
  const text = kit.quote(config);
  if (s.encoder && s.config === text) return;
  closing(s);
  s.config = text;
  s.two = two;
  const pt = codec.payloadType || 0, one = s.encoder = new AudioEncoder({
    output(chunk) {
      const [stamp, level] = s.stamps.get(chunk.timestamp) || [clock(), 127];
      s.stamps.delete(chunk.timestamp);
      if (s.encoder === one && (level === 127 || isOn(s.track))) packet(s, chunk, stamp, level, pt);
    },
    error() {
      if (s.encoder === one) s.encoder = null;
    }
  });
  one.configure(config);
};
const closing = s => {
  const {encoder} = s;
  s.encoder = null;
  s.stamps.clear();
  if (encoder && encoder.state !== 'closed') encoder.close();
};
// The page may get to a block long after `end`, its last sample's place in the context's clock. Date it by that clock, not by
// its arrival.
const block = (s, l, r, two, end) => {
  if (s.over) return;
  const t = s.frames / RATE * 1000000, time = clock() - (context.currentTime - end) * 1000000, e = s.encodings[0], {codec} = s, on = isOn(s.track);
  s.frames += BLOCK;
  if (s.delay === null) {
    s.delay = Math.round(time - t);
    s.least = Infinity;
    s.looks = s.ahead = 0;
  }
  // Date each block exactly 20 ms after the previous one: a remote receiver takes any other step for lost or late audio. Follow
  // the page's clock in whole blocks. Leave time out if the context falls behind, and leave a block out if it gets ahead. A late
  // measurement only adds to the difference, so use the smallest one in 5 seconds.
  s.least = Math.min(s.least, time - t - s.delay);
  if (++s.looks === 250) {
    if (Math.abs(s.least) > 30000) {
      s.ahead = Math.round(-s.least / 20000);
      s.delay -= s.ahead * 20000;
    }
    s.least = Infinity;
    s.looks = 0;
  }
  if (s.ahead > 0) return s.ahead--;
  // After a long stop of the page, such as a dialog, skip what is over 2 seconds old.
  if (context.currentTime - end > 2) return;
  const stamp = t + s.delay, name = nameOf(codec), mono = !s.two || name !== 'OPUS';
  if (!e.active || !codec) return;
  const data = mono ? new Float32Array(BLOCK) : new Float32Array(2 * BLOCK);
  let sum = 0;
  if (on) {
    if (mono) for (let i = 0; i < BLOCK; i++) data[i] = two ? (l[i] + r[i]) / 2 : l[i];
    else {
      data.set(l, 0);
      data.set(r, BLOCK);
    }
    for (let i = 0; i < data.length; i++) sum += data[i] * data[i];
    sum /= data.length;
  }
  s.level = Math.sqrt(sum);
  s.energy += sum * BLOCK / RATE;
  const level = sum > 0 ? Math.min(127, Math.max(0, Math.round(-10 * Math.log10(sum)))) : 127;
  if (name === 'PCMU' || name === 'PCMA') {
    const out = new Uint8Array(BLOCK / 6), law = name === 'PCMU' ? ulaw : alaw;
    for (let i = 0; i < out.length; i++) {
      let v = 0;
      for (let k = 0; k < 6; k++) v += data[i * 6 + k];
      out[i] = law(v / 6);
    }
    return packet(s, out, stamp, level, codec.payloadType || 0);
  }
  if (!s.encoder) tune(s);
  if (!s.encoder) return;
  const timestamp = Math.round(t);
  if (s.stamps.size > 100) s.stamps.clear();
  s.stamps.set(timestamp, [stamp, level]);
  const sound = new AudioData({format: 'f32-planar', sampleRate: RATE, numberOfFrames: BLOCK, numberOfChannels: mono ? 1 : 2, timestamp, data});
  s.encoder.encode(sound);
  sound.close();
};

// Reorder and decode incoming audio, then adjust its duration to keep playback synchronized. Schedule each block on
// a whole-frame boundary to avoid audible gaps.
const FADE = 240, WAKE = RATE / 40, FULL = RATE / 2;
const length = (name, b) => { // Measured in frames at 48 kHz.
  if (name !== 'OPUS') return b.length * 6;
  const c = b[0] >> 3, one = c < 12 ? [480, 960, 1920, 2880][c & 3] : c < 16 ? [480, 960][c & 1] : [120, 240, 480, 960][c & 3];
  return one * [1, 2, 2, b.length > 1 ? b[1] & 63 : 1][b[0] & 3];
};
const micro = frames => frames / RATE * 1000000;
const here = () => Math.round(context.currentTime * RATE);
const arrive = (r, body) => {
  const v = new DataView(body.buffer, body.byteOffset), at = v.getUint32(0, true) + v.getUint32(4, true) * TWO32, common = !!(v.getUint32(8, true) & 4);
  const name = payload(r, v.getUint32(12, true)), data = body.slice(HEAD_IN), level = v.getUint32(20, true), n = perf.now();
  r.source = {source: v.getUint32(16, true), level, stamp: at, at: perf.timeOrigin + n};
  r.received++;
  if (name !== 'OPUS' && name !== 'PCMU' && name !== 'PCMA' || !data.length || context.state !== 'running') return;
  // The sender's reports adjust the clock of `at`, the first one by a lot. That is neither lost nor late audio: move `skew` and
  // carry on from the last block.
  const last = r.wait.at(-1), step = at - r.skew - (last ? last.stamp + micro(last.frames) : r.next);
  if (r.next !== null && Math.abs(step) < (common === r.common ? 10000 : 2000000)) r.skew += step;
  r.common = common;
  const now = here(), stamp = at - r.skew, transit = now - stamp / 1000000 * RATE;
  if (r.next !== null && Math.abs(stamp - r.next) > 2000000) reset(r);
  if (r.base === null) {
    r.base = r.low = transit;
    r.turn = n;
  }
  if (n - r.turn > 5000) {
    r.base = Math.min(r.low, transit);
    r.low = transit;
    r.turn = n;
  }
  r.low = Math.min(r.low, transit);
  r.base = Math.min(r.base, transit);
  r.late = Math.max(r.late * 0.995, Math.min(FULL, transit - r.base));
  if (r.next !== null && stamp < r.next - 1000) {
    r.tardy++;
    return;
  }
  let i = r.wait.length;
  while (i && r.wait[i - 1].stamp > stamp) i--;
  if (i && r.wait[i - 1].stamp === stamp) return;
  r.wait.splice(i, 0, {stamp, name, data, frames: length(name, data)});
  drain(r);
};
const reset = r => {
  r.next = r.base = r.check = null;
  r.wait = [];
  r.order = [];
  r.dry = true;
  if (r.decoder) r.decoder.reset();
  r.set = false;
};
const drain = (r, checked = false) => {
  if (r.over || !context) return;
  for (;;) {
    const p = r.wait[0], left = r.at + r.ahead - here();
    if (!p) {
      // Fade the previous audio block to avoid a click when the next block is late.
      if (!r.dry && r.next !== null && left < WAKE && !r.ahead) {
        // After a busy spell the next packet may already be on its way to the page. Check once more with
        // half a block still to play. A real packet advances the queue and cancels this check.
        if (!checked && !r.hidden && left > BLOCK / 2) {
          const at = r.at;
          if (r.check !== at) {
            r.check = at;
            after(() => {
              if (r.check !== at) return;
              r.check = null;
              if (r.at === at) drain(r, true);
            }, (left - BLOCK / 2) * 1000 / RATE);
          }
          return;
        }
        if (r.hidden < 3 * BLOCK) {
          r.extra += BLOCK;
          lay(r, fake(r, BLOCK), true);
        } else r.dry = true;
      }
      return;
    }
    if (r.next === null || r.dry && r.wait.length) {
      r.next = p.stamp;
    }
    const gap = p.stamp - r.next;
    if (gap > 5000) {
      if (left > WAKE && r.wait.length < 25) return; // it may still come
      const lost = Math.max(0, Math.round(gap / 1000000 * RATE) - r.extra); // some was filled while waiting
      if (lost) r.order.push({hide: Math.min(lost, 5 * BLOCK)});
      r.ahead += Math.min(lost, 5 * BLOCK);
      r.next = p.stamp;
      if (!r.order.some(x => x.stamp !== undefined)) turn(r);
    }
    r.wait.shift();
    r.extra = 0;
    r.next = p.stamp + micro(p.frames);
    r.ahead += p.frames;
    r.order.push({stamp: p.stamp, frames: p.frames});
    if (p.name === 'OPUS') decode(r, p);
    else {
      const pcm = new Float32Array(p.frames), a = p.name === 'PCMA';
      for (let i = 0; i < p.data.length; i++) {
        const v = unlaw(a, p.data[i]);
        for (let k = 1; k < 7; k++) pcm[i * 6 + k - 1] = r.held + (v - r.held) * k / 6;
        r.held = v;
      }
      turn(r, p.stamp, [pcm, pcm]);
    }
  }
};
const decode = (r, p) => {
  try {
    if (!r.decoder || r.decoder.state === 'closed') {
      const one = r.decoder = new AudioDecoder({output(d) {
        if (r.decoder !== one || r.over) return d.close();
        const {numberOfFrames: n, numberOfChannels: c, timestamp} = d, l = new Float32Array(n), m = c > 1 ? new Float32Array(n) : l;
        if (d.format === 'f32') { // Preserve WebKit's sample format. Converting it in copyTo() leaks a block on each call.
          const both = new Float32Array(n * c);
          d.copyTo(both, {planeIndex: 0});
          for (let i = 0, k = 0; i < n; i++, k += c) {
            l[i] = both[k];
            if (c > 1) m[i] = both[k + 1];
          }
        } else {
          d.copyTo(l, {planeIndex: 0, format: 'f32-planar'});
          if (c > 1) d.copyTo(m, {planeIndex: 1, format: 'f32-planar'});
        }
        d.close();
        turn(r, timestamp, [l, m]);
      }, error() {
        if (r.decoder === one) reset(r);
      }});
      r.set = false;
    }
    if (!r.set) r.decoder.configure({codec: 'opus', sampleRate: RATE, numberOfChannels: 2});
    r.set = true;
    r.decoder.decode(new EncodedAudioChunk({type: 'key', timestamp: p.stamp, data: p.data}));
  } catch (e) {
    reset(r);
  }
};
// Match decoded blocks to the input sequence while preserving gaps for missing audio.
const turn = (r, stamp, pcm) => {
  while (r.order.length) {
    const x = r.order[0];
    if (x.hide) {
      r.order.shift();
      r.ahead -= x.hide;
      for (let n = x.hide; n > 0; n -= BLOCK) lay(r, fake(r, Math.min(n, BLOCK)), true);
      continue;
    }
    if (!pcm || x.stamp > stamp) return;
    r.order.shift();
    r.ahead -= x.frames;
    if (x.stamp < stamp) continue; // The decoder skipped this block.
    r.placed = stamp;
    lay(r, pcm, false);
    return;
  }
};
// Conceal missing audio by alternating reversed and forward copies of the last block, fading to silence.
const fake = (r, n) => {
  const out = [new Float32Array(n), new Float32Array(n)], last = r.past;
  for (let c = 0; last && c < 2; c++) {
    const from = last[c], size = from.length;
    for (let i = 0; i < n; i++) {
      const at = r.hidden + i, turn = at % (2 * size);
      out[c][i] = from[turn < size ? size - 1 - turn : turn - size] * Math.max(0, 1 - at / (3 * BLOCK));
    }
  }
  return out;
};
const lay = (r, pcm, hidden) => {
  const now = here();
  let size = pcm[0].length;
  const least = Math.max(r.target || 0, 0) * RATE / 1000;
  let goal = Math.min(FULL, Math.max(r.late + 2 * WAKE, 3 * BLOCK, least));
  if (r.common && r.picture !== null) {
    // Delay audio by up to 200 ms to keep it in sync with video.
    const slow = (r.picture + r.skew - (clock() - micro(now) + micro(r.base))) / 1000000 * RATE;
    goal = Math.max(goal, Math.min(slow, goal + RATE / 5));
  }
  if (r.at < now + 64) {
    if (!r.dry) r.breaks++;
    r.dry = true;
  }
  if (r.dry) {
    if (hidden) return;
    r.at = now + Math.max(BLOCK, Math.round(goal - (now - (r.placed / 1000000 * RATE + r.base))));
    r.dry = false;
    r.fade = true;
    r.hold = goal;
    r.speed = 1;
    r.phase = 0;
    r.tail = [new Float32Array(3), new Float32Array(3)];
  }
  // Compare the current playout delay against the target delay (`goal`).
  if (!hidden) {
    const held = r.at - (r.placed / 1000000 * RATE + r.base);
    r.hold += (held - r.hold) / 25;
    const off = r.hold - goal;
    if (off > FULL / 2 && quiet(pcm)) {
      r.hold -= size;
      r.skipped += size;
      return;
    }
    const cut = off > RATE / 8 ? period(pcm, off > FULL / 2 ? 0.5 : 0.9) : 0;
    if (cut) {
      pcm = shorten(pcm, cut);
      size -= cut;
      r.hold -= cut;
      r.skipped += cut;
    }
    // Limit normal speed adjustments to 0.5%. Allow up to 2% for larger timing errors.
    const most = Math.abs(off) > RATE / 8 && !cut ? 0.02 : 0.005;
    r.speed = Math.abs(off) < 96 ? 1 + off / RATE / 4 : 1 + Math.max(-most, Math.min(most, off / RATE / 2));
  }
  if (r.fade || r.hidden && !hidden) {
    const rest = fake(r, FADE);
    for (let c = 0; c < (pcm[0] === pcm[1] ? 1 : 2); c++) {
      for (let i = 0; i < FADE && i < size; i++) pcm[c][i] = (pcm[c][i] * i + (r.fade ? 0 : rest[c][i] * (FADE - i))) / FADE;
    }
    r.fade = false;
  }
  r.hidden = hidden ? r.hidden + size : 0;
  if (hidden) r.concealed += size;
  else r.past = pcm;
  r.total += size;
  const out = stretch(r, pcm), n = out[0].length;
  if (!n) return;
  const buffer = context.createBuffer(2, n, RATE), node = context.createBufferSource();
  buffer.copyToChannel(out[0], 0);
  buffer.copyToChannel(out[1], 1);
  node.buffer = buffer;
  node.connect(r.sink.node);
  node.onended = () => {
    r.nodes.delete(node);
    node.onended = null;
    node.disconnect();
    drain(r);
  };
  r.nodes.add(node);
  node.start(r.at / RATE);
  let sum = 0;
  for (let i = 0; i < n; i++) sum += out[0][i] * out[0][i];
  r.level = Math.sqrt(sum / n);
  r.energy += sum / RATE;
  r.jitterBufferDelay += (r.at - now) / RATE * n;
  if (!hidden && r.common && ++r.syncBlockCount % 10 === 0) {
    const by = clock() + micro(r.at - now) - r.placed - r.skew;
    for (const [t, x] of gets) if (x.kind === 'video' && x.pc === r.pc) toVideoWorker({do: 'sound', t, by});
  }
  r.at += n;
};
const quiet = pcm => pcm.every(x => {
  let sum = 0;
  for (let i = 0; i < x.length; i += 4) sum += x[i] * x[i];
  return sum / (x.length / 4) < 0.0001;
});
// Find the shift, up to half a block, at which the channels together best repeat themselves. Return 0 if they never repeat
// closely enough.
const period = ([left, right], least) => {
  const half = left.length >> 1, all = right === left ? [left] : [left, right];
  let best = least, found = 0;
  for (let by = 120; by <= half; by++) {
    let both = 0, one = 0, two = 0;
    for (const x of all) {
      for (let i = 0; i < half; i += 4) {
        const a = x[i], b = x[i + by];
        both += a * b;
        one += a * a;
        two += b * b;
      }
    }
    const match = both / Math.sqrt(one * two);
    if (match > best) {
      best = match;
      found = by;
    }
  }
  return found;
};
// Play a block sooner without changing its pitch by removing whole periods with a crossfade.
const shorten = (pcm, by) => {
  const cut = x => {
    const out = x.slice(by);
    for (let i = 0; i < by; i++) out[i] = (x[i] * (by - i) + out[i] * i) / by;
    return out;
  };
  const left = cut(pcm[0]);
  return [left, pcm[1] === pcm[0] ? left : cut(pcm[1])];
};
// Keep the last three samples so four-point interpolation can span block boundaries.
const stretch = (r, pcm) => {
  const size = pcm[0].length, {speed, tail} = r, all = [new Float32Array(size + 3), new Float32Array(size + 3)];
  for (let c = 0; c < 2; c++) {
    all[c].set(tail[c], 0);
    all[c].set(pcm[c], 3);
  }
  // Interpolate between the middle two samples of the four-sample window.
  let at = r.phase, n = 0;
  const most = Math.ceil((size - at) / speed) + 1, out = [new Float32Array(most), new Float32Array(most)];
  if (speed === 1 && at === 0) {
    out[0].set(all[0].subarray(1, size + 1));
    out[1].set(all[1].subarray(1, size + 1));
    n = size;
    at = size;
  } else {
    for (; at < size; at += speed, n++) {
      const i = Math.floor(at), f = at - i;
      for (let c = 0; c < 2; c++) {
        const x = all[c], a = x[i], b = x[i + 1], d = x[i + 2], e = x[i + 3];
        out[c][n] = b + f / 2 * (d - a + f * (2 * a - 5 * b + 4 * d - e + f * (3 * (b - d) + e - a)));
      }
    }
  }
  r.phase = at - size;
  for (let c = 0; c < 2; c++) tail[c].set(all[c].subarray(size, size + 3));
  return [out[0].subarray(0, n), out[1].subarray(0, n)];
};
const payload = (r, pt) => {
  if (!r.names || !r.names.has(pt)) {
    r.names = new Map();
    const list = r.codecs();
    for (let i = 0; i < list.length; i++) r.names.set(list[i].payloadType, nameOf(list[i]));
  }
  return r.names.get(pt);
};

// Interface to rtc.js
const TIMES = 1000, gone = new Map();
// Keep recent track statistics available for requests that complete after close().
const remember = (map, t, x) => {
  map.delete(t);
  gone.set(x, t);
  if (gone.size > 16) gone.delete(gone.keys().next().value);
};
const past = (map, t, side) => {
  if (map.has(t)) return map.get(t);
  let found;
  for (const [x, n] of gone) if (n === t && (side === 'send') === 'counts' in x) found = x;
  return found;
};
const real = {
  __proto__: null,
  // Create a receiver track before the first media frame arrives.
  empty(kind, R) {
    const sink = R.sink = {__proto__: null, node: null, canvas: null, paint: null, id: null};
    if (kind === 'audio') {
      sink.node = sound().createMediaStreamDestination();
      // Feed silence into the destination so media elements can start playback before the first audio packet
      // arrives.
      const still = context.createConstantSource();
      still.offset.value = 0;
      still.connect(sink.node);
      still.start();
      sink.still = still;
      return sink.node.stream.getAudioTracks()[0];
    }
    const one = pool.shift();
    if (one) {
      sink.id = one.id;
      return one.track;
    }
    const canvas = sink.canvas = document.createElement('canvas');
    canvas.width = canvas.height = 2;
    sink.paint = canvas.getContext('2d', {alpha: false});
    const track = canvas.captureStream().getVideoTracks()[0];
    setProto(track, Track.prototype);
    return track;
  },
  // Wait for the video tracks in the new description before calling go(), subject to a timeout.
  ready(want, go) {
    const missing = want - pool.length - makes.size;
    if (want <= 0 || state === 'here') return go();
    let called = false;
    const once = () => {
      if (called) return;
      if (state !== 'here' && (state !== 'there' || pool.length < want)) return void whenReady.push(once);
      called = true;
      go();
    };
    ready(() => {
      for (let i = 0; state === 'there' && i < missing; i++) {
        makes.set(++made, true);
        toVideoWorker({do: 'make', id: made});
      }
      once();
    });
    after(() => {
      if (!called) go();
      called = true;
    }, 2000);
  },
  attach(side, T) {
    const {t} = T;
    if (side === 'send') {
      const {kind, track} = T.sender;
      const s = {t, kind, track, codec: null, encodings: [], over: false, counts: [], copy: false, player: null, rates: [], input: null, node: null, encoder: null, config: '', two: false,
        stamps: new Map(), frames: 0, delay: null, least: 0, looks: 0, ahead: 0, bps: null, level: 0, energy: 0, packets: 0};
      copy(s, T);
      sends.set(t, s);
      watch(track, s);
      if (kind === 'audio') {
        noise(1);
        listen(s);
      } else {
        toVideoWorker({do: 'send', t});
        source(s);
      }
      return refresh(s);
    }
    const {receiver: R} = T, {kind, target} = R;
    const r = {pc: T.P.id, t, kind, target, codecs: () => codecs(T), over: false, names: null, sink: R.sink, seen: null, times: [], source: null, received: 0, picture: null, common: false, wait: [], order: [], ahead: 0,
      extra: 0, next: null, check: null, skew: 0, base: null, low: 0, turn: 0, late: 0, at: 0, dry: true, fade: false, hidden: 0, past: null, phase: 0, speed: 1, tail: null,
      hold: 0, placed: 0, syncBlockCount: 0, nodes: new Set(), decoder: null, set: false, held: 0, level: 0, energy: 0, concealed: 0, total: 0, tardy: 0, skipped: 0, breaks: 0, jitterBufferDelay: 0};
    track(R);
    r.sink = R.sink;
    gets.set(t, r);
    if (kind === 'audio') noise(1);
    else {
      toVideoWorker({do: 'get', t, id: r.sink.id});
      if (R.target) toVideoWorker({do: 'least', t, ms: R.target});
    }
  },
  detach(side, T) {
    const {t} = T;
    if (side === 'send') {
      const s = sends.get(t);
      if (!s) return;
      remember(sends, t, s);
      s.over = true;
      unwatch(s.track, s);
      if (s.kind === 'audio') {
        deafen(s);
        closing(s);
        noise(-1);
      } else {
        unsource(s);
        toVideoWorker({do: 'end', t});
      }
      return;
    }
    const r = gets.get(t);
    if (!r) return;
    remember(gets, t, r);
    r.over = true;
    if (r.kind === 'audio') {
      for (const node of r.nodes) {
        node.onended = null;
        node.stop();
        node.disconnect();
      }
      r.nodes.clear();
      if (r.decoder && r.decoder.state !== 'closed') r.decoder.close();
      if (T.stopped && r.sink && r.sink.still) r.sink.still.stop();
      noise(-1);
    } else toVideoWorker({do: T.stopped ? 'drop' : 'pause', t});
  },
  // The page replaced the sender's track or changed its encodings.
  change(T) {
    const s = sends.get(T.t);
    if (!s) return;
    if (s.track !== T.sender.track) {
      unwatch(s.track, s);
      s.track = T.sender.track;
      watch(s.track, s);
      if (s.kind === 'audio') {
        deafen(s);
        listen(s);
      } else source(s);
    }
    copy(s, T);
    refresh(s);
  },
  hint(T) {
    const r = gets.get(T.t), {kind, target} = T.receiver;
    if (!r) return;
    r.target = target;
    if (kind === 'video') toVideoWorker({do: 'least', t: T.t, ms: target || 0});
  },
  codec(T) {
    const s = sends.get(T.t);
    if (!s) return;
    copy(s, T);
    refresh(s);
  },
  keyframe(T, i) {
    if (T.sender.kind === 'video') toVideoWorker({do: 'key', t: T.t, i});
  },
  bitrate(T, bps, i) {
    const s = sends.get(T.t);
    if (!s) return;
    if (s.kind === 'video') return toVideoWorker({do: 'rate', t: T.t, i: i || 0, bps});
    // Avoid restarting the encoder for minor bitrate changes.
    if (s.bps !== null && Math.abs(bps - s.bps) < s.bps / 5) return;
    s.bps = bps;
    tune(s);
  },
  frame(t, body) {
    const r = gets.get(t);
    if (!r || body.length <= HEAD_IN) return;
    if (r.kind === 'audio') return arrive(r, body);
    const v = new DataView(body.buffer, body.byteOffset), name = payload(r, v.getUint32(12, true));
    r.source = {source: v.getUint32(16, true), level: 255, stamp: v.getUint32(0, true) + v.getUint32(4, true) * TWO32, at: perf.timeOrigin + perf.now()};
    if (name !== 'VP8' && name !== 'VP9' && name !== 'H264') return;
    const b = body.slice().buffer;
    toVideoWorker({do: 'in', t, name, b}, [b]);
  },
  sources(T) {
    const r = gets.get(T.t), x = r && r.source;
    if (!x || perf.timeOrigin + perf.now() - x.at > 10000) return [];
    const out = {timestamp: x.at, source: x.source, rtpTimestamp: Math.floor(x.stamp / 1000000 * (r.kind === 'audio' ? RATE : 90000)) % TWO32};
    if (r.kind === 'audio') out.audioLevel = x.level === 255 ? r.level : x.level === 127 ? 0 : Math.pow(10, -x.level / 20);
    return [out];
  },
  // Merge local statistics and remove the internal routing fields `t`, `side` and `encoding`.
  merge(list) {
    for (let i = 0; i < list.length; i++) {
      const o = list[i], {t, side, type, encoding} = o, s = past(sends, t, 'send'), r = past(gets, t, 'receive');
      delete o.t;
      delete o.side;
      delete o.encoding;
      if (side === 'send' && s) {
        const c = s.counts[encoding || 0], recent = c ? c.times.filter(x => perf.now() - x < TIMES).length : 0;
        if (type === 'media-source') {
          if (s.kind === 'audio') Object.assign(o, {audioLevel: s.level, totalAudioEnergy: s.energy, totalSamplesDuration: s.frames / RATE});
          else if (c) Object.assign(o, {width: c.w, height: c.h, frames: c.frames, framesPerSecond: recent});
        } else if (type === 'outbound-rtp' && c) {
          Object.assign(o, {framesEncoded: c.frames, keyFramesEncoded: c.keys, framesSent: c.frames, frameWidth: c.w, frameHeight: c.h, framesPerSecond: recent,
            totalEncodeTime: c.spent / 1000, qualityLimitationReason: c.limit, qualityLimitationDurations: {...c.limits},
            qualityLimitationResolutionChanges: c.turns, hugeFramesSent: c.huge, scalabilityMode: 'L1T1'});
        }
      } else if (side === 'receive' && r && type === 'inbound-rtp') {
        if (r.kind === 'audio') {
          Object.assign(o, {audioLevel: r.level, totalAudioEnergy: r.energy, totalSamplesDuration: r.total / RATE, totalSamplesReceived: r.total,
            concealedSamples: r.concealed, concealmentEvents: r.breaks, removedSamplesForAcceleration: r.skipped, jitterBufferDelay: r.jitterBufferDelay, jitterBufferEmittedCount: r.total});
        } else if (r.seen) {
          const x = r.seen, [a, b] = [r.times[0], r.times[r.times.length - 1]];
          Object.assign(o, {framesReceived: x.received, framesDecoded: x.decoded, keyFramesDecoded: x.keys, framesDropped: x.dropped, frameWidth: x.w, frameHeight: x.h,
            framesPerSecond: b[0] > a[0] ? Math.round((b[1] - a[1]) * 1000 / (b[0] - a[0])) : 0, totalDecodeTime: x.spent / 1000, jitterBufferDelay: x.waited / 1000,
            jitterBufferEmittedCount: x.emitted});
        }
      }
    }
    return list;
  },
  // Release the worker and audio context when the last connection closes.
  over() {
    if (sends.size || gets.size) return;
    if (worker) worker.terminate();
    worker = inside = null;
    state = 'none';
    backlog = [];
    whenReady = [];
    makes.clear();
    for (let i = 0; i < pool.length; i++) pool[i].track.stop();
    pool.length = 0;
    if (!context) return;
    context.removeEventListener('statechange', changed);
    for (let i = 0; i < GESTURES.length; i++) g.removeEventListener(GESTURES[i], wake, true);
    context.close().catch(() => {});
    context = module = null;
    sounds = 0;
  }
};
return real;
})
