// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

(value => {
'use strict';
const BINARY = {}, open = new Set(), tag = Object.prototype.toString;
const size = Object.getOwnPropertyDescriptor(ArrayBuffer.prototype, 'byteLength').get;
const buffer = v => {
  try {
    size.call(v);
    return true;
  } catch (e) {
    return false;
  }
};
const PLAIN = new Set(['Object', 'Arguments', 'Error', 'String', 'Number', 'Boolean']);
const HEX = c => (c < 16 ? '\\u000' : c < 256 ? '\\u00' : '\\u') + c.toString(16).toUpperCase();
const quote = s => '"' + s.toWellFormed().replace(/[\u0000-\u001f"\\<\u2028\u2029]/g, c => {
  switch (c) {
    case '\b': return '\\b';
    case '\f': return '\\f';
    case '\n': return '\\n';
    case '\r': return '\\r';
    case '\t': return '\\t';
    case '"': return '\\"';
    case '\\': return '\\\\';
    default: return HEX(c.charCodeAt(0));
  }
}) + '"';
const real = v => {
  if (Object.is(v, -0)) return '-0.0';
  if (Math.abs(v) >= 1e12) return v.toExponential();
  const s = String(v);
  return s.includes('.') || s.includes('e') ? s : s + '.0';
};
const order = (a, b) => {
  const x = [...a], y = [...b], n = Math.min(x.length, y.length);
  for (let i = 0; i < n; i++) if (x[i] !== y[i]) return x[i].codePointAt(0) - y[i].codePointAt(0);
  return x.length - y.length;
};
const convert = (v, depth) => {
  switch (typeof v) {
    case 'boolean': return String(v);
    case 'string': return quote(v);
    case 'number':
      if (!Number.isFinite(v)) return undefined;
      return v === (v | 0) && !Object.is(v, -0) ? String(v) : real(v);
    case 'object': break;
    default: return undefined;
  }
  if (v === null) return 'null';
  if (depth >= 100) return undefined;
  if (ArrayBuffer.isView(v) || buffer(v)) throw BINARY;
  const kind = tag.call(v).slice(8, -1);
  if (kind === 'Date') return real(Number.isNaN(+v) ? 0 : +v / 1000);
  if (kind === 'RegExp') return quote(String(v));
  if (open.has(v)) return 'null';
  const list = Array.isArray(v);
  if (!list && !PLAIN.has(kind)) return '{}';
  open.add(v);
  try {
    if (list) {
      const items = [];
      for (let i = 0; i < v.length; i++) items.push(member(v, i, depth) ?? 'null');
      return '[' + items.join(',') + ']';
    }
    const members = [];
    for (const key of Object.keys(v).sort(order)) {
      const text = member(v, key, depth);
      if (text !== undefined) members.push(quote(key) + ':' + text);
    }
    return '{' + members.join(',') + '}';
  } finally {
    open.delete(v);
  }
};
const member = (v, key, depth) => {
  let e;
  try {
    e = v[key];
  } catch (x) {
    return 'null';
  }
  return convert(e, depth + 1);
};
try {
  return convert(value, 0) ?? 'null';
} catch (e) {
  if (e === BINARY) return '';
  throw e;
}
})
