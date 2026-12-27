// The notes by date: a month, and what belongs to one of its days.

import {from_nepali, nepali_days, nepali_months, to_nepali} from './notes.js';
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

export const IN_NEPAL = /^Asia\/K(?:athmandu|atmandu)$/.test(Intl.DateTimeFormat().resolvedOptions().timeZone);
// What the settings offer. When nothing is chosen it goes by where the phone is: both in Nepal, else the usual one.
export const CALENDARS = {ad: 'AD', 'ad-bs': 'AD with Nepali dates (BS)', 'bs-ad': 'Nepali dates (BS) with AD'};
const chosen = () => CALENDARS[app.prefs.calendar] ? app.prefs.calendar : IN_NEPAL ? 'bs-ad' : 'ad';

const WEEK = ['आइत', 'सोम', 'मंगल', 'बुध', 'बिही', 'शुक्र', 'शनि'];
const LONG_WEEK = ['आइतबार', 'सोमबार', 'मंगलबार', 'बुधबार', 'बिहीबार', 'शुक्रबार', 'शनिबार'];
const inNepali = number => String(number).replace(/\d/g, digit => '०१२३४५६७८९'[digit]);
const nepaliOf = date => to_nepali(date.getFullYear(), date.getMonth() + 1, date.getDate());

// A day of the Nepali calendar in words.
function inWords(date, isNepali) {
    const [year, month, day] = nepaliOf(date) ?? [];

    return year ? isNepali ? `${LONG_WEEK[date.getDay()]}, ${inNepali(day)} ${nepali_months()[month - 1]} ${inNepali(year)}`
        : `${day} ${nepali_months()[month + 11]} ${year}` : '';
}

// A month of either calendar: `days` are its days as dates, `of(date)` the number a day has there, and `beside`
// that in the other calendar.
function monthOf(date, isNepali) {
    const names = nepali_months();
    const here = nepaliOf(date);
    const short = (day, set) => day.toLocaleDateString([], set);

    if (isNepali && here) {
        const [year, month] = here;
        const [y, m, d] = from_nepali(year, month, 1);
        const days = Array.from({length: nepali_days(year, month)}, (_, at) => new Date(y, m - 1, d + at));
        const [first, last] = [days[0], days.at(-1)];

        return {
            days,
            title: `${names[month - 1]} ${inNepali(year)}`,
            other: `${short(first, {month: 'short'})} – ${short(last, {month: 'short', year: 'numeric'})}`,
            of: day => inNepali(nepaliOf(day)?.[2] ?? ''),
            beside: day => day.getDate() === 1 ? short(day, {month: 'short'}) : String(day.getDate()),
        };
    }

    const days = Array.from({length: new Date(date.getFullYear(), date.getMonth() + 1, 0).getDate()},
        (_, at) => new Date(date.getFullYear(), date.getMonth(), at + 1));
    const [first, last] = [nepaliOf(days[0]), nepaliOf(days.at(-1))];

    return {
        days,
        title: short(date, {month: 'long', year: 'numeric'}),
        other: first && last ? `${names[first[1] - 1]}${first[0] === last[0] ? '' : ` ${inNepali(first[0])}`} – ${
            names[last[1] - 1]} ${inNepali(last[0])}` : '',
        of: day => String(day.getDate()),
        beside: day => {
            const [, month, number] = nepaliOf(day) ?? [];

            return number === 1 ? names[month - 1] : number ? inNepali(number) : '';
        },
    };
}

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

const timeOf = (note, what) => ({remind: note.remind, made: note.created, changed: note.updated})[what];

// What was on that day, and at what time.
function saidOf(note, what) {
    const clock = new Date(timeOf(note, what) * 1000).toLocaleTimeString([], {hour: 'numeric', minute: '2-digit'});

    return `${{remind: 'Reminder', made: 'New', changed: 'Changed'}[what]} \u00b7 ${clock}`;
}

// `rows(notes)` shows notes. Gives what is under the title.
export function calendar(to, rows) {
    const today = new Date();
    const days = byDay();
    let picked = new Date(to.year ?? today.getFullYear(), to.month ?? today.getMonth(), to.day ?? today.getDate());
    const name = make('b', 'grow');
    const grid = make('div', 'month');
    const below = make('div');
    const kind = chosen();

    function move(by) {
        const {days: there} = monthOf(picked, kind === 'bs-ad');
        const next = by < 0 ? new Date(there[0].getFullYear(), there[0].getMonth(), there[0].getDate() - 1)
            : new Date(there.at(-1).getFullYear(), there.at(-1).getMonth(), there.at(-1).getDate() + 1);
        const shown = monthOf(next, kind === 'bs-ad').days;

        picked = shown.some(day => keyOf(day) === keyOf(today)) ? today : shown[0];
        draw();
    }

    function draw() {
        // So that the way back leads here.
        app.replace({...to, year: picked.getFullYear(), month: picked.getMonth(), day: picked.getDate()});

        const isNepali = kind === 'bs-ad' && Boolean(nepaliOf(picked));
        const isBoth = kind !== 'ad';
        const {days: shown, title, other, of, beside} = monthOf(picked, isNepali);
        const start = isNepali ? 0 : FIRST;

        name.replaceChildren(make('span', '', title), isBoth && other ? make('small', '', other) : '');
        grid.classList.toggle('both', isBoth);
        grid.classList.toggle('bs', isNepali);

        // Whole weeks: the days before and after belong to the months beside it, and lead there.
        const before = (shown[0].getDay() - start + 7) % 7;
        const after = (start + 6 - shown.at(-1).getDay() + 7) % 7;
        const [first, last] = [shown[0], shown.at(-1)];
        const weeks = [...Array.from({length: before}, (_, at) => new Date(first.getFullYear(), first.getMonth(), first.getDate() - before + at)),
            ...shown, ...Array.from({length: after}, (_, at) => new Date(last.getFullYear(), last.getMonth(), last.getDate() + 1 + at))];
        const heads = Array.from({length: 7}, (_, at) => make('small', '', isNepali ? WEEK[at]
            : new Date(2023, 0, 1 + (start + at) % 7).toLocaleDateString([], {weekday: 'narrow'})));

        grid.replaceChildren(...heads, ...weeks.map(date => {
            const has = [...days.get(keyOf(date))?.values() ?? []];
            const marks = make('span', 'marks', [has.some(({what}) => what !== 'remind') && make('i'),
                has.some(({what}) => what === 'remind') && make('i', 'rings')].filter(Boolean));
            const one = button(`date${keyOf(date) === keyOf(today) ? ' today' : ''}${date < first || date > last ? ' other' : ''}`, [make('span', '', of(date)),
                isBoth && make('small', '', beside(date)), marks].filter(Boolean), () => {
                picked = date;
                draw();
            });

            one.setAttribute('aria-pressed', keyOf(date) === keyOf(picked));
            one.setAttribute('aria-label', [date.toLocaleDateString([], {day: 'numeric', month: 'long'}), isBoth && inWords(date),
                has.length === 1 ? '1 note' : `${has.length} notes`].filter(Boolean).join(', '));
            return one;
        }));

        const has = [...days.get(keyOf(picked))?.values() ?? []]
            .sort((one, two) => timeOf(one.note, one.what) - timeOf(two.note, two.what));
        const written = app.notes.find(journalOf(picked));

        below.replaceChildren(make('h2', 'part', make('span', 'grow', [make('span', '', picked.toLocaleDateString([],
            {weekday: 'long', day: 'numeric', month: 'long'})), isBoth && nepaliOf(picked) && make('small', 'in-nepali', inWords(picked, true))]
            .filter(Boolean)), writable() || written ? button('', written ? 'Open the journal' : 'Write a journal',
            () => written ? app.go({view: 'note', id: written}) : app.make(journal(picked))) : null),
        ...has.length ? rows(has.map(({note, what}) => ({...note, when: saidOf(note, what)}))) : [make('p', 'quiet', 'Nothing on this day')]);
    }

    draw();
    return [make('div', 'months', round('back', 'The month before', () => move(-1)), name,
        button('chip', 'Today', () => {
            picked = today;
            draw();
        }), round('next', 'The next month', () => move(1))), grid, below];
}
