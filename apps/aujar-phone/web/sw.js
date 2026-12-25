// Lets the page open without a connection. Only the page's own files: notes never come by here.
'use strict';

// Written by `just phone`: another version, other files.
const VERSION = 'aujar-notes-dev';
const FILES = ['./', 'index.html', 'app.css', 'app.js', 'board.js', 'data.js', 'doc.js', 'folder.js',
    'kept.js', 'looks.css', 'looks.js', 'native.js', 'pad.js', 'remind.js', 'start.js', 'store.js', 'ui.js', 'icon.png',
    'app.webmanifest', 'notes.js', 'notes_bg.wasm'];

addEventListener('install', event => {
    event.waitUntil(caches.open(VERSION)
        // Past the browser's own cache, so that all are of one version.
        .then(cache => cache.addAll(FILES.map(file => new Request(file, {cache: 'reload'}))))
        .then(() => skipWaiting()));
});

addEventListener('activate', event => {
    event.waitUntil(caches.keys()
        .then(names => Promise.all(names.filter(name => name.startsWith('aujar-notes-') && name !== VERSION)
            .map(name => caches.delete(name))))
        .then(() => clients.claim()));
});

addEventListener('fetch', event => {
    if (event.request.method !== 'GET' || !event.request.url.startsWith(registration.scope))
        return;

    event.respondWith(caches.open(VERSION)
        .then(cache => cache.match(event.request, {ignoreSearch: true}))
        .then(kept => kept ?? fetch(event.request)));
});

// A reminder was tapped.
addEventListener('notificationclick', event => {
    event.notification.close();
    event.waitUntil(clients.matchAll({type: 'window'}).then(pages => pages[0]?.focus() ?? clients.openWindow('./')));
});
