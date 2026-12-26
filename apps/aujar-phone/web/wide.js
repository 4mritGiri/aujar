// The page in a wide window, on a computer or a tablet: a sidebar with the folders, a field that goes
// anywhere (Ctrl+K), shortcuts, and files and notes that are dragged.

import {act, app, noteOf, setPrefs, writable} from './store.js';
import {button, field, icon, make, round, say, sheet} from './ui.js';

const wide = matchMedia('(min-width: 900px)');
const HOME = {view: 'home', folder: ''};
// So many notes are shown in an open folder.
const MANY = 60;
const KINDS = {Document: 'notes', Markdown: 'code', Database: 'table', Board: 'draw'};

const side = make('aside');
const open = new Set();
// What `app.js` does: `create(folder)`, `folderMenu(path)`, `noteMenu(id)`, `newFolder(folder)`, `commands()`
// and `dropped(files, folder)`.
let acts = null;
let shown = HOME;

const list = wanted => JSON.parse(app.notes.list(JSON.stringify({place: 'notes', order: app.prefs.order, ...wanted})));
const isOpen = () => app.prefs.side !== false;

export function toggle() {
    setPrefs({side: !isOpen()});
    draw(shown);
}

// ---- The sidebar -------------------------------------------------------------------------------

function place(key, name, text, act, {on = false, count = '', depth = 0} = {}) {
    const made = button(`place${on ? ' on' : ''}`, [icon(name), make('span', 'grow', text),
        count ? make('small', '', String(count)) : null].filter(Boolean), act);

    made.dataset.key = key;
    made.title = text;
    made.style.setProperty('--depth', depth);

    if (on)
        made.setAttribute('aria-current', 'page');

    return made;
}

const menuOn = (box, act) => box.addEventListener('contextmenu', event => {
    event.preventDefault();
    act();
});

function noteRow(note, depth) {
    const made = place(note.id, KINDS[note.kind], note.title, () => app.go({view: 'note', id: note.id}),
        {on: shown.id === note.id, depth});

    menuOn(made, () => acts.noteMenu(note.id));
    drags(made, note.id);
    return made;
}

function tree(parent, depth) {
    return JSON.parse(app.notes.foldersIn(parent)).flatMap(({path, name, count}) => {
        const isUnfolded = open.has(path);
        const row = place(path, 'folder', name, () => app.go({view: 'home', folder: path}),
            {on: shown.view === 'home' && shown.folder === path, count, depth});
        const fold = button(`fold${isUnfolded ? ' on' : ''}`, icon('next'), () => {
            if (!open.delete(path))
                open.add(path);

            draw(shown);
        });
        const more = button('fold more', icon('more'), () => acts.folderMenu(path));
        const line = make('div', 'branch', fold, row, more);

        fold.setAttribute('aria-label', `${isUnfolded ? 'Close' : 'Open'} ${name}`);
        fold.setAttribute('aria-expanded', isUnfolded);
        fold.dataset.key = `fold ${path}`;
        fold.style.setProperty('--depth', depth);
        more.setAttribute('aria-label', `Folder ${name}`);
        line.dataset.folder = path;
        menuOn(row, () => acts.folderMenu(path));

        return isUnfolded ? [line, ...tree(path, depth + 1),
            ...list({folder: path, deep: false}).slice(0, MANY).map(note => noteRow(note, depth + 1))] : [line];
    });
}

// Show the sidebar for where one is, when there is room for it.
export function draw(to) {
    // The folder of what is open is open too, once.
    const folder = to.view === 'note' ? app.notes && noteOf(to.id)?.folder : to.folder;

    if (folder && (to.id !== shown.id || to.folder !== shown.folder)) {
        const parts = folder.split('/');
        const last = to.view === 'note' ? parts.length : parts.length - 1;

        for (let at = 1; at <= last; at += 1)
            open.add(parts.slice(0, at).join('/'));
    }

    shown = to;

    const is = Boolean(acts && app.notes && wide.matches);

    document.body.dataset.wide = is ? isOpen() ? 'side' : 'closed' : '';

    if (!is) {
        side.replaceChildren();
        return;
    }

    const at = side.querySelector('.places')?.scrollTop ?? 0;
    const focus = side.contains(document.activeElement) ? document.activeElement.dataset.key : null;

    if (!isOpen()) {
        side.replaceChildren(round('list', 'Show the sidebar (Ctrl+\\)', toggle));
        return;
    }

    const due = list({only: 'reminders', deep: true}).filter(note => note.rang).length;
    const goes = (key, name, text, to, more = {}) => place(key, name, text, () => app.go(to), {on: Object.keys(to)
        .every(part => (shown[part] ?? '') === to[part]) && (shown.label ?? '') === (to.label ?? '')
        && (shown.only ?? '') === (to.only ?? ''), ...more});
    const labels = app.notes.labels();
    const places = make('div', 'places',
        goes('home', 'home', 'Home', HOME),
        goes('notes', 'all', 'All notes', {view: 'list', place: 'notes'}),
        goes('bell', 'bell', 'Reminders', {view: 'list', place: 'notes', only: 'reminders'}, {count: due}),
        make('div', 'part-of', make('span', 'grow', 'Folders'), writable()
            ? round('plus', 'New folder', () => acts.newFolder('')) : null),
        ...tree('', 0),
        ...labels.length ? [make('div', 'part-of', 'Labels'), ...labels.map(label => goes(`#${label}`, 'label', label,
            {view: 'list', place: 'notes', label}))] : [],
        make('div', 'part-of', 'More'),
        goes('archive', 'archive', 'Archive', {view: 'list', place: 'archive'}),
        goes('trash', 'trash', 'Trash', {view: 'list', place: 'trash'}));

    side.replaceChildren(make('div', 'side-top', make('b', 'grow', 'Aujar Notes'),
        round('list', 'Hide the sidebar (Ctrl+\\)', toggle)),
    ...writable() ? [button('big fresh', [icon('plus'), ' New'], () => acts.create(shown.folder ?? ''))] : [],
    button('field seek', [icon('find'), make('span', 'grow', 'Find or do\u2026'), make('kbd', '', 'Ctrl K')], palette),
    places, goes('settings', 'settings', 'Settings', {view: 'settings'}));
    places.scrollTop = at;

    if (focus)
        side.querySelector(`[data-key="${CSS.escape(focus)}"]`)?.focus();
}

// ---- Anywhere at once --------------------------------------------------------------------------

function palette() {
    const words = field({placeholder: 'A note, a folder or something to do\u2026', autocomplete: 'off'});
    const rows = make('div', 'found');
    const box = sheet('', [words, rows]);
    let picked = 0;
    let found = [];

    const pick = at => {
        picked = Math.max(0, Math.min(found.length - 1, at));
        [...rows.children].forEach((row, at) => {
            row.classList.toggle('on', at === picked);
            row.setAttribute('aria-selected', at === picked);
        });
        rows.children[picked]?.scrollIntoView({block: 'nearest'});
    };
    const run = at => {
        const [,,, act] = found[at] ?? [];

        if (act) {
            box.close();
            act();
        }
    };
    const draw = () => {
        const query = words.value.trim();
        const parts = query.toLowerCase().split(/\s+/).filter(Boolean);
        const has = text => parts.every(part => text.toLowerCase().includes(part));

        found = [
            ...list({query, deep: true, order: 'edited'}).slice(0, query ? 12 : 6).map(note =>
                [KINDS[note.kind], note.title, note.folder, () => app.go({view: 'note', id: note.id})]),
            ...(query ? app.notes.folders() : []).filter(has).slice(0, 6).map(folder =>
                ['folder', folder.split('/').at(-1), folder, () => app.go({view: 'home', folder})]),
            ...acts.commands().filter(([, text]) => has(text)),
        ];

        if (query && writable()) {
            found.push(['plus', `New note \u201c${query}\u201d`, '', () => app.make({kind: 'document', folder: shown.folder ?? '',
                title: query})]);
        }

        rows.replaceChildren(...found.map(([name, text, about], at) => {
            const row = button('pick', [icon(name), make('span', '', text), make('small', 'dim', about)], () => run(at));

            row.setAttribute('role', 'option');
            row.addEventListener('pointermove', () => at !== picked && pick(at));
            return row;
        }));
        pick(0);
    };

    box.classList.add('palette');
    rows.setAttribute('role', 'listbox');
    words.setAttribute('aria-label', 'Find or do');
    words.addEventListener('input', draw);
    words.addEventListener('keydown', event => {
        if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
            event.preventDefault();
            pick(picked + (event.key === 'ArrowDown' ? 1 : -1));
        } else if (event.key === 'Enter' && !event.isComposing) {
            event.preventDefault();
            run(picked);
        }
    });
    draw();
    words.focus();
}

const KEYS = [['Ctrl+K', 'Find a note or a folder, or do something'], ['Alt+N', 'New note'], ['Ctrl+\\', 'Show or hide the sidebar'],
    ['Ctrl+,', 'Settings'], ['Ctrl+/', 'These shortcuts'], ['Ctrl+B, Ctrl+I, Ctrl+E', 'Bold, italic, code'],
    ['Ctrl+Z, Ctrl+Y', 'Undo, redo'], ['Tab, Shift+Tab', 'Move a list item in or out'], ['/', 'In a note: everything you can put in'],
    ['Esc', 'Done writing, or close what is open'], ['Right click', 'The menu of a note or a folder']];

function shortcuts() {
    const box = sheet('Shortcuts', [make('div', 'facts', KEYS.flatMap(([keys, text]) =>
        [make('kbd', '', keys), make('span', '', text)])), make('div', 'acts', button('', 'Close', () => box.close()))]);
}

export const commands = [['list', 'Show or hide the sidebar', 'Ctrl+\\', toggle], ['info', 'Shortcuts', 'Ctrl+/', shortcuts]];

addEventListener('keydown', event => {
    if (!acts || !app.notes || document.querySelector('dialog[open]'))
        return;

    const command = (event.ctrlKey || event.metaKey) && !event.shiftKey && !event.altKey;
    const does = command ? {k: palette, '\\': wide.matches && toggle, ',': () => app.go({view: 'settings'}), '/': shortcuts}[event.key]
        : event.altKey && !event.ctrlKey && event.code === 'KeyN' && writable()
            && (() => app.make({kind: 'document', folder: shown.folder ?? ''}));

    if (does) {
        event.preventDefault();
        app.flush();
        does();
    }
});

// ---- Dragging ----------------------------------------------------------------------------------

const NOTE = 'application/x-aujar-note';
let into = null;

// The note can be dragged onto a folder.
export function drags(box, id) {
    if (!wide.matches || !writable())
        return;

    box.draggable = true;
    box.addEventListener('dragstart', event => {
        event.dataTransfer.setData(NOTE, id);
        event.dataTransfer.effectAllowed = 'move';
    });
}

function mark(box) {
    if (into !== box) {
        into?.classList.remove('into');
        box?.classList.add('into');
        into = box;
    }
}

const kinds = event => [...event.dataTransfer?.types ?? []];
const folderAt = event => event.target.closest?.('[data-folder]');

addEventListener('dragover', event => {
    if (!acts || !app.notes)
        return;

    const files = kinds(event).includes('Files');
    const folder = folderAt(event);

    if (files || kinds(event).includes(NOTE) && folder) {
        event.preventDefault();
        event.dataTransfer.dropEffect = files ? 'copy' : 'move';
    }

    mark(files || kinds(event).includes(NOTE) ? folder ?? null : null);
});
addEventListener('dragend', () => mark(null));
addEventListener('dragleave', event => event.relatedTarget === null && mark(null));
addEventListener('drop', event => {
    if (!acts || !app.notes)
        return;

    const folder = folderAt(event)?.dataset.folder;
    const id = event.dataTransfer.getData(NOTE);

    mark(null);

    if (kinds(event).includes('Files')) {
        event.preventDefault();

        // Beneath a question or a file that is open nothing changes.
        if (event.dataTransfer.files.length && !document.querySelector('dialog[open]'))
            acts.dropped([...event.dataTransfer.files], folder ?? shown.folder ?? '');
    } else if (id && folder !== undefined) {
        event.preventDefault();
        moveTo(id, folder);
    }
});

function moveTo(id, folder) {
    const from = noteOf(id)?.folder ?? '';

    if (from === folder)
        return;

    app.flush();

    if (act({do: 'folder', id, folder}) !== null) {
        app.refresh();
        say(`Moved to ${folder}`, 'Undo', () => {
            act({do: 'folder', id, folder: from});
            app.refresh();
        });
    }
}

// ---- Beginning ---------------------------------------------------------------------------------

export function begin(given) {
    acts = given;
    document.body.prepend(side);
    side.setAttribute('aria-label', 'Places');
    wide.addEventListener('change', () => draw(shown));
}
