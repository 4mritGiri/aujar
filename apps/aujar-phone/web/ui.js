// Making things on the page: buttons, sheets, questions.

const ICONS = {
    back: 'M15 5l-7 7 7 7',
    next: 'M9 5l7 7-7 7',
    plus: 'M12 5v14M5 12h14',
    minus: 'M5 12h14',
    pin: 'M9 4h6l-1 6 3 3H7l3-3zM12 13v7',
    pen: 'M4 20l1-4L16 5l3 3L8 19z',
    more: 'M5 12h.01M12 12h.01M19 12h.01',
    sync: 'M4 11a8 8 0 0 1 14-4l2 2M20 5v4h-4M20 13a8 8 0 0 1-14 4l-2-2M4 19v-4h4',
    wifi: 'M4 10a12 12 0 0 1 16 0M7 13.5a7.5 7.5 0 0 1 10 0M10 17a3 3 0 0 1 4 0M12 19.5h.01',
    lock: 'M6 11h12v9H6zM8 11V8a4 4 0 0 1 8 0v3',
    unlock: 'M6 11h12v9H6zM8 11V8a4 4 0 0 1 7.5-2',
    trash: 'M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13',
    archive: 'M4 5h16v4H4zM6 9v10h12V9M10 13h4',
    task: 'M4 6h5v5H4zM5 16l2 2 4-4M13 8h7M14 17h6',
    list: 'M9 6h11M9 12h11M9 18h11M5 6h.01M5 12h.01M5 18h.01',
    numbers: 'M10 6h10M10 12h10M10 18h10M4 5l1.5-1v5M4 14h2.5L4 18h3',
    bold: 'M7 5h6a3.5 3.5 0 0 1 0 7H7zM7 12h7a3.5 3.5 0 0 1 0 7H7z',
    italic: 'M10 5h7M7 19h7M14 5l-4 14',
    strike: 'M5 12h14M16 8c0-2-2-3-4-3s-4 1-4 3c0 4 8 3 8 8 0 2-2 3-4 3s-4-1-4-3',
    mark: 'M4 20h7M8 16l8-11 4 3-8 11H8z',
    code: 'M8 7l-5 5 5 5M16 7l5 5-5 5',
    link: 'M10 14a4 4 0 0 0 6 0l3-3a4 4 0 0 0-6-6l-1 1M14 10a4 4 0 0 0-6 0l-3 3a4 4 0 0 0 6 6l1-1',
    heading: 'M6 5v14M18 5v14M6 12h12',
    text: 'M5 6h14M12 6v13',
    quote: 'M5 5v14M10 8h9M10 12h9M10 16h6',
    callout: 'M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16M12 11v5M12 8h.01',
    sum: 'M17 5H7l6 7-6 7h10',
    graph: 'M4 4v16h16M6 16c4 0 5-9 8-9s3 5 5 5',
    table: 'M4 5h16v14H4zM4 10h16M10 5v14',
    rule: 'M4 12h16',
    picture: 'M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4M15 9h.01',
    file: 'M6 3h8l4 4v14H6zM14 3v4h4',
    out: 'M14 5h5v14h-5M10 8l-4 4 4 4M6 12h9',
    share: 'M12 15V4M8 8l4-4 4 4M5 13v7h14v-7',
    save: 'M12 4v11M8 11l4 4 4-4M5 19h14',
    open: 'M12 15V5M8 9l4-4 4 4M5 19h14',
    notes: 'M6 4h12v16H6zM9 9h6M9 13h6',
    home: 'M4 11l8-7 8 7v9h-5v-6H9v6H4z',
    folder: 'M3 6h6l2 2h10v11H3z',
    bell: 'M6 17V11a6 6 0 0 1 12 0v6l1 1H5zM10 21h4',
    label: 'M4 4h8l8 8-8 8-8-8zM8 8h.01',
    color: 'M12 3a9 9 0 1 0 0 18c2 0 2-2 1-3s0-3 2-3h3c2 0 3-1 3-3 0-5-4-9-9-9M8 9h.01M13 7h.01M17 10h.01',
    crop: 'M7 3v14h14M3 7h14v14',
    turn: 'M5 12a7 7 0 1 0 2.5-5.4M5 4v4h4',
    looks: 'M9 4a5.5 5.5 0 1 0 0 11 5.5 5.5 0 0 0 0-11M15 9a5.5 5.5 0 1 1-6 5',
    close: 'M6 6l12 12M18 6L6 18',
    light: 'M13 3L6 13h5l-1 8 7-11h-5z',
    copy: 'M9 9h11v11H9zM5 15H4V4h11v1',
    clock: 'M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16M12 8v4l3 2',
    find: 'M11 5a6 6 0 1 0 0 12 6 6 0 0 0 0-12M15.5 15.5L20 20',
    info: 'M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16M12 11v5M12 8h.01',
    comment: 'M4 5h16v11H11l-4 4v-4H4z',
    left: 'M4 6h16M4 10h10M4 14h16M4 18h10',
    middle: 'M4 6h16M7 10h10M4 14h16M7 18h10',
    right: 'M4 6h16M10 10h10M4 14h16M10 18h10',
    in: 'M4 6h16M10 12h10M4 18h16M4 9l3 3-3 3',
    outdent: 'M4 6h16M10 12h10M4 18h16M7 9l-3 3 3 3',
    up: 'M12 19V5M6 11l6-6 6 6',
    down: 'M12 5v14M6 13l6 6 6-6',
    eraser: 'M9 19l-5-5L14 4l6 6-9 9zM9 9l6 6M8 19h12',
    grid: 'M5 5h5v5H5zM14 5h5v5h-5zM5 14h5v5H5zM14 14h5v5h-5z',
    undo: 'M8 5L4 9l4 4M4 9h10a5 5 0 0 1 0 10h-3',
    redo: 'M16 5l4 4-4 4M20 9H10a5 5 0 0 0 0 10h3',
    done: 'M5 12l5 5L19 7',
    settings: 'M4 7h9M17 7h3M4 17h3M11 17h9M15 5v4M9 15v4',
    filter: 'M4 5h16l-6 7v6l-4 2v-8z',
    sort: 'M7 5v14M4 16l3 3 3-3M13 7h7M13 12h5M13 17h3',
    board: 'M4 5h5v14H4zM11 5h5v9h-5zM18 5h3v6h-3z',
    cards: 'M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z',
    select: 'M5 3l14 8-6 2-3 6z',
    hand: 'M8 12V6a1.5 1.5 0 0 1 3 0v5V4.5a1.5 1.5 0 0 1 3 0V11V6a1.5 1.5 0 0 1 3 0v8c0 4-2 6-5 6s-5-2-7-6c-1-2 1-3 3-1',
    draw: 'M4 18c4-8 5 4 9-4s3-8 7-8',
    rect: 'M4 6h16v12H4z',
    ellipse: 'M12 6c5 0 8 3 8 6s-3 6-8 6-8-3-8-6 3-6 8-6',
    diamond: 'M12 4l8 8-8 8-8-8z',
    arrow: 'M5 19L19 5M10 5h9v9',
    line: 'M5 19L19 5',
    sticky: 'M5 5h14v9l-5 5H5zM14 19v-5h5',
    frame: 'M7 3v18M17 3v18M3 7h18M3 17h18',
    erase: 'M9 19l-5-5L14 4l6 6-9 9zM9 19h11',
    scan: 'M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4M7 9h10v6H7z',
    ring: 'M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16',
    translate: 'M4 6h10M9 4v2M12 6c-1 4-4 7-8 9M6 9c1 3 4 5 7 6M12 20l4-10 4 10M13.500 17h5',
    coins: 'M6 4h12v16l-2-1.500-2 1.500-2-1.500-2 1.500-2-1.500-2 1.500zM9 9h6M9 13h6',
    calendar: 'M4 6h16v14H4zM4 10h16M8 3v4M16 3v4',
    all: 'M5 4h14v4H5zM5 10h14v4H5zM5 16h14v4H5z',
};

const SVG = 'http://www.w3.org/2000/svg';

export function svg(tag, set = {}) {
    const made = document.createElementNS(SVG, tag);

    for (const [name, value] of Object.entries(set))
        made.setAttribute(name, value);

    return made;
}

// A picture that `notes.js` made, as an element. Everything of a note in it is escaped there.
export function drawn(text) {
    const root = new DOMParser().parseFromString(text, 'image/svg+xml').documentElement;

    return root.nodeName === 'svg' ? document.adoptNode(root) : svg('svg');
}

export function icon(name) {
    const made = svg('svg', {viewBox: '0 0 24 24', class: 'i', 'aria-hidden': 'true'});

    made.append(svg('path', {d: ICONS[name]}));
    return made;
}

// A folder with its tab, as large as what it is in: only its left end has a form of its own.
export function folderShape() {
    const made = svg('svg', {class: 'shape', 'aria-hidden': 'true'});

    made.append(svg('path', {d: 'M0 40V14A14 14 0 0 1 14 0H62C75 0 77 13 90 13V40Z'}), svg('rect', {y: 13, width: '100%', rx: 14}));
    return made;
}

export function make(tag, name = '', ...children) {
    const made = document.createElement(tag);

    if (name)
        made.className = name;

    made.append(...children.flat().filter(child => child !== null && child !== undefined && child !== false));
    return made;
}

export const field = (set, name = 'field') => Object.assign(make(set.tag ?? 'input', name),
    {...set, tag: undefined});

export function button(name, children, act) {
    const made = make('button', name, ...[children].flat());

    made.type = 'button';
    made.addEventListener('click', act);
    return made;
}

export function round(name, label, act, on = false) {
    const made = button(`round${on ? ' on' : ''}`, icon(name), act);

    made.setAttribute('aria-label', label);
    made.title = label;
    return made;
}

const says = document.getElementById('says');
let saying = 0;

// `stay`: until something else is said.
export function say(text, verb = '', act = null, stay = false) {
    clearTimeout(saying);
    // Nothing outside of a dialog that fills the page can be seen or tapped.
    ([...document.querySelectorAll('dialog.large[open]')].at(-1) ?? document.body).append(says);
    says.replaceChildren(make('span', '', text));

    if (act) {
        says.append(button('', verb, () => {
            says.replaceChildren();
            act();
        }));
    }

    if (!stay)
        saying = setTimeout(() => says.replaceChildren(), act ? 7000 : 4000);
}

let busy = false;

// Say what is being done for as long as it takes. `act` may say how far it is. Not twice at once.
export async function during(text, act) {
    if (busy)
        return;

    const tell = text => say(text, '', null, true);

    busy = true;
    tell(text);

    try {
        await act(tell);
    } finally {
        busy = false;

        // Nothing else was said in the end.
        if (says.textContent.endsWith('\u2026'))
            says.replaceChildren();
    }
}

// A sheet over the page. `close` is called once, however it goes away.
export function sheet(title, children, close = null) {
    const box = make('dialog', 'sheet', title ? make('h2', '', title) : null, children);

    box.addEventListener('click', event => event.target === box && !box.classList.contains('paper') && box.close());
    box.addEventListener('close', () => {
        if (box.contains(says))
            document.body.append(says);

        box.remove();
        close?.();
    });
    document.body.append(box);
    box.showModal();
    return box;
}

// Close what is on top; whether there was something.
export function closeTop() {
    const box = [...document.querySelectorAll('dialog[open]')].at(-1);

    if (box?.leave)
        box.leave();
    else
        box?.close();

    return Boolean(box);
}

// Where the mouse was pressed last, and when.
let mouse = null;

addEventListener('pointerdown', event => {
    mouse = {x: event.clientX, y: event.clientY, at: event.timeStamp, isMouse: event.pointerType === 'mouse'};
}, {capture: true});

// With a mouse and room, a menu opens there and not from below.
function atMouse(box) {
    if (!box.open || !document.body.dataset.wide)
        return;

    box.classList.add('at');

    if (!mouse?.isMouse || performance.now() - mouse.at > 60_000)
        return;

    const {width, height} = box.getBoundingClientRect();

    box.classList.add('there');
    box.style.left = `${Math.max(8, Math.min(mouse.x, innerWidth - width - 8))}px`;
    box.style.top = `${Math.max(8, Math.min(mouse.y, innerHeight - height - 8))}px`;
}

// A question over the page; `true` for yes.
export function ask(title, about, verb, loss = false) {
    return new Promise(done => {
        let yes = false;
        const box = sheet(title, [make('p', '', about), make('div', 'acts',
            button('', 'Cancel', () => box.close()),
            button(loss ? 'loss' : 'on', verb, () => {
                yes = true;
                box.close();
            }))], () => done(yes));
    });
}

// Something to type; `null` when it was left.
export function askFor(title, value = '', set = {}) {
    return new Promise(done => {
        let given = null;
        const words = field({value, ...set, tag: set.long ? 'textarea' : 'input'});
        const form = make('form', '', words, make('div', 'acts', button('', 'Cancel', () => box.close()),
            Object.assign(button('on', set.verb ?? 'OK', () => {}), {type: 'submit'})));
        const box = sheet(title, form, () => done(given));

        words.setAttribute('aria-label', title);
        form.addEventListener('submit', event => {
            event.preventDefault();
            given = words.value;
            box.close();
        });
        words.focus();
        words.select();
    });
}

// A choice of things to do: `[icon, text, act, more]`, where `more` may say `loss` or `on`.
export function menu(...rows) {
    return titled('', ...rows);
}

export function titled(title, ...rows) {
    const box = sheet(title, rows.flat().length === 0 ? [] : rows.filter(Boolean).map(([name, text, act, more]) =>
        button(`pick ${more ?? ''}`, [name instanceof Node ? name : icon(name), make('span', '', text),
            more === 'on' ? icon('done') : null], () => {
            box.close();
            act();
        })));

    box.classList.add('menu');
    queueMicrotask(() => atMouse(box));
    return box;
}

// One of several values: `[value, text]`.
export function choose(title, rows, now, act) {
    return titled(title, ...rows.map(([value, text]) =>
        [value === now ? 'done' : 'next', text, () => act(value), value === now ? 'on' : '']));
}

export function chip(text, act, on = false) {
    const made = button(`chip${on ? ' on' : ''}`, text, act);

    made.setAttribute('aria-pressed', on);
    return made;
}

export function dot(color) {
    const made = make('span', 'hue');

    if (color)
        made.style.background = color;

    return made;
}

// Made once: a slow phone needs a while for each, and every note has a date.
const CLOCK = new Intl.DateTimeFormat([], {hour: '2-digit', minute: '2-digit'});
const DAY = new Intl.DateTimeFormat([], {day: 'numeric', month: 'short'});
const LONG_DAY = new Intl.DateTimeFormat([], {day: 'numeric', month: 'short', year: 'numeric'});

export function when(seconds, time = false) {
    if (!seconds)
        return '';

    const date = new Date(seconds * 1000);
    const today = new Date();

    if (date.toDateString() === today.toDateString())
        return CLOCK.format(date);

    const text = (date.getFullYear() === today.getFullYear() ? DAY : LONG_DAY).format(date);

    return time ? `${text}, ${CLOCK.format(date)}` : text;
}

// Two or three choices beside each other, one of them on.
export function segments(name, choices, on, pick) {
    const made = make('div', 'segments', choices.map(([id, text]) => {
        const one = button('', text, () => {
            mark(id);
            pick(id);
        });

        one.dataset.id = id;
        one.setAttribute('role', 'radio');
        return one;
    }));
    const mark = id => [...made.children].forEach(one => one.setAttribute('aria-checked', one.dataset.id === id));

    made.setAttribute('role', 'radiogroup');
    made.setAttribute('aria-label', name);
    mark(on);
    return made;
}
