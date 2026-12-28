// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

(refuses => {
'use strict';
const {apply, defineProperty, getOwnPropertyDescriptor} = Reflect;
const read = getOwnPropertyDescriptor(Document.prototype, 'cookie').get;
const wrap = (owner, name, key, instead) => {
    const kept = getOwnPropertyDescriptor(owner, name);
    if (!kept || typeof kept[key] !== 'function') return;
    kept[key] = new Proxy(kept[key], {
        __proto__: null,
        apply: (native, self, given) => refuses() ? instead(self, given[0]) : apply(native, self, given),
    });
    defineProperty(owner, name, kept);
};
const fail = async () => {
    throw new TypeError('An unknown error occurred while writing the cookie.');
};
wrap(Document.prototype, 'cookie', 'get', self => {
    apply(read, self, []);
    return '';
});
wrap(Document.prototype, 'cookie', 'set', (self, text) => {
    apply(read, self, []);
    `${text}`;
});
if (typeof ServiceWorkerContainer === 'function') {
    wrap(ServiceWorkerContainer.prototype, 'register', 'value', async () => {
        throw new DOMException('Failed to register a ServiceWorker: The user denied permission to use Service Worker.', 'NotSupportedError');
    });
}
if (typeof CookieStore !== 'function') return;
wrap(CookieStore.prototype, 'get', 'value', async () => null);
wrap(CookieStore.prototype, 'getAll', 'value', async () => []);
wrap(CookieStore.prototype, 'set', 'value', fail);
wrap(CookieStore.prototype, 'delete', 'value', fail);
const stop = Event.prototype.stopImmediatePropagation;
self.cookieStore?.addEventListener('change', event => {
    if (refuses()) apply(stop, event, []);
}, true);
})
