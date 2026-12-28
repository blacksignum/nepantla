// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

((tell, describe, note) => {
'use strict';
const LOOK = 0, SCROLL = 1, FINGER = 2, NATURAL = 3, AGAIN = 4, LEAVE = 5, PART = 6, BACK = 7, ABOVE = 8, COUNT = 9;
const CAUGHT = 0, BEYOND = 1, TOUCHED = 2, ASK_ABOVE = 3, RELEASED = 4, TAKEN = 5, COUNTED = 6, FLING = 100, LINGER = 300, SLOP = 8, FRAMES = 240, NEAR = 4, CHANGE = 8, LONGEST = 4096;
const ELEMENT = 1, DOCUMENT = 9, FRAGMENT = 11;
const WHOLE = ':root:is(*,#a#a#a)', FREE = `${WHOLE},${WHOLE}>body{height:fit-content!important;min-height:0!important}`;
const STILL = `${WHOLE}{overflow:hidden!important}`;
const passive = {capture: true, passive: true}, active = {capture: true, passive: false}, main = window === top;

const getter = (owner, name) => {
    const get = Object.getOwnPropertyDescriptor(owner.prototype, name).get;
    return e => Reflect.apply(get, e, []);
};
const [kind, parent, owner] = ['nodeType', 'parentNode', 'ownerDocument'].map(name => getter(Node, name));
const [root, body, head, scrolling, state, view] = ['documentElement', 'body', 'head', 'scrollingElement', 'readyState', 'defaultView']
    .map(name => getter(Document, name));
const slot = getter(Element, 'assignedSlot'), host = getter(ShadowRoot, 'host');
const up = n => {
    if (kind(n) === DOCUMENT) return view(n)?.frameElement;
    return kind(n) === ELEMENT && slot(n) || parent(n) || (kind(n) === FRAGMENT ? host(n) : null);
};
const scroller = d => scrolling(d) || root(d);
const start = (s, across, down) => {
    const sideways = !s.writingMode.startsWith('horizontal'), back = s.direction === 'rtl';
    const left = sideways ? s.writingMode.endsWith('-rl') : back, top = sideways && back !== (s.writingMode === 'sideways-lr');
    return [left ? Math.max(0, across) : 0, top ? Math.max(0, down) : 0];
};
const plain = s => s.direction === 'ltr' && s.writingMode === 'horizontal-tb';
const edge = d => {
    const area = view(d).visualViewport, page = scroller(d), flow = [root(d), body(d)].map(n => n && getComputedStyle(n)).find(s => s && !plain(s));
    return flow ? start(flow, page.scrollWidth - area.width * area.scale, page.scrollHeight - area.height * area.scale) : [0, 0];
};

const free = /auto|scroll/, fixed = /visible|clip/, stops = /contain|none/;
const flat = /^(inline|ruby|ruby-text|table-(row|column|header|footer)(-group)?)$/, drawn = /^(img|canvas|svg)$/;
const own = n => {
    const d = owner(n), page = root(d);
    if (n === page || n !== body(d)) return n !== page;
    const s = getComputedStyle(page);
    return !(s.overflowX === 'visible' && s.overflowY === 'visible');
};
const allowed = from => {
    let x = true, y = true, pinch = true, across = true, down = true;
    for (let n = from; n; n = up(n)) {
        if (kind(n) === DOCUMENT) across = down = false;
        if (kind(n) !== ELEMENT) continue;
        const s = getComputedStyle(n), action = s.touchAction || 'auto';
        if (action !== 'auto' && action !== 'manipulation' && (!flat.test(s.display) || drawn.test(n.localName))) {
            if (across) x &&= /pan-(x|left|right)/.test(action);
            if (down) y &&= /pan-(y|up|down)/.test(action);
            pinch &&= action.includes('pinch-zoom');
        }
        if (!own(n)) continue;
        across &&= !free.test(s.overflowX);
        down &&= !free.test(s.overflowY);
    }
    return [x, y, pinch];
};
const room = (at, size, all, by) => by < 0 ? at > 1 : at + size < all - 1;
const goes = (from, dx, dy) => {
    const pick = (x, y) => dx ? x : y, by = dx || dy;
    let last = from;
    for (let n = from; n; n = up(n)) {
        last = n;
        if (kind(n) === DOCUMENT) {
            const area = view(n).visualViewport, page = scroller(n), [left, top] = edge(n);
            if (room(pick(area.pageLeft + left, area.pageTop + top), pick(area.width, area.height), pick(page.scrollWidth, page.scrollHeight), by)) return true;
        } else if (kind(n) === ELEMENT && own(n)) {
            const s = getComputedStyle(n);
            if (fixed.test(s.overflowX)) continue;
            const [left, top] = start(s, n.scrollWidth - n.clientWidth, n.scrollHeight - n.clientHeight);
            if (free.test(pick(s.overflowX, s.overflowY))
                && room(pick(n.scrollLeft + left, n.scrollTop + top), pick(n.clientWidth, n.clientHeight), pick(n.scrollWidth, n.scrollHeight), by)) return true;
            if (stops.test(pick(s.overscrollBehaviorX, s.overscrollBehaviorY))) return true;
        }
    }
    return kind(last) === DOCUMENT && view(last) !== window.top ? null : false;
};

let fingers = false, dragged = null, flying = null, moved = 0, freed = -FLING, seen = '', back = null;
let rule = null, first = null, block = null, last = null, told = '', asked = false, slid = false, touches = 0, took = -1;
const box = target => kind(target) === DOCUMENT ? scroller(target) : target;
const spot = target => `${box(target)?.scrollLeft} ${box(target)?.scrollTop}`;
const still = target => {
    const e = box(target), [x, y] = [e.scrollLeft, e.scrollTop];
    for (const by of [1, -1, 0]) e.scrollTo({left: x + by, top: y + by, behavior: 'instant'});
};
const press = at => {
    if (flying?.isConnected && (at - moved < FLING || spot(flying) !== seen)) {
        still(flying);
        note(CAUGHT, performance.now() - at, 0);
    }
    flying = dragged = null;
    fingers = true;
};
const release = drags => {
    flying = dragged;
    moved = performance.now();
    freed = drags ? moved : -FLING;
    fingers = false;
};
const scrolled = e => {
    const now = performance.now();
    if (fingers) dragged = e.target;
    else if (now - freed < FLING) flying = e.target;
    else if (flying !== e.target) return;
    else if (now - moved > LINGER) flying = null;
    moved = now;
    seen = spot(e.target);
};
const began = e => {
    if (!e.isTrusted || e.touches.length !== 1) return;
    if (!main) press(e.timeStamp);
    back = block = null;
    asked = true;
    slid = false;
    told = '';
    rule = allowed(e.composedPath()[0]);
    first = last = [e.touches[0].screenX, e.touches[0].screenY];
};
const pull = (e, was) => {
    const [x, y] = [was[0] - last[0], was[1] - last[1]], side = Math.abs(x) > Math.abs(y);
    const [dx, dy] = side ? [Math.sign(x), 0] : [0, Math.sign(y)], now = `${dx} ${dy}`;
    if (!dx && !dy || now === told) return;
    const more = goes(e.composedPath()[0], dx, dy);
    if (more) return;
    setTimeout(() => {
        if (e.defaultPrevented) return;
        told = now;
        note(more === null ? ASK_ABOVE : BEYOND, dx, dy);
    });
};
const slides = e => {
    if (!e.isTrusted) return;
    if (asked) {
        asked = false;
        setTimeout(note, 0, TOUCHED, 0, 0);
    }
    if (!rule) return;
    const t = e.touches[0], was = last, [dx, dy] = [Math.abs(t.screenX - first[0]), Math.abs(t.screenY - first[1])];
    last = [t.screenX, t.screenY];
    slid ||= Math.hypot(dx, dy) > SLOP;
    if (rule.includes(false)) {
        const [x, y, pinch] = rule;
        if (block === null || e.touches.length > 1) block = e.touches.length > 1 ? !pinch : dx > dy ? !x : !y;
        if (block && e.cancelable) e.preventDefault();
    }
    if (e.touches.length === 1) pull(e, was);
};
const ended = e => {
    if (e.isTrusted && !e.touches.length) release(slid);
};
const kept = e => {
    if (!e.isTrusted) return;
    if (e.type === 'touchstart' && e.touches.length === 1) touches++;
    const now = touches;
    if (took !== now) setTimeout(() => {
        if (took === now || !e.defaultPrevented) return;
        took = now;
        note(TAKEN, 0, 0);
    });
};
const lifted = e => {
    if (e.isTrusted) note(RELEASED, 0, 0);
};
const listen = () => {
    addEventListener('touchstart', began, passive);
    addEventListener('touchmove', slides, active);
    addEventListener('scroll', scrolled, passive);
    for (const name of ['touchstart', 'touchmove', 'touchend']) addEventListener(name, kept, passive);
    addEventListener('mouseup', lifted, passive);
    if (!main) for (const name of ['touchend', 'touchcancel']) addEventListener(name, ended, passive);
};
listen();
new MutationObserver(listen).observe(document, {childList: true});
if (!main) return;

const area = visualViewport, sheet = new CSSStyleSheet();
let said = '', meta = null, serial = 0, turn = 0, natural = false, sample = null, share = 0, hint = 0, base = 0, over = 0;
let part = null, placed = 0, worn = '', nodes = [];

const dress = () => {
    const css = (natural ? FREE : '') + (part ? STILL : '');
    if (!css && !worn) return;
    if (css !== worn) sheet.replaceSync(worn = css);
    const list = document.adoptedStyleSheets, on = list.includes(sheet);
    if (css && !on) document.adoptedStyleSheets = [...list, sheet];
    else if (!css && on) document.adoptedStyleSheets = list.filter(s => s !== sheet);
};
const go = (x, y) => {
    const [left, top] = edge(document), to = {top: Math.round(y - top), behavior: 'instant'};
    if (x !== null) to.left = Math.round(x - left);
    scrollTo(to);
};
const tall = page => {
    const box = root(document).getBoundingClientRect().height, window = area.height * area.scale;
    if (box !== base) [base, over] = [box, 0];
    if (page.scrollHeight > window + 1) over = page.scrollHeight;
    const now = Math.max(box, over);
    if (sample && !part && Math.abs(window - sample[1]) >= CHANGE) {
        const grown = (now - sample[0]) / (window - sample[1]), near = grown > 0.02 && grown < 1.05 ? Math.min(grown, 1) : 0;
        if (Math.abs(near - hint) < 0.02) share = near;
        hint = near;
    }
    const first = !sample;
    sample = [now, window];
    if (first && window > 4 * CHANGE && Math.abs(now - window) <= 1) return window / 2;
    return Math.max(0, now - share * window);
};
const viewport = () => {
    let text = null, mobile = false;
    for (const m of Document.prototype.getElementsByTagName.call(document, 'meta')) {
        const name = (m.getAttribute('name') || '').toLowerCase(), content = m.getAttribute('content') || '';
        if (name === 'viewport') text = content;
        else if (name === 'mobileoptimized' || name === 'handheldfriendly' && /^\s*true\s*$/i.test(content)) mobile = true;
    }
    return (text ?? (mobile ? 'width=device-width' : '')).slice(0, LONGEST);
};
const wait = now => {
    if (now.left !== undefined) return;
    now.left = FRAMES;
    const next = () => requestAnimationFrame(() => {
        if (part !== now || placed === now.id) return;
        look(false);
        if (placed !== now.id && --now.left > 0) next();
    });
    next();
};
const frames = (count, then) => requestAnimationFrame(() => count > 1 ? frames(count - 1, then) : then());
const settle = () => {
    const now = part;
    if (!now) return;
    const off = Math.abs(area.pageTop + edge(document)[1] - now.top) >= 1;
    if (placed !== now.id && !now.ready) {
        if (Math.abs(innerHeight - now.height) > NEAR) {
            now.grows = true;
            return wait(now);
        }
        if (!now.grows) {
            if (off) go(null, now.top);
            if (!now.counted) {
                now.counted = true;
                frames(2, () => {
                    if (part !== now) return;
                    now.ready = true;
                    look(false);
                });
            }
            return;
        }
    }
    if (off) go(null, now.top);
    placed = now.id;
};
const look = force => {
    const page = scroller(document);
    if (!page || !body(document) && state(document) === 'loading') return;
    dress();
    const text = viewport();
    if (text !== meta) {
        const [way] = performance.getEntriesByType('navigation');
        describe(text, meta === null, !!way && way.type !== 'navigate');
        meta = text;
        force = true;
    }
    settle();
    if (back && (page.scrollHeight - area.height > back[1] - 1 || state(document) === 'complete')) {
        const to = back;
        back = null;
        go(...to);
    }
    const [left, top] = edge(document);
    const all = [area.pageLeft + left, area.pageTop + top, area.scale, page.scrollWidth, natural ? tall(page) : page.scrollHeight];
    const now = [...all, turn, placed].join();
    if (!force && now === said) return;
    said = now;
    tell(...all, serial, turn, placed);
};

const act = (mode, x, y, n) => {
    if (mode === FINGER) return x ? press(performance.now() - y) : release(!!y);
    if (mode === ABOVE) return goes(document, x, y) ? undefined : note(BEYOND, x, y);
    if (mode === LEAVE) return Document.prototype.exitFullscreen.call(document);
    if (mode === COUNT) return requestAnimationFrame(() => {
        note(COUNTED, n, 1);
        frames(2, () => note(COUNTED, n, 0));
    });
    if (mode === LOOK) turn = n;
    if (mode === BACK && history.scrollRestoration !== 'manual') back = [x, y];
    if (mode === SCROLL) {
        serial = n;
        back = null;
        if (root(document)) go(x, y);
    }
    if (mode === NATURAL) {
        natural = !!x;
        sample = null;
        share = hint = over = 0;
    }
    if (mode === PART) {
        part = n ? {id: n, height: x, top: y} : null;
        placed = 0;
    }
    if (mode === AGAIN) meta = null;
    look(mode !== LOOK);
};
Object.defineProperty(globalThis, 'nepantlaView', {value: act});

const later = e => {
    if (e.type !== 'scroll' || e.target === document || e.target === area) look(false);
};
const boxes = new ResizeObserver(() => look(false)), tags = new MutationObserver(() => look(false));
const follow = () => {
    for (const name of ['scroll', 'resize', 'load']) addEventListener(name, later, passive);
    for (const name of ['scroll', 'resize']) area.addEventListener(name, later, passive);
    const [page, inner, top] = [root, body, head].map(get => get(document));
    if (page) born.observe(page, {childList: true});
    if (page !== nodes[0] || inner !== nodes[1] || top !== nodes[2]) {
        nodes = [page, inner, top];
        boxes.disconnect();
        tags.disconnect();
        for (const e of [page, inner]) if (e) boxes.observe(e);
        if (top) tags.observe(top, {childList: true, subtree: true, attributes: true, attributeFilter: ['content']});
    }
    look(false);
};
const born = new MutationObserver(follow);
born.observe(document, {childList: true});
follow();
})
