// A document: blocks that are read, and written in where they are tapped. What a block is and how it
// looks comes from `notes.js`; the text is kept as Markdown there.

import * as native from './native.js';
import {blocks_of, changes, graph, page_from, reshape, text_from, typed} from './notes.js';
import {canRead, openFile as openOther, read} from './reader.js';
import {act, app, bytesOf, changed, dark, address, keepFile, noteOf, now, pickFiles, places, showPicture,
    typeOf} from './store.js';
import {sendOrSave} from './paper.js';
import {ask, askFor, button, chip, choose, drawn, field, icon, make, menu, round, say, sheet, titled, when}
    from './ui.js';

// What is open: its blocks, what they were saved as, and what is written in.
let doc = null;
const STEPS = 80;

const kindOf = block => typeof block.kind === 'string' ? block.kind : Object.keys(block.kind)[0];
const plain = (kind = 'text', text = '', indent = 0) => ({kind, indent, text, rows: [], shape: {}});
const hasText = block => !['table', 'rule', 'file'].includes(kindOf(block));
const keepsLines = block => ['code', 'math'].includes(kindOf(block));
const canAlign = block => ['text', 'heading', 'quote', 'callout'].includes(kindOf(block));
const SIDES = [['left', 'Left', 'left'], ['center', 'Middle', 'middle'], ['right', 'Right', 'right']];
const sideOf = block => canAlign(block) && ['center', 'right'].includes(block.shape?.align) ? block.shape.align : 'left';
const isList = block => ['bullet', 'number', 'todo'].includes(kindOf(block));

export const KINDS = [
    ['text', 'Text', 'text'], [{heading: 1}, 'Heading 1', 'heading'], [{heading: 2}, 'Heading 2', 'heading'],
    [{heading: 3}, 'Heading 3', 'heading'], ['bullet', 'List', 'list'], [{number: 1}, 'Numbered list', 'numbers'],
    [{todo: false}, 'To-do', 'task'], ['quote', 'Quote', 'quote'], [{callout: 'note'}, 'Callout', 'callout'],
    [{callout: 'tip'}, 'Callout: tip', 'callout'], [{callout: 'warning'}, 'Callout: warning', 'callout'],
    [{callout: 'danger'}, 'Callout: danger', 'callout'], [{code: ''}, 'Code', 'code'], ['math', 'Equation', 'sum'],
];

// ---- Showing -----------------------------------------------------------------------------------

// Put the document of `note` into `into`.
export function show(note, into, editable) {
    doc = {id: note.id, before: note.text, into, editable, at: null, past: [], ahead: [],
        remarks: note.remarks.filter(remark => !remark.done && remark.about), bar: null,
        blocks: JSON.parse(blocks_of(note.text))};
    draw();
}

// Begin to write: only a field that is on the page can have the keyboard.
export const begin = () => hasText(doc.blocks[0] ?? plain()) && write(0);

export function leave() {
    if (!doc)
        return;

    save();
    doc.bar?.remove();
    doc = null;
}

export const isWriting = () => doc?.at !== null && doc?.at !== undefined;

const worked = () => JSON.parse(page_from(JSON.stringify(doc.blocks), ...places()));

function draw() {
    const rows = worked().map(({html, sums}, at) => {
        // Making the page took some signs out.
        const box = make('div', 'block');

        // Only tags that `aujar_vault::notes::html` and `page.rs` write: see their tests.
        box.innerHTML = html;
        dress(box, at);

        if (at === doc.at)
            box.replaceChildren(...writer(at, sums));

        return box;
    });

    if (!rows.length || doc.editable) {
        const end = button('end', rows.length ? '' : 'Tap to write', () => {
            // After a table or a picture, or under everything.
            const last = doc.blocks.at(-1);

            if (last && hasText(last) && !last.text)
                write(doc.blocks.length - 1);
            else
                insert(doc.blocks.length, plain());
        });

        end.setAttribute('aria-label', 'Write at the end');

        if (doc.editable)
            rows.push(end);
    }

    doc.into.replaceChildren(...rows);
    drawBar();
}

function dress(box, at) {
    const block = doc.blocks[at];

    for (const image of box.querySelectorAll('img[data-file]'))
        showPicture(image);

    for (const figure of box.querySelectorAll('figure[data-share]'))
        figure.style.width = `${figure.dataset.share}%`;

    for (const input of box.querySelectorAll('input[data-task]')) {
        input.disabled = !doc.editable;
        input.addEventListener('change', () => {
            step();
            block.kind = {todo: input.checked};
            save();
            draw();
        });
    }

    markRemarks(box, at);
    box.addEventListener('click', event => tapped(event, at));
}

async function tapped(event, at) {
    const link = event.target.closest('a');
    const block = doc?.blocks[at];

    if (!block || at === doc.at || event.target.closest('input, textarea, button, .remarked'))
        return;

    if (link?.dataset.note) {
        const found = app.notes.find(link.dataset.note);

        if (found)
            app.go({view: 'note', id: found});
        else if (await ask('There is no such note', `Make a note called \u201c${link.dataset.note}\u201d?`, 'Make It'))
            app.make({kind: 'document', title: link.dataset.note});

        return;
    }

    if (link?.dataset.open) {
        openFile(link.dataset.open, link.textContent);
        return;
    }

    if (link)
        return;

    // Something was picked to copy.
    if (String(getSelection()))
        return;

    if (kindOf(block) === 'file') {
        picture(at);
        return;
    }

    if (kindOf(block) === 'code' && block.kind.code === 'graph') {
        largeGraph(at);
        return;
    }

    if (doc.editable) {
        const cell = event.target.closest('[data-cell]')?.dataset.cell.split(' ').map(Number);

        write(at, null, cell);
    }
}

async function openFile(name, title) {
    const [bytes, called] = [await bytesOf(name), fileName(name, title)];
    const id = doc?.id;

    if (!bytes)
        say('This file is not here yet');
    else if (canRead(called))
        await read({name: called, bytes, keep: doc?.editable ? made => replaceFile(id, name, called, made) : null,
            inNote: true});
    else
        await openOther(called, bytes);
}

// What the user calls a file, with the ending that says what it is.
function fileName(path, title) {
    const ending = `.${path.split('.').at(-1)}`;
    const name = (title || path.split('/').at(-1)).trim();

    return name.toLowerCase().endsWith(ending.toLowerCase()) ? name : name + ending;
}

async function saveFile(name, title) {
    const bytes = await bytesOf(name);

    if (bytes)
        sendOrSave(fileName(name, title), typeOf(name), bytes);
    else
        say('This file is not here yet');
}

// A changed file in the place of the old one. Undo and earlier versions still have that.
async function replaceFile(id, old, called, bytes) {
    const path = await keepFile(new File([bytes], called, {type: typeOf(old)}));

    if (!path || doc?.id !== id)
        return false;

    step();

    for (const block of doc.blocks) {
        if (block.kind.file?.path === old)
            block.kind.file.path = path;

        block.text = block.text.replaceAll(`](${old})`, `](${path})`);
    }

    save();
    draw();
    return true;
}

// ---- Keeping -----------------------------------------------------------------------------------

function step() {
    const now = JSON.stringify(doc.blocks);

    if (doc.past.at(-1) !== now)
        doc.past.push(now);

    if (doc.past.length > STEPS)
        doc.past.shift();

    doc.ahead = [];
}

function go(from, to) {
    const then = doc[from].pop();

    if (!then)
        return;

    doc[to].push(JSON.stringify(doc.blocks));
    doc.blocks = JSON.parse(then);
    doc.at = doc.at !== null && doc.at < doc.blocks.length ? doc.at : null;
    save();
    draw();
}

let pause = 0;

const saveSoon = () => {
    clearTimeout(pause);
    pause = setTimeout(save, 900);
};

export function save() {
    clearTimeout(pause);

    if (!doc?.editable)
        return;

    const text = text_from(JSON.stringify(doc.blocks));

    if (text === doc.before)
        return;

    // Only read, and written a little differently: that is no change.
    if (!doc.past.length && text === text_from(blocks_of(doc.before)))
        return;

    const note = noteOf(doc.id);

    if (note && app.notes.write(doc.id, note.title, doc.before, text, now())) {
        doc.before = text;
    } else {
        // A computer changed it while it was open here. Both stay.
        doc.id = app.notes.add(`${note?.heading ?? 'Note'} (from this ${native.DEVICE})`, text, note?.folder ?? '', now());
        doc.before = text;
        app.replace({view: 'note', id: doc.id});
        say('Changed on a computer meanwhile: yours is kept as a second note');
    }

    changed();
}

// What a computer wrote meanwhile, when nothing is written here now.
export function renew() {
    const note = doc && noteOf(doc.id);

    if (note && note.text !== doc.before && !isWriting())
        return true;

    return false;
}

// ---- Writing in a block ------------------------------------------------------------------------

function write(at, caret = null, cell = null) {
    if (at >= doc.blocks.length) {
        insert(doc.blocks.length, plain());
        return;
    }

    doc.at = at;
    doc.cell = cell;
    draw();

    const area = cell ? doc.into.querySelector(`[data-at="${cell.join(' ')}"]`)
        : doc.into.querySelector('.writing textarea');

    if (area) {
        const place = caret ?? area.value.length;

        area.focus();
        area.setSelectionRange(place, place);
        area.scrollIntoView({block: 'nearest'});
    }
}

function insert(at, ...blocks) {
    step();
    doc.blocks.splice(at, 0, ...blocks);
    saveSoon();
    write(at + blocks.length - 1);
}

export function done() {
    if (!doc)
        return;

    // Empty lines are not kept.
    doc.blocks = doc.blocks.filter(block => kindOf(block) !== 'text' || block.text.trim());
    doc.at = null;
    save();
    draw();
}

const area = (value, act) => {
    const made = field({tag: 'textarea', value, rows: 1}, '');

    made.addEventListener('input', act);
    return made;
};

function writer(at, sums) {
    const block = doc.blocks[at];
    const kind = kindOf(block);

    if (kind === 'table')
        return [tableWriter(at)];

    if (!hasText(block))
        return [make('hr')];

    const box = make('div', `writing${kind === 'text' ? '' : ` ${kind}`}${kind === 'heading' ? block.kind.heading : ''}`);
    const words = area(block.text, event => typing(event, at));
    const mark = {bullet: '\u2022', number: '1.', quote: '\u275d'}[kind];

    words.placeholder = {code: 'Code', math: 'LaTeX, such as \\frac{a}{b}'}[kind]
        ?? (at === 0 && doc.blocks.length === 1 ? 'Write, or type / for more' : '');
    words.setAttribute('aria-label', 'Text');
    words.addEventListener('keydown', event => keyed(event, at));
    words.addEventListener('beforeinput', event => {
        doc.soft = event.inputType === 'insertLineBreak' && doc.shift;

        if (event.inputType === 'deleteContentBackward')
            before(event, words, at);
    });
    words.addEventListener('paste', event => pasted(event, at));
    words.addEventListener('blur', saveSoon);

    if (kind === 'todo') {
        const tick = field({type: 'checkbox', checked: block.kind.todo}, '');

        tick.addEventListener('change', () => {
            block.kind = {todo: tick.checked};
            saveSoon();
        });
        box.append(tick);
    } else if (mark) {
        box.append(make('span', 'dot', mark));
    }

    box.append(words);
    box.classList.add(sideOf(block));
    box.style.marginLeft = `${Math.min(block.indent, 8) * 22}px`;

    const below = make('div', 'preview');

    preview(below, block);
    doc.below = below;
    offer(sums);
    return [box, below];
}

// An equation or a graph is shown while it is written.
function preview(into, block) {
    if (kindOf(block) === 'math' || block.kind.code === 'graph')
        into.innerHTML = worked()[doc.at]?.html ?? '';
}

let looking = 0;

function typing(event, at) {
    const words = event.target;
    const block = doc.blocks[at];
    const caret = words.selectionStart;
    let {value} = words;

    if (block.text === value)
        return;

    if (!doc.typed || doc.typed !== at || now() - (doc.stepped ?? 0) > 3) {
        step();
        doc.typed = at;
        doc.stepped = now();
    }

    // Enter: the rest is the next block. An empty one of a list ends that.
    if (['insertLineBreak', 'insertParagraph'].includes(event.inputType) && !keepsLines(block) && !doc.soft) {
        const [first, rest] = [value.slice(0, caret - 1), value.slice(caret)];

        if (isList(block) && !first && !rest) {
            if (block.indent)
                block.indent -= 1;
            else
                block.kind = 'text';

            block.text = '';
            saveSoon();
            write(at, 0);
            return;
        }

        const kind = kindOf(block);
        const next = plain(kind === 'todo' ? {todo: false} : isList(block) ? block.kind : 'text', rest, block.indent);

        if (canAlign(next))
            next.shape = {align: canAlign(block) ? block.shape?.align ?? 'auto' : 'auto'};

        block.text = first;
        doc.blocks.splice(at + 1, 0, next);
        saveSoon();
        write(at + 1, 0);
        return;
    }

    // `# ` and the like make another kind of block.
    if (kindOf(block) === 'text' && event.inputType === 'insertText' && /\s$/.test(value.slice(0, caret))) {
        const made = typed(value.slice(0, caret));

        if (made) {
            Object.assign(block, JSON.parse(made), {text: value.slice(caret)});

            if (!canAlign(block))
                block.shape = {};

            saveSoon();
            write(at, 0);
            return;
        }
    }

    if (value === '/' && kindOf(block) === 'text') {
        value = '';
        words.value = '';
        block.text = '';
        add(at, true);
        return;
    }

    block.text = value;
    saveSoon();
    clearTimeout(looking);
    looking = setTimeout(() => {
        if (doc?.at !== at)
            return;

        offer(worked()[at]?.sums ?? []);
        preview(doc.below, block);
    }, 200);
}

function keyed(event, at) {
    const words = event.target;

    doc.shift = event.shiftKey;

    if (event.key === 'Backspace')
        before(event, words, at);

    if (event.key === 'Tab') {
        event.preventDefault();

        if (doc.offer)
            doc.offer();
        else
            indent(event.shiftKey ? -1 : 1);
    }

    if (event.key === 'Escape')
        done();

    if ((event.ctrlKey || event.metaKey) && !event.altKey) {
        const side = event.shiftKey && {l: 'left', e: 'center', r: 'right'}[event.key.toLowerCase()];
        const marks = {b: '**', i: '*', e: '`'}[event.key];

        if (side && canAlign(doc.blocks[at])) {
            event.preventDefault();
            align(side);
        } else if (marks) {
            event.preventDefault();
            wrap(marks);
        } else if (event.key === 'z' && !event.shiftKey) {
            event.preventDefault();
            go('past', 'ahead');
        } else if (event.key === 'y' || event.key === 'z' || event.key === 'Z') {
            event.preventDefault();
            go('ahead', 'past');
        }
    }
}

// Backspace at the start: first plain text, then one with the block before.
function before(event, words, at) {
    if (event.defaultPrevented || words.selectionStart || words.selectionEnd)
        return;

    const block = doc.blocks[at];
    const last = doc.blocks[at - 1];

    if (block.indent) {
        event.preventDefault();
        indent(-1, 0);
    } else if (kindOf(block) !== 'text') {
        event.preventDefault();
        step();
        block.kind = 'text';
        saveSoon();
        write(at, 0);
    } else if (last) {
        event.preventDefault();
        step();

        if (!hasText(last)) {
            // A picture is not deleted by a key: only an empty line after it.
            if (block.text)
                return;

            doc.blocks.splice(at, 1);
            doc.at = null;
            saveSoon();
            draw();
            return;
        }

        const caret = last.text.length;

        last.text += block.text;
        doc.blocks.splice(at, 1);
        saveSoon();
        write(at - 1, caret);
    }
}

function pasted(event, at) {
    const files = [...event.clipboardData?.files ?? []].filter(file => file.type.startsWith('image/'));

    if (files.length) {
        event.preventDefault();
        addPictures(files, at + 1);
        return;
    }

    const text = event.clipboardData?.getData('text/plain') ?? '';
    const block = doc.blocks[at];

    if (keepsLines(block) || !text.trim().includes('\n'))
        return;

    event.preventDefault();
    step();

    const words = event.target;
    const [from, to] = [words.selectionStart, words.selectionEnd];
    const rest = block.text.slice(to);
    const made = JSON.parse(blocks_of(text));

    block.text = block.text.slice(0, from);

    if (rest)
        made.push(plain(isList(block) ? block.kind : 'text', rest, block.indent));

    doc.blocks.splice(block.text ? at + 1 : at, block.text ? 0 : 1, ...made);
    saveSoon();
    write(at + made.length - (block.text ? 0 : 1));
}

// ---- What the bar does -------------------------------------------------------------------------

const words = () => doc.into.querySelector('.writing textarea, .cells textarea:focus') ?? doc.last;

// Put a change into the field as if it was typed.
function put(area, text, from, to, start = from + text.length, end = start) {
    area.setRangeText(text, from, to, 'end');
    area.setSelectionRange(start, end);
    area.focus();
    area.dispatchEvent(new InputEvent('input', {inputType: 'insertReplacementText'}));
}

function wrap(open, close = open) {
    const area = words();

    if (!area)
        return;

    const [from, to] = [area.selectionStart, area.selectionEnd];
    const picked = area.value.slice(from, to);
    const has = area.value.slice(from - open.length, from) === open && area.value.slice(to, to + close.length) === close;

    if (has)
        put(area, picked, from - open.length, to + close.length, from - open.length, to - open.length);
    else
        put(area, open + picked + close, from, to, from + open.length, to + open.length);
}

function indent(by, caret = null) {
    const block = doc.blocks[doc.at];

    step();
    block.indent = Math.max(0, Math.min(8, block.indent + by));
    saveSoon();
    write(doc.at, caret ?? words()?.selectionStart);
}

function align(to, caret = words()?.selectionStart) {
    const block = doc.blocks[doc.at];

    step();
    // At the left is as usual.
    block.shape = {...block.shape, align: to === 'left' ? 'auto' : to};
    saveSoon();
    write(doc.at, caret);
}

function move(up) {
    const to = doc.at + (up ? -1 : 1);

    if (to < 0 || to >= doc.blocks.length)
        return;

    step();
    [doc.blocks[doc.at], doc.blocks[to]] = [doc.blocks[to], doc.blocks[doc.at]];
    saveSoon();
    write(to);
}

function remove(at) {
    step();
    doc.blocks.splice(at, 1);
    doc.at = null;
    save();
    draw();
    say('Deleted', 'Undo', () => doc && go('past', 'ahead'));
}

function turn(kind) {
    const block = doc.blocks[doc.at];

    step();
    block.kind = structuredClone(kind);

    if (!canAlign(block))
        block.shape = {};

    saveSoon();
    write(doc.at);
}

// What to put after the block `at`, or in place of it when it is empty.
function add(at = doc.at ?? doc.blocks.length - 1, instead = false) {
    const block = doc.blocks[at];
    const swap = instead || (block && kindOf(block) === 'text' && !block.text);
    const place = made => {
        if (swap && doc.blocks[at]) {
            step();
            doc.blocks.splice(at, 1, made);
            saveSoon();
            write(at);
        } else {
            insert(at + 1, made);
        }
    };
    const empty = (columns, rows) => ({...plain('table'),
        rows: Array.from({length: rows}, () => Array(columns).fill(''))});

    titled('Add', ...KINDS.map(([kind, text, name]) => [name, text, () => place(plain(structuredClone(kind)))]),
        ['graph', 'Graph', () => place(plain({code: 'graph'}, 'y = x^2'))],
        ['table', 'Table', () => place(empty(3, 3))],
        ['picture', 'Picture or photo', async () => addPictures(await pickFiles('image/*', true), at + 1)],
        ['file', 'File', async () => addFiles(await pickFiles(), at + 1)],
        ['rule', 'Divider', () => {
            place(plain('rule'));
            insert(doc.at + 1, plain());
        }],
        ['calendar', 'Today\u2019s date', () => place(plain('text',
            new Date().toLocaleDateString([], {dateStyle: 'long'})))]);
}

async function addPictures(files, at) {
    for (const file of files) {
        const name = await keepFile(file);

        if (name && doc) {
            step();
            doc.blocks.splice(at, 0, plain({file: {picture: true, path: name}}));
            at += 1;
        }
    }

    if (doc) {
        doc.at = null;
        save();
        draw();
    }
}

async function addFiles(files, at) {
    for (const file of files) {
        const name = await keepFile(file);

        if (name && doc) {
            step();
            doc.blocks.splice(at, 0, plain({file: {picture: file.type.startsWith('image/'), path: name}}, file.name));
        }
    }

    if (doc) {
        doc.at = null;
        save();
        draw();
    }
}

// Offer the answer of a sum.
function offer(sums) {
    const [first] = sums;

    doc.offer = first ? () => {
        const area = words();
        const gap = first[0] === first[1] && !/\s$/.test(area.value.slice(0, first[0])) ? ' ' : '';

        put(area, gap + first[2], first[0], first[1]);
    } : null;

    const box = doc.bar?.querySelector('.offer');

    box?.replaceChildren(...first ? [chip(`= ${first[2]}`, doc.offer, true)] : []);
}

function drawBar() {
    doc.bar?.remove();
    doc.bar = null;

    if (doc.at === null)
        return;

    const block = doc.blocks[doc.at];
    const kind = kindOf(block);
    const at = doc.at;
    const tools = [
        round('plus', 'Add', () => add()),
        ...kind === 'table' ? tableTools(at) : [
            round('text', 'Turn into', () => titled('Turn into', ...KINDS.map(([to, text, name]) =>
                [name, text, () => turn(to), JSON.stringify(to) === JSON.stringify(block.kind) ? 'on' : '']))),
            canAlign(block) ? round(SIDES.find(([side]) => side === sideOf(block))[2], 'Align', () => {
                // The menu takes the keyboard, and the place in the words is lost.
                const caret = words()?.selectionStart;

                titled('Align', ...SIDES.map(([side, text, name]) =>
                    [name, text, () => align(side, caret), side === sideOf(block) ? 'on' : '']));
            }) : null,
            round('task', 'To-do', () => turn(kind === 'todo' ? 'text' : {todo: false}), kind === 'todo'),
            round('list', 'List', () => turn(kind === 'bullet' ? 'text' : 'bullet'), kind === 'bullet'),
        ],
        ...keepsLines(block) ? [] : [
            round('bold', 'Bold', () => wrap('**')), round('italic', 'Italic', () => wrap('*')),
            round('strike', 'Strike through', () => wrap('~~')), round('mark', 'Highlight', () => wrap('==')),
            round('code', 'Code', () => wrap('`')), round('sum', 'Formula', () => wrap('$')),
            round('link', 'Link to a note or page', link)],
        kind === 'code' ? round('code', 'Language', async () => {
            const name = await askFor('Language', block.kind.code, {placeholder: 'rust, python, graph \u2026'});

            if (name !== null)
                turn({code: name.trim().replace(/[\s`]/g, '')});
        }) : null,
        round('comment', 'Comment', () => remark(at)),
        round('outdent', 'Less indent', () => indent(-1)), round('in', 'More indent', () => indent(1)),
        round('up', 'Move up', () => move(true)), round('down', 'Move down', () => move(false)),
        round('undo', 'Undo', () => go('past', 'ahead')), round('redo', 'Redo', () => go('ahead', 'past')),
        round('trash', 'Delete', () => remove(at)),
    ];
    const bar = make('div', 'bar', make('div', 'offer'), make('div', 'tools', tools),
        round('done', 'Done', done, true));

    // The field keeps the caret, and the keyboard stays.
    bar.addEventListener('mousedown', event => event.preventDefault());
    doc.bar = bar;
    document.body.append(bar);

    const area = doc.into.querySelector('.writing textarea');

    if (area)
        offer(worked()[at]?.sums ?? []);
}

async function link() {
    const area = words();

    if (!area)
        return;

    const [from, to] = [area.selectionStart, area.selectionEnd];
    const picked = area.value.slice(from, to);
    const search = field({placeholder: 'Title of a note, or a web address', value: picked});
    const rows = make('div', 'scroll');
    const use = text => {
        box.close();
        put(area, text, from, to);
    };
    const look = () => {
        const words = search.value.trim();
        const web = /^(https?:\/\/|mailto:|tel:)\S+$/i.test(words);
        const found = JSON.parse(app.notes.list(JSON.stringify({place: 'notes', deep: true, query: words})));

        rows.replaceChildren(...[
            web ? button('pick', [icon('link'), words], () => use(picked && picked !== words
                ? `[${picked}](${words})` : words)) : null,
            ...found.filter(note => note.id !== doc.id && !/[[\]|#]/.test(note.title)).slice(0, 30).map(note =>
                button('pick', [icon('notes'), note.title], () => use(picked && picked !== note.title
                    ? `[[${note.title}|${picked}]]` : `[[${note.title}]]`)))].filter(Boolean));
    };
    const box = sheet('Link', [search, rows]);

    search.addEventListener('input', look);
    search.focus();
    look();
}

// ---- Tables ------------------------------------------------------------------------------------

function tableWriter(at) {
    const block = doc.blocks[at];
    const table = make('table', 'cells');

    block.rows.forEach((row, y) => table.append(make('tr', '', row.map((cell, x) => {
        const words = area(cell.replaceAll('<br>', '\n'), () => {
            if (doc.typed !== `${y} ${x}`)
                step();

            doc.typed = `${y} ${x}`;
            block.rows[y][x] = words.value.replaceAll('\n', '<br>');
            saveSoon();
        });

        words.dataset.at = `${y} ${x}`;
        words.setAttribute('aria-label', `Row ${y + 1}, column ${x + 1}`);
        words.addEventListener('focus', () => {
            doc.cell = [y, x];
            doc.last = words;
        });
        return make(y === 0 && !block.shape.no_header ? 'th' : 'td', '', words);
    }))));
    return make('div', 'table', table);
}

function tableTools(at) {
    const change = (op, cell = doc.cell) => {
        step();
        doc.blocks[at] = JSON.parse(reshape(JSON.stringify(doc.blocks[at]), JSON.stringify(op)));
        saveSoon();

        const {rows} = doc.blocks[at];

        write(at, null, [Math.min(cell[0], rows.length - 1), Math.min(cell[1], rows[0].length - 1)]);
    };
    const here = () => {
        doc.cell ??= [0, 0];
        return doc.cell;
    };

    return [
        round('table', 'Rows and columns', () => {
            const [y, x] = here();

            titled('Table',
                ['down', 'Add a row below', () => change({do: 'addRow', at: y + 1}, [y + 1, x])],
                ['next', 'Add a column after', () => change({do: 'addColumn', at: x + 1}, [y, x + 1])],
                ['up', 'Move the row up', () => change({do: 'moveRow', at: y, up: true}, [Math.max(0, y - 1), x])],
                ['down', 'Move the row down', () => change({do: 'moveRow', at: y, up: false}, [y + 1, x])],
                ['back', 'Move the column left', () => change({do: 'moveColumn', at: x, up: true}, [y, Math.max(0, x - 1)])],
                ['next', 'Move the column right', () => change({do: 'moveColumn', at: x, up: false}, [y, x + 1])],
                ['text', 'Where the words stand', () => choose('Column', [['left', 'Left'], ['center', 'Middle'],
                    ['right', 'Right']], doc.blocks[at].shape.aligns?.[x], align => change({do: 'align', at: x, align}))],
                ['heading', 'First row is a header', () => change({do: 'header', on: doc.blocks[at].shape.no_header}),
                    doc.blocks[at].shape.no_header ? '' : 'on'],
                ['trash', 'Delete the row', () => change({do: 'removeRow', at: y}), 'loss'],
                ['trash', 'Delete the column', () => change({do: 'removeColumn', at: x}), 'loss']);
        }),
        round('sum', 'Work out', () => titled('Of the cells above', ...['sum', 'average', 'min', 'max', 'count']
            .map(name => ['sum', name, () => {
                const [y, x] = here();

                step();
                doc.blocks[at].rows[y][x] = `=${name}`;
                saveSoon();
                write(at, null, [y, x]);
            }]))),
    ];
}

// ---- Pictures ----------------------------------------------------------------------------------

// A picture over the whole page, with those of the note beside it.
async function picture(at) {
    const block = doc.blocks[at];
    const {path, picture: seen} = block.kind.file;
    const all = doc.blocks.map((other, index) => other.kind.file?.picture ? index : -1).filter(index => index >= 0);
    const place = all.indexOf(at);

    if (!seen && !doc.editable) {
        openFile(path, block.text);
        return;
    }

    const edit = async change => {
        box.close();
        step();
        change(doc.blocks[at]);
        save();
        draw();
    };
    const image = make('img');
    const found = seen && await address(path);
    const box = sheet('', [seen ? make('div', 'view', image) : null, make('div', 'acts wrap',
        all[place - 1] !== undefined && seen ? round('back', 'Before', () => {
            box.close();
            picture(all[place - 1]);
        }) : null,
        round('save', 'Share or save', () => saveFile(path, block.text || path.split('/').at(-1))),
        doc.editable && seen ? round('cards', 'Size', () => choose('How wide', [[0, 'Its own size'], [25, '25%'],
            [50, '50%'], [75, '75%'], [100, '100%']], block.shape.share ?? 0, share => edit(block => {
            block.shape = {...block.shape, share};
        }))) : null,
        doc.editable && seen ? round('list', 'Place', () => choose('Where', [['left', 'Left'], ['center', 'Middle'],
            ['right', 'Right']], block.shape.align, align => edit(block => {
            block.shape = {...block.shape, align};
        }))) : null,
        seen ? null : button('on', 'Open', () => {
            box.close();
            openFile(path, block.text);
        }),
        doc.editable ? round('pen', seen ? 'Caption' : 'Name', async () => {
            const text = await askFor(seen ? 'Caption' : 'Name', block.text);

            if (text !== null)
                edit(block => {
                    block.text = text.trim();
                });
        }) : null,
        doc.editable ? round('trash', 'Delete', () => {
            box.close();
            remove(at);
        }) : null,
        all[place + 1] !== undefined && seen ? round('next', 'Next', () => {
            box.close();
            picture(all[place + 1]);
        }) : null,
        round('done', 'Close', () => box.close()))]);

    box.classList.add('large');

    if (found)
        image.src = found;
    else if (seen)
        image.replaceWith(make('p', 'quiet', 'Picture not here yet'));

    image.addEventListener('click', () => image.classList.toggle('near'));
}

// ---- Graphs ------------------------------------------------------------------------------------

// Drag to move, two fingers to zoom.
function largeGraph(at) {
    const block = doc.blocks[at];
    const sheetOf = JSON.stringify(doc.blocks);
    const room = make('div', 'plot');
    const fingers = new Map();
    let view = [];
    const draw = () => {
        const made = JSON.parse(graph(sheetOf, block.text, new Float64Array(view), dark.matches));

        view = made.view;
        room.replaceChildren(drawn(made.svg));
    };
    const zoom = by => {
        const [x, y] = [(view[0] + view[1]) / 2, (view[2] + view[3]) / 2];
        const [wide, high] = [(view[1] - view[0]) * by / 2, (view[3] - view[2]) * by / 2];

        view = [x - wide, x + wide, y - high, y + high];
        draw();
    };
    const apart = () => {
        const [a, b] = [...fingers.values()];

        return Math.hypot(a[0] - b[0], a[1] - b[1]);
    };

    room.addEventListener('pointerdown', event => {
        room.setPointerCapture(event.pointerId);
        fingers.set(event.pointerId, [event.clientX, event.clientY]);
    });
    room.addEventListener('pointermove', event => {
        const last = fingers.get(event.pointerId);

        if (!last)
            return;

        const far = fingers.size > 1 ? apart() : 0;

        fingers.set(event.pointerId, [event.clientX, event.clientY]);

        if (far) {
            zoom(far / Math.max(1, apart()));
            return;
        }

        const {width, height} = room.getBoundingClientRect();
        const dx = (event.clientX - last[0]) / width * (view[1] - view[0]);
        const dy = (event.clientY - last[1]) / height * (view[3] - view[2]);

        view = [view[0] - dx, view[1] - dx, view[2] + dy, view[3] + dy];
        draw();
    });

    for (const name of ['pointerup', 'pointercancel'])
        room.addEventListener(name, event => fingers.delete(event.pointerId));

    const box = sheet('', [room, make('div', 'acts wrap', round('plus', 'Closer', () => zoom(1 / 1.5)),
        round('minus', 'Further away', () => zoom(1.5)), round('home', 'As at first', () => {
            view = [];
            draw();
        }), doc.editable ? round('pen', 'Edit', () => {
            box.close();
            write(at);
        }) : null, round('done', 'Close', () => box.close()))]);

    box.classList.add('large');
    draw();
}

// ---- Comments ----------------------------------------------------------------------------------

const count = (text, words) => text.split(words).length - 1;
const texts = () => doc.blocks.map(block => kindOf(block) === 'table' ? block.rows.flat().join('\n') : block.text);

// Underline the words that comments are about.
function markRemarks(box, at) {
    const all = texts();

    for (const remark of doc.remarks) {
        const before = all.slice(0, at).reduce((sum, text) => sum + count(text, remark.about), 0);
        let nth = (remark.nth ?? 0) - before;

        if (nth < 0 || nth >= count(all[at], remark.about))
            continue;

        const walk = document.createTreeWalker(box, NodeFilter.SHOW_TEXT);

        for (let node = walk.nextNode(); node; node = walk.nextNode()) {
            const found = node.data.indexOf(remark.about);

            if (found < 0)
                continue;

            if (nth > 0) {
                nth -= 1;
                continue;
            }

            const range = document.createRange();
            const mark = make('span', 'remarked');

            range.setStart(node, found);
            range.setEnd(node, found + remark.about.length);
            range.surroundContents(mark);
            mark.addEventListener('click', event => {
                event.stopPropagation();
                document.querySelector(`[data-remark="${remark.at}"]`)?.scrollIntoView({block: 'center',
                    behavior: 'smooth'});
            });
            break;
        }
    }
}

async function remark(at) {
    const area = words();
    const about = area ? area.value.slice(area.selectionStart, area.selectionEnd).trim() : '';

    if (about.includes('\n')) {
        say('Pick words in one line');
        return;
    }

    const start = area ? area.value.indexOf(about, area.selectionStart) : 0;
    const nth = about ? texts().slice(0, at).reduce((sum, text) => sum + count(text, about), 0)
        + count(area.value.slice(0, start), about) : 0;
    const text = await askFor(about ? `Comment on \u201c${about}\u201d` : 'Comment on the note', '',
        {long: true, verb: 'Comment'});

    if (!text?.trim())
        return;

    save();

    const note = noteOf(doc.id);

    act({do: 'comments', id: doc.id, comments: [...note.remarks, {text: text.trim(), about, nth, at: now(),
        by: app.name}]});
    done();
    app.refresh();
}

const LIKES = ['\ud83d\udc4d', '\u2764\ufe0f', '\ud83d\ude04', '\ud83c\udf89', '\ud83d\udc40', '\u2705'];

// The comments of a note, under it.
export function remarks(note, all, editable, again) {
    const save = (change) => {
        const list = noteOf(note.id).remarks;

        change(list);
        act({do: 'comments', id: note.id, comments: list});
        again();
    };
    const seen = note.remarks.map((remark, at) => [remark, at]).filter(([remark]) => all || !remark.done);
    const face = remark => make('div', 'dim', [remark.by, when(remark.at, true)].filter(Boolean).join(' \u00b7 '));

    return seen.map(([remark, at]) => {
        const more = round('more', 'More', () => menu(
            ['comment', 'Reply', async () => {
                const text = await askFor('Reply', '', {long: true, verb: 'Reply'});

                if (text?.trim())
                    save(list => {
                        (list[at].replies ??= []).push({text: text.trim(), at: now(), by: app.name});
                    });
            }],
            ['done', remark.done ? 'Open again' : 'Resolve', () => save(list => {
                list[at].done = !remark.done;
            })],
            ['pen', 'Edit', async () => {
                const text = await askFor('Comment', remark.text, {long: true});

                if (text?.trim())
                    save(list => {
                        list[at].text = text.trim();
                    });
            }],
            ['trash', 'Delete', async () => {
                if (await ask('Delete this comment?', 'Its replies go too.', 'Delete', true))
                    save(list => list.splice(at, 1));
            }, 'loss']));
        const likes = make('div', 'chips wrap', LIKES.filter(like => editable || remark.likes?.includes(like))
            .map(like => chip(like, () => editable && save(list => {
                const mine = list[at].likes ??= [];

                list[at].likes = mine.includes(like) ? mine.filter(other => other !== like) : [...mine, like];
            }), remark.likes?.includes(like))));
        const box = make('div', `remark${remark.done ? ' over' : ''}`, make('div', 'line', make('div', 'grow',
            face(remark)), editable ? more : null), remark.about ? make('i', '', `\u201c${remark.about}\u201d`) : null,
        make('div', 'words', remark.text), (remark.replies ?? []).map(reply => make('div', 'reply', face(reply),
            make('div', 'words', reply.text))), likes);

        box.dataset.remark = remark.at;
        return box;
    });
}

// ---- Find and replace --------------------------------------------------------------------------

export function find(note, editable, again) {
    const [what, by] = [field({placeholder: 'Find'}), field({placeholder: 'Replace with'})];
    const says = make('p', 'dim', '');
    const escape = text => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    const look = () => {
        const now = noteOf(note.id).text;
        const found = what.value ? [...now.matchAll(new RegExp(escape(what.value), 'giu'))].length : 0;

        says.textContent = what.value ? `${found} found` : '';
        return found;
    };
    const box = sheet('Find', [what, editable ? by : null, says, make('div', 'acts',
        button('', 'Show', () => {
            box.close();
            jump(what.value);
        }),
        editable ? button('on', 'Replace All', async () => {
            const found = look();

            if (!found || !await ask(`Replace ${found}?`, 'The version before stays under Earlier versions.', 'Replace'))
                return;

            const old = noteOf(note.id);
            const text = old.text.replace(new RegExp(escape(what.value), 'giu'), () => by.value);

            box.close();
            app.notes.write(note.id, old.title, old.text, text, now());
            changed();
            again();
        }) : null)]);

    what.addEventListener('input', look);
    what.focus();
}

// To the first place with these words.
export function jump(words) {
    const wanted = words.toLowerCase();
    const found = wanted && [...document.querySelectorAll('.text .block, .raw')]
        .find(block => block.textContent.toLowerCase().includes(wanted));

    if (!found) {
        say('Not found');
        return;
    }

    found.scrollIntoView({block: 'center', behavior: 'smooth'});
    found.classList.add('found');
    setTimeout(() => found.classList.remove('found'), 2500);
}

export function outline() {
    const heads = (doc?.blocks ?? []).map((block, at) => [block, at]).filter(([block]) => kindOf(block) === 'heading');

    if (!heads.length) {
        say('There are no headings');
        return;
    }

    titled('Headings', ...heads.map(([block, at]) => ['heading', '\u2003'.repeat(block.kind.heading - 1) + block.text,
        () => doc.into.children[at]?.scrollIntoView({block: 'start', behavior: 'smooth'})]));
}

// ---- Earlier versions --------------------------------------------------------------------------

export function versions(note, editable, again) {
    if (!note.versions.length) {
        say('None yet. They are kept when you edit after a break');
        return;
    }

    const old = app.notes.plainText(note.id);

    titled('Earlier versions', ...note.versions.map(([at, text], index) => ['clock', when(at, true), () => {
        const lines = JSON.parse(changes(text, old)).map(([sign, line]) => make('div',
            {'+': 'added', '-': 'removed'}[sign] ?? '', line || '\u00a0'));
        const box = sheet(when(at, true), [make('p', '', 'Red was there then; green is new since.'),
            make('div', 'scroll diff', lines), make('div', 'acts', button('', 'Close', () => box.close()),
                editable ? button('on', 'Restore', () => {
                    box.close();

                    if (act({do: 'restore', id: note.id, at: index}) !== null)
                        say('Restored. What it said before is kept as a version');

                    again();
                }) : null)]);
    }]));
}
