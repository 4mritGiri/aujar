// The notes that are open, and how they get to the folder and back.

import * as kept from './kept.js';
import * as remind from './remind.js';
import {make, say} from './ui.js';
import {Away} from './wifi.js';

export const now = () => Math.floor(Date.now() / 1000);

export const app = {
    notes: null,
    folder: null,
    // Notes without a sync folder.
    alone: false,
    // Changed here and not in the folder yet.
    waiting: false,
    // The computer did not answer the last time, and when all was the same.
    away: false,
    synced: 0,
    // How the page is to look.
    prefs: {layout: '', cards: false, order: 'edited', places: 2, lakh: false, autoShot: true, side: true},
    // Draw again what is shown, and write down what is being typed. Set by `app.js`.
    refresh() {},
    flush() {},
    // Something is new about the computers.
    linkChanged() {},
};

export const dark = matchMedia('(prefers-color-scheme: dark)');
export const writable = () => !app.folder || app.folder.writes;

let running = null;
let stamp = '';

export const forgetStamp = () => {
    stamp = '';
};

export function tell(text) {
    const line = document.getElementById('state');

    if (line)
        line.textContent = text;
}

export async function keepCopy() {
    await kept.put('copy', app.notes.keep());
    await kept.put('waiting', app.waiting);
}

// Read files of the folder: together where that is possible, else one by one.
async function readAll(folder, paths, tell) {
    if (folder.readMany)
        return folder.readMany(paths, tell);

    const files = [];

    for (const path of paths) {
        files.push(await folder.read(path));
        tell(files.length);
    }

    return files;
}

async function syncOnce() {
    const {folder, notes} = app;

    if (!folder || !notes || folder.local || !await folder.allowed())
        return false;

    // From before anything is read: what a computer writes meanwhile is seen the next time.
    const seen = await folder.stamp(notes.device());

    app.away = false;

    if (seen === stamp && !app.waiting) {
        app.synced = now();
        return false;
    }

    await folder.sendKept?.();

    // With another key the copy is another one too: both or none.
    if (folder.linked && notes.setKeys(folder.keys()))
        await kept.swap({key: await kept.seal(notes.key()), copy: notes.keep()}, []);

    notes.lookAgain();

    const take = async (paths, tell = () => {}) => {
        for (const [at, bytes] of (await readAll(folder, paths, tell)).entries()) {
            if (bytes)
                notes.handOver(paths[at], bytes);
        }
    };

    await take((await folder.names('devices')).map(name => `devices/${name}`));

    if (folder.linked)
        await take([`parted/${notes.device()}`]);

    const asked = new Set();

    for (;;) {
        const wanted = notes.takeIn(false).filter(path => !asked.has(path));

        // The rest has not arrived in the folder yet.
        if (!wanted.length)
            break;

        wanted.forEach(path => asked.add(path));
        await take(wanted, count => {
            if (count % 25 === 0)
                tell(`Reading ${count} of ${wanted.length}\u2026`);
        });
    }

    // What is typed until here goes along, and what comes later waits for the next round.
    app.flush();
    app.waiting = false;
    notes.takeIn(true);
    // First on the phone: if writing stops half way, nothing is lost.
    await kept.put('copy', notes.keep());

    if (folder.writes) {
        const out = notes.outgoing(await folder.names('objects'), now());

        for (let at = 0; at < out.length; at += 2) {
            await folder.write(out[at], out[at + 1]);

            if (at % 50 === 48)
                tell(`Writing ${at / 2 + 1} of ${out.length / 2}\u2026`);
        }

        notes.sent();
    }

    if (notes === app.notes)
        await keepCopy();

    stamp = seen;
    app.synced = now();
    return true;
}

// One round after the other. Whether it worked.
export function sync() {
    running ??= syncOnce().then(changed => {
        if (changed) {
            app.refresh();
            remind.plan();
        }

        return true;
    }, error => {
        app.waiting = true;

        // It is not always near: what is written here goes along the next time.
        if (error instanceof Away) {
            app.away = true;
            return false;
        }

        console.error(error);

        // Said at the top of the lists.
        if (app.folder?.stranger) {
            app.refresh();
            return false;
        }

        say(`Not synced: ${error.message}`, 'Try again', sync);
        return false;
    }).finally(() => {
        running = null;
        tell('');
    });

    return running;
}

let later = 0;

export async function settle() {
    clearTimeout(later);
    await running;
}

// Something was changed here.
export async function changed() {
    app.waiting = !app.alone;
    clearTimeout(later);
    later = setTimeout(sync, 1500);
    remind.plan();
    await keepCopy();
}

// Have it done: see `ops.rs`. `null` when it was not, else the id of what was made or ''.
export function act(op) {
    try {
        const made = app.notes.act(JSON.stringify(op), now());

        if (made === undefined)
            return null;

        changed();
        return made;
    } catch (fault) {
        say(fault.message);
        return null;
    }
}

export const noteOf = id => JSON.parse(app.notes.note(id) ?? 'null');
export const places = () => [app.prefs.places, app.prefs.lakh, dark.matches];

export async function setPrefs(set) {
    Object.assign(app.prefs, set);
    await kept.put('prefs', {...app.prefs});
}

// ---- Pictures ----------------------------------------------------------------------------------

const TYPES = {png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp',
    svg: 'image/svg+xml', bmp: 'image/bmp', avif: 'image/avif', pdf: 'application/pdf',
    epub: 'application/epub+zip', csv: 'text/csv', txt: 'text/plain', md: 'text/markdown',
    docx: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
    xlsx: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
    pptx: 'application/vnd.openxmlformats-officedocument.presentationml.presentation',
    odt: 'application/vnd.oasis.opendocument.text', ods: 'application/vnd.oasis.opendocument.spreadsheet',
    odp: 'application/vnd.oasis.opendocument.presentation'};
const known = new Map();

export const typeOf = name => TYPES[name.split('.').at(-1).toLowerCase()] ?? 'application/octet-stream';

export async function bytesOf(name) {
    const path = app.notes.pictureFile(name);
    const {folder} = app;
    const sealed = path && folder && await folder.allowed()
        && await (folder.file ? folder.file(path) : folder.read(path));

    return sealed ? app.notes.picture(name, sealed) ?? null : null;
}

// An address for a picture or a file of the notes. A few stay for the next time.
export async function address(name) {
    const old = known.get(name);

    if (old)
        return old;

    const bytes = await bytesOf(name);

    if (!bytes)
        return null;

    const made = URL.createObjectURL(new Blob([bytes], {type: typeOf(name)}));

    known.set(name, made);

    if (known.size > 40) {
        const [first, gone] = known.entries().next().value;

        known.delete(first);
        // One that is shown is loaded already.
        setTimeout(() => URL.revokeObjectURL(gone), 10_000);
    }

    return made;
}

export async function showPicture(image) {
    const found = await address(image.dataset.file).catch(() => null);

    if (found)
        image.src = found;
    else
        image.replaceWith(make('span', 'gone', `Picture not here yet${image.alt && `: ${image.alt}`}`));
}

// Keep a file of the phone with the notes; what a note calls it, or `null`.
export async function keepFile(file) {
    if (!app.folder?.writes || !await app.folder.allowed()) {
        say('Files need the sync folder: allow it first');
        return null;
    }

    try {
        const ending = /\.(\w+)$/.exec(file.name)?.[1] ?? file.type.split('/')[1] ?? 'jpg';
        const [name, path, bytes] = app.notes.addPicture(ending.toLowerCase(),
            new Uint8Array(await file.arrayBuffer()));

        await (app.folder.keep ? app.folder.keep(path, bytes) : app.folder.write(path, bytes));
        return name;
    } catch (fault) {
        say(`Not added: ${fault.message}`);
        return null;
    }
}

// Let the user choose files; an empty list when that was left.
export function pickFiles(accept = '', several = false) {
    return new Promise(done => {
        const input = Object.assign(make('input'), {type: 'file', accept, multiple: several, hidden: true});

        input.addEventListener('change', () => {
            done([...input.files]);
            input.remove();
        });
        input.addEventListener('cancel', () => {
            done([]);
            input.remove();
        });
        document.body.append(input);
        input.click();
    });
}
