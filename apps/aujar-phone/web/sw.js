// Lets the page open without a connection. Only the page's own files: notes never come by here.
'use strict';

// Written by `just phone`: another version, other files.
const VERSION = 'aujar-notes-dev';
const FILES = ['./', 'index.html', 'app.css', 'app.js', 'arrange.js', 'board.js', 'calendar.js', 'camera.js', 'code.js', 'data.js', 'doc.js', 'erase.js', 'folder.js',
    'kept.js', 'linked.js', 'live.js', 'looks.css', 'looks.js', 'native.js', 'pad.js', 'paper.js', 'reader.js', 'remind.js', 'scan.js', 'smart.js', 'start.js', 'steady.js', 'store.js', 'sums.js', 'templates.js', 'ui.js', 'wide.js', 'wifi.js',
    'icon.png', 'icon-full.png',
    'app.webmanifest', 'notes.js', 'notes_bg.wasm'];
// Large, and only for who opens a PDF or scans: kept from then on.
const LATER = ['pdf-work.js', 'pdf.js', 'pdf_bg.wasm', 'read-work.js', 'ocr.js', 'ocr_bg.wasm', 'find.onnx', 'quick.onnx',
    'sure.onnx', 'numerals.onnx', 'tesseract.js', 'tesseract.wasm', 'nep.traineddata'];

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

    event.respondWith(answer(event.request));
});

async function answer(request) {
    const cache = await caches.open(VERSION);
    const kept = await cache.match(request, {ignoreSearch: true});

    if (kept)
        return kept;

    const found = await fetch(request);

    if (found.ok && LATER.includes(new URL(request.url).pathname.split('/').at(-1)))
        await cache.put(request, found.clone());

    return found;
}

// A reminder was tapped.
addEventListener('notificationclick', event => {
    event.notification.close();
    event.waitUntil(clients.matchAll({type: 'window'}).then(pages => pages[0]?.focus() ?? clients.openWindow('./')));
});
