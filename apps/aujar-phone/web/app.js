// The page: the list, a note, writing. What notes are, and how they sync, is in `notes.js`, made
// from Rust; the text of a note comes from there as HTML in which nothing of the note is a tag.

import init, {Notes} from './notes.js';
import {Files, Folder, NAME, canRead, canWrite} from './folder.js';
import * as kept from './kept.js';

const main = document.getElementById('main');
const says = document.getElementById('says');
const now = () => Math.floor(Date.now() / 1000);
const dark = matchMedia('(prefers-color-scheme: dark)');

let notes = null;
let folder = null;
let shown = {view: 'list'};
// What the list is of.
const list = {kept: 'notes', folder: '', query: '', from: 0};

// ---- Making things ---------------------------------------------------------------------------

const ICONS = {
    back: 'M15 5l-7 7 7 7',
    plus: 'M12 5v14M5 12h14',
    pin: 'M9 4h6l-1 6 3 3H7l3-3zM12 13v7',
    pen: 'M4 20l1-4L16 5l3 3L8 19z',
    more: 'M5 12h.01M12 12h.01M19 12h.01',
    sync: 'M4 11a8 8 0 0 1 14-4l2 2M20 5v4h-4M20 13a8 8 0 0 1-14 4l-2-2M4 19v-4h4',
    lock: 'M6 11h12v9H6zM8 11V8a4 4 0 0 1 8 0v3',
    trash: 'M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13',
    archive: 'M4 5h16v4H4zM6 9v10h12V9M10 13h4',
    task: 'M4 6h5v5H4zM5 16l2 2 4-4M13 8h7M14 17h6',
    list: 'M9 6h11M9 12h11M9 18h11M5 6h.01M5 12h.01M5 18h.01',
    bold: 'M7 5h6a3.5 3.5 0 0 1 0 7H7zM7 12h7a3.5 3.5 0 0 1 0 7H7z',
    heading: 'M6 5v14M18 5v14M6 12h12',
    picture: 'M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4M15 9h.01',
    out: 'M14 5h5v14h-5M10 8l-4 4 4 4M6 12h9',
    notes: 'M6 4h12v16H6zM9 9h6M9 13h6',
    folder: 'M3 6h6l2 2h10v11H3z',
};

function icon(name) {
    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');

    svg.setAttribute('viewBox', '0 0 24 24');
    svg.setAttribute('class', 'i');
    svg.setAttribute('aria-hidden', 'true');
    path.setAttribute('d', ICONS[name]);
    svg.append(path);
    return svg;
}

function make(tag, name = '', ...children) {
    const made = document.createElement(tag);

    if (name)
        made.className = name;

    made.append(...children.filter(child => child !== null && child !== undefined));
    return made;
}

function button(name, children, act) {
    const made = make('button', name, ...[children].flat());

    made.type = 'button';
    made.addEventListener('click', act);
    return made;
}

function round(name, label, act, on = false) {
    const made = button(`round${on ? ' on' : ''}`, icon(name), act);

    made.setAttribute('aria-label', label);
    return made;
}

let saying = 0;

function say(text, verb = '', act = null) {
    clearTimeout(saying);
    says.replaceChildren(make('span', '', text));

    if (act) {
        says.append(button('', verb, () => {
            says.replaceChildren();
            act();
        }));
    }

    saying = setTimeout(() => says.replaceChildren(), act ? 7000 : 4000);
}

// A question over the page; `true` for yes.
function ask(title, about, verb, loss = false) {
    return new Promise(done => {
        const box = make('dialog', '', make('h2', '', title), make('p', '', about));
        const answer = yes => () => {
            box.close();
            done(yes);
        };

        box.append(make('div', 'acts', button('', 'Cancel', answer(false)),
            button(loss ? 'loss' : 'on', verb, answer(true))));
        box.addEventListener('close', () => {
            box.remove();
            done(false);
        });
        document.body.append(box);
        box.showModal();
    });
}

// A choice of things to do.
function menu(...rows) {
    const box = make('dialog');

    for (const [name, text, act] of rows.filter(Boolean)) {
        box.append(button('pick', [icon(name), text], () => {
            box.close();
            act();
        }));
    }

    box.addEventListener('click', event => event.target === box && box.close());
    box.addEventListener('close', () => box.remove());
    document.body.append(box);
    box.showModal();
}

// ---- Syncing -----------------------------------------------------------------------------------

let running = null;
let stamp = '';
// Changed here and not in the folder yet.
let waiting = false;
let state = '';

async function keepCopy() {
    await kept.put('copy', notes.keep());
    await kept.put('waiting', waiting);
}

async function syncOnce() {
    if (!folder || !notes || !await folder.allowed())
        return false;

    // From before anything is read: what a computer writes meanwhile is seen the next time.
    const seen = await folder.stamp(notes.device());

    if (seen === stamp && !waiting)
        return false;

    const from = notes;

    from.lookAgain();

    for (const name of await folder.names('devices')) {
        const bytes = await folder.read(`devices/${name}`);

        if (bytes)
            from.handOver(`devices/${name}`, bytes);
    }

    const asked = new Set();

    for (;;) {
        const wanted = from.takeIn(false).filter(path => !asked.has(path));

        // The rest has not arrived in the folder yet.
        if (!wanted.length)
            break;

        for (const [at, path] of wanted.entries()) {
            asked.add(path);

            if (at % 25 === 24)
                tell(`Reading ${at + 1} of ${wanted.length}\u2026`);

            const bytes = await folder.read(path);

            if (bytes)
                from.handOver(path, bytes);
        }
    }

    // What is typed from here on waits for the next round.
    waiting = false;
    from.takeIn(true);
    // First on the phone: if writing stops half way, nothing is lost.
    await kept.put('copy', from.keep());

    if (folder.writes) {
        const out = from.outgoing(await folder.names('objects'), now());

        for (let at = 0; at < out.length; at += 2)
            await folder.write(out[at], out[at + 1]);

        from.sent();
    }

    if (from === notes)
        await keepCopy();

    stamp = seen;
    return true;
}

// One round after the other.
function sync() {
    running ??= syncOnce().then(changed => {
        state = folder ? '' : 'away';

        if (changed)
            refresh();
    }, error => {
        console.error(error);
        waiting = true;
        state = 'failed';
        say(`Not synced: ${error.message}`, 'Try again', sync);
    }).finally(() => {
        running = null;
        tell('');
    });

    return running;
}

function tell(text) {
    const line = document.getElementById('state');

    if (line)
        line.textContent = text;
}

let later = 0;

// Something was changed here.
async function changed() {
    waiting = true;
    clearTimeout(later);
    later = setTimeout(sync, 1500);
    await keepCopy();
}

// ---- Starting ----------------------------------------------------------------------------------

function start(problem = '') {
    const error = make('p', 'bad', problem);
    const screen = make('div', 'start', Object.assign(make('img'), {src: 'icon.png', alt: ''}),
        make('h1', '', 'Aujar Notes'));

    if (folder) {
        screen.append(...signIn(error));
        main.replaceChildren(screen);
        return;
    }

    screen.append(make('p', '', `Choose the folder your computers sync through: the one with \u201c${NAME}\u201d ` +
        'in it. It has to be on this phone, for example with Syncthing.'), error);

    if (canWrite()) {
        screen.append(button('big', 'Choose Folder', async () => {
            try {
                const chosen = await Folder.of(await showDirectoryPicker({mode: 'readwrite'}));

                chosen ? await use(chosen) : error.replaceChildren(missing);
            } catch (fault) {
                if (fault.name !== 'AbortError')
                    error.textContent = fault.message;
            }
        }));
    } else if (canRead()) {
        const field = Object.assign(make('input'), {type: 'file', webkitdirectory: true, hidden: true});

        field.addEventListener('change', () => {
            const chosen = Files.of(field.files);

            chosen ? use(chosen) : error.replaceChildren(missing);
        });
        screen.append(field, button('big', 'Choose Folder', () => field.click()),
            make('p', '', 'This browser can only read folders. To write here too, use Chrome on Android.'));
    } else {
        screen.append(make('p', 'bad', 'This browser cannot open folders. Use Chrome on Android, or ' +
            'Safari on an iPhone or iPad with a current system.'));
    }

    screen.append(make('p', 'dim', 'Everything stays on this phone: the page has no server and cannot ' +
        'send your notes anywhere.'));
    main.replaceChildren(screen);
}

const missing = `There is no \u201c${NAME}\u201d in that folder. Turn sync on in Aujar on a computer first ` +
    '(Settings \u203a Sync), and wait until the folder has arrived here.';

let keyFile = null;

async function use(chosen) {
    folder = chosen;
    keyFile = await folder.read('key');
    start();
}

function signIn(error) {
    const field = Object.assign(make('input', 'field'), {type: 'password', autocomplete: 'off',
        placeholder: 'Sync password'});
    const stay = Object.assign(make('input'), {type: 'checkbox'});
    const go = button('big', 'Open', () => form.requestSubmit());
    const form = make('form', 'start', make('p', '', 'The password you chose in Settings \u203a Sync on your ' +
        'computer. It is not the vault\u2019s master password.'), field, error,
    make('label', 'tick', stay, make('span', '', 'Stay signed in on this phone',
        make('br'), make('span', 'dim', 'Only when nobody else can unlock it'))), go);

    form.style.padding = '0';
    field.setAttribute('aria-label', 'Sync password or code');
    form.addEventListener('submit', async event => {
        event.preventDefault();

        if (!field.value || go.disabled)
            return;

        go.disabled = true;
        go.textContent = 'Opening\u2026';
        error.textContent = '';

        // While this is a tap: later the browser would refuse to ask.
        const allowed = folder?.allow().catch(() => false);

        // Deriving the key keeps the page busy: first let it say so.
        await new Promise(done => setTimeout(done, 60));

        try {
            const opened = new Notes(keyFile, field.value, phoneName(), await kept.get('copy'));

            if (stay.checked)
                await kept.putKey(opened.key());
            else
                await kept.drop('key');

            await allowed;
            await enter(opened);
        } catch (fault) {
            error.textContent = fault.message;
            go.disabled = false;
            go.textContent = 'Open';
            field.select();
        }
    });

    const rows = [form];

    if ('BarcodeDetector' in window && navigator.mediaDevices) {
        rows.push(button('plain', 'Scan a computer\u2019s QR code instead', () => scan(code => {
            field.value = code;
            form.requestSubmit();
        })));
    }

    rows.push(button('plain', 'Another folder', async () => {
        if (await kept.get('waiting') && !await ask('Use another folder?', 'Some of what you wrote on this ' +
            'phone is not in the sync folder yet, and would be lost.', 'Use Another', true))
            return;

        folder = null;
        start();
    }));
    return rows;
}

// The code of Settings › Sync › Show Code on a computer.
async function scan(found) {
    const video = Object.assign(make('video'), {playsInline: true, muted: true});
    const box = make('dialog', '', make('h2', '', 'Scan the code'), make('p', '',
        'On the computer: Settings \u203a Sync \u203a Show Code.'), video,
    make('div', 'acts', button('', 'Cancel', () => box.close())));
    let stream = null;

    box.addEventListener('close', () => {
        stream?.getTracks().forEach(track => track.stop());
        stream = null;
        box.remove();
    });
    document.body.append(box);
    box.showModal();

    try {
        stream = await navigator.mediaDevices.getUserMedia({video: {facingMode: 'environment'}});

        if (!box.open) {
            stream.getTracks().forEach(track => track.stop());
            return;
        }

        video.srcObject = stream;
        await video.play();

        const detector = new BarcodeDetector({formats: ['qr_code']});

        while (stream) {
            const [code] = await detector.detect(video);

            if (code?.rawValue.toUpperCase().startsWith('AUJAR-SYNC:')) {
                box.close();
                found(code.rawValue);
                return;
            }

            await new Promise(done => setTimeout(done, 200));
        }
    } catch (fault) {
        if (box.open) {
            box.close();
            say(`No camera: ${fault.message}`);
        }
    }
}

function phoneName() {
    const agent = navigator.userAgent;

    return /iPhone/.test(agent) ? 'iPhone' : /iPad/.test(agent) ? 'iPad'
        : /Android/.test(agent) ? 'Android phone' : 'Web page';
}

async function enter(opened) {
    notes = opened;
    waiting = await kept.get('waiting') ?? false;
    await kept.put('keyFile', keyFile);

    if (folder?.root)
        await kept.put('folder', folder.root);

    history.replaceState({view: 'list'}, '');
    show({view: 'list'});
    // The browser may not throw the copy away to make room.
    navigator.storage?.persist?.();
    stamp = '';
    await sync();
}

async function begin() {
    await init();
    keyFile = await kept.get('keyFile') ?? null;

    const handle = await kept.get('folder');

    if (handle)
        folder = new Folder(handle);

    if (!keyFile) {
        folder = null;
        start();
        return;
    }

    const key = await kept.getKey();

    if (key) {
        try {
            await enter(Notes.again(keyFile, key, phoneName(), await kept.get('copy')));
            return;
        } catch (fault) {
            console.error(fault);
        }
    }

    // Read-only browsers do not keep the folder: the copy opens without it.
    main.replaceChildren(make('div', 'start', Object.assign(make('img'), {src: 'icon.png', alt: ''}),
        make('h1', '', 'Aujar Notes'), ...signIn(make('p', 'bad', ''))));
}

// ---- The list ----------------------------------------------------------------------------------

const ROWS = 60;

function row(note) {
    const title = make('b', '', make('span', '', note.title));
    const facts = [note.folder, ...note.labels.map(label => `#${label}`)];

    if (note.pinned)
        title.append(icon('pin'));

    if (note.locked)
        title.append(icon('lock'));

    if (note.checks[1])
        facts.unshift(`${note.checks[0]} of ${note.checks[1]} done`);

    const made = button('row', [title, note.about ? make('p', '', note.about) : null,
        make('small', '', [when(note.updated), ...facts].filter(Boolean).join(' \u00b7 '))]
        .filter(Boolean), () => go({view: 'note', id: note.id}));

    if (note.color)
        made.style.setProperty('--tint', note.color);

    return made;
}

function when(seconds) {
    const date = new Date(seconds * 1000);
    const day = {day: 'numeric', month: 'short'};

    if (!seconds)
        return '';

    if (date.toDateString() === new Date().toDateString())
        return date.toLocaleTimeString([], {hour: '2-digit', minute: '2-digit'});

    return date.toLocaleDateString([], date.getFullYear() === new Date().getFullYear() ? day
        : {...day, year: 'numeric'});
}

const writable = () => !folder || folder.writes;

function rowsOf() {
    const found = JSON.parse(notes.list(list.kept, list.folder, list.query));
    const rows = found.slice(0, list.from + ROWS).map(row);

    if (!found.length) {
        rows.push(make('p', 'quiet', list.query ? 'Nothing matches'
            : list.kept === 'trash' ? 'The Trash is empty' : 'No notes here yet'));
    }

    if (found.length > rows.length) {
        rows.push(button('plain', `Show more (${found.length - rows.length} left)`, () => {
            list.from += ROWS;
            box().replaceChildren(...rowsOf());
        }));
    }

    return rows;
}

const box = () => document.getElementById('rows');

function showList() {
    const search = Object.assign(make('input', 'field search'), {type: 'search',
        placeholder: {notes: 'Search notes', archive: 'Search the archive', trash: 'Search the Trash'}[list.kept],
        value: list.query});
    const chips = ['', ...notes.folders()].map(name => {
        const made = button(`chip${name === list.folder ? ' on' : ''}`, name || 'All', () => {
            list.folder = name;
            list.from = 0;
            showList();
        });

        made.setAttribute('aria-pressed', name === list.folder);
        return made;
    });
    const rows = make('div', '', ...rowsOf());
    const line = make('div', 'dim');

    rows.id = 'rows';
    line.id = 'state';
    search.setAttribute('aria-label', 'Search');
    search.addEventListener('input', () => {
        list.query = search.value;
        list.from = 0;
        rows.replaceChildren(...rowsOf());
    });

    const top = make('div', 'top', make('div', 'grow', search), round('sync', 'Sync now', async () => {
        if (!folder || !await folder.allow().catch(() => false)) {
            pickAgain();
            return;
        }

        stamp = '';
        await sync();

        if (!state)
            say(folder.writes ? 'Everything is synced' : 'Read again');
    }), round('more', 'More', () => menu(
        list.kept !== 'notes' && ['notes', 'Notes', () => turn('notes')],
        list.kept !== 'archive' && ['archive', 'Archive', () => turn('archive')],
        list.kept !== 'trash' && ['trash', 'Trash', () => turn('trash')],
        ['folder', 'Choose the folder again', pickAgain],
        ['out', 'Sign out', signOut],
    )));

    main.replaceChildren(...[top, chips.length > 1 ? make('div', 'chips', ...chips) : null, banner(), line, rows,
        writable() && list.kept === 'notes' ? add() : null].filter(Boolean));
}

function turn(to) {
    Object.assign(list, {kept: to, folder: '', from: 0, query: ''});
    showList();
}

function add() {
    const made = button('add', icon('plus'), () => go({view: 'edit', id: null}));

    made.setAttribute('aria-label', 'New note');
    return made;
}

// Why this is not all there could be.
function banner() {
    if (!folder)
        return bar('These are your notes as they were the last time.', 'Choose the folder', pickAgain);

    if (!folder.writes)
        return bar('Reading only: this browser cannot write into folders.');

    const line = make('div');

    folder.allowed().then(allowed => {
        if (!allowed) {
            line.replaceWith(bar('Aujar may not use the sync folder now.', 'Allow', async () => {
                if (await folder.allow().catch(() => false)) {
                    stamp = '';
                    await sync();
                    refresh();
                }
            }));
        }
    });
    return line;
}

function bar(text, verb, act) {
    const line = make('div', 'note-bar', text);

    if (verb)
        line.append(' ', button('chip on', verb, act));

    return line;
}

async function pickAgain() {
    try {
        if (canWrite()) {
            const chosen = await Folder.of(await showDirectoryPicker({mode: 'readwrite'}));

            await take(chosen);
        } else {
            const field = Object.assign(make('input'), {type: 'file', webkitdirectory: true});

            field.addEventListener('change', () => take(Files.of(field.files)));
            field.click();
        }
    } catch (fault) {
        if (fault.name !== 'AbortError')
            say(fault.message);
    }
}

async function take(chosen) {
    const key = chosen && await chosen.read('key');

    if (!key) {
        say('There is no sync folder in there');
        return;
    }

    if (key.length !== keyFile.length || key.some((byte, at) => byte !== keyFile[at])) {
        say('That is another sync folder. Sign out first to use it');
        return;
    }

    folder = chosen;

    if (folder.root)
        await kept.put('folder', folder.root);

    stamp = '';
    await sync();
    refresh();
}

async function signOut() {
    const about = waiting ? 'Some of what you wrote here is not in the sync folder yet, and would be lost. '
        : '';

    if (!await ask('Sign out?', `${about}The copy of your notes is taken off this phone. The sync folder ` +
        'and your computers keep theirs.', 'Sign Out', true))
        return;

    clearTimeout(later);
    await running;
    await kept.clear();
    location.replace(location.pathname);
}

// ---- A note ------------------------------------------------------------------------------------

let pictures = [];

function forgetPictures() {
    pictures.forEach(address => URL.revokeObjectURL(address));
    pictures = [];
}

const TYPES = {png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp',
    svg: 'image/svg+xml', bmp: 'image/bmp', avif: 'image/avif'};

async function address(name, type) {
    const path = notes.pictureFile(name);
    const sealed = path && folder && await folder.allowed() && await folder.read(path);
    const bytes = sealed && notes.picture(name, sealed);

    if (!bytes)
        return null;

    const made = URL.createObjectURL(new Blob([bytes], {type}));

    pictures.push(made);
    return made;
}

function showNote(id) {
    const text = notes.note(id, dark.matches);

    if (!text) {
        go({view: 'list'}, true);
        return;
    }

    const note = JSON.parse(text);
    const body = make('div', 'text');
    const editable = writable() && !note.locked;

    // Only tags that `aujar_vault::notes::html` writes: see its tests.
    body.innerHTML = note.html;

    for (const image of body.querySelectorAll('img[data-file]')) {
        const name = image.dataset.file;

        address(name, TYPES[name.split('.').at(-1).toLowerCase()] ?? 'application/octet-stream').then(found => {
            if (found)
                image.src = found;
            else
                image.replaceWith(make('span', 'gone', `Picture not here yet${image.alt && `: ${image.alt}`}`));
        });
    }

    body.addEventListener('click', async event => {
        const link = event.target.closest('a');

        if (link?.dataset.note) {
            const found = notes.find(link.dataset.note);

            found ? go({view: 'note', id: found}) : say('There is no such note');
        } else if (link?.dataset.open) {
            const found = await address(link.dataset.open, 'application/octet-stream');

            if (found)
                Object.assign(make('a'), {href: found, download: link.textContent}).click();
            else
                say('This file is not here yet');
        }
    });

    const tick = act => event => {
        // Drawn again from what the note says now.
        if (!act())
            say('This note was changed or is locked');
        else
            changed();

        event.target.blur();
        showNote(id);
    };

    for (const field of body.querySelectorAll('input[data-task]')) {
        field.disabled = !editable;
        field.addEventListener('change', tick(() => notes.toggle(id, Number(field.dataset.task), now())));
    }

    note.tasks.forEach(([words, done], at) => {
        const field = Object.assign(make('input'), {type: 'checkbox', checked: done, disabled: !editable});
        const label = make('div');

        label.innerHTML = words;
        field.addEventListener('change', tick(() => notes.check(id, at, now())));
        body.append(make('div', 'item', field, label));
    });

    if (note.board) {
        const image = make('img', 'board');
        const made = URL.createObjectURL(new Blob([note.board], {type: 'image/svg+xml'}));

        pictures.push(made);
        image.src = made;
        image.alt = 'The board';
        body.append(image);
    }

    for (const comment of note.comments) {
        body.append(make('div', 'remark', comment.about ? make('i', '', `\u201c${comment.about}\u201d`) : null,
            make('div', '', make('b', '', comment.by ? `${comment.by}: ` : ''), comment.text),
            ...comment.replies.map(([by, words]) => make('div', '', make('b', '', by ? `${by}: ` : ''), words))));
    }

    const move = (to, words) => {
        const from = note.place;

        if (!notes.moveTo(id, to, now()))
            return;

        changed();
        history.back();
        say(words, 'Undo', () => {
            notes.moveTo(id, from, now());

            if (note.pinned)
                notes.pin(id, true);

            changed();
            refresh();
        });
    };
    const top = make('div', 'top', round('back', 'Back', () => history.back()), make('div', 'grow'));

    if (editable && note.place === 'notes') {
        top.append(round('pin', note.pinned ? 'Take off the pin' : 'Pin', () => {
            notes.pin(id, !note.pinned);
            changed();
            showNote(id);
        }, note.pinned));

        if (note.text !== null)
            top.append(round('pen', 'Edit', () => go({view: 'edit', id})));
    }

    if (editable) {
        top.append(round('more', 'More', () => menu(
            note.place !== 'notes' && ['notes', 'Put back into the notes', () => move('notes', 'Put back')],
            note.place === 'notes' && ['archive', 'Archive', () => move('archive', 'Archived')],
            note.place !== 'trash' && ['trash', 'Move to Trash', () => move('trash', 'Moved to the Trash')],
        )));
    }

    const facts = [note.folder, ...note.labels.map(label => `#${label}`), when(note.updated),
        note.locked && 'Locked', note.text === null && `${note.kind}: change it on a computer`];

    main.replaceChildren(top, make('h1', 'title', note.title || (note.text === null ? note.heading : '')),
        make('div', 'dim', facts.filter(Boolean).join(' \u00b7 ')), body);
}

// ---- Writing -----------------------------------------------------------------------------------

// What is being written: kept with every pause, so nothing is lost when the phone rings.
let draft = null;

function saveDraft() {
    if (!draft)
        return;

    const [title, text] = [draft.title.value, draft.text.value];

    if (title === draft.was[0] && text === draft.was[1])
        return;

    if (!draft.id) {
        if (!title.trim() && !text.trim())
            return;

        draft.id = notes.add(title, text, list.kept === 'notes' ? list.folder : '', now());
        // So that going back and forth finds the note, not another new one.
        if (history.state?.view === 'edit' && !history.state.id)
            history.replaceState({view: 'edit', id: draft.id}, '');
    } else if (!notes.write(draft.id, title, draft.before, text, now())) {
        // A computer changed it while it was open here. Both stay.
        draft.id = notes.add(`${title} (from this phone)`, text, list.folder, now());
        say('Changed on a computer meanwhile: yours is kept as a second note');
    }

    draft.was = [title, text];
    draft.before = JSON.parse(notes.note(draft.id, false)).text;
    changed();
}

let pause = 0;

function showEdit(id) {
    const note = id ? JSON.parse(notes.note(id, false) ?? 'null') : {title: '', text: ''};

    if (!note || note.locked) {
        history.back();
        return;
    }

    const title = Object.assign(make('input'), {value: note.title, placeholder: 'Title'});
    const text = Object.assign(make('textarea'), {value: note.text, placeholder: 'Write\u2026'});

    // The field has line ends of its own.
    draft = {id, title, text, before: note.text, was: [title.value, text.value]};

    for (const field of [title, text]) {
        field.addEventListener('input', () => {
            clearTimeout(pause);
            pause = setTimeout(saveDraft, 1200);
        });
    }

    const typed = () => text.dispatchEvent(new Event('input'));
    // Put `mark` before the lines that are picked.
    const lines = mark => () => {
        const from = text.value.lastIndexOf('\n', text.selectionStart - 1) + 1;
        const end = text.selectionEnd;
        const picked = text.value.slice(from, end);
        const all = picked.split('\n').every(line => line.startsWith(mark));

        text.setRangeText(picked.split('\n').map(line => all ? line.slice(mark.length) : mark + line)
            .join('\n'), from, end, 'end');
        text.focus();
        typed();
    };
    const bold = () => {
        const [from, end] = [text.selectionStart, text.selectionEnd];

        text.setRangeText(`**${text.value.slice(from, end)}**`, from, end, 'end');

        if (from === end)
            text.setSelectionRange(from + 2, from + 2);

        text.focus();
        typed();
    };

    text.addEventListener('keydown', event => {
        if (event.key !== 'Enter' || event.isComposing || text.selectionStart !== text.selectionEnd)
            return;

        // The next item of the list; an empty one ends it.
        const from = text.value.lastIndexOf('\n', text.selectionStart - 1) + 1;
        const line = text.value.slice(from, text.selectionStart);
        const mark = /^(\s*[-*] (?:\[[ xX]\] )?)(.*)$/.exec(line);

        if (!mark)
            return;

        event.preventDefault();

        if (mark[2])
            text.setRangeText(`\n${mark[1].replace(/\[[xX]\]/, '[ ]')}`, text.selectionStart, text.selectionStart, 'end');
        else
            text.setRangeText('', from, text.selectionStart, 'end');

        typed();
    });

    const camera = Object.assign(make('input'), {type: 'file', accept: 'image/*', hidden: true});

    camera.addEventListener('change', async () => {
        const [file] = camera.files;

        if (!file || !folder?.writes || !await folder.allowed()) {
            if (file)
                say('Pictures need the sync folder: allow it first');

            return;
        }

        try {
            const ending = /\.(\w+)$/.exec(file.name)?.[1] ?? file.type.split('/')[1] ?? 'jpg';
            const [name, path, bytes] = notes.addPicture(ending.toLowerCase(),
                new Uint8Array(await file.arrayBuffer()));

            await folder.write(path, bytes);
            text.setRangeText(`\n![](${name})\n`, text.selectionEnd, text.selectionEnd, 'end');
            typed();
        } catch (fault) {
            say(`Not added: ${fault.message}`);
        }
    });

    const top = make('div', 'top', round('back', 'Done', () => history.back()), make('div', 'grow'),
        make('span', 'dim', 'Saves by itself'));
    const tools = make('div', 'tools', round('task', 'To-do', lines('- [ ] ')), round('list', 'List', lines('- ')),
        round('heading', 'Heading', lines('## ')), round('bold', 'Bold', bold),
        round('picture', 'Picture', () => camera.click()), camera);

    // The field keeps the caret, and the keyboard stays.
    tools.addEventListener('mousedown', event => event.preventDefault());
    main.replaceChildren(top, make('div', 'edit', title, text), tools);

    if (!id)
        text.focus();
}

// ---- Going about -------------------------------------------------------------------------------

function show(to) {
    clearTimeout(pause);
    saveDraft();
    draft = null;
    forgetPictures();
    shown = to;

    if (to.view === 'note')
        showNote(to.id);
    else if (to.view === 'edit')
        showEdit(to.id);
    else
        showList();
}

function go(to, instead = false) {
    if (instead)
        history.replaceState(to, '');
    else
        history.pushState(to, '');

    show(to);
    scrollTo(0, 0);
}

// Something arrived. What someone writes in stays as it is.
function refresh() {
    if (shown.view === 'list' && document.activeElement?.type !== 'search')
        showList();
    else if (shown.view === 'list')
        box().replaceChildren(...rowsOf());
    else if (shown.view === 'note')
        showNote(shown.id);
}

addEventListener('popstate', event => notes && show(event.state ?? {view: 'list'}));
document.addEventListener('visibilitychange', () => {
    if (!notes)
        return;

    if (document.visibilityState === 'hidden')
        saveDraft();

    sync();
});
dark.addEventListener('change', () => notes && refresh());
setInterval(() => notes && document.visibilityState === 'visible' && sync(), 20_000);

if ('serviceWorker' in navigator)
    navigator.serviceWorker.register('sw.js').catch(error => console.warn(error));

begin().catch(error => {
    console.error(error);
    main.replaceChildren(make('p', 'quiet bad', `Aujar Notes did not start: ${error.message}`));
});
