// A database: its rows as a table, as columns of cards or as a gallery. What is in a view is worked
// out by `notes.js`.

import {choices} from './notes.js';
import {act, app, changed, now} from './store.js';
import {ask, askFor, button, chip, choose, dot, field, icon, make, menu, round, say, sheet, titled} from './ui.js';

const given = {};
// The view that is shown, by the note.
const seen = new Map();

const kinds = () => Object.assign(given, given.kinds ? {} : JSON.parse(choices()));

export const colors = () => kinds().colors;

let open = null;

export function show(note, into, editable) {
    open = {id: note.id, into, editable};
    draw();
}

// How far each view was scrolled sideways: it stays there when it is drawn again.
const scrolled = new Map();

function draw() {
    const {id, into, editable} = open;
    let data;

    try {
        data = JSON.parse(app.notes.table(id, seen.get(id) ?? 0));
    } catch (fault) {
        into.replaceChildren(make('p', 'bad', fault.message));
        return;
    }

    open.data = data;

    const view = data.views[data.at];
    const shown = data.fields.filter(({id}) => !view.hidden.includes(id));
    const tabs = data.views.map((view, at) => chip(view.name || view.layout, () => {
        seen.set(id, at);
        draw();
    }, at === data.at));

    if (editable)
        tabs.push(round('plus', 'New view', () => titled('New view', ...kinds().layouts.map(([layout, name]) =>
            [layout === 'gallery' ? 'cards' : layout, name, () => {
                const made = change({do: 'addView', name, layout}, false);

                seen.set(id, made ?? 0);
                draw();
            }]))));

    const tools = editable ? make('div', 'line wrap',
        chip([icon('filter'), view.filters.length ? ` ${view.filters.length}` : ''], filters, view.filters.length > 0),
        chip([icon('sort'), view.sort ? ` ${named(view.sort[0])}` : ''], sort, Boolean(view.sort)),
        chip([icon('board'), view.group ? ` ${named(view.group)}` : ''], group, Boolean(view.group)),
        chip('Fields', fields), round('more', 'View', viewMenu)) : null;
    const body = {table: grid, board, gallery}[view.layout](data, shown, view);

    into.replaceChildren(make('div', 'chips', tabs), tools ?? '', body,
        editable && view.layout !== 'board' ? button('plain', '+ New row', () => add('')) : '',
        make('div', 'dim', data.count[0] === data.count[1] ? `${data.count[1]} rows`
            : `${data.count[0]} of ${data.count[1]} rows`));

    const place = `${id} ${data.at}`;

    // When all of the page is drawn again, this is not in it yet, and cannot scroll.
    queueMicrotask(() => {
        body.scrollLeft = scrolled.get(place) ?? 0;
    });
    body.addEventListener('scroll', () => scrolled.set(place, body.scrollLeft), {passive: true});
}

const named = id => open.data.fields.find(field => field.id === id)?.name ?? '';

// `null` when it was not done.
function change(op, again = true) {
    try {
        const made = app.notes.actTable(open.id, JSON.stringify(op), now());

        changed();

        if (again)
            draw();

        return made ?? 0;
    } catch (fault) {
        say(fault.message);
        return null;
    }
}

function setView(set) {
    const at = open.data.at;

    change({do: 'view', at, view: {...open.data.views[at], ...set}});
}

function add(value) {
    const id = change({do: 'addRow', view: open.data.at, group: value});

    if (id)
        row(id);
}

// ---- The three ways ----------------------------------------------------------------------------

function tag(field, name) {
    const made = make('span', 'tag', name);
    const hue = open.data.hues[field.id]?.[name];

    if (hue)
        made.style.setProperty('--hue', hue);

    return made;
}

// A value as it is read.
function value(field, text) {
    if (!text)
        return field.kind === 'checkbox' ? make('span', 'box') : null;

    if (field.kind === 'checkbox')
        return make('span', 'box on', icon('done'));

    if (field.kind === 'select')
        return tag(field, text);

    if (field.kind === 'tags')
        return make('span', 'line wrap', text.split(',').map(name => name.trim()).filter(Boolean)
            .map(name => tag(field, name)));

    if (field.kind === 'url' && /^https?:\/\//i.test(text)) {
        const link = Object.assign(make('a', '', text.replace(/^https?:\/\/(www\.)?/, '')),
            {href: text, target: '_blank', rel: 'noopener noreferrer'});

        link.addEventListener('click', event => event.stopPropagation());
        return link;
    }

    if (field.kind === 'date' && /^\d{4}-\d\d-\d\d$/.test(text))
        return new Date(`${text}T12:00`).toLocaleDateString([], {dateStyle: 'medium'});

    return text;
}

const cell = (row, field) => row.cells[field.id] ?? '';

function grid(data, shown) {
    const table = make('table', 'data');

    table.append(make('tr', '', shown.map(field => {
        const head = make('th', '', button('', field.name || 'Untitled', () => open.editable && fieldMenu(field)));

        return head;
    })));

    for (const {value: name, color, rows} of data.groups) {
        if (data.groups.length > 1) {
            const line = Object.assign(make('td', 'group', dot(color), ` ${name || 'None'} \u00b7 ${rows.length}`),
                {colSpan: shown.length});

            table.append(make('tr', '', line));
        }

        for (const one of rows) {
            const line = make('tr', '', shown.map(field => {
                const box = make('td', field.kind === 'number' ? 'right' : '', value(field, cell(one, field)));

                // A tick needs no form.
                if (field.kind === 'checkbox' && open.editable) {
                    box.addEventListener('click', event => {
                        event.stopPropagation();
                        change({do: 'set', row: one.id, field: field.id, value: cell(one, field) ? '' : 'x'});
                    });
                }

                return box;
            }));

            line.addEventListener('click', () => row(one.id));
            table.append(line);
        }
    }

    if (data.sums.some(Boolean))
        table.append(make('tr', 'sums', data.fields.map((field, at) => shown.includes(field)
            ? make('td', field.kind === 'number' ? 'right' : '', data.sums[at]) : null)));

    return make('div', 'table', table);
}

function card(one, shown) {
    const [title, ...rest] = shown;
    const made = button('card', [make('b', '', title && cell(one, title) || 'Untitled'),
        ...rest.filter(field => cell(one, field)).map(field => make('div', 'dim', value(field, cell(one, field))))],
    () => row(one.id));

    return made;
}

function board(data, shown, view) {
    const by = data.fields.find(field => field.id === view.group);

    if (!by)
        return make('p', 'quiet', 'Choose a field to make columns of');

    return make('div', 'columns', data.groups.map(({value: name, color, rows}) => {
        const column = make('div', 'column', make('div', 'line', dot(color), make('b', 'grow', name || 'None'),
            make('span', 'dim', String(rows.length))), rows.map(one => {
            const made = card(one, shown.filter(field => field !== by));

            if (open.editable)
                drag(made, one, by);

            return made;
        }), open.editable ? button('plain', '+ New', () => add(name)) : null);

        column.dataset.value = name;
        return column;
    }));
}

// Hold a card, then take it to another column.
function drag(card, one, by) {
    let held = 0;
    let ghost = null;
    let column = null;
    const over = () => {
        clearTimeout(held);
        ghost?.remove();
        column?.classList.remove('into');
    };

    card.addEventListener('contextmenu', event => event.preventDefault());
    card.addEventListener('pointerdown', event => {
        const {left, top, width} = card.getBoundingClientRect();
        const [dx, dy] = [event.clientX - left, event.clientY - top];

        held = setTimeout(() => {
            navigator.vibrate?.(15);
            ghost = card.cloneNode(true);
            ghost.classList.add('ghost');
            ghost.style.width = `${width}px`;
            document.body.append(ghost);
            place(event);
        }, 350);

        const place = event => {
            ghost.style.transform = `translate(${event.clientX - dx}px, ${event.clientY - dy}px)`;
        };
        const move = next => {
            if (!ghost) {
                if (Math.hypot(next.clientX - event.clientX, next.clientY - event.clientY) > 8)
                    clearTimeout(held);

                return;
            }

            place(next);

            const under = document.elementFromPoint(next.clientX, next.clientY)?.closest('.column');
            const box = open.into.querySelector('.columns');

            if (next.clientX > innerWidth - 40)
                box.scrollBy(12, 0);
            else if (next.clientX < 40)
                box.scrollBy(-12, 0);

            column?.classList.remove('into');
            column = under;
            column?.classList.add('into');
        };
        const stop = () => {
            const to = ghost && column?.dataset.value;
            const dragged = ghost;

            over();
            removeEventListener('pointermove', move);
            removeEventListener('pointerup', stop);
            removeEventListener('pointercancel', stop);

            if (dragged) {
                // This was no tap.
                card.addEventListener('click', event => event.stopImmediatePropagation(), {capture: true, once: true});
                setTimeout(() => to !== undefined && to !== null &&
                    change({do: 'set', row: one.id, field: by.id, value: to}), 30);
            }

            ghost = null;
        };

        addEventListener('pointermove', move);
        addEventListener('pointerup', stop);
        addEventListener('pointercancel', stop);
    });
    // While it is held the page does not scroll along.
    card.addEventListener('touchmove', event => ghost && event.preventDefault(), {passive: false});
}

function gallery(data, shown) {
    return make('div', 'gallery', data.groups.flatMap(({value: name, color, rows}) => [
        data.groups.length > 1 ? make('div', 'group', dot(color), ` ${name || 'None'}`) : null,
        ...rows.map(one => card(one, shown))]));
}

// ---- One row -----------------------------------------------------------------------------------

function row(id) {
    const find = () => open.data.groups.flatMap(group => group.rows).find(row => row.id === id);
    const set = (field, text) => change({do: 'set', row: id, field: field.id, value: text});
    // Kept here too: a filter may hide the row while it is changed.
    const cells = {...find()?.cells};
    const inputs = open.data.fields.map(one => {
        const text = cells[one.id] ?? '';
        let input;

        if (!open.editable) {
            input = make('div', 'words', value(one, text) ?? '\u2014');
        } else if (one.kind === 'select' || one.kind === 'tags') {
            const box = make('div', 'chips wrap');
            const draw = () => {
                const mine = (cells[one.id] ?? '').split(',').map(name => name.trim()).filter(Boolean);
                const known = open.data.fields.find(field => field.id === one.id).choices ?? [];
                const put = names => {
                    cells[one.id] = names.join(', ');
                    set(one, cells[one.id]);
                    draw();
                };

                box.replaceChildren(...known.map(({name}) => {
                    const on = one.kind === 'tags' ? mine.includes(name) : cells[one.id] === name;
                    const made = chip(name, () => {
                        if (one.kind === 'tags')
                            put(on ? mine.filter(other => other !== name) : [...mine, name]);
                        else
                            put(on ? [] : [name]);
                    }, on);

                    made.prepend(dot(open.data.hues[one.id]?.[name]), ' ');
                    return made;
                }), round('plus', 'New choice', async () => {
                    const name = (await askFor('New choice'))?.replaceAll(',', ' ').trim();

                    if (name)
                        put(one.kind === 'tags' ? [...mine, name] : [name]);
                }));
            };

            draw();
            input = box;
        } else if (one.kind === 'checkbox') {
            input = field({type: 'checkbox', checked: Boolean(text)}, 'check');
            input.addEventListener('change', () => set(one, input.checked ? 'x' : ''));
        } else {
            const long = one.kind === 'text';

            input = field({tag: long ? 'textarea' : 'input', value: text, ...long ? {rows: 1} : {},
                ...one.kind === 'date' ? {type: 'date'} : one.kind === 'url' ? {type: 'url'} : {}});

            if (one.kind === 'number')
                input.inputMode = 'decimal';

            input.addEventListener('change', () => set(one, input.value));
        }

        return make('label', 'stack', make('span', 'dim', one.name || 'Untitled'), input);
    });
    const box = sheet('', [make('div', 'scroll', inputs), make('div', 'acts wrap',
        open.editable ? round('trash', 'Delete', async () => {
            if (await ask('Delete this row?', 'Earlier versions of the note may still have it.', 'Delete', true)) {
                box.close();
                change({do: 'removeRow', row: id});
            }
        }) : null,
        open.editable ? round('copy', 'Duplicate', () => {
            box.close();

            const made = change({do: 'copyRow', row: id});

            if (made)
                row(made);
        }) : null,
        open.editable ? round('up', 'Move up', () => change({do: 'moveRow', row: id, up: true})) : null,
        open.editable ? round('down', 'Move down', () => change({do: 'moveRow', row: id, up: false})) : null,
        button('on', 'Done', () => box.close()))]);
}

// ---- Views and fields --------------------------------------------------------------------------

function viewMenu() {
    const {data} = open;
    const view = data.views[data.at];

    menu(['pen', 'Rename the view', async () => {
        const name = await askFor('Name', view.name);

        if (name?.trim())
            setView({name: name.trim()});
    }], ['cards', 'Show as', () => choose('Show as', kinds().layouts, view.layout, layout => setView({layout,
        // Columns need a field to go by.
        group: view.group ?? (layout === 'board' ? data.fields.find(({kind}) => kind === 'select')?.id ?? null : null)}))],
    data.views.length > 1 && ['trash', 'Delete the view', async () => {
        if (await ask(`Delete the view \u201c${view.name}\u201d?`, 'The rows stay.', 'Delete', true)) {
            seen.set(open.id, 0);
            change({do: 'removeView', at: data.at});
        }
    }, 'loss']);
}

const pick = (title, act, none) => titled(title, ...none ? [none] : [],
    ...open.data.fields.map(field => ['text', field.name || 'Untitled', () => act(field)]));

function sort() {
    const view = open.data.views[open.data.at];

    pick('Sort by', field => choose(field.name, [[false, 'Smallest first'], [true, 'Largest first']],
        view.sort?.[0] === field.id ? view.sort[1] : null, down => setView({sort: [field.id, down]})),
    view.sort && ['erase', 'As the rows are', () => setView({sort: null})]);
}

function group() {
    const view = open.data.views[open.data.at];

    pick('Group by', field => setView({group: field.id}),
        view.group && ['erase', 'No groups', () => setView({group: null})]);
}

function filters() {
    const view = open.data.views[open.data.at];
    const {tests} = kinds();
    const put = (at, filter) => {
        const all = [...view.filters];

        if (filter)
            all.splice(at, 1, filter);
        else
            all.splice(at, 1);

        setView({filters: all});
    };
    const edit = (at, field) => titled(field.name, ...tests.map(([test, name, takes]) => ['filter', name, async () => {
        const known = field.choices ?? [];

        if (!takes) {
            put(at, {field: field.id, test, value: ''});
        } else if (known.length) {
            titled(name, ...known.map(choice => [dot(open.data.hues[field.id]?.[choice.name]), choice.name,
                () => put(at, {field: field.id, test, value: choice.name})]));
        } else {
            const value = await askFor(`${field.name} ${name}`, '', field.kind === 'date' ? {type: 'date'} : {});

            if (value)
                put(at, {field: field.id, test, value});
        }
    }]));

    titled('Only rows where', ...view.filters.map((filter, at) => {
        const [, name] = tests.find(([test]) => test === filter.test);

        return ['trash', `${named(filter.field)} ${name} ${filter.value}`, () => put(at, null)];
    }), ['plus', 'Add a filter', () => pick('Which field', field => edit(view.filters.length, field))]);
}

function fields() {
    const view = open.data.views[open.data.at];

    titled('Fields', ...open.data.fields.map(field => ['settings', `${field.name || 'Untitled'}${
        view.hidden.includes(field.id) ? ' (hidden)' : ''}`, () => fieldMenu(field)]),
    ['plus', 'New field', () => titled('New field', ...kinds().kinds.map(([kind, name]) => ['plus', name, async () => {
        const text = await askFor('Name', name);

        if (text?.trim())
            change({do: 'addField', name: text, kind});
    }]))]);
}

function fieldMenu(one) {
    const view = open.data.views[open.data.at];
    const first = open.data.fields[0].id === one.id;
    const hidden = view.hidden.includes(one.id);

    titled(one.name || 'Untitled', ['pen', 'Rename', async () => {
        const name = await askFor('Name', one.name);

        if (name?.trim())
            change({do: 'nameField', field: one.id, name});
    }], ['settings', 'What it holds', () => choose('What it holds', kinds().kinds, one.kind,
        kind => change({do: 'kindField', field: one.id, kind}))],
    ['select', 'tags'].includes(one.kind) && ['color', 'Choices', () => options(one)],
    ['sort', 'Smallest first', () => setView({sort: [one.id, false]})],
    ['sort', 'Largest first', () => setView({sort: [one.id, true]})],
    ['lock', hidden ? 'Show in this view' : 'Hide in this view', () => setView({hidden: hidden
        ? view.hidden.filter(id => id !== one.id) : [...view.hidden, one.id]})],
    !first && ['back', 'Move left', () => change({do: 'moveField', field: one.id, up: true})],
    !first && ['next', 'Move right', () => change({do: 'moveField', field: one.id, up: false})],
    !first && ['trash', 'Delete', async () => {
        if (await ask(`Delete \u201c${one.name}\u201d?`, 'Everything in this column goes too.', 'Delete', true))
            change({do: 'removeField', field: one.id});
    }, 'loss']);
}

function options(field) {
    titled(field.name, ...(field.choices ?? []).map(({name, color}) => [dot(open.data.hues[field.id]?.[name]), name,
        () => menu(['pen', 'Rename', async () => {
            const to = await askFor('Name', name);

            if (to?.trim())
                change({do: 'nameChoice', field: field.id, old: name, new: to});
        }], ['color', 'Color', () => titled('Color', ...colors().map(([value, text, hue]) => [dot(hue), text,
            () => change({do: 'colorChoice', field: field.id, name, color: value}), value === color ? 'on' : '']))],
        ['trash', 'Delete', async () => {
            if (await ask(`Delete \u201c${name}\u201d?`, 'It is taken out of the rows that have it.', 'Delete', true))
                change({do: 'nameChoice', field: field.id, old: name, new: ''});
        }, 'loss'])]), ['plus', 'New choice', async () => {
        const name = await askFor('New choice');

        if (name?.trim())
            change({do: 'addChoice', field: field.id, name});
    }]);
}
