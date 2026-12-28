// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

((tell, page) => {
'use strict';
const call = Reflect.apply, type = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'type').get;
const {getAttribute, hasAttribute} = Element.prototype;
const reportFileInput = e => {
    try {
        if (call(type, e, []) !== 'file') return;
        const flag = (name, bit) => call(hasAttribute, e, [name]) ? bit : 0;
        tell(call(getAttribute, e, ['accept']) || '', flag('multiple', 1) | flag('capture', 2) | flag('webkitdirectory', 4));
    } catch (x) {}
};
if (!page) return addEventListener('click', e => reportFileInput(e.composedPath()[0]), true);
const watch = (owner, name) => {
    const p = Object.getOwnPropertyDescriptor(owner, name);
    if (!p) return;
    p.value = new Proxy(p.value, {__proto__: null, apply(f, self, given) { reportFileInput(self); return call(f, self, given); }});
    Object.defineProperty(owner, name, p);
};
watch(HTMLElement.prototype, 'click');
watch(HTMLInputElement.prototype, 'showPicker');
})
