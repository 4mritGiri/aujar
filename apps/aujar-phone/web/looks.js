// The designs one can choose from: how a page is put together. Their colors and shapes are in
// `looks.css`, by the name in `data-look`.

import * as board from './board.js';
import * as native from './native.js';
import * as remind from './remind.js';
import {app, dark, noteOf, showPicture} from './store.js';
import {button, icon, make, round, say, sheet, titled, when} from './ui.js';

const LOOKS = [['aujar', 'Aujar', 'Like on your computer'], ['colorful', 'Colorful', 'Cards in color'],
    ['paper', 'Paper', 'Only your words'], ['glass', 'Glass', 'By day, search below']];

// Kept where a start has it at once, before the notes are read.
const NAME = 'aujar-look';

export const look = () => document.body.dataset.look;
export const lookName = () => LOOKS.find(([id]) => id === look())[1];

export function wear(name) {
    document.body.dataset.look = LOOKS.some(([id]) => id === name) ? name : 'aujar';
    localStorage.setItem(NAME, look());

    const back = getComputedStyle(document.body).getPropertyValue('--back').trim();

    document.querySelectorAll('meta[name=theme-color]').forEach(meta => {
        meta.content = back;
    });
    native.paint(back);
}

wear(localStorage.getItem(NAME));
dark.addEventListener('change', () => wear(look()));

export function chooseLook() {
    const box = sheet('Design', [make('div', 'looks', LOOKS.map(([id, name, about]) => {
        const small = make('div', 'small-look', make('div', 'm-top'), ...[1, 2, 3, 4].map(() => make('div', 'm-note')),
            make('div', 'm-bar'));
        const made = button(`look${look() === id ? ' on' : ''}`, [small, make('b', '', name), make('small', 'dim', about)],
            () => {
                box.close();
                wear(id);
                app.refresh();
                say(`Design: ${name}`);
            });

        small.dataset.look = id;
        made.setAttribute('aria-pressed', look() === id);
        return made;
    }))]);
}

const list = wanted => JSON.parse(app.notes.list(JSON.stringify({place: 'notes', deep: true, ...wanted})));

const HOME = {view: 'home', folder: ''};
const REMINDERS = {view: 'list', place: 'notes', only: 'reminders'};
const CALENDAR = {view: 'calendar'};
const FOLDERS = {view: 'folders', folder: ''};

// How many reminders have come and wait.
const waiting = () => list({only: 'reminders'}).filter(note => note.rang).length;

// ---- Where one can go --------------------------------------------------------------------------

// For designs without a bar of places.
function places() {
    const count = waiting();

    titled('', ['notes', 'All notes', () => app.go(HOME)],
        ['bell', count ? `Reminders (${count})` : 'Reminders', () => app.go(REMINDERS)],
        ['folder', 'Folders', () => app.go(FOLDERS)],
        ['calendar', 'Calendar', () => app.go(CALENDAR)],
        ...app.notes.labels().map(label => ['label', `#${label}`, () => app.go({view: 'list', place: 'notes', label})]),
        ['archive', 'Archive', () => app.go({view: 'list', place: 'archive'})],
        ['trash', 'Trash', () => app.go({view: 'list', place: 'trash'})],
        ['settings', 'Settings', settings]);
}

const settings = () => app.go({view: 'settings'});

function placesButton(name) {
    const made = round(name, 'Places', places);

    if (waiting())
        made.classList.add('has');

    return made;
}

function tabs(on) {
    const tab = (name, text, to, count = 0) => {
        const made = button(`tab${on === text ? ' on' : ''}`, [icon(name), make('span', '', text),
            count ? make('em', '', String(count)) : null].filter(Boolean), () => app.go(to));

        made.setAttribute('aria-label', count ? `${text}, ${count}` : text);

        if (on === text)
            made.setAttribute('aria-current', 'page');

        return made;
    };

    return {home: tab('home', 'Home', HOME), notes: tab('notes', 'Notes', {view: 'list', place: 'notes'}),
        bell: tab('bell', 'Reminders', REMINDERS, waiting()), folders: tab('folder', 'Folders', FOLDERS)};
}

// What lies over the bottom: `plus` makes something new, or is `null`; `search` is the field.
export function below(on, plus, search) {
    if (look() === 'paper')
        return plus;

    if (look() === 'glass')
        return search || plus ? make('div', 'under', search ?? make('div', 'grow'), plus) : null;

    const {home, notes, bell, folders} = tabs(on);

    if (look() === 'colorful')
        return [make('nav', 'short-nav', home, folders, bell), plus];

    return make('nav', '', home, notes, plus, bell, folders);
}

// ---- Over the list -----------------------------------------------------------------------------

let seeking = false;

// `title` is empty at the root; `view` and `more` are buttons, `search` makes the field.
export function above({root, title, back, search, view, more, count}) {
    const name = title && make('h1', 'title', title);

    if (look() === 'aujar' && root) {
        const hour = new Date().getHours();

        return [make('div', 'top', make('h1', 'title grow', hour < 5 ? 'Good night' : hour < 12 ? 'Good morning'
            : hour < 18 ? 'Good afternoon' : 'Good evening'), round('calendar', 'Calendar', () => app.go(CALENDAR)),
            round('settings', 'Settings', settings)), search()];
    }

    if (look() === 'paper') {
        const field = search();

        // Only there when it is wanted.
        seeking = Boolean(field.value);

        const heading = name || make('h1', 'title', 'Notes');
        const place = make('div', 'grow', seeking ? field : heading);

        return [make('div', 'top', title ? back : placesButton('list'), place, round('find', 'Search', () => {
            seeking = !seeking;
            place.replaceChildren(seeking ? field : heading);

            if (seeking) {
                field.focus();
            } else if (field.value) {
                field.value = '';
                field.dispatchEvent(new Event('input'));
            }
        }), view, more)];
    }

    if (look() === 'glass') {
        return [make('div', 'top', title ? make('div', 'pill', back) : null, make('div', 'grow', name || make('h1', 'title', 'Notes'),
            count === null ? null : make('div', 'dim count', count === 1 ? '1 note' : `${count} notes`)),
        make('div', 'pill', placesButton('folder'), view, more))];
    }

    return [make('div', 'top', title ? back : null, make('div', 'grow', search()), view, more,
        root ? round('calendar', 'Calendar', () => app.go(CALENDAR)) : null,
        root ? round('settings', 'Settings', settings) : null), name];
}

// The folders and labels as a line to tap, in the colorful design.
export function line(folder) {
    if (look() !== 'colorful')
        return null;

    const chip = (text, to, on) => {
        const made = button(`chip${on ? ' on' : ''}`, text, () => on ? null : app.go(to));

        made.setAttribute('aria-pressed', on);
        return made;
    };
    const known = JSON.parse(app.notes.foldersIn(''));
    const labels = app.notes.labels();

    return known.length + labels.length === 0 ? null : make('div', 'chips', chip('All', HOME, !folder),
        known.map(({name, path}) => chip(name, {view: 'home', folder: path}, folder === path)),
        labels.map(label => chip(`#${label}`, {view: 'list', place: 'notes', label}, false)));
}

// ---- The rows ----------------------------------------------------------------------------------

export const inCards = () => app.prefs.layout ? app.prefs.layout === 'cards' : app.prefs.cards || look() === 'colorful';

// Cards lie as close as they can: each takes as many of the low rows of the grid as it is high.
const LOW = 4;
const GAP = 14;
const widths = new WeakMap();
const sizes = new ResizeObserver(changes => changes.forEach(({target, contentRect: {width}}) => {
    if (widths.get(target) === width)
        return;

    widths.set(target, width);
    target.classList.add('close');

    const highs = [...target.children].map(card => card.offsetHeight);

    highs.forEach((high, at) => {
        target.children[at].style.gridRowEnd = `span ${Math.ceil((high + GAP) / LOW)}`;
    });
}));

// `row` makes one of a note. They are together by day, or when `by` is 'due' by when they are to be remembered.
export function rows(notes, row, by = '') {
    const box = some => {
        const made = make('div', inCards() ? 'cards-of' : 'rows-of', some.map(row));

        if (inCards())
            sizes.observe(made);

        return made;
    };

    // Cards of many heights are one wall.
    if (inCards() && look() !== 'glass' || app.prefs.order === 'title' && !by)
        return notes.length ? [box(notes)] : [];

    const date = new Date();
    const day = ago => new Date(date.getFullYear(), date.getMonth(), date.getDate() - ago).getTime() / 1000;
    const name = note => {
        if (by)
            return note.rang ? 'Now' : note.remind < day(0) ? 'Earlier' : note.remind < day(-1) ? 'Today' : note.remind < day(-2) ? 'Tomorrow' : 'Later';

        const at = app.prefs.order === 'created' ? note.created : note.updated;

        return note.pinned ? 'Pinned' : at >= day(0) ? 'Today' : at >= day(1) ? 'Yesterday' : at >= day(7) ? 'Previous 7 days'
            : at >= day(30) ? 'Previous 30 days' : new Date(at * 1000).toLocaleDateString([], {month: 'long', year: 'numeric'});
    };

    return [...Map.groupBy(notes, name)].flatMap(([text, some]) => [make('h2', 'day', text), box(some)]);
}

function tile(note, hold) {
    let seen = null;

    if (note.picture) {
        seen = Object.assign(make('img'), {alt: ''});
        seen.dataset.file = note.picture;
    } else if (note.kind === 'Board') {
        seen = board.preview(noteOf(note.id).text);
    }

    const top = make('div', 'tile-top', seen ?? (note.about && note.kind !== 'Board' && note.kind !== 'Database'
        ? make('p', '', note.about) : icon({Database: 'table', Board: 'draw'}[note.kind] ?? 'notes')));
    const made = button('tile', [top, make('b', '', note.title), make('small', 'dim', note.checks[1]
        ? `${note.checks[0]} of ${note.checks[1]} done` : when(note.updated))], () => app.go({view: 'note', id: note.id}));

    made.dataset.kind = note.kind;

    if (note.color)
        made.style.setProperty('--tint', note.color);

    if (note.picture)
        showPicture(seen);

    hold(made, note.id);
    return made;
}

function due(note) {
    return make('div', 'line', round('ring', 'Done', () => remind.finish(note.id)), button('grow', make('span', '', note.title), () => app.go({view: 'note', id: note.id})),
    make('small', note.rang ? 'bad' : 'dim', note.rang ? 'Now' : when(note.remind)));
}

const TILES = 8;

// Home of the Aujar design: what is for today, what was worked on, and the folders.
export function dashboard(folderCard, hold) {
    const date = new Date();
    const night = new Date(date.getFullYear(), date.getMonth(), date.getDate() + 1).getTime() / 1000;
    const today = list({only: 'reminders'}).filter(note => note.rang || note.remind && note.remind < night);
    const notes = list({order: 'edited'});
    const folders = JSON.parse(app.notes.foldersIn(''));

    if (!notes.length && !folders.length)
        return [make('p', 'quiet', 'No notes yet. Write your first one with the button below')];

    return [
        ...today.length ? [make('h2', 'part', 'Today'), make('div', 'due', today.map(due))] : [],
        ...notes.length ? [make('h2', 'part', make('span', 'grow', 'Continue'),
            button('', 'All notes', () => app.go({view: 'list', place: 'notes'}))),
        make('div', 'strip', notes.slice(0, TILES).map(note => tile(note, hold)))] : [],
        ...folders.length ? [make('h2', 'part', 'Folders'), make('div', 'folders', folders.map(folderCard))] : [],
    ];
}
