// The button's little window: connecting to Aujar, what fits the page that is open, and reading a
// QR code on it.
'use strict';

const api = globalThis.browser ?? globalThis.chrome;
const main = document.getElementById('main');
const send = message => api.runtime.sendMessage(message).catch(() => ({answer: 'closed'}));

function make(tag, name, text) {
    const made = document.createElement(tag);

    made.className = name;
    made.textContent = text;
    return made;
}

function show(title, about, ...rest) {
    main.replaceChildren(make('h1', '', title), make('p', '', about), ...rest);
}

function button(name, text, act) {
    const made = make('button', name, text);

    made.addEventListener('click', act);
    return made;
}

const open = text => button('main', text, async () => {
    await send({kind: 'open'});
    window.close();
});

// `then` runs once the vault is open.
function unlock(then, pin = false) {
    const what = pin ? 'PIN or master password' : 'Master password';
    const form = make('form', '', '');
    const field = make('input', '', '');
    const bad = make('p', 'bad', '');
    const go = button('main', 'Unlock', () => {});

    field.type = 'password';
    field.placeholder = what;
    field.autocomplete = 'off';
    field.setAttribute('aria-label', what);
    form.append(field, bad, go);
    form.addEventListener('submit', async event => {
        event.preventDefault();

        if (!field.value || go.disabled)
            return;

        const tab = Number.parseInt(new URLSearchParams(location.search).get('tab') ?? '', 10);

        go.disabled = true;
        go.textContent = 'Unlocking\u2026';
        bad.textContent = '';

        const answer = await send({kind: 'unlock', password: field.value, tab});

        go.disabled = false;
        go.textContent = 'Unlock';

        if (answer.answer === 'ready') {
            field.value = '';
            then();
            return;
        }

        bad.textContent = answer.message && answer.answer === 'error' ? answer.message
            : 'Aujar cannot be reached';
        field.select();
    });
    show('Unlock the vault', pin ? 'With the PIN or the master password of Aujar.'
        : 'With the master password of Aujar.', form,
        button('link', 'Unlock in Aujar instead', async () => {
            await send({kind: 'open'});
            window.close();
        }));
    field.focus();
}

async function connect() {
    const hello = await send({kind: 'hello'});

    if (hello.answer !== 'waiting') {
        await start();
        return;
    }

    show('Compare the code', 'Aujar asks whether to let this browser in. Allow it if Aujar shows ' +
        'the same code.', make('p', 'code', hello.code));

    // Until the person has answered there.
    for (let turn = 0; turn < 120; turn++) {
        await new Promise(done => setTimeout(done, 1000));

        if (!['stranger', 'closed'].includes((await send({kind: 'state'})).answer)) {
            await start();
            return;
        }
    }
}

const host = page => new URL(page).host;

function row(title, about, act) {
    const made = button('row', '', act);

    made.append(make('b', '', title), make('span', '', about));
    return made;
}

// A card only goes where nobody can listen: over https, or to this computer itself. Aujar looks at
// this too.
const isPrivate = page => page.startsWith('https:') ||
    ['localhost', '127.0.0.1', '[::1]'].includes(new URL(page).hostname);

const back = () => button('link', 'Back', start);

// The frames of a page with fields for a card or an address. Each says so by itself, and the
// browser says whose it is.
async function framesOf(tab) {
    const frames = [];
    const hear = (message, sender) => {
        if (sender.id === api.runtime.id && sender.tab?.id === tab.id &&
            message?.kind === 'fields' && /^https?:/.test(sender.url ?? ''))
            frames.push({...message, page: sender.url, frame: sender.frameId});

        return false;
    };

    api.runtime.onMessage.addListener(hear);
    await api.tabs.sendMessage(tab.id, {kind: 'which'}).catch(() => {});
    await new Promise(done => setTimeout(done, 200));
    api.runtime.onMessage.removeListener(hear);
    return frames;
}

const PARTS = {
    card: {
        number: ['number'], code: ['code'], holder: ['holder'], given: ['holder'],
        family: ['holder'], month: ['month'], year: ['year'], until: ['month', 'year'],
    },
};

// Fill in what was chosen in the frames of one website.
async function putIn(tab, what, id, frames) {
    let done = false;

    for (const frame of frames) {
        const {answer, ...kept} = await send({kind: what, page: frame.page, id});

        if (answer !== what) {
            show('Not filled in', kept.message ?? 'Aujar cannot be reached.', back());
            return;
        }

        // Each gets only what it has fields for.
        const wanted = what === 'card' &&
            new Set(frame.card.flatMap(part => PARTS.card[part] ?? []));
        const given = wanted
            ? Object.fromEntries(Object.entries(kept).filter(([name]) => wanted.has(name))) : kept;

        done = await api.tabs.sendMessage(tab.id, {kind: 'put', me: frame.me, what, kept: given},
            {frameId: frame.frame}).catch(() => false) || done;
    }

    if (done)
        window.close();
    else
        show('Not filled in', 'The fields are not there any more.', back());
}

function choose(tab, what, choice, frames) {
    const sites = Map.groupBy(frames.filter(frame => frame[what]), frame => host(frame.page));

    if (sites.size === 1 && sites.has(host(tab.url))) {
        putIn(tab, what, choice.id, frames.filter(frame => frame[what]));
        return;
    }

    show(`Whose fields are these?`, `The page is ${host(tab.url)}. ` +
        (sites.size === 1 ? `Its ${what} fields belong to ${[...sites.keys()][0]}, for example a ` +
            'payment service. Fill them in only if you know it.'
            : `Its ${what} fields belong to several websites. Choose who gets it.`),
    ...[...sites].map(([site, own]) => row(site, `Gets “${choice.title}”`,
        () => putIn(tab, what, choice.id, own))), back());
}

async function offer() {
    const [tab] = await api.tabs.query({active: true, currentWindow: true});

    if (!/^https?:/.test(tab?.url ?? '')) {
        show('Connected', 'Open a website to fill in its password.', open('Open the vault'));
        return;
    }

    const [found, frames] = await Promise.all([send({kind: 'find', page: tab.url}), framesOf(tab)]);
    const rows = (found.logins ?? []).map(login => row(login.title, login.username || 'No username',
        async () => {
            const done = await api.tabs.sendMessage(tab.id, {kind: 'choose', id: login.id},
                {frameId: 0}).catch(() => false);

            if (done)
                window.close();
            else
                show('Not filled in', 'There are no fields for a sign-in on this page.', back());
        }));

    for (const [what, kind] of [['card', 'cards'], ['address', 'addresses']]) {
        const own = frames.filter(frame => frame[what] &&
            (what === 'address' || isPrivate(frame.page)));

        if (!own.length)
            continue;

        const {choices = []} = await send({kind, page: own[0].page});

        if (choices.length)
            rows.push(make('h2', '', what === 'card' ? 'Cards' : 'Addresses'),
                ...choices.map(choice => row(choice.title, choice.about,
                    () => choose(tab, what, choice, own))));
    }

    const scan = button('link', 'Scan a QR code for one-time codes', () => scanPage(tab));

    if (rows.length)
        show('Fill in', host(tab.url), ...rows, scan);
    else
        show('Nothing for this website', host(tab.url), open('Open the vault'), scan);
}

// --- One-time codes from a QR code -----------------------------------------------------------

// So many pixels are enough to read a code, and few enough to send.
const PIXELS = 2_000_000;

// What the tab shows now, in shades of gray.
async function picture() {
    const shot = await api.tabs.captureVisibleTab({format: 'png'});
    const bitmap = await createImageBitmap(await (await fetch(shot)).blob());
    const scale = Math.min(1, Math.sqrt(PIXELS / (bitmap.width * bitmap.height)));
    const [width, height] = [bitmap.width, bitmap.height].map(side => Math.floor(side * scale));
    const canvas = new OffscreenCanvas(width, height).getContext('2d');

    canvas.drawImage(bitmap, 0, 0, width, height);

    const {data} = canvas.getImageData(0, 0, width, height);
    const gray = new Uint8Array(width * height);

    for (let at = 0; at < gray.length; at++)
        gray[at] = (data[at * 4] * 77 + data[at * 4 + 1] * 151 + data[at * 4 + 2] * 28) >> 8;

    let text = '';

    for (let at = 0; at < gray.length; at += 8192)
        text += String.fromCharCode(...gray.subarray(at, at + 8192));

    return {width, height, pixels: btoa(text)};
}

async function scanPage(tab) {
    show('Reading the QR code\u2026', host(tab.url));

    const shot = await picture().catch(() => null);
    const read = shot && await send({kind: 'scan', ...shot});

    if (read?.answer !== 'scanned') {
        show('No code was read', read?.message ?? 'This page cannot be looked at.',
            button('main', 'Try again', () => scanPage(tab)), back());
        return;
    }

    const {logins = []} = await send({kind: 'find', page: tab.url});
    const keep = async id => {
        const kept = await send({kind: 'keepcode', page: tab.url, id, key: read.key});

        if (kept.answer !== 'code') {
            show('Not saved', kept.message ?? 'Aujar cannot be reached.', back());
            return;
        }

        const put = await api.tabs.sendMessage(tab.id, {kind: 'code', code: kept.code},
            {frameId: 0}).catch(() => false);

        show(`Saved in “${kept.title}”`, put ? 'The code of this moment is filled in.'
            : 'Type this code on the page to finish. A new one comes every 30 seconds.',
        make('p', 'code', kept.code), button('main', 'Done', () => window.close()));
    };

    show('Keep these one-time codes', [read.issuer, read.account].filter(Boolean).join(' \u00b7 ') ||
        host(tab.url), ...logins.map(login => row(login.title,
        login.codes ? 'Has one-time codes already' : login.username || 'No username', () => {
            if (!login.codes) {
                keep(login.id);
                return;
            }

            show('Replace its one-time codes?', `“${login.title}” has a key already. Without it you ` +
                'may not get in where it is still used.',
            button('main danger', 'Replace', () => keep(login.id)), back());
        })), row('New entry', host(tab.url), () => keep(null)), back());
}

async function start() {
    const now = await send({kind: 'state'});

    switch (now.answer) {
    case 'closed':
        show('Aujar cannot be reached', 'Open Aujar. If it is open, go to Notes & Vault › ' +
            'Settings › Vault & Privacy and set up browsers there.',
        button('main', 'Try again', start));
        break;
    case 'stranger':
        show('Connect to Aujar', 'Passwords come from the vault on this computer.',
            // This little window closes when Aujar's comes up, and the code with it.
            button('main', 'Connect', () => {
                api.tabs.create({url: api.runtime.getURL('popup.html#connect')});
                window.close();
            }));
        break;
    case 'locked':
        unlock(start, now.pin);
        break;
    case 'none':
        show('There is no vault yet', 'Make one in Aujar.', open('Open Aujar'));
        break;
    default:
        await offer();
    }
}

if (location.hash === '#connect')
    connect();
else if (location.hash === '#unlock')
    send({kind: 'state'}).then(now => unlock(() => window.close(), now.pin));
else
    start();
