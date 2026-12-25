// Reminders: when a repeated one comes next, telling that one came, and setting one.

import * as native from './native.js';
import {act, app, noteOf, now} from './store.js';
import {button, chip, field, icon, make, say, sheet, when} from './ui.js';

const DAY = 86_400;
const DAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];

// When what came at `at` comes next, after `after`: at the same time of the day. As on the
// computers (`when.rs`).
export function next(repeat, at, after) {
    const then = new Date(at * 1000);
    const every = Math.max(1, repeat.every);
    const days = repeat.days ?? [];
    const on = (year, month, day) => Math.floor(new Date(year, month, day, then.getHours(),
        then.getMinutes()).getTime() / 1000);
    const ahead = count => on(then.getFullYear(), then.getMonth(), then.getDate() + count);
    // One less, for a day that is shorter or longer than others.
    const passed = Math.floor(Math.max(0, after - at) / DAY) - 1;
    const first = step => Math.max(1, Math.floor(passed / step));

    if (repeat.unit === 'week' && days.length) {
        for (let count = Math.max(1, passed); count < Math.max(1, passed) + every * 7 + 9; count += 1) {
            const day = then.getDay() + count;

            if (Math.floor(day / 7) % every === 0 && days.includes(day % 7) && ahead(count) > after)
                return ahead(count);
        }

        return null;
    }

    if (repeat.unit === 'day' || repeat.unit === 'week') {
        const step = every * (repeat.unit === 'week' ? 7 : 1);

        for (let count = first(step); count < first(step) + 4; count += 1) {
            if (ahead(count * step) > after)
                return ahead(count * step);
        }

        return null;
    }

    const step = every * (repeat.unit === 'year' ? 12 : 1);
    const start = first(step * 31);

    for (let count = start; count < start + 4 + Math.max(0, Math.floor(passed / 700)); count += 1) {
        const month = then.getMonth() + count * step;
        const last = new Date(then.getFullYear(), month + 1, 0).getDate();
        const found = on(then.getFullYear(), month, Math.min(repeat.day ?? then.getDate(), last));

        if (found > after)
            return found;
    }

    return null;
}

export function say_repeat(repeat) {
    if (!repeat)
        return 'Once';

    if (repeat.days?.length === 5 && [1, 2, 3, 4, 5].every(day => repeat.days.includes(day)))
        return 'Every weekday';

    const many = repeat.every > 1 ? `Every ${repeat.every} ${repeat.unit}s` : `Every ${repeat.unit}`;

    return repeat.days?.length ? `${many} on ${repeat.days.map(day => DAYS[day]).join(', ')}` : many;
}

// Reminders that have come. Each once.
export function ring() {
    if (!app.notes)
        return;

    let came = false;

    for (const [id, at, repeat, title] of JSON.parse(app.notes.due(now()))) {
        const again = repeat && at !== null && at <= now() ? next(repeat, at, now()) : null;

        if (act({do: 'ring', id, next: again}) === null)
            continue;

        came = true;
        say(`Reminder: ${title}`);

        if (!native.isApp && window.Notification?.permission === 'granted') {
            navigator.serviceWorker?.ready.then(worker => worker.showNotification(title,
                {tag: id, icon: 'icon.png', data: id})).catch(console.warn);
        }
    }

    if (came)
        app.refresh();
}

// What was answered on a notification while the page was closed.
export function takeAnswers() {
    ring();

    for (const [id, what, until] of native.answers())
        act(what === 'done' ? {do: 'answer', id} : {do: 'snooze', id, until});

    ring();
}

let later = 0;

// Tell the app when to come up. A repeated one has a few ahead, as the page is not there then.
export function plan() {
    if (!native.isApp)
        return;

    clearTimeout(later);
    later = setTimeout(() => {
        const rows = [];

        for (const [id, title, snoozed, at, repeat] of JSON.parse(app.notes.coming())) {
            if (snoozed)
                rows.push([id, title, snoozed]);

            for (let time = at, count = 0; time && count < 12; count += 1) {
                rows.push([id, title, time]);
                time = repeat ? next(repeat, time, Math.max(time, now())) : null;
            }
        }

        native.remind(rows);
    }, 400);
}

export function answer(id) {
    act({do: 'answer', id});
    native.clear(id);
}

// Done with it, also before it comes: a repeated one waits for its next time.
export function finish(id) {
    const {rang, remind, remindAt: at, repeat} = noteOf(id);

    if (rang) {
        answer(id);
        app.refresh();
        say('Done');
        return;
    }

    const snoozed = remind !== at;
    const then = snoozed ? at : repeat && next(repeat, at, Math.max(at, now()));
    const set = to => act({do: 'remind', id, at: to || null, repeat: to ? repeat : null});

    set(then);
    native.clear(id);
    app.refresh();
    say(then ? `Done. Again ${when(then)}` : 'Done', 'Undo', () => {
        set(at);

        if (snoozed)
            act({do: 'snooze', id, until: remind});

        app.refresh();
    });
}

export function snooze(id, until) {
    act({do: 'snooze', id, until});
    native.clear(id);
}

async function allow() {
    if (native.isApp) {
        if (!native.mayNotify() && await native.askToNotify() !== 'yes')
            say('Allow notifications for Aujar Notes in the phone\u2019s settings, or no reminder is shown');
    } else if (window.Notification?.permission === 'default') {
        await Notification.requestPermission();
    }
}

const at = (days, hour) => {
    const date = new Date();

    date.setDate(date.getDate() + days);
    date.setHours(hour, 0, 0, 0);
    return Math.floor(date.getTime() / 1000);
};

const local = seconds => {
    const date = new Date(seconds * 1000);

    return new Date(date.getTime() - date.getTimezoneOffset() * 60_000).toISOString().slice(0, 16);
};

// Set, change or take away the reminder of a note.
export function setReminder(note) {
    const time = field({type: 'datetime-local', value: local(note.remindAt ?? at(1, 9))});
    const count = field({type: 'number', min: 1, max: 99, value: note.repeat?.every ?? 1}, 'field short');
    let unit = note.repeat?.unit ?? '';
    let days = [...note.repeat?.days ?? []];
    const units = make('div', 'chips wrap');
    const more = make('div', 'stack');
    const show = () => {
        units.replaceChildren(...[['', 'Once'], ['day', 'Daily'], ['week', 'Weekly'], ['month', 'Monthly'],
            ['year', 'Yearly']].map(([value, text]) => chip(text, () => {
            unit = value;
            show();
        }, unit === value)));
        const word = make('span', '', count.value === '1' ? unit : `${unit}s`);

        count.oninput = () => {
            word.textContent = count.value === '1' ? unit : `${unit}s`;
        };
        more.replaceChildren(...unit ? [make('label', 'line', 'Every', count, word)] : []);

        if (unit === 'week') {
            more.append(make('div', 'chips wrap', DAYS.map((name, day) => chip(name, () => {
                days = days.includes(day) ? days.filter(other => other !== day) : [...days, day].sort();
                show();
            }, days.includes(day)))));
        }
    };
    const set = async (seconds, repeat = null) => {
        box.close();
        await allow();

        if (act({do: 'remind', id: note.id, at: seconds, repeat}) !== null) {
            native.clear(note.id);
            say(`Reminds ${when(seconds, true)}`);
        }

        app.refresh();
    };
    const evening = at(0, 18);
    const box = sheet('Remind me', [make('div', 'chips wrap',
        chip('In 1 hour', () => set(now() + 3600)),
        evening > now() ? chip('This evening', () => set(evening)) : null,
        chip('Tomorrow 9:00', () => set(at(1, 9))),
        chip('Next week', () => set(at(7, 9)))), time, units, more, make('div', 'acts',
        note.remindAt || note.remind ? button('loss', 'Remove', () => {
            box.close();
            act({do: 'remind', id: note.id, at: null, repeat: null});
            native.clear(note.id);
            app.refresh();
        }) : button('', 'Cancel', () => box.close()),
        button('on', 'Set', () => {
            const seconds = Math.floor(new Date(time.value).getTime() / 1000);
            const every = Math.min(99, Math.max(1, Number(count.value) || 1));

            if (!Number.isFinite(seconds) || seconds <= now()) {
                say('Choose a time that is still to come');
                return;
            }

            const repeat = unit && {every, unit, ...unit === 'week' && days.length ? {days} : {},
                ...unit === 'month' || unit === 'year' ? {day: new Date(seconds * 1000).getDate()} : {}};

            set(seconds, repeat || null);
        }))]);

    show();
}

// Over a note whose reminder came.
export function answers(note) {
    const then = (text, act) => chip(text, () => {
        act();
        app.refresh();
    });

    return note.rang ? make('div', 'note-bar', icon('bell'), ` Reminder from ${when(note.rang, true)} `,
        make('div', 'chips wrap', then('Done', () => answer(note.id)),
            then('In 10 minutes', () => snooze(note.id, now() + 600)),
            then('In 1 hour', () => snooze(note.id, now() + 3600)),
            then('Tomorrow', () => snooze(note.id, at(1, 9))))) : null;
}
