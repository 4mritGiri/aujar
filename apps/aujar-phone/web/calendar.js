// The notes by date: a month, and what belongs to one of its days.

import {app, writable} from './store.js';
import {journal, journalOf} from './templates.js';
import {button, make, round} from './ui.js';

const keyOf = date => `${date.getFullYear()}-${date.getMonth() + 1}-${date.getDate()}`;
const dayOf = seconds => keyOf(new Date(seconds * 1000));
// As the user's country begins a week: 1 is Monday, 7 is Sunday.
const FIRST = (() => {
    const place = new Intl.Locale(navigator.language);

    return (place.getWeekInfo?.() ?? place.weekInfo)?.firstDay ?? 1;
})() % 7;

// What was made, changed or is to be remembered on each day.
function byDay() {
    const days = new Map();
    const put = (day, note, what) => {
        const notes = days.get(day) ?? days.set(day, new Map()).get(day);

        if (!notes.has(note.id))
            notes.set(note.id, {note, what});
    };

    for (const note of JSON.parse(app.notes.list(JSON.stringify({place: 'notes', deep: true, order: 'edited'})))) {
        if (note.remind)
            put(dayOf(note.remind), note, 'remind');

        put(dayOf(note.created), note, 'made');
        put(dayOf(note.updated), note, 'changed');
    }

    return days;
}

// `rows(notes)` shows notes. Gives what is under the title.
export function calendar(to, rows) {
    const today = new Date();
    const days = byDay();
    let [year, month] = [to.year ?? today.getFullYear(), to.month ?? today.getMonth()];
    let picked = new Date(year, month, to.day ?? today.getDate());
    const name = make('b', 'grow');
    const grid = make('div', 'month');
    const below = make('div');

    function move(by) {
        const next = new Date(year, month + by, 1);

        [year, month] = [next.getFullYear(), next.getMonth()];
        picked = keyOf(next).startsWith(`${today.getFullYear()}-${today.getMonth() + 1}-`) ? today : next;
        draw();
    }

    function draw() {
        // So that the way back leads here.
        app.replace({...to, year: picked.getFullYear(), month: picked.getMonth(), day: picked.getDate()});
        name.textContent = new Date(year, month, 1).toLocaleDateString([], {month: 'long', year: 'numeric'});

        const before = (new Date(year, month, 1).getDay() - FIRST + 7) % 7;
        const length = new Date(year, month + 1, 0).getDate();
        const heads = Array.from({length: 7}, (_, at) => make('small', '', new Date(2023, 0, 1 + (FIRST + at) % 7)
            .toLocaleDateString([], {weekday: 'narrow'})));

        grid.replaceChildren(...heads, ...Array.from({length: before}, () => make('span')), ...Array.from({length}, (_, at) => {
            const date = new Date(year, month, at + 1);
            const has = [...days.get(keyOf(date))?.values() ?? []];
            const marks = make('span', 'marks', [has.some(({what}) => what !== 'remind') && make('i'),
                has.some(({what}) => what === 'remind') && make('i', 'rings')].filter(Boolean));
            const one = button(`date${keyOf(date) === keyOf(today) ? ' today' : ''}`, [make('span', '', String(at + 1)), marks], () => {
                picked = date;
                draw();
            });

            one.setAttribute('aria-pressed', keyOf(date) === keyOf(picked));
            one.setAttribute('aria-label', `${date.toLocaleDateString([], {day: 'numeric', month: 'long'})}, ${has.length === 1
                ? '1 note' : `${has.length} notes`}`);
            return one;
        }));

        const has = [...days.get(keyOf(picked))?.values() ?? []];
        const written = app.notes.find(journalOf(picked));

        below.replaceChildren(make('h2', 'part', make('span', 'grow', picked.toLocaleDateString([], {weekday: 'long', day: 'numeric',
            month: 'long'})), writable() || written ? button('', written ? 'Open the journal' : 'Write a journal',
            () => written ? app.go({view: 'note', id: written}) : app.make(journal(picked))) : null),
        ...has.length ? rows(has.map(({note}) => note)) : [make('p', 'quiet', 'Nothing on this day')]);
    }

    draw();
    return [make('div', 'months', round('back', 'The month before', () => move(-1)), name,
        button('chip', 'Today', () => {
            [year, month, picked] = [today.getFullYear(), today.getMonth(), today];
            draw();
        }), round('next', 'The next month', () => move(1))), grid, below];
}
