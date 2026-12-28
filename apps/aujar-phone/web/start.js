// Getting to the notes: a sync folder and its password, or none at all.

import {camera} from './camera.js';
import {Notes} from './notes.js';
import {AppFolder, Files, Folder, Local, NAME, canRead, canWrite, pick} from './folder.js';
import * as kept from './kept.js';
import {Linked} from './linked.js';
import * as native from './native.js';
import {app, forgetStamp, keepCopy, settle, sync} from './store.js';
import {ask, askFor, button, field, icon, make, say, sheet, titled} from './ui.js';
import {Away, Computer} from './wifi.js';

const main = document.getElementById('main');
const missing = `There is no \u201c${NAME}\u201d in that folder. Turn sync on in Aujar on a computer first ` +
    '(Settings \u203a Sync), and wait until the folder has arrived here.';

// How the code on a computer's screen begins: to belong to it, or to use its folder as before.
const LINK = 'AUJAR-LINK:';
const CALL = 'AUJAR-WIFI:';
// Aujar Link has keys and no key file.
const NO_FILE = new Uint8Array();

let keyFile = null;
// What to do with the notes once they are open. Set by `app.js`.
let opened = null;

const head = () => [Object.assign(make('img'), {src: 'icon.png', alt: ''}), make('h1', '', 'Aujar Notes')];

export function phoneName() {
    const agent = navigator.userAgent;

    if (native.called())
        return native.called();

    return /iPhone/.test(agent) ? 'iPhone' : /iPad/.test(agent) ? 'iPad'
        : /Android/.test(agent) ? 'Android phone' : 'Web page';
}

// Let the user choose a folder; `then` gets it. `error` is where to say what is wrong.
function chooser(error, then) {
    const failed = fault => {
        if (fault.name !== 'AbortError')
            error.textContent = fault.message;
    };
    const use = async chosen => {
        error.textContent = '';

        if (chosen)
            await then(chosen);
        else
            error.textContent = missing;
    };

    if (canWrite())
        return button(native.canCall ? 'big soft' : 'big', 'Choose the Sync Folder', () => pick().then(use).catch(failed));

    if (!canRead()) {
        return make('p', 'bad', 'This browser cannot open folders. Use ' + (native.HERE === 'phone' ? 'Aujar\u2019s Android app, Chrome on ' +
            'Android, or Safari on an iPhone or iPad with a current system.' : 'Chrome or Edge.'));
    }

    const files = Object.assign(make('input'), {type: 'file', webkitdirectory: true, hidden: true});

    files.addEventListener('change', () => use(Files.of(files.files)).catch(failed));
    return make('div', 'stack', files, button('big', 'Choose the Sync Folder', () => files.click()),
        make('p', 'dim', 'This browser can only read folders. To write here too, use ' + (native.HERE === 'phone'
            ? 'the Android app or Chrome on Android.' : 'Chrome or Edge, or Aujar itself.')));
}

// `gone`: who took this phone off the list, when that was just now.
export function start(gone = '') {
    const error = make('p', 'bad', '');

    main.replaceChildren(make('div', 'start', head(), gone && make('p', 'note-bar', `This phone was removed from your devices by ${gone}. ` +
        'Its notes were deleted here; your other devices keep them.'), error,
        ...native.canCall ? [make('p', '', 'With your computer, over the same Wi-Fi. There, open Aujar\u2019s notes, Settings \u203a Sync, ' +
            'and add a phone. Then scan the code it shows.'),
        button('big', [icon('wifi'), ' Scan the Code'], () => callIn(error, async (folder, lock, notes) => {
            keyFile = lock;
            app.folder = folder;
            await kept.putKey(notes.key());
            await folder.save?.();
            await enter(notes);
        }))] : [],
        make('p', '', `${native.canCall ? 'Or through a folder' : 'With your computers: choose the folder they sync through'}, ` +
            `the one with \u201c${NAME}\u201d in it. It has to be on this ${native.DEVICE}, for example with Syncthing.`),
        chooser(error, async chosen => {
            app.folder = chosen;
            keyFile = await chosen.read('key');
            password();
        }),
        make('p', '', 'Or without a computer. You can connect one later, and your notes go along.'),
        button('big soft', native.HERE === 'phone' ? 'Start on This Phone Only' : 'Start in This Browser Only', () => startAlone()),
        button('plain', 'Look around first, with demo notes', () => startAlone(true)),
        make('p', 'dim', native.canCall
            ? 'There is no server: your notes go to your own computers and nowhere else.'
            : `Everything stays on this ${native.DEVICE}: there is no server, and your notes are not sent anywhere.`)));
}

async function startAlone(demo = false) {
    const notes = Notes.alone(phoneName());

    await kept.put('alone', true);
    await kept.putKey(notes.key());
    await enter(notes, true, demo);
}

// Scan the code of a computer and be let in. `then` gets its folder, the key file, and the notes with nothing in
// them yet.
function callIn(error, then) {
    error.textContent = '';
    scan(['On the computer: Settings \u203a Sync \u203a Add a phone.', native.canLink ? [LINK, CALL] : [CALL], true], async code => {
        if (code.toUpperCase().startsWith(LINK)) {
            await linkIn(code, error, then);
            return;
        }

        const wait = sheet('Connecting\u2026', [make('p', '', 'Looking for your computer on this Wi-Fi.')]);

        try {
            const folder = new Computer(code);
            const [lock, key] = await folder.join(phoneName());

            await then(folder, lock, new Notes(lock, key, phoneName()));
        } catch (fault) {
            error.textContent = /does not know/.test(fault.message)
                ? 'This code was used already, or is too old. Show a new one on the computer.'
                : fault instanceof Away ? 'Your computer cannot be reached. Both have to be on the same Wi-Fi, and the ' +
                    'code has to be on its screen still.' : fault.message;

            if (!error.isConnected)
                say(error.textContent);
        } finally {
            wait.close();
        }
    });
}

// The same with Aujar Link. The computer asks its user first.
async function linkIn(code, error, then) {
    const about = make('p', '', 'Looking for your computer on this Wi-Fi.');
    let waits = true;
    let left = false;
    const wait = sheet('Connecting\u2026', [about, button('big soft', 'Cancel', () => wait.close())], () => {
        if (waits) {
            left = true;
            native.linkCancel();
        }
    });

    asked = name => {
        about.textContent = `Now say on \u201c${name}\u201d that this is your phone. After that the notes come here, which can ` +
            'take a while the first time.';
    };

    try {
        await native.linkJoin(code);
        waits = false;

        const folder = new Linked();

        await then(folder, NO_FILE, Notes.again(NO_FILE, folder.keys(), phoneName()));
    } catch (fault) {
        // Who cancelled knows it.
        if (!left) {
            error.textContent = fault.message;

            if (!error.isConnected)
                say(fault.message);
        }
    } finally {
        waits = false;
        asked = null;
        wait.close();
    }
}

// Shows that the computer asks its user now.
let asked = null;

// What the app says about the computers.
window.aujarLink = said => {
    if (said.startsWith('asked '))
        asked?.(said.slice(6));
    else if (said === 'removed')
        removed();
    else if (app.folder?.linked && app.notes)
        said === 'got' ? sync() : app.linkChanged();
};

// This phone was taken off the list: the app has deleted what it had, and here goes the rest.
async function removed() {
    app.notes = null;
    await settle();
    await kept.clear();
    history.replaceState(null, '');
    location.replace(location.pathname);
}

function password() {
    const error = make('p', 'bad', '');

    main.replaceChildren(make('div', 'start', head(), signIn(error, async (notes, stay) => {
            if (stay)
                await kept.putKey(notes.key());
            else
                await kept.drop('key');

            await enter(notes);
        }),
        button('plain', 'Another folder', async () => {
            if (await kept.get('waiting') && !await ask('Use another folder?', 'Some of what you wrote on this ' +
                'phone is not in the sync folder yet, and would be lost.', 'Use Another', true))
                return;

            native.forgetFolder();
            await kept.drop('wifi');
            app.folder = null;
            start();
        })));
}

// The form for the sync password. `then` gets the notes, and whether to stay signed in.
function signIn(error, then, fresh = false) {
    const word = field({type: 'password', autocomplete: 'off', placeholder: 'Sync password'});
    const stay = field({type: 'checkbox', checked: native.isApp}, '');
    const go = button('big', 'Open', () => form.requestSubmit());
    const form = make('form', 'stack', make('p', '', 'The password you chose in Settings \u203a Sync on your ' +
        'computer. It is not the vault\u2019s master password.'), word, error,
    make('label', 'tick', stay, make('span', '', `Stay signed in on this ${native.DEVICE}`, make('br'),
        make('span', 'dim', 'Only when nobody else can unlock it'))), go,
    navigator.mediaDevices ? button('plain', 'Scan a computer\u2019s QR code instead', () => scan(['On the computer: Settings \u203a Sync ' +
        '\u203a Show Code.', 'AUJAR-SYNC:'], code => {
        word.value = code;
        form.requestSubmit();
    })) : null);

    word.setAttribute('aria-label', 'Sync password or code');
    form.addEventListener('submit', async event => {
        event.preventDefault();

        if (!word.value || go.disabled)
            return;

        go.disabled = true;
        go.textContent = 'Opening\u2026';
        error.textContent = '';

        // While this is a tap: later the browser would refuse to ask.
        const allowed = app.folder?.allow().catch(() => false);

        // Deriving the key keeps the page busy: first let it say so.
        await new Promise(done => setTimeout(done, 60));

        try {
            const notes = new Notes(keyFile, word.value, phoneName(), fresh ? undefined : await kept.get('copy'));

            await allowed;

            await then(notes, stay.checked);
        } catch (fault) {
            error.textContent = fault.message;
            go.disabled = false;
            go.textContent = 'Open';
            word.select();
        }
    });
    return form;
}

// Read the code that a computer shows, one that `starts` like that. `typed`: it can be given as text too.
function scan([about, starts, typed = false], found) {
    const all = [starts].flat();

    camera({
        modes: ['code'],
        about: () => about,
        found(code, box) {
            if (!all.some(start => code.toUpperCase().startsWith(start))) {
                say(code.toUpperCase().startsWith(LINK) ? 'For this code the app has to be newer. On the computer, choose \u201cThe App Is Older\u201d'
                    : 'This is another code');
                return;
            }

            box.close();
            found(code);
        },
        type: typed && (async box => {
            box.close();

            const text = (await askFor('The code as text', '', {placeholder: `${all[0]}1:\u2026`,
                autocapitalize: 'characters'}))?.trim();

            if (text)
                found(text);
        }),
    });
}

// Only one page at a time has the notes: two would write over each other. Goes on when this is the one.
export function alone() {
    if (!navigator.locks)
        return Promise.resolve();

    const NAME = 'aujar-notes';
    const line = new BroadcastChannel(NAME);

    return new Promise(ready => {
        let free = null;
        // Another page has them now, and this one lets go of everything.
        const gone = () => {
            line.close();
            app.notes = null;
            document.querySelectorAll('dialog[open]').forEach(box => box.close());
            document.body.dataset.wide = '';
            main.replaceChildren(make('div', 'start', ...head(), make('p', '', 'Your notes are open in another tab or window now.'),
                button('big', 'Use Them Here', () => location.reload())));
        };
        const have = () => {
            line.addEventListener('message', async () => {
                if (app.notes) {
                    app.flush();
                    await settle();
                    await keepCopy().catch(console.error);
                }

                gone();
                free();
            });
            ready();
            return new Promise(done => {
                free = done;
            });
        };
        const take = async () => {
            line.postMessage('give');

            try {
                await navigator.locks.request(NAME, {signal: AbortSignal.timeout(4000)}, have);
            } catch (fault) {
                if (fault.name !== 'TimeoutError' && fault.name !== 'AbortError')
                    throw fault;

                // It does not answer: a page that sleeps.
                if (!free)
                    await navigator.locks.request(NAME, {steal: true}, have).catch(gone);
                else
                    gone();
            }
        };

        // A page that is just being left still has them for a moment.
        navigator.locks.request(NAME, {signal: AbortSignal.timeout(1000)}, have).catch(() => {
            if (free) {
                gone();
                return;
            }

            main.replaceChildren(make('div', 'start', ...head(), make('p', '', 'Your notes are open in another tab or window.'),
                button('big', 'Use Them Here', take)));
        });
    });
}

async function enter(notes, alone = false, demo = false) {
    app.notes = notes;
    app.alone = alone;

    if (alone) {
        app.folder = new Local();
    } else {
        await kept.put('keyFile', keyFile);

        if (app.folder?.root)
            await kept.put('folder', app.folder.root);

        if (app.folder && !app.folder.wifi)
            await kept.drop('wifi');

        if (app.folder?.linked)
            await kept.put('link', true);
        else if (app.folder)
            await kept.drop('link');
    }

    app.waiting = await kept.get('waiting') ?? false;
    await keepCopy();
    // The browser may not throw the copy away to make room.
    navigator.storage?.persist?.();
    forgetStamp();
    opened(demo);
    await sync();
}

export async function begin(then) {
    opened = then;

    const gone = native.linkGone();

    if (gone) {
        await kept.clear();
        native.linkGoneSeen();
        start(gone);
        return;
    }

    Object.assign(app.prefs, await kept.get('prefs'));

    const alone = await kept.get('alone') ?? false;
    const handle = await kept.get('folder');
    const key = await kept.getKey();
    const copy = await kept.get('copy');

    keyFile = await kept.get('keyFile') ?? null;

    if (alone) {
        // The key is the only way in: without it nothing is written over.
        if (!key)
            throw new Error('the key of your notes cannot be read');

        await enter(Notes.again(new Uint8Array(), key, phoneName(), copy), true);
        return;
    }

    if (!keyFile) {
        start();
        return;
    }

    const isLinked = native.canLink && await kept.get('link');
    const computer = !isLinked && native.canCall && await Computer.again();

    if (isLinked)
        app.folder = new Linked();
    else if (computer)
        app.folder = computer;
    else if (native.isApp)
        app.folder = native.hasFolder() ? new AppFolder() : null;
    else if (handle)
        app.folder = new Folder(handle);

    // It has no password: without the key there is only to connect again.
    if (isLinked && !key) {
        start();
        return;
    }

    if (key) {
        try {
            await enter(Notes.again(keyFile, key, phoneName(), copy));
            return;
        } catch (fault) {
            console.error(fault);
        }
    }

    // Read-only browsers do not keep the folder: the copy opens without it.
    password();
}

// The same folder once more, after the browser forgot it.
export function pickAgain() {
    const error = make('p', 'bad', '');
    const box = sheet('Choose the folder', [error, chooser(error, async chosen => {
        const key = await chosen.read('key');

        if (!key || key.length !== keyFile.length || key.some((byte, at) => byte !== keyFile[at])) {
            error.textContent = 'That is another sync folder. Sign out first to use it.';
            return;
        }

        box.close();
        app.folder = chosen;

        if (chosen.root)
            await kept.put('folder', chosen.root);

        await kept.drop('wifi');
        forgetStamp();
        await sync();
        app.refresh();
    })]);
}

// Over Wi-Fi from now on, in place of a folder or when the computer took this phone off its list.
export function callAgain() {
    callIn(make('p'), async (folder, lock, notes) => {
        if (folder.linked) {
            await linkAgain(folder, notes);
            return;
        }

        if (lock.length !== keyFile.length || lock.some((byte, at) => byte !== keyFile[at])) {
            if (await ask('Put the notes together?', `${folder.name} syncs in another way than before: sync was set up ` +
                'again there, or it is another computer. The notes on this phone go to it, and its notes come here.',
            'Put Together')) {
                await moveIn(notes, folder, lock, true);
            } else {
                // Without a name it is not written down.
                folder.name = '';
                await folder.leave().catch(() => {});
            }

            return;
        }

        await settle();
        await kept.putKey(app.notes.key());
        await folder.save();
        native.forgetFolder();
        await kept.drop('folder');
        app.folder = folder;
        forgetStamp();
        await sync();
        app.refresh();
        say(`Connected with ${folder.name}`);
    });
}

// From a folder to Aujar Link, or once more to it.
async function linkAgain(folder, notes) {
    const old = app.folder;
    let isSame = true;

    await settle();

    try {
        app.notes.setKeys(folder.keys());
        app.notes.moveToLink();
    } catch {
        isSame = false;
    }

    if (isSame) {
        const there = new Set(await folder.names('objects'));

        // Pictures that the computer does not have yet.
        for (const name of app.notes.pictures()) {
            const path = app.notes.pictureFile(name);

            if (!path || there.has(path.split('/')[1]))
                continue;

            const bytes = old?.wifi ? await kept.get(`file:${path}`) : await old?.read(path).catch(() => null);

            if (bytes)
                await folder.write(path, bytes);
        }

        await kept.swap({key: await kept.seal(app.notes.key()), copy: app.notes.keep(), keyFile: NO_FILE, link: true, waiting: true},
            ['wifi', 'folder', 'out']);
        keyFile = NO_FILE;
        app.folder = folder;
        app.waiting = true;
        native.forgetFolder();
        forgetStamp();
        await sync();
        await kept.dropFiles();
        app.refresh();
        say(`Connected with ${folder.name}`);
    } else if (await ask('Put the notes together?', `${folder.name} has other notes than those that were synced here. The notes on ` +
        'this phone go to it, and its notes come here.', 'Put Together')) {
        await moveIn(notes, folder, NO_FILE, true);
    } else {
        await folder.leave();
        return;
    }

    // Off the list of those that sync the old way.
    if (old?.wifi)
        old.leave().catch(() => {});
}

// Notes that were only here go to a sync folder.
export function connect() {
    if (!native.canCall) {
        connectFolder();
        return;
    }

    titled('Connect your computers', ['wifi', 'Over the same Wi-Fi', () => callIn(make('p'),
        (folder, lock, notes) => moveIn(notes, folder, lock, true))], ['folder', `Through a sync folder on this ${native.DEVICE}`, connectFolder]);
}

function connectFolder() {
    const error = make('p', 'bad', '');
    const box = sheet('Connect your computers', [make('p', '', 'Choose the folder your computers sync through. The ' +
        `notes on this ${native.DEVICE} are put together with those in it.`), error, chooser(error, async chosen => {
        const [old, own] = [app.notes, app.folder];

        keyFile = await chosen.read('key');
        app.folder = chosen;

        const back = () => {
            // Not signed in after all.
            if (app.notes === old)
                app.folder = own;
        };

        box.close();

        const form = sheet('Sync password', signIn(make('p', 'bad', ''), async (notes, stay) => {
            app.folder = own;
            await moveIn(notes, chosen, keyFile, stay);
            form.close();
        }, true), back);
    })]);
}

// Take the notes that were only here, with their pictures, to `folder`.
async function moveIn(notes, folder, lock, stay) {
    const [old, own] = [app.notes, app.folder];

    notes.adopt(old);

    for (const name of old.pictures()) {
        const path = old.pictureFile(name);
        // From a computer that is not there any more, those that are on this phone.
        const sealed = path && await (own.file ? own.file(path) : own.read(path)).catch(() => null);
        const bytes = sealed && old.picture(name, sealed);

        if (bytes)
            await folder.write(...notes.adoptPicture(name, bytes));
    }

    await settle();

    // The old copy goes only together with its key, and when the new ones are there. What waited to be
    // sent was for the folder before, and went along above.
    await kept.swap({keyFile: lock, waiting: true, copy: notes.keep(),
        ...folder.wifi ? {wifi: await folder.seal(), wifiName: folder.name} : {},
        ...folder.linked ? {link: true} : {},
        ...stay ? {key: await kept.seal(notes.key())} : {}}, ['alone', 'out', ...stay ? [] : ['key']]);
    keyFile = lock;
    app.notes = notes;
    app.folder = folder;
    await enter(notes);
    await kept.dropFiles();

    if (folder.wifi || folder.linked) {
        native.forgetFolder();
        await kept.drop('folder');
    }

    say('Connected');
}

export async function signOut() {
    const only = app.alone;
    const about = only ? `Your notes are only on this ${native.DEVICE}. All of them would be deleted, and cannot be brought back. `
        + 'Save them with \u201cSave all notes\u201d first.'
        : app.folder?.linked ? `${app.waiting ? 'Some of what you wrote here did not go out yet, and would be lost. ' : ''}The copy of your ` +
            'notes is taken off this phone, and it syncs no more. Your computers keep theirs. Remove this phone there too, in Settings \u203a Sync.'
        : `${app.waiting ? 'Some of what you wrote here is not in the sync folder yet, and would be lost. ' : ''}` +
            `The copy of your notes is taken off this ${native.DEVICE}. The sync folder and your computers keep theirs.`;

    if (!await ask(only ? 'Delete all notes?' : 'Sign out?', about, only ? 'Delete Everything' : 'Sign Out', true))
        return;

    if (only && !await ask('Really delete everything?', `${JSON.parse(app.notes.list(JSON.stringify(
        {place: 'notes', deep: true}))).length} notes will be gone.`, 'Delete Everything', true))
        return;

    await settle();

    // Off the computer's list, if it is near.
    if (app.folder?.wifi)
        await Promise.race([app.folder.leave().catch(() => {}), new Promise(done => setTimeout(done, 3000))]);

    if (app.folder?.linked)
        await app.folder.leave();

    app.notes = null;
    native.remind([]);
    native.forgetFolder();
    await kept.clear();
    // Not back to where one was.
    history.replaceState(null, '');
    location.replace(location.pathname);
}
