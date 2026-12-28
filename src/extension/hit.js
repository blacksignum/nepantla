// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

((tell, mode, x, y, ended) => {
'use strict';
const POINT = 1, FOCUS = 2, WATCH = 3, NOTE = 4, HELD = 6, MENU = 7, RAISED = 8, EDITABLE = 1, UNSURE = 2, BLIND = 4, ELEMENT = 1, FRAGMENT = 11, MAX_URL = 2 * 1024 * 1024, DRAG = 500;
const call = Reflect.apply;
const getter = (owner, name) => {
    const get = Object.getOwnPropertyDescriptor(owner.prototype, name).get;
    return e => call(get, e, []);
};
const method = (owner, name) => {
    const f = owner.prototype[name];
    return (e, ...given) => call(f, e, given);
};
const attribute = method(Element, 'getAttribute'), attributeOf = method(Element, 'getAttributeNS'), has = method(Element, 'hasAttribute');
const tags = method(Element, 'getElementsByTagName'), matches = method(Element, 'matches'), box = method(Element, 'getBoundingClientRect');
const local = getter(Element, 'localName'), space = getter(Element, 'namespaceURI'), root = getter(Element, 'shadowRoot');
const slot = getter(Element, 'assignedSlot'), left = getter(Element, 'clientLeft'), top = getter(Element, 'clientTop');
const child = getter(Node, 'firstChild'), kind = getter(Node, 'nodeType'), parent = getter(Node, 'parentNode'), owner = getter(Node, 'ownerDocument'), base = getter(Node, 'baseURI');
const host = getter(ShadowRoot, 'host'), images = getter(Document, 'images');
const type = getter(HTMLInputElement, 'type'), content = getter(HTMLElement, 'isContentEditable');
const inside = {iframe: getter(HTMLIFrameElement, 'contentDocument'), frame: getter(HTMLFrameElement, 'contentDocument')};
const address = {a: getter(HTMLAnchorElement, 'href'), area: getter(HTMLAreaElement, 'href'), img: getter(HTMLImageElement, 'src'),
    input: getter(HTMLInputElement, 'src'), object: getter(HTMLObjectElement, 'data'), embed: getter(HTMLEmbedElement, 'src')};
const chosen = getter(HTMLImageElement, 'currentSrc');
const at = [method(Document, 'elementFromPoint'), method(ShadowRoot, 'elementFromPoint')];
const active = [getter(Document, 'activeElement'), getter(ShadowRoot, 'activeElement')];

const element = n => !!n && kind(n) === ELEMENT;
const html = (e, ...names) => space(e) === 'http://www.w3.org/1999/xhtml' && (!names.length || names.includes(local(e)));
const svg = (e, name) => space(e) === 'http://www.w3.org/2000/svg' && local(e) === name;
const up = n => element(n) && slot(n) || parent(n) || (kind(n) === FRAGMENT ? host(n) : null);
const fits = s => s.length > MAX_URL ? '' : s;
const reference = e => {
    const a = attribute(e, 'href') ?? attributeOf(e, 'http://www.w3.org/1999/xlink', 'href');
    if (a === null) return '';
    try { return new URL(a, base(e)).href; } catch (x) { return a; }
};
const href = e => {
    if (html(e, 'a', 'area')) return has(e, 'href') ? fits(address[local(e)](e)) : '';
    return svg(e, 'a') ? fits(reference(e)) : '';
};
const source = (e, name = 'src') => attribute(e, name) ? fits(address[local(e)](e)) : '';
const picture = e => {
    if (html(e, 'img')) return fits(chosen(e)) || source(e);
    if (html(e, 'input')) return type(e) === 'image' ? source(e) : '';
    if (html(e, 'object', 'embed')) return /^image\//i.test(attribute(e, 'type') || '') ? source(e, local(e) === 'object' ? 'data' : 'src') : '';
    if (html(e, 'area')) {
        let map = parent(e);
        while (map && !(element(map) && html(map, 'map'))) map = parent(map);
        const name = map && (attribute(map, 'name') || attribute(map, 'id'));
        const user = name && Array.from(images(owner(e))).find(i => (attribute(i, 'usemap') || '').replace(/^[^#]*#/, '') === name);
        return user ? picture(user) : '';
    }
    return svg(e, 'image') ? fits(reference(e)) : '';
};
const first = e => {
    const image = tags(e, 'img')[0];
    return image && html(image) ? source(image) : '';
};
const field = e => html(e, 'textarea') || html(e, 'input') && /^(text|password|search|email|url|tel|number)$/.test(type(e));
const writes = e => {
    if (field(e)) return !matches(e, ':disabled') && !has(e, 'readonly');
    if (html(e, 'input')) return false;
    while (element(e) && !html(e)) e = parent(e);
    return element(e) && content(e);
};
const hosts = e => html(e) && /-|^(article|aside|blockquote|body|div|footer|h[1-6]|header|main|nav|p|section|span)$/.test(local(e)); // may have a root
const pointed = e => {
    const image = picture(e);
    let n = e, link = '';
    // A closed shadow root exposes only its host, which can look like an empty element or a wrapper around light DOM
    // content.
    let hidden = html(e, 'object', 'embed') || hosts(e) && !child(e);
    while (n && !(link = element(n) ? href(n) : '')) {
        hidden ||= element(n) && html(n) && local(n).includes('-') && !root(n);
        n = up(n);
    }
    tell(POINT, link, image || (link ? first(n) : ''), (writes(e) ? EDITABLE : 0) | (hidden ? UNSURE : 0));
};
const focused = e => {
    const link = href(e), image = first(e), editable = writes(e) || /^textbox$/i.test(attribute(e, 'role') || '');
    // For a closed shadow root, report its host as the focus target.
    if (!link && !image && !editable && !root(e) && !has(e, 'tabindex')
        && hosts(e)) return tell(FOCUS, '', '', BLIND);
    tell(FOCUS, link, image, editable ? EDITABLE : 0);
};
const changed = e => {
    const s = getComputedStyle(e);
    return ['transform', 'translate', 'scale', 'rotate', 'perspective', 'offsetPath'].some(k => (s[k] || 'none') !== 'none')
        || (s.zoom || '1') !== '1';
};
const kept = name => Object.getOwnPropertyDescriptor(globalThis, name)?.value;
const keep = (name, value) => Object.defineProperty(globalThis, name, {value, configurable: true});
const arm = w => {
    const end = kept('nepantlaEnded');
    if (!end) return;
    for (const name of ['pointerdown', 'click', 'dblclick']) w.addEventListener(name, end, true);
    for (const name of ['pointerup', 'touchmove', 'touchend', 'wheel']) w.addEventListener(name, end, {capture: true, passive: true});
};
const lost = e => {
    e.stopImmediatePropagation();
    const same = {bubbles: true, composed: true, view: e.view};
    for (const k of ['screenX', 'screenY', 'clientX', 'clientY', 'pointerId', 'pointerType', 'isPrimary', 'touches', 'targetTouches', 'changedTouches',
        'ctrlKey', 'shiftKey', 'altKey', 'metaKey']) if (k in e) same[k] = e[k];
    e.composedPath()[0].dispatchEvent(e.type === 'touchend' ? new TouchEvent('touchcancel', same) : new PointerEvent('pointercancel', same));
};
const deep = (from, next) => {
    let e = next[0](from, x, y);
    while (e) {
        const shadow = root(e);
        let below = null;
        if (shadow) {
            below = next[1](shadow, x, y);
        } else if (html(e, 'iframe', 'frame')) {
            const d = inside[local(e)](e);
            if (!d) return null;
            if (next === at && d.defaultView) arm(d.defaultView); // Restore listeners removed by document.open().
            if (next === at) {
                for (let n = e; n; n = up(n)) if (element(n) && changed(n)) return null;
                const r = box(e), s = getComputedStyle(e);
                x -= r.left + left(e) + parseFloat(s.paddingLeft);
                y -= r.top + top(e) + parseFloat(s.paddingTop);
            }
            below = next[0](d, x, y);
        }
        if (!below || below === e) return e;
        e = below;
    }
    return undefined;
};

if (mode === POINT || mode === MENU) {
    x /= visualViewport.scale;
    y /= visualViewport.scale;
}
if (mode === WATCH || mode === POINT) {
    let listen = kept('nepantlaFocused');
    if (!listen && mode === WATCH) {
        listen = e => {
            if (!e.isTrusted) return;
            const path = e.composedPath();
            // Focus changes within a shadow root may be invisible to the window.
            for (const n of path) if (n !== window && kind(n) === FRAGMENT) n.addEventListener('focusin', listen, true);
            if (path[0] !== window && element(path[0])) focused(path[0]);
        };
        keep('nepantlaFocused', listen);
    }
    if (listen) addEventListener('focusin', listen, true); // document.open() removes it
    if (mode === WATCH && !kept('nepantlaEnded')) {
        let last = -1, before = -1, start = 0, gone = false, dragged = -Infinity;
        keep('nepantlaEnded', e => {
            if (!e.isTrusted) return;
            if (e.type === 'touchmove') {
                dragged = e.timeStamp;
                return;
            }
            if (e.type === 'wheel') {
                if (e.timeStamp - dragged < DRAG) e.stopImmediatePropagation();
                return;
            }
            if (e.type === 'pointerup') {
                if (e.pointerType !== 'touch') return;
                const at = last;
                gone = e.timeStamp < start || e.timeStamp > e.view.performance.now() + 1000;
                if (gone) lost(e);
                else setTimeout(() => ended(performance.now() - at, RAISED));
                return;
            }
            if (e.type === 'touchend') {
                if (gone) lost(e);
                return;
            }
            if (e.type === 'pointerdown') { // a page can keep mousedown from happening
                start = e.timeStamp;
                const now = performance.now(), at = now - (e.view.performance.now() - e.timeStamp);
                [before, last] = [last, at];
                ended(now - at, HELD);
                return;
            }
            if (!e.detail) return; // the keyboard clicks without a press
            const cancelled = t => t >= 0 && ended(performance.now() - t, 0);
            if (e.screenX > -1000 && !cancelled(last) && !(e.type === 'dblclick' && cancelled(before))) return;
            e.stopImmediatePropagation();
            e.preventDefault();
        });
    }
    arm(window);
}
if (mode === POINT) {
    const e = deep(document, at);
    if (e) pointed(e);
    else tell(POINT, '', '', e === null ? UNSURE | BLIND : 0);
}
if (mode === MENU) {
    const e = deep(document, at);
    e?.dispatchEvent(new MouseEvent('contextmenu', {bubbles: true, cancelable: true, composed: true, view: window, clientX: x, clientY: y}));
}
if (mode === FOCUS || mode === NOTE) {
    const e = deep(document, active);
    const before = kept('nepantlaFocus')?.deref();
    keep('nepantlaFocus', e ? new WeakRef(e) : undefined);
    if (mode === FOCUS && e && e !== before && !html(e, 'body', 'iframe', 'frame')) focused(e);
}
})
