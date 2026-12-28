// The page: where one is, the lists, a note and the settings. What notes are, and how they sync, is in
// `notes.js`, made from Rust.

import init, {kits} from './notes.js';
import * as board from './board.js';
import {CALENDARS, IN_NEPAL, calendar} from './calendar.js';
import * as data from './data.js';
import * as doc from './doc.js';
import * as looks from './looks.js';
import * as native from './native.js';
import * as pad from './pad.js';
import * as remind from './remind.js';
import {sendOrSave, translate} from './paper.js';
import {openFile, openFiles} from './reader.js';
import {scan} from './scan.js';
import {doubles, wordsOf} from './smart.js';
import {alone, begin, callAgain, connect, phoneName, pickAgain, signOut} from './start.js';
import {act, app, bytesOf, changed, dark, forgetStamp, keepFile, noteOf, now, pickFiles, setPrefs, showPicture, sync,
    typeOf, writable} from './store.js';
import {journal, journalOf, meeting, study} from './templates.js';
import {ask, askFor, button, chip, choose, closeTop, dot, during, field, folderShape, icon, make, round, say, sheet, titled,
    when} from './ui.js';
import {Away} from './wifi.js';
import * as wide from './wide.js';

const main = document.getElementById('main');
const HOME = {view: 'home', folder: ''};
const ROWS = 60;

let shown = HOME;
let query = '';
let from = 0;

app.name = phoneName();

// ---- Going about -------------------------------------------------------------------------------

// The note that was just made: when nothing was written into it, it goes again.
let made = null;

function show(to) {
    doc.leave();
    board.leave();
    titleDone();

    const left = made && made !== to.id && noteOf(made);

    if (left && !left.title && ['', '- [ ]'].includes(left.text.trim()) && !left.tasks.length && !left.sketch
        && !left.remind)
        act({do: 'remove', id: made});

    if (made !== to.id)
        made = null;

    shown = to;
    document.body.dataset.view = to.view;
    document.body.style.removeProperty('--tint');

    ({home: showFolder, list: showList, folders: showFolder, note: showNote, settings: showSettings,
        calendar: showCalendar}[to.view] ?? showFolder)(to);
    wide.draw(shown);
}

function go(to) {
    // Already there: back to the top.
    if (Object.keys({...to, ...shown}).every(key => key === 'top' || to[key] === shown[key]) && !query) {
        scrollTo({top: 0, behavior: 'smooth'});
        return;
    }

    history.replaceState({...history.state, top: scrollY}, '');
    history.pushState(to, '');
    query = '';
    from = 0;
    show(to);
    scrollTo(0, 0);
}

app.go = go;
app.replace = to => {
    history.replaceState(to, '');
    shown = to;
};

const back = () => history.length > 1 ? history.back() : go(HOME);

// Something arrived. What someone writes in stays as it is.
app.refresh = () => {
    if (!app.notes)
        return;

    const typing = document.activeElement?.matches('input:not([type=checkbox]), textarea');

    if (shown.view === 'note') {
        if (doc.isWriting() || typing || document.querySelector('dialog[open]'))
            return;

        if (board.isOpen() && !board.renew())
            return;

        show(shown);
    } else if (typing) {
        document.getElementById('rows')?.replaceChildren(...rowsOf(shown));
        wide.draw(shown);
    } else {
        show(shown);
    }
};

app.flush = () => {
    doc.save();
    board.save();
    titleDone();
};

addEventListener('popstate', event => {
    if (!app.notes)
        return;

    const to = event.state ?? HOME;

    query = '';
    show(to);
    scrollTo(0, to.top ?? 0);
});

// The back button of the app; whether there was somewhere to go.
window.aujarBack = () => {
    if (closeTop())
        return true;

    if (doc.isWriting()) {
        doc.done();
        return true;
    }

    if (!app.notes || shown.view === 'home' && !shown.folder)
        return false;

    history.back();
    return true;
};

// ---- Making things -----------------------------------------------------------------------------

function plus(folder = '') {
    if (!writable())
        return null;

    const made = button('add', icon(['paper', 'glass'].includes(looks.look()) ? 'pen' : 'plus'), () => create(folder));

    made.setAttribute('aria-label', 'New');
    return made;
}

app.make = note => {
    const id = act({do: 'add', note});

    if (id) {
        made = id;
        go({view: 'note', id, fresh: true});
    }

    return id;
};

function create(folder) {
    const kind = (name, text, kind, more = {}) => [name, text, () => app.make({kind, folder, ...more})];
    const templates = JSON.parse(app.notes.list(JSON.stringify({place: 'notes', folder: 'Templates', deep: true})));

    const box = titled(folder ? `New in ${folder.split('/').at(-1)}` : 'New',
        kind('notes', 'Note', 'document'),
        ['task', 'Checklist', () => app.make({kind: 'document', folder, text: '- [ ] '})],
        kind('table', 'Database', 'database'), kind('draw', 'Board', 'board'),
        ['picture', 'Photo', async () => {
            const files = await pickFiles('image/*', true);
            const names = [];

            for (const file of files)
                names.push(await keepFile(file));

            const text = names.filter(Boolean).map(name => `![](${name})`).join('\n\n');

            if (text)
                app.make({kind: 'document', folder, text});
        }],
        ['scan', 'Scan paper or a QR code', () => scan({folder})],
        ['file', 'Open a file', () => openFiles(folder)],
        ['folder', 'Folder', () => newFolder(folder)],
        ['copy', 'From a template', () => titled('Templates', ...ready(folder), ...kitRows(folder), ...templates.map(note =>
            ['notes', note.title, () => {
                const old = noteOf(note.id);
                const today = new Date(Date.now() - new Date().getTimezoneOffset() * 60_000).toISOString().slice(0, 10);

                app.make({kind: old.kind.toLowerCase(), folder, labels: old.labels, color: old.colorName,
                    checks: old.tasks, title: old.title.replaceAll('{{date}}', today),
                    text: old.text.replaceAll('{{date}}', today)});
            }]), ['settings', 'More templates\u2026', chooseUses])],
        ['open', 'Import files', () => importFiles(folder)]);

    box.classList.add('new');

    if (looks.look() === 'aujar')
        box.querySelector('h2').after(quick(folder, box));
}

let allKits = null;

const kitsOf = () => allKits ??= JSON.parse(kits());

const KIT_ICONS = {students: 'pen', teachers: 'draw', business: 'table', stories: 'notes', scripts: 'text', anime: 'picture',
    everyday: 'task'};

// A note from a template of what Aujar is used for.
const fromKit = (note, folder) => {
    const day = new Date().toLocaleDateString([], {dateStyle: 'long'});
    const dated = text => text.replaceAll('{{date}}', day);

    app.make({kind: note.kind.toLowerCase(), folder, title: dated(note.title), text: dated(note.text)});
};

// The rows of a menu with the templates of what was chosen.
const kitRows = folder => kitsOf().filter(({id}) => app.prefs.kits?.includes(id)).flatMap(({notes}) =>
    // A meeting is offered above them.
    notes.filter(({name}) => name !== 'Meeting').map(note => [KINDS[note.kind], note.name, () => fromKit(note, folder)]));

// What it is used for: any of them, or none. `then` is called after each tap.
const uses = then => make('div', 'chips wrap uses', kitsOf().map(({id, name}) => {
    const now = app.prefs.kits ?? [];
    const isOn = now.includes(id);

    return chip([icon(KIT_ICONS[id]), ` ${name}`], () => setPrefs({kits: isOn ? now.filter(one => one !== id) : [...now, id]})
        .then(then), isOn);
}));

function chooseUses() {
    const about = make('p', '', 'Your choice brings fitting templates under + \u203a From a template. Nothing else changes.');
    const box = sheet('What do you use Aujar for?', [about, uses(function again() {
        box.querySelector('.uses').replaceWith(uses(again));
    }), make('div', 'acts', button('on', 'Done', () => {
        box.close();
        app.refresh();
    }))]);
}

// An empty home asks what it is for, and offers what goes with that.
function welcome() {
    const box = make('div', 'welcome');
    const fill = () => {
        const some = kitsOf().filter(({id}) => app.prefs.kits?.includes(id));

        box.replaceChildren(make('h2', '', 'What will you use it for?'),
            make('p', 'dim', 'Choose one or more, or just begin with the button below.'), uses(fill),
            ...some.flatMap(({name, notes}) => [make('h3', '', name), make('div', 'folders starts', notes.map(note =>
                button('start-of', [icon(KINDS[note.kind]), make('span', '', note.name)], () => fromKit(note, ''))))]));
    };

    fill();
    return box;
}

// Those that come with the app.
function ready(folder) {
    const today = new Date();
    const written = app.notes.find(journalOf(today));

    return [['task', 'Meeting', () => app.make({...meeting(today), folder})],
        ['notes', 'Study notes', () => app.make({...study(today), folder})],
        ['calendar', written ? 'Journal of today' : 'Daily journal', () => written ? go({view: 'note', id: written})
            : app.make(journal(today))]];
}

// A thought that needs no page of its own.
function quick(folder, box) {
    const words = field({placeholder: 'Write something quick \u2026', enterKeyHint: 'done'});
    const form = make('form', '', words);

    words.setAttribute('aria-label', 'Write something quick');
    form.addEventListener('submit', event => {
        event.preventDefault();

        const id = words.value.trim() && act({do: 'add', note: {kind: 'document', folder, text: words.value.trim()}});

        box.close();

        if (id) {
            app.refresh();
            say('Kept', 'Open', () => go({view: 'note', id}));
        }
    });
    return form;
}

async function newFolder(folder) {
    const name = (await askFor('New folder'))?.replaceAll('/', ' ').trim();

    if (name) {
        act({do: 'addFolder', folder: folder ? `${folder}/${name}` : name});
        app.refresh();
    }
}

// Files from outside: one is shown, several become notes.
async function dropped(files, folder) {
    if (files.length === 1)
        await openFile(files[0].name, new Uint8Array(await files[0].arrayBuffer()), folder);
    else
        titled(`${files.length} files`, ['open', 'Make notes of them', () => importFiles(folder, files)]);
}

async function importFiles(folder, given = null) {
    const files = given ?? await pickFiles('', true);
    let count = 0;

    for (const file of files) {
        try {
            app.notes.takeFile(file.name, new Uint8Array(await file.arrayBuffer()), folder, now());
            count += 1;
        } catch (fault) {
            say(`${file.name}: ${fault.message}`);
        }
    }

    if (count) {
        changed();
        app.refresh();
        say(count === 1 ? 'Imported' : `${count} files imported`);
    }
}

// ---- Lists -------------------------------------------------------------------------------------

const KINDS = {Document: 'notes', Markdown: 'code', Database: 'table', Board: 'draw'};

// What a card or a row does.
function acts(made, note) {
    made.dataset.kind = note.kind;
    made.classList.toggle('pinned', note.pinned);
    wide.drags(made, note.id);

    if (note.color)
        made.style.setProperty('--tint', note.color);

    hold(made, () => {
        if (picking)
            pickOne(note.id);
        else
            noteMenu(note.id, true);
    });
    return made;
}

const opens = note => () => picking ? pickOne(note.id) : go({view: 'note', id: note.id});

function pictureOf(note) {
    const image = Object.assign(make('img', 'thumb'), {alt: '', loading: 'lazy'});

    image.dataset.file = note.picture;
    showPicture(image);
    return image;
}

const MARKS = [['rang', 'bell'], ['pinned', 'pin'], ['locked', 'lock'], ['comments', 'comment']];

// A row is always two lines: what it is and when, then what is in it and where it belongs. `note.when` is said
// instead of when it was changed.
function row(note, picked) {
    const isChosen = picked?.has(note.id);
    const [done, checks] = note.checks;
    const facts = [checks ? make('small', `fact${done === checks ? ' all' : ''}`, icon('done'), `${done}/${checks}`) : null,
        note.folder && note.folder !== shown.folder ? make('small', 'fact', icon('folder'), make('span', '', note.folder.split('/').at(-1))) : null,
        note.labels.length ? make('small', 'fact', make('span', '', `#${note.labels[0]}`), note.labels.length > 1 ? ` +${note.labels.length - 1}` : null) : null]
        .filter(Boolean).slice(0, 2);
    const lead = picked ? make('span', `lead pick-of${isChosen ? ' on' : ''}`, isChosen ? icon('done') : null)
        : note.picture ? pictureOf(note) : make('span', 'lead', icon(KINDS[note.kind]));
    const made = button(`row${isChosen ? ' chosen' : ''}`, [lead, make('div', 'grow',
        make('b', '', make('span', '', note.title || 'Untitled'), MARKS.filter(([is]) => note[is]).map(([, name]) => icon(name)),
            make('time', '', note.when ?? when(note.updated))),
        make('div', 'second', make('p', '', note.about || note.kind), facts))], opens(note));

    if (picked)
        made.setAttribute('aria-pressed', isChosen);

    return acts(made, note);
}

function card(note, picked) {
    const facts = [note.repeats || note.remind ? `\u23f0 ${when(note.remind, true)}` : '', when(note.updated),
        note.folder !== shown.folder && note.folder, ...note.labels.map(label => `#${label}`)];
    const title = make('b', '', icon(KINDS[note.kind]), make('span', '', note.title));

    for (const [is, name] of MARKS) {
        if (note[is])
            title.append(icon(name));

        if (note[is] && name === 'pin')
            title.lastChild.classList.add('is-pin');
    }

    if (note.checks[1])
        facts.unshift(`${note.checks[0]} of ${note.checks[1]} done`);

    return acts(button(`row${picked?.has(note.id) ? ' chosen' : ''}`, [make('div', 'grow', title,
        note.about ? make('p', '', note.about) : null,
        make('small', '', facts.filter(Boolean).join(' \u00b7 '))), note.picture ? pictureOf(note) : null].filter(Boolean), opens(note)), note);
}

// Held down, or clicked with the other button.
function hold(box, act) {
    box.addEventListener('contextmenu', event => {
        event.preventDefault();
        act();
    });
}

const wanted = to => JSON.stringify({place: to.place ?? 'notes', folder: to.folder ?? '', query,
    deep: to.view === 'list' || Boolean(query) || to.view === 'home' && !to.folder, label: to.label ?? '',
    only: to.only ?? '', order: app.prefs.order});

function rowsOf(to) {
    if (to.view === 'home' && !to.folder && !query && !picking && looks.look() === 'aujar')
        return looks.dashboard(folderCard, (box, id) => hold(box, () => noteMenu(id, true)), writable() && welcome);

    const found = JSON.parse(app.notes.list(wanted(to)));
    const isDue = to.only === 'reminders';

    // Those that have come, then the next ones.
    if (isDue) {
        found.sort((one, two) => two.rang - one.rang || one.remind - two.remind);
        found.forEach(note => {
            note.when = note.rang ? 'Now' : when(note.remind, true);
        });
    }

    const some = found.slice(0, from + ROWS);
    const rows = [];

    // At the root of a design that shows everything, folders have a page of their own.
    if ((to.folder || to.view === 'folders') && !query) {
        const folders = JSON.parse(app.notes.foldersIn(to.folder));

        if (folders.length)
            rows.push(make('div', 'folders', folders.map(folderCard)));

        if (to.view === 'folders' && folders.length && found.length)
            rows.push(make('h2', 'part', 'In no folder'));

        if (!folders.length && !found.length)
            rows.push(make('p', 'quiet', to.folder ? 'Nothing in this folder yet' : 'No folders yet'));
    } else if (!found.length && to.view === 'home' && !query && writable()) {
        rows.push(welcome());
    } else if (!found.length) {
        rows.push(make('p', 'quiet', query ? 'Nothing matches' : to.place === 'trash' ? 'The Trash is empty'
            : to.only ? 'No reminders. Set one with the clock in a note'
                : to.view === 'home' ? 'No notes yet. Write your first one with the button below' : 'No notes here yet'));
    }

    rows.push(...looks.rows(some, note => (looks.inCards() ? card : row)(note, picking), isDue ? 'due' : ''));

    if (found.length > some.length) {
        rows.push(button('plain', `Show more (${found.length - some.length} left)`, () => {
            from += ROWS;
            document.getElementById('rows').replaceChildren(...rowsOf(to));
        }));
    }

    return rows;
}

function folderCard(folder) {
    const {count, name, path} = folder;
    const open = button('open', [], () => go({view: 'home', folder: path}));
    const plus = round('plus', `New in ${name}`, () => create(path));
    const more = round('more', `Folder ${name}`, () => folderMenu(path));
    // The first one is in front.
    const pages = folder.pages.map(({title, about, picture, color}) => {
        const image = picture && Object.assign(make('img'), {alt: '', loading: 'lazy'});
        const sheet = make('div', 'leaf', image, make('b', '', title), image ? null : make('p', '', about));

        if (image) {
            image.dataset.file = picture;
            showPicture(image);
        }

        if (color)
            sheet.style.setProperty('--tint', color);

        return sheet;
    });
    const made = make('div', 'folder', folderShape(), ...pages.reverse(), make('div', 'front', folderShape(),
        make('b', '', make('span', '', name), folder.pinned ? icon('pin') : null, folder.locked ? icon('lock') : null),
        make('small', '', count === 0 ? 'Empty' : count === 1 ? '1 item' : `${count} items`)), open, plus, more);

    made.dataset.folder = path;
    open.setAttribute('aria-label', `${name}, ${count === 1 ? '1 item' : `${count} items`}`);
    hold(made, () => folderMenu(path));
    return made;
}

function searchBar(placeholder, to) {
    const search = field({type: 'search', placeholder, value: query}, 'field search');

    search.setAttribute('aria-label', 'Search');
    search.addEventListener('input', () => {
        query = search.value;
        from = 0;
        document.getElementById('rows').replaceChildren(...rowsOf(to));
    });
    return search;
}

function page({title, placeholder, more, on}, to, ...under) {
    const rows = make('div', '', rowsOf(to));
    const root = to.view === 'home' && !to.folder;
    const glass = looks.look() === 'glass';
    const made = to.place === 'trash' ? null : plus(to.folder);

    rows.id = 'rows';
    main.replaceChildren(...[
        looks.above({root, title, more, back: round('back', 'Back', back), search: () => searchBar(placeholder, to),
            view: viewButton(), count: glass && to.view !== 'folders' ? JSON.parse(app.notes.list(wanted(to))).length : null}),
        banner(), Object.assign(make('div', 'dim'), {id: 'state'}), under, rows,
        picking ? pickBar() : looks.below(on, made, glass ? searchBar(placeholder, to) : null),
    ].flat().filter(Boolean));
}

const viewButton = () => round('sort', 'View', () => titled('View',
    ['list', 'List', () => setPrefs({layout: 'list'}).then(app.refresh), looks.inCards() ? '' : 'on'],
    ['cards', 'Cards', () => setPrefs({layout: 'cards'}).then(app.refresh), looks.inCards() ? 'on' : ''],
    ...[['edited', 'Last edited first'], ['created', 'Newest first'], ['title', 'By title']].map(([order, text]) =>
        ['sort', text, () => setPrefs({order}).then(app.refresh), app.prefs.order === order ? 'on' : '']),
    ['done', 'Choose several', () => choosing()],
    ['color', 'Design', looks.chooseLook]));

function showFolder(to) {
    const {folder} = to;
    const name = folder.split('/').at(-1);

    if (folder && !app.notes.folders().includes(folder)) {
        app.replace(HOME);
        show(HOME);
        return;
    }

    page({title: folder ? name : to.view === 'folders' ? 'Folders' : '',
        placeholder: folder ? `Search in ${name}` : looks.look() === 'aujar' ? 'Search notes, #labels, words' : 'Search notes',
        more: folder ? round('more', 'Folder', () => folderMenu(folder)) : null,
        on: folder || to.view === 'folders' ? 'Folders' : 'Home'}, to, to.view === 'home' ? looks.line(folder) : null);
}

function showList(to) {
    const names = {archive: 'the archive', trash: 'the Trash'};
    const title = to.label ? `#${to.label}` : to.only ? 'Reminders' : {archive: 'Archive', trash: 'Trash'}[to.place];
    const labels = to.place === 'notes' && !to.only ? app.notes.labels() : [];

    page({title, placeholder: `Search ${to.only ? 'reminders' : names[to.place] ?? 'all notes'}`,
        on: to.only ? 'Reminders' : to.place === 'notes' && !to.label ? 'Notes' : ''}, to,
    labels.length ? make('div', 'chips', labels.map(label => chip(`#${label}`, () => go(label === to.label
        ? {view: 'list', place: 'notes'} : {view: 'list', place: 'notes', label}), label === to.label))) : null,
    to.place === 'trash' && writable() ? make('div', 'note-bar', 'Deleted for good after 7 days. ',
        chip('Empty the Trash', async () => {
            if (await ask('Empty the Trash?', 'Everything in it is deleted for good, on your computers too.', 'Delete', true)) {
                act({do: 'emptyTrash'});
                app.refresh();
            }
        })) : null);
}

function showCalendar(to) {
    main.replaceChildren(make('div', 'top', round('back', 'Back', back), make('h1', 'title grow', 'Calendar')),
        ...calendar(to, notes => [make('div', 'rows-of', notes.map(note => row(note, null)))]),
        ...[looks.below('', plus(), null) ?? []].flat());
}

// Notes that say the same: which to keep is up to the user.
async function showDoubles() {
    let groups = [];
    let notes = new Map();

    await during('Comparing your notes\u2026', async () => {
        const all = JSON.parse(app.notes.list(JSON.stringify({place: 'notes', deep: true, order: 'edited'})));

        // Let the words be seen first.
        await new Promise(done => setTimeout(done, 60));
        notes = new Map(all.map(note => [note.id, note]));
        groups = doubles(all.map(note => [note.id, wordsOf(app.notes.plainText(note.id) ?? '')]));
    });

    if (!groups.length) {
        say('No notes say the same');
        return;
    }

    const box = sheet('Notes that say the same', groups.map(group => make('div', 'rows-of', group.map(id => {
        const note = notes.get(id);
        const line = make('div', 'line', button('grow', [make('b', '', note.title), make('small', 'dim',
            [note.folder, when(note.updated)].filter(Boolean).join(' \u00b7 '))], () => {
            box.close();
            go({view: 'note', id});
        }), writable() && !note.locked ? round('trash', `Move ${note.title} to the Trash`, () => {
            if (app.notes.moveTo(id, 'trash', now())) {
                changed();
                line.remove();
                say('Moved to the Trash');
            }
        }) : null);

        return line;
    }))));

    box.classList.add('doubles');
}

// Why this is not all there could be.
function banner() {
    const {folder} = app;

    if (!folder)
        return bar('These are your notes as they were the last time.', 'Choose the folder', pickAgain);

    if (folder.linked && folder.stranger)
        return bar('This phone does not reach your computers any more.', 'Connect again', callAgain);

    if (folder.stranger)
        return bar(`This phone was taken off the list on ${folder.name || 'your computer'}.`, 'Connect again', callAgain);

    if (!folder.writes)
        return bar('Reading only: this browser cannot write into folders.');

    const line = make('div');

    folder.allowed().then(allowed => {
        if (!allowed) {
            line.replaceWith(bar('Aujar may not use the sync folder now.', 'Allow', async () => {
                if (await folder.allow().catch(() => false)) {
                    forgetStamp();
                    await sync();
                    app.refresh();
                } else {
                    pickAgain();
                }
            }));
        }
    });
    return line;
}

function bar(text, verb, act) {
    return make('div', 'note-bar', text, verb ? [' ', button('chip on', verb, act)] : null);
}

// ---- Several at once ---------------------------------------------------------------------------

let picking = null;

function choosing(...ids) {
    picking = new Set(ids);
    app.refresh();
}

function pickOne(id) {
    if (!picking.delete(id))
        picking.add(id);

    app.refresh();
}

function pickBar() {
    const all = (make, done) => {
        const count = [...picking].filter(id => act(make(id)) !== null).length;

        picking = null;
        app.refresh();
        say(`${count} ${done}`);
    };
    const some = [...picking];
    const trash = async to => {
        const moved = some.filter(id => app.notes.moveTo(id, to, now()));

        picking = null;
        changed();
        app.refresh();
        say(`${moved.length} moved`, 'Undo', () => {
            moved.forEach(id => app.notes.moveTo(id, shown.place ?? 'notes', now()));
            changed();
            app.refresh();
        });
    };

    return make('div', 'bar picks', make('span', 'grow dim', `${picking.size} chosen`),
        make('div', 'tools', round('folder', 'Move', () => some.length && pickFolder('Move to', '', folder =>
            all(id => ({do: 'folder', id, folder}), 'moved'))),
        round('color', 'Color', () => some.length && colors('', color => all(id => ({do: 'color', id, color}), 'colored'))),
        round('notes', 'Save as an e-book', async () => {
            const texts = some.filter(id => noteOf(id)?.isText);

            if (!texts.length)
                say('Only notes with text can be in a book');
            else
                saveBook(texts, texts.length === 1 ? noteOf(texts[0]).heading : 'My Notes');
        }),
        round('archive', 'Archive', () => some.length && trash('archive')),
        round('trash', 'Move to Trash', () => some.length && trash('trash'))),
        round('done', 'Done', () => {
            picking = null;
            app.refresh();
        }, true));
}

// ---- Folders -----------------------------------------------------------------------------------

// Choose a folder. `not` and what is in it cannot be chosen.
function pickFolder(title, not, act) {
    const all = app.notes.folders().filter(folder => !not || folder !== not && !folder.startsWith(`${not}/`));

    titled(title, ['home', 'No folder', () => act('')],
        ...all.map(folder => ['folder', '\u2003'.repeat(folder.split('/').length - 1) + folder.split('/').at(-1),
            () => act(folder)]),
        ['plus', 'New folder', async () => {
            const name = (await askFor('New folder', '', {placeholder: 'Work, or Work/Trips'}))?.trim();

            if (name)
                act(name);
        }]);
}

function folderMenu(path) {
    if (!writable())
        return;

    const [name, around] = [path.split('/').at(-1), path.split('/').slice(0, -1).join('/')];
    const about = JSON.parse(app.notes.foldersIn(around)).find(folder => folder.path === path) ?? {};
    const under = folder => folder ? `${folder}/${name}` : name;
    const run = (op, to = null) => {
        if (act(op) === null)
            return;

        if (to !== null && shown.folder === path)
            app.replace({view: 'home', folder: to});

        app.refresh();
    };

    titled(name,
        ['pen', 'Rename', async () => {
            const to = (await askFor('Name', name))?.replaceAll('/', ' ').trim();

            if (to && to !== name) {
                const whole = around ? `${around}/${to}` : to;

                if (app.notes.folders().includes(whole) && !await ask(`There is a folder \u201c${to}\u201d`,
                    'What is in both is put together.', 'Put Together'))
                    return;

                run({do: 'moveFolder', from: path, to: whole}, whole);
            }
        }],
        ['folder', 'Move to', () => pickFolder('Move to', path, to =>
            run({do: 'moveFolder', from: path, to: under(to)}, under(to)))],
        ['copy', 'Duplicate', () => run({do: 'copyFolder', from: path, to: `${path} (copy)`})],
        ['pin', about.pinned ? 'Take off the pin' : 'Pin', () => run({do: 'pinFolder', folder: path, on: !about.pinned})],
        ['sort', 'Order of its notes', () => choose('Order', [[null, 'As in other folders'], ['edited', 'Last edited first'],
            ['created', 'Newest first'], ['title', 'By title']], undefined, order => run({do: 'orderFolder', folder: path, order}))],
        ['lock', about.ownLock ? 'Unlock' : 'Lock', () => run({do: 'lockFolder', folder: path, on: !about.ownLock})],
        ['trash', 'Delete', async () => {
            if (await ask(`Delete \u201c${name}\u201d?`, about.count === 1 ? 'The note in it goes to the Trash for 7 days.'
                : `The ${about.count ?? 0} notes in it go to the Trash for 7 days.`,
                'Delete', true))
                run({do: 'trashFolder', folder: path}, around);
        }, 'loss']);
}

// ---- A note ------------------------------------------------------------------------------------

const colors = (now, act) => titled('Color', ...data.colors().map(([value, name, hue]) =>
    [dot(hue), name, () => act(value), value === now ? 'on' : '']));

async function setLabels(note) {
    const text = await askFor('Labels', note.labels.join(', '), {placeholder: 'home, work'});

    if (text !== null) {
        act({do: 'labels', id: note.id, labels: text.split(',')});
        app.refresh();
    }
}

function move(note, to, words) {
    if (!app.notes.moveTo(note.id, to, now())) {
        say('It is locked. Unlock it first');
        return;
    }

    changed();

    if (shown.view === 'note')
        back();
    else
        app.refresh();

    say(words, 'Undo', () => {
        app.notes.moveTo(note.id, note.place, now());

        if (note.pinned)
            app.notes.pin(note.id, true);

        changed();
        app.refresh();
    });
}

function pin(note) {
    app.notes.pin(note.id, !note.pinned);
    changed();
    app.refresh();
}

async function shareNote(id) {
    if (!await native.share(noteOf(id).heading, app.notes.plainText(id)))
        copyNote(id);
}

async function copyNote(id) {
    await navigator.clipboard.writeText(app.notes.plainText(id));
    say('Copied');
}

// The pictures in these notes, by name, as `notes.js` takes them.
async function saveBook(ids, title) {
    const pictures = [];
    const texts = ids.map(id => noteOf(id).text).join('\n');

    for (const name of app.notes.pictures().filter(name => texts.includes(name))) {
        const bytes = await bytesOf(name);

        if (bytes)
            pictures.push(name, bytes);
    }

    const book = app.notes.book(ids, title, pictures);

    if (book)
        sendOrSave(`${title.replace(/[\\/:*?"<>|]/g, ' ').trim() || 'Notes'}.epub`, typeOf('a.epub'), book);
    else
        say('This is too much for one file');
}

const saveNote = id => native.save(...app.notes.file(id)).catch(fault => say(fault.message));

function noteMenu(id, listed = false) {
    // First what is being typed.
    app.flush();

    const note = noteOf(id);

    if (!note)
        return;

    const editable = writable() && !note.locked;
    const there = note.place === 'notes';
    const run = op => {
        if (act(op) !== null)
            app.refresh();
    };

    titled(listed ? note.heading : '',
        listed && ['done', 'Choose several', () => choosing(id)],
        editable && listed && there && ['pin', note.pinned ? 'Take off the pin' : 'Pin', () => pin(note)],
        writable() && there && ['bell', 'Remind me', () => remind.setReminder(note)],
        editable && ['color', 'Color', () => colors(note.colorName, color => run({do: 'color', id, color}))],
        editable && ['label', 'Labels', () => setLabels(note)],
        editable && ['folder', 'Move to', () => pickFolder('Move to', '', folder => run({do: 'folder', id, folder}))],
        ...listed ? [] : [
            ...board.menuRows(),
            note.isText && ['find', editable ? 'Find and replace' : 'Find', () => doc.find(note, editable, app.refresh)],
            note.isText && ['heading', 'Headings', doc.outline],
            editable && note.isText && ['task', 'Add a checklist under it', () => {
                run({do: 'checks', id, checks: [...note.tasks, {text: '', done: false}]});
                document.querySelector('.checks .line:last-child textarea')?.focus();
            }],
            editable && note.isText && ['draw', 'Drawing', () => pad.edit(note, app.refresh)],
            editable && note.isText && ['code', 'Edit as Markdown', () => raw(note)],
            note.remarks.some(remark => remark.done) && ['comment', 'Show resolved comments', () => {
                resolved = !resolved;
                app.refresh();
            }, resolved ? 'on' : ''],
            ['clock', 'Earlier versions', () => doc.versions(note, editable, () => {
                doc.leave();
                board.leave();
                show(shown);
            })],
        ],
        ['share', 'Share', () => shareNote(id)],
        ['copy', 'Copy as text', () => copyNote(id)],
        native.canTranslate && note.isText && ['translate', 'Translate', () => translate(app.notes.plainText(id) ?? '')],
        ['save', note.kind === 'Database' ? 'Save as CSV' : note.kind === 'Board' ? 'Save for Excalidraw'
            : 'Save as Markdown', () => saveNote(id)],
        !listed && note.isText && ['file', 'Print or save as PDF', () => {
            doc.done();
            native.print(note.heading);
        }],
        note.isText && ['notes', 'Save as an e-book', () => saveBook([id], note.heading)],
        writable() && ['copy', 'Duplicate', () => run({do: 'duplicate', id})],
        writable() && there && ['copy', 'Save as a template', () => {
            const made = act({do: 'duplicate', id});

            if (made) {
                act({do: 'folder', id: made, folder: 'Templates'});
                act({do: 'title', id: made, title: note.heading});
                say('It is offered under + \u203a From a template');
            }
        }],
        writable() && (note.ownLock || !note.locked) && [note.ownLock ? 'unlock' : 'lock', note.ownLock ? 'Unlock' : 'Lock',
            () => run({do: 'lock', id, on: !note.ownLock})],
        ['info', 'About this note', () => about(note)],
        editable && !there && ['notes', 'Put back into the notes', () => move(note, 'notes', 'Put back')],
        editable && there && ['archive', 'Archive', () => move(note, 'archive', 'Archived')],
        editable && note.place !== 'trash' && ['trash', 'Move to Trash', () => move(note, 'trash', 'Moved to the Trash'), 'loss'],
        editable && note.place === 'trash' && ['trash', 'Delete for good', async () => {
            if (await ask('Delete for good?', 'It cannot be brought back, here or on your computers.', 'Delete', true)) {
                act({do: 'remove', id});

                if (shown.view === 'note')
                    back();
                else
                    app.refresh();
            }
        }, 'loss']);
}

function about(note) {
    const [words, signs] = note.counts;

    const box = sheet('About this note', [make('div', 'facts', [['Kind', note.kind], ['Folder', note.folder || 'None'],
        ['Made', when(note.created, true)], ['Edited', when(note.updated, true)], ['Words', words], ['Signs', signs],
        ['Reading', `${Math.max(1, Math.round(words / 200))} min`], ['Linked from', note.links.length]]
        .flatMap(([name, value]) => [make('span', 'dim', name), make('span', '', String(value))])),
    make('div', 'acts', button('', 'Close', () => box.close()))]);
}

let resolved = false;
let titling = null;

// Keep the title that is being typed.
function titleDone() {
    if (!titling)
        return;

    const {id, area, links} = titling;
    const note = app.notes && noteOf(id);
    const title = area.value.trim();

    if (!note || note.title === title)
        return;

    const old = note.title;

    if (act({do: 'title', id, title}) !== null && old && links)
        act({do: 'relink', old, new: title});
}

function titleOf(note, editable) {
    if (!editable)
        return make('h1', 'title', note.title || (note.isText ? '' : note.heading));

    const area = field({tag: 'textarea', value: note.title, rows: 1, placeholder: 'Title'}, 'title');

    area.setAttribute('aria-label', 'Title');
    titling = {id: note.id, area, links: true};
    area.addEventListener('keydown', event => {
        if (event.key === 'Enter') {
            event.preventDefault();
            area.blur();
        }
    });
    area.addEventListener('blur', titleDone);
    return area;
}

function checks(note, editable) {
    if (!note.tasks.length)
        return null;

    const list = structuredClone(note.tasks);
    const save = () => act({do: 'checks', id: note.id, checks: list});
    const box = make('div', 'checks');
    const draw = (focus = -1) => {
        box.replaceChildren(...list.map((task, at) => {
            const tick = field({type: 'checkbox', checked: task.done, disabled: !editable}, 'check');
            const text = field({tag: 'textarea', value: task.text, rows: 1, disabled: !editable}, 'grow');

            tick.setAttribute('aria-label', 'Done');
            text.setAttribute('aria-label', 'To do');
            tick.addEventListener('change', () => {
                task.done = tick.checked;
                save();
                draw();
            });
            text.addEventListener('input', event => {
                if (event.inputType === 'insertLineBreak' || event.inputType === 'insertParagraph') {
                    const caret = text.selectionStart;

                    task.text = text.value.slice(0, caret - 1);
                    list.splice(at + 1, 0, {text: text.value.slice(caret), done: false});
                    save();
                    draw(at + 1);
                    return;
                }

                task.text = text.value;
            });
            text.addEventListener('change', save);
            return make('div', `line${task.done ? ' over' : ''}`, tick, text, editable ? round('trash', 'Take away', () => {
                list.splice(at, 1);
                save();

                if (list.length)
                    draw();
                else
                    box.remove();
            }) : null);
        }), editable ? button('plain', '+ To-do', () => {
            list.push({text: '', done: false});
            save();
            draw(list.length - 1);
        }) : '');
        box.querySelectorAll('textarea')[focus]?.focus();
    };

    draw();
    return box;
}

// The whole text as Markdown.
function raw(note) {
    const area = field({tag: 'textarea', value: note.text}, 'field raw');
    let kept = note.text;
    const save = () => {
        // The field has line ends of its own.
        if (area.value === kept.replaceAll('\r\n', '\n'))
            return;

        if (app.notes.write(note.id, noteOf(note.id).title, kept, area.value, now()))
            kept = area.value;
        else
            app.notes.add(`${note.heading} (from this ${native.DEVICE})`, area.value, note.folder, now());

        changed();
    };
    let pause = 0;

    area.setAttribute('aria-label', 'Markdown');
    area.addEventListener('input', () => {
        clearTimeout(pause);
        pause = setTimeout(save, 900);
    });
    area.addEventListener('change', save);

    const box = sheet('', [area, make('div', 'acts', button('on', 'Done', () => box.close()))], () => {
        clearTimeout(pause);
        save();
        doc.leave();
        show(shown);
    });

    box.classList.add('large');
    area.focus();
    area.setSelectionRange(0, 0);
}

function showNote(to) {
    const note = noteOf(to.id);

    titling = null;

    if (!note) {
        app.replace(HOME);
        show(HOME);
        return;
    }

    const editable = writable() && !note.locked;
    const top = make('div', 'top', round('back', 'Back', back), make('div', 'grow'));
    const body = make('div', 'text');
    const facts = make('div', 'line wrap facts-line', [
        chip([icon('folder'), ` ${note.folder || 'No folder'}`], () => editable && pickFolder('Move to', '', folder => {
            act({do: 'folder', id: note.id, folder});
            app.refresh();
        })),
        ...note.labels.map(label => chip(`#${label}`, () => go({view: 'list', place: 'notes', label}))),
        note.remind ? chip([icon('bell'), ` ${when(note.remind, true)}${note.repeats
            ? `, ${remind.say_repeat(note.repeat).toLowerCase()}` : ''}`], () => remind.setReminder(note)) : null,
        note.locked ? make('span', 'dim', note.ownLock ? 'Locked' : 'Locked with its folder') : null]);
    const under = [];

    if (note.kind === 'Board') {
        under.push(board.show(note, top));
    } else if (note.kind === 'Database') {
        data.show(note, body, editable);
        under.push(body);
    } else {
        doc.show(note, body, editable);
        under.push(body, checks(note, editable), pad.show(note, editable, app.refresh));
    }

    if (writable() && note.place === 'notes') {
        if (editable)
            top.append(round('pin', note.pinned ? 'Take off the pin' : 'Pin', () => pin(note), note.pinned));

        top.append(round('clock', 'Remind me', () => remind.setReminder(note), Boolean(note.remind)));
    }

    top.append(round('more', 'More', () => noteMenu(note.id)));

    if (note.color)
        document.body.style.setProperty('--tint', note.color);

    if (note.kind !== 'Board') {
        under.push(...doc.remarks(note, resolved, writable(), app.refresh));

        if (note.links.length) {
            under.push(make('div', 'linked', make('div', 'dim', 'Linked from'), note.links.map(([id, title]) =>
                chip([icon('link'), ` ${title}`], () => go({view: 'note', id})))));
        }
    }

    main.replaceChildren(...[top, remind.answers(note), titleOf(note, editable), facts, ...under].filter(Boolean));

    if (to.fresh) {
        app.replace({view: 'note', id: note.id});

        if (note.isText && editable)
            doc.begin();
    }
}

// ---- Settings ----------------------------------------------------------------------------------

// Notes of every kind, in one folder.
async function addDemo() {
    try {
        const files = app.notes.demo(now());

        for (let at = 0; at < files.length; at += 2)
            await (app.folder.keep ? app.folder.keep(files[at], files[at + 1]) : app.folder.write(files[at], files[at + 1]));

        await changed();
        go({view: 'home', folder: 'Demo'});
        say('The demo is one folder: delete it when you are done');
    } catch (fault) {
        say(fault.message);
    }
}

function showSettings() {
    const line = (name, text, act, more = '') => button('setting', [icon(name), make('span', 'grow', text),
        make('span', 'dim', more)], act);
    const {prefs} = app;
    const others = app.alone ? [] : app.notes.computers();
    const again = () => show(shown);

    main.replaceChildren(...[make('div', 'top', round('back', 'Back', back), make('h1', 'title grow', 'Settings')),
        line('color', 'Design', looks.chooseLook, looks.lookName()),
        line('archive', 'Archive', () => go({view: 'list', place: 'archive'})),
        line('trash', 'Trash', () => go({view: 'list', place: 'trash'})),
        make('h2', '', 'Sync'),
        app.alone ? make('p', 'dim', `Your notes are only on this ${native.DEVICE}. Connect your computers, or save a copy now and then.`)
            : app.folder?.linked ? devices(app.folder) : make('p', 'dim', app.folder?.wifi ? callState()
                : others.length ? `With ${others.join(', ')}` : 'Through the sync folder'),
        app.alone ? line('sync', 'Connect your computers', connect) : line('sync', 'Sync now', async () => {
            if (app.folder?.stranger) {
                callAgain();
                return;
            }

            if (!app.folder || !await app.folder.allow().catch(() => false)) {
                pickAgain();
                return;
            }

            forgetStamp();
            app.folder.hurry?.();

            // First out with what was written here, then what they have.
            if (app.folder.linked) {
                const reached = await sync() && await app.folder.reach();

                await sync();
                say(reached ? 'Everything is synced' : new Away().message);
                again();
            } else if (await sync()) {
                say(app.folder.writes ? 'Everything is synced' : 'Read again');
                again();
            } else if (app.away) {
                say(new Away().message);
                again();
            }
        }),
        app.folder?.linked ? line('wifi', 'Sync in the background', () => {
            native.setBackground(!native.background());
            again();
        }, native.background() ? 'On' : 'Off') : null,
        app.folder?.linked ? make('p', 'dim', 'Then new notes are here before you open the app. Android shows a small notification for it.') : null,
        app.alone || app.folder?.linked || !native.canCall ? null
            : line('wifi', app.folder?.wifi ? 'Connect with a new code' : 'Connect over Wi-Fi instead', callAgain),
        app.alone || app.folder?.linked ? null
            : line('folder', app.folder?.wifi ? 'Use a sync folder instead' : 'Choose the folder again', pickAgain),
        make('h2', '', 'Dates'),
        line('calendar', 'Calendar shows', () => choose('Calendar shows', [['', `Automatic: ${CALENDARS[IN_NEPAL ? 'bs-ad' : 'ad']}`],
            ...Object.entries(CALENDARS)], prefs.calendar ?? '', calendar => setPrefs({calendar}).then(again)),
        CALENDARS[prefs.calendar] ?? 'Automatic'),
        make('h2', '', 'Sums'),
        line('sum', 'Decimals', () => choose('Decimals', [0, 1, 2, 3, 4, 6].map(places => [places, String(places)]),
            prefs.places, places => setPrefs({places}).then(again)), String(prefs.places)),
        line('sum', 'Grouping', () => choose('Grouping', [[false, '1,250,000'], [true, '12,50,000']], prefs.lakh,
            lakh => setPrefs({lakh}).then(again)), prefs.lakh ? '12,50,000' : '1,250,000'),
        native.appLock() ? make('h2', '', 'Privacy') : null,
        native.appLock() ? line('lock', 'Lock the app', () => native.setAppLock(native.appLock() !== 'on').then(again)
            .catch(fault => say(fault.message)), native.appLock() === 'on' ? 'On' : 'Off') : null,
        native.appLock() ? make('p', 'dim', 'Opens with your fingerprint, or the PIN of the phone. Reminders still show the title of a note.') : null,
        make('h2', '', 'Your notes'),
        writable() ? line('notes', 'What you use Aujar for', chooseUses, kitsOf().filter(({id}) => prefs.kits?.includes(id))
            .map(({name}) => name).join(', ')) : null,
        line('calendar', 'Calendar', () => go({view: 'calendar'})),
        line('copy', 'Find duplicates', showDoubles),
        native.canPin && writable() ? line('plus', 'Quick note on the home screen', () => native.pinNew() || say('The home screen does not allow it')) : null,
        writable() ? line('open', 'Import files', () => importFiles(''), 'Markdown, Office, CSV') : null,
        writable() && app.folder?.writes ? line('cards', 'Add the demo folders', addDemo) : null,
        line('save', 'Save all notes', saveAll, 'Zip'),
        native.isApp && !native.mayNotify() ? line('bell', 'Allow reminders', () => native.askToNotify().then(again)) : null,
        line('out', app.alone ? `Delete everything on this ${native.DEVICE}` : 'Sign out', signOut),
        make('p', 'dim', native.isApp ? 'Reminders come also while the app is closed.'
            : 'In a browser, reminders come only while this page is open. The Android app shows them always.')].filter(Boolean));
}

// The computers and phones that belong together, and how it is with each.
function devices(folder) {
    const rows = folder.devices().filter(device => !device.here).map(({name, phone, seen, trouble}) => make('p', 'dim',
        make('b', '', name), ` \u00b7 ${trouble ?? (seen ? `The same as here ${when(seen, true)}`
            : phone ? 'Not met yet' : 'Not here yet')}`));

    return make('div', 'devices', rows);
}

app.linkChanged = () => {
    const at = document.querySelector('.devices');

    if (at && app.folder?.linked)
        at.replaceWith(devices(app.folder));
};

// How it is with the computer on the same Wi-Fi.
function callState() {
    const {name} = app.folder;
    const last = app.synced ? `Synced ${when(app.synced, true)}` : '';

    if (app.away)
        return `${name} cannot be reached now. What you write goes along later. ${last}`;

    return `With ${name}, over Wi-Fi. ${last}`;
}

async function saveAll() {
    if (!await ask('Save all notes?', 'They are saved as readable files, not encrypted.', 'Save'))
        return;

    const pictures = [];
    let away = 0;

    for (const name of app.notes.pictures()) {
        const bytes = await bytesOf(name);

        if (bytes)
            pictures.push(name, bytes);
        else
            away += 1;
    }

    if (away && !await ask(`${away} pictures or files are missing`, `They are not on this ${native.DEVICE}, and your computer cannot ` +
        'be reached now or does not have them.', 'Save Without Them'))
        return;

    const zip = app.notes.pack(pictures);

    if (zip)
        native.save('Aujar Notes.zip', 'application/zip', zip).catch(fault => say(fault.message));
    else
        say('This is too much for one file');
}

// ---- Beginning ---------------------------------------------------------------------------------

// Something another app or a notification sent here.
window.aujarCome = () => {
    const come = app.notes && native.incoming();

    if (!come)
        return;

    remind.takeAnswers();
    closeTop();

    if (come.id && noteOf(come.id)) {
        go({view: 'note', id: come.id});
    } else if (come.file) {
        fetch('come').then(async found => {
            if (!found.ok)
                throw new Error('the file cannot be read');

            await openFile(come.file, new Uint8Array(await found.arrayBuffer()));
        }).catch(fault => say(`${come.file}: ${fault.message}`));
    } else if (come.text !== undefined) {
        app.make({kind: 'document', title: come.title ?? '', text: come.text});
    }
};

document.addEventListener('visibilitychange', () => {
    if (!app.notes)
        return;

    app.flush();
    remind.takeAnswers();
    app.folder?.hurry?.();
    sync();
});
addEventListener('pagehide', () => app.notes && app.flush());
dark.addEventListener('change', () => app.notes && app.refresh());
setInterval(() => {
    if (app.notes && document.visibilityState === 'visible') {
        remind.ring();
        sync();
    }
}, 20_000);
// Asking a computer costs little, and one is waiting for what it says.
setInterval(() => app.folder?.wifi && document.visibilityState === 'visible' && app.notes && sync(), 5000);

if (!native.isApp && 'serviceWorker' in navigator)
    navigator.serviceWorker.register('sw.js').catch(error => console.warn(error));

const quickly = (name, text, about, kind, more = {}) => [name, text, about, () => app.make({kind, folder: shown.folder ?? '',
    ...more})];

wide.begin({create, folderMenu, newFolder, dropped, noteMenu: id => noteMenu(id, true), commands: () => [
    ...writable() ? [quickly('notes', 'New note', 'Alt+N', 'document'), quickly('task', 'New checklist', '', 'document', {text: '- [ ] '}),
        quickly('table', 'New database', '', 'database'), quickly('draw', 'New board', '', 'board'),
        ['folder', 'New folder', '', () => newFolder(shown.folder ?? '')],
        ['open', 'Import files', '', () => importFiles(shown.folder ?? '')]] : [],
    ['file', 'Open a file', 'PDF, e-book, Word\u2026', () => openFiles(shown.folder ?? '')],
    ['scan', 'Scan paper or a QR code', '', () => scan({folder: shown.folder ?? ''})],
    ['home', 'Home', '', () => go(HOME)],
    ['bell', 'Reminders', '', () => go({view: 'list', place: 'notes', only: 'reminders'})],
    ['calendar', 'Calendar', '', () => go({view: 'calendar'})],
    ['archive', 'Archive', '', () => go({view: 'list', place: 'archive'})],
    ['trash', 'Trash', '', () => go({view: 'list', place: 'trash'})],
    ['settings', 'Settings', 'Ctrl+,', () => go({view: 'settings'})],
    ['color', 'Design', looks.lookName(), looks.chooseLook],
    ['save', 'Save all notes', 'Zip', saveAll],
    ...wide.commands,
]});

init().then(() => alone()).then(() => begin((demo = false) => {
    const at = history.state?.view ? history.state : HOME;

    history.replaceState(at, '');

    if (writable())
        act({do: 'sweep'});

    show(at);
    remind.takeAnswers();
    remind.plan();
    window.aujarCome();

    if (demo)
        addDemo();
})).catch(error => {
    console.error(error);
    main.replaceChildren(make('p', 'quiet bad', `Aujar Notes did not start: ${error.message}`));
});
