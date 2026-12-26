// A board under the finger: tools, picking, writing. What is on it is kept and drawn by `Canvas` in
// `notes.js`.

import {Canvas} from './notes.js';
import * as native from './native.js';
import {act, address, app, dark, keepFile, noteOf, now, pickFiles, typeOf, writable} from './store.js';
import {askFor, drawn, field, make, menu, round, say, svg, titled, button} from './ui.js';

const INKS = ['#1e1e1e', '#e03131', '#2f9e44', '#1971c2', '#f08c00', '#6741d9', '#c2255c', '#0c8599'];
const GROUNDS = ['transparent', '#ffc9c9', '#b2f2bb', '#a5d8ff', '#ffec99', '#d0bfff', '#fcc2d7', '#99e9f2'];
const PAPERS = ['#ffffff', '#f8f9fa', '#f5faff', '#fffce8', '#fdf8f6', '#121212'];
const NAMES = {'#1e1e1e': 'Black', '#e03131': 'Red', '#2f9e44': 'Green', '#1971c2': 'Blue', '#f08c00': 'Orange',
    '#6741d9': 'Purple', '#c2255c': 'Pink', '#0c8599': 'Teal', transparent: 'None', '#ffc9c9': 'Light red',
    '#b2f2bb': 'Light green', '#a5d8ff': 'Light blue', '#ffec99': 'Yellow', '#d0bfff': 'Light purple',
    '#fcc2d7': 'Light pink', '#99e9f2': 'Light teal', '#ffffff': 'White', '#f8f9fa': 'Gray', '#f5faff': 'Pale blue',
    '#fffce8': 'Pale yellow', '#fdf8f6': 'Pale brown', '#121212': 'Black'};
const TOOLS = [['hand', 'Move about'], ['select', 'Pick'], ['draw', 'Pen'], ['erase', 'Eraser'],
    ['rect', 'Rectangle'], ['ellipse', 'Ellipse'], ['diamond', 'Diamond'], ['arrow', 'Arrow'], ['line', 'Line'],
    ['text', 'Text'], ['sticky', 'Sticky note'], ['frame', 'Frame']];
const SHAPES = {rect: 'rectangle', ellipse: 'ellipse', diamond: 'diamond', arrow: 'arrow', line: 'line',
    frame: 'frame', draw: 'freedraw'};

let open = null;

export function show(note, top) {
    const editable = writable() && !note.locked;
    let canvas;

    try {
        canvas = new Canvas(note.text, now());
    } catch (fault) {
        return make('p', 'bad', fault.message);
    }

    open = {id: note.id, canvas, before: note.text, editable, tool: 'hand', picked: [], tidy: false,
        look: {stroke: INKS[0], background: 'transparent', width: 2}, view: null, fingers: new Map()};

    const paper = make('div', 'paper');

    open.paper = paper;
    open.layer = svg('svg', {class: 'layer'});
    open.over = make('div', 'over');
    open.bar = make('div', 'bar flat');
    paper.append(open.over);
    paper.addEventListener('pointerdown', down);
    paper.addEventListener('pointermove', move);
    paper.addEventListener('pointerup', up);
    paper.addEventListener('pointercancel', up);
    // The press that comes after a touch would take the keyboard from what is written in.
    paper.addEventListener('mousedown', event => !event.target.closest('textarea') && event.preventDefault());
    paper.addEventListener('dblclick', event => open.editable && writeAt(...at(event)));
    paper.addEventListener('wheel', event => {
        event.preventDefault();

        if (event.ctrlKey)
            zoom(event.deltaY > 0 ? 1.1 : 1 / 1.1, event.clientX, event.clientY);
        else
            pan(-event.deltaX, -event.deltaY);
    }, {passive: false});

    if (editable) {
        top.append(round('undo', 'Undo', () => {
            canvas.undo();
            after();
        }), round('redo', 'Redo', () => {
            canvas.redo();
            after();
        }));
    }

    top.append(round('all', 'Show everything', fit));
    requestAnimationFrame(() => {
        fit();
        pictures();
    });
    drawBar();
    return make('div', 'canvas', paper, open.bar);
}

// A small picture of a board; `null` when there is nothing on it.
export function preview(text) {
    let canvas = null;

    try {
        canvas = new Canvas(text, now());

        const box = canvas.around('[]');
        const made = box && drawn(canvas.svg(dark.matches) ?? '');

        if (!made)
            return null;

        const [left, top, right, bottom] = box;

        made.removeAttribute('width');
        made.removeAttribute('height');
        made.setAttribute('viewBox', `${left - 8} ${top - 8} ${right - left + 16} ${bottom - top + 16}`);
        return made;
    } catch {
        return null;
    } finally {
        canvas?.free();
    }
}

export function leave() {
    if (!open)
        return;

    save();
    open.canvas.free();
    open = null;
}

export const isOpen = () => Boolean(open);

export const menuRows = () => open ? [
    ['share', 'Save as a picture (SVG)', async () => {
        const made = open.canvas.export();

        if (made)
            await native.save(`${noteOf(open.id).heading}.svg`, 'image/svg+xml', made);
        else
            say('The board is empty');
    }],
    ['find', 'Find on the board', async () => {
        const words = await askFor('Find');
        const found = words && JSON.parse(open.canvas.find(words));

        if (!words)
            return;

        if (!found.length) {
            say('Not found');
            return;
        }

        open.picked = found;
        look(found);
    }],
    open.editable && ['graph', 'Flowchart from Mermaid', async () => {
        const text = await askFor('Mermaid', 'graph TD\n  A[Start] --> B{Ready?}\n  B -->|yes| C[Go]',
            {long: true, verb: 'Draw'});

        if (!text)
            return;

        try {
            open.picked = JSON.parse(open.canvas.mermaid(text));
            after();
            look(open.picked);
        } catch (fault) {
            say(fault.message);
        }
    }],
    open.editable && ['color', 'Color of the ground', () => titled('Ground', ...PAPERS.map(color => [swatch(color), NAMES[color], () => {
        open.canvas.setPaper(color);
        after();
    }]))],
    open.editable && open.canvas.hasLocked() && ['unlock', 'Unlock everything on it', () => {
        open.canvas.lock('[]');
        after();
    }]] : [];

function swatch(color) {
    const made = make('span', `hue${color === 'transparent' ? ' none' : ''}`);

    if (color !== 'transparent')
        made.style.background = color;

    return made;
}

// ---- Looking -----------------------------------------------------------------------------------

const size = () => open.paper.getBoundingClientRect();
const ids = () => JSON.stringify(open.picked);

// From the glass to the board.
function at(event) {
    const {left, top} = size();
    const {x, y, scale} = open.view;

    return [x + (event.clientX - left) / scale, y + (event.clientY - top) / scale];
}

function look(ids) {
    const box = open.canvas.around(JSON.stringify(ids));
    const {width, height} = size();

    if (!box) {
        open.view = {x: -width / 2, y: -height / 2, scale: 1};
    } else {
        const [left, top, right, bottom] = box;
        const room = 28;
        const scale = Math.min(1.5, (width - room) / Math.max(1, right - left), (height - room) / Math.max(1, bottom - top));

        open.view = {scale, x: (left + right) / 2 - width / 2 / scale, y: (top + bottom) / 2 - height / 2 / scale};
    }

    draw();
}

const fit = () => look([]);

function pan(dx, dy) {
    open.view.x -= dx / open.view.scale;
    open.view.y -= dy / open.view.scale;
    place();
}

function zoom(by, x, y) {
    const {left, top} = size();
    const {view} = open;
    const scale = Math.min(8, Math.max(0.05, view.scale / by));
    const [px, py] = [(x - left), (y - top)];

    view.x += px / view.scale - px / scale;
    view.y += py / view.scale - py / scale;
    view.scale = scale;
    place();
}

// Only the view moved: the picture stays the same.
function place() {
    const {width, height} = size();
    const {x, y, scale} = open.view;

    for (const layer of [open.picture, open.layer])
        layer?.setAttribute('viewBox', `${x} ${y} ${width / scale} ${height / scale}`);

    marks();
}

function draw() {
    const made = drawn(open.canvas.svg(dark.matches) ?? '<svg xmlns="http://www.w3.org/2000/svg"/>');

    made.removeAttribute('width');
    made.removeAttribute('height');
    made.classList.add('layer');
    made.setAttribute('preserveAspectRatio', 'none');
    open.layer.setAttribute('preserveAspectRatio', 'none');
    open.picture = made;
    open.paper.style.background = open.canvas.paper() ?? '';
    open.paper.replaceChildren(made, open.layer, open.over);
    place();
}

// The box around what is picked, with something to size and to turn it by.
function marks() {
    const box = open.picked.length && open.canvas.around(ids());

    open.over.replaceChildren();

    if (!box)
        return;

    const {x, y, scale} = open.view;
    const [left, top, right, bottom] = box;
    const frame = make('div', 'picked');

    Object.assign(frame.style, {left: `${(left - x) * scale - 5}px`, top: `${(top - y) * scale - 5}px`,
        width: `${(right - left) * scale + 10}px`, height: `${(bottom - top) * scale + 10}px`});

    if (open.editable)
        frame.append(make('span', 'grip size'), make('span', 'grip turn'));

    open.over.append(frame);
}

async function pictures() {
    const {canvas} = open;
    let some = false;

    for (const [id, path] of JSON.parse(canvas.picturesWanted())) {
        // One on the web would tell the other side that the board is looked at.
        const found = path.startsWith('data:image/') ? path : path.startsWith('files/') && await address(path);

        if (found && open?.canvas === canvas) {
            canvas.setPicture(id, found);
            some = true;
        }
    }

    if (some && open?.canvas === canvas)
        draw();
}

// ---- Keeping -----------------------------------------------------------------------------------

let pause = 0;

function after() {
    const known = new Set(JSON.parse(open.canvas.whole(ids())));

    open.picked = open.picked.filter(id => known.has(id) && open.canvas.around(JSON.stringify([id])));
    draw();
    drawBar();
    clearTimeout(pause);
    pause = setTimeout(save, 900);
}

export function save() {
    clearTimeout(pause);

    if (!open?.editable || !open.canvas.canUndo() && !open.canvas.canRedo())
        return;

    const text = open.canvas.text();

    if (text === open.before)
        return;

    if (act({do: 'text', id: open.id, before: open.before, text}) !== null) {
        open.before = text;
        return;
    }

    const note = noteOf(open.id);
    const made = act({do: 'add', note: {kind: 'board', title: `${note?.heading ?? 'Board'} (from this ${native.DEVICE})`, text,
        folder: note?.folder ?? ''}});

    if (made) {
        open.id = made;
        open.before = text;
        app.replace({view: 'note', id: made});
        say('Changed on a computer meanwhile: yours is kept as a second board');
    }
}

export const renew = () => open && !open.fingers.size && noteOf(open.id)?.text !== open.before;

// ---- Fingers -----------------------------------------------------------------------------------

function down(event) {
    if (!open.view || event.target.closest('textarea'))
        return;

    // Next to what is written: that is done.
    const writing = open.over.querySelector('textarea');

    if (writing) {
        writing.blur();
        return;
    }

    open.paper.setPointerCapture(event.pointerId);
    open.fingers.set(event.pointerId, [event.clientX, event.clientY]);

    // A second finger looks about, whatever the first one began.
    if (open.fingers.size > 1) {
        open.act = null;
        open.layer.replaceChildren();
        marks();
        return;
    }

    const spot = at(event);
    const near = 12 / open.view.scale;
    const {tool, canvas} = open;
    const grip = event.target.classList;

    open.act = {from: spot, last: spot, first: [event.clientX, event.clientY], path: [...spot], tool, moved: false};

    if (grip.contains('grip')) {
        open.act.tool = grip.contains('size') ? 'size' : 'turn';
        open.act.box = canvas.around(ids());
    } else if (tool === 'select') {
        const hit = canvas.hit(...spot, near);

        if (hit && !open.picked.includes(hit)) {
            open.picked = event.shiftKey ? [...open.picked, hit] : JSON.parse(canvas.whole(JSON.stringify([hit])));
            marks();
            drawBar();
        }

        open.act.tool = hit ? 'move' : 'lasso';
    } else if (tool === 'erase') {
        open.act.gone = canvas.erase(...spot, near);
    }
}

function move(event) {
    const last = open.fingers.get(event.pointerId);

    if (!last)
        return;

    const apart = () => {
        const [a, b] = [...open.fingers.values()];

        return [Math.hypot(a[0] - b[0], a[1] - b[1]), (a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
    };

    if (open.fingers.size > 1) {
        const before = apart();

        open.fingers.set(event.pointerId, [event.clientX, event.clientY]);

        const now = apart();

        pan(now[1] - before[1], now[2] - before[2]);
        zoom(before[0] / Math.max(1, now[0]), now[1], now[2]);
        return;
    }

    open.fingers.set(event.pointerId, [event.clientX, event.clientY]);

    const {act} = open;

    if (!act)
        return;

    act.moved ||= Math.hypot(event.clientX - act.first[0], event.clientY - act.first[1]) > 6;

    if (!act.moved)
        return;

    const spot = at(event);
    const [x, y] = act.from;

    if (act.tool === 'hand') {
        pan(event.clientX - last[0], event.clientY - last[1]);
        return;
    }

    act.last = spot;

    if (act.tool === 'erase') {
        act.gone = open.canvas.erase(...spot, 12 / open.view.scale) || act.gone;

        if (act.gone)
            draw();

        return;
    }

    if (act.tool === 'draw') {
        for (const one of event.getCoalescedEvents?.() ?? [event])
            act.path.push(...at(one));

        shadow('polyline', {points: act.path.join(' ')});
    } else if (act.tool === 'arrow' || act.tool === 'line') {
        shadow('line', {x1: x, y1: y, x2: spot[0], y2: spot[1]});
    } else if (act.tool === 'move') {
        const frame = open.over.firstChild;

        if (frame)
            frame.style.transform = `translate(${(spot[0] - x) * open.view.scale}px, ${(spot[1] - y) * open.view.scale}px)`;
    } else if (act.tool === 'size') {
        const [left, top, right, bottom] = act.box;

        shadow('rect', {x: left, y: top, width: Math.max(4, right - left + spot[0] - x),
            height: Math.max(4, bottom - top + spot[1] - y)}, true);
    } else if (act.tool === 'turn') {
        open.over.firstChild.style.transform = `rotate(${turned(act)}rad)`;
    } else if (act.tool === 'ellipse') {
        shadow('ellipse', {cx: (x + spot[0]) / 2, cy: (y + spot[1]) / 2, rx: Math.abs(spot[0] - x) / 2,
            ry: Math.abs(spot[1] - y) / 2});
    } else if (act.tool !== 'text' && act.tool !== 'sticky') {
        shadow('rect', {x: Math.min(x, spot[0]), y: Math.min(y, spot[1]), width: Math.abs(spot[0] - x),
            height: Math.abs(spot[1] - y)}, act.tool === 'lasso');
    }
}

const turned = ({box, from, last}) => {
    const [cx, cy] = [(box[0] + box[2]) / 2, (box[1] + box[3]) / 2];

    return Math.atan2(last[1] - cy, last[0] - cx) - Math.atan2(from[1] - cy, from[0] - cx);
};

function shadow(tag, set, thin = false) {
    open.layer.replaceChildren(svg(tag, {...set, fill: 'none', stroke: thin ? '#0b62d6' : open.look.stroke,
        'stroke-width': thin ? 1.5 / open.view.scale : open.look.width, 'stroke-linecap': 'round',
        'stroke-linejoin': 'round', ...thin ? {'stroke-dasharray': 5 / open.view.scale} : {}}));
}

function up(event) {
    open.fingers.delete(event.pointerId);

    const {act, canvas, view} = open;

    open.act = null;
    open.layer.replaceChildren();

    if (!act || event.type === 'pointercancel') {
        marks();
        return;
    }

    const {from, last, moved, tool} = act;

    if (tool === 'hand' || tool === 'move' || tool === 'lasso') {
        const hit = !moved && canvas.hit(...from, 12 / view.scale);

        if (tool === 'move' && moved) {
            canvas.moveBy(ids(), last[0] - from[0], last[1] - from[1]);
            after();
        } else if (tool === 'lasso' && moved) {
            open.picked = JSON.parse(canvas.whole(canvas.within(...from, ...last)));
            marks();
            drawBar();
        } else if (!moved) {
            // Tapped again: write in it.
            if (hit && open.picked.includes(hit) && open.editable && now() - (open.tapped ?? 0) < 2) {
                write(hit);
                return;
            }

            open.tapped = now();
            open.picked = hit ? JSON.parse(canvas.whole(JSON.stringify([hit]))) : [];
            marks();
            drawBar();
        }
    } else if (tool === 'size' && moved) {
        const [left, top, right, bottom] = act.box;

        canvas.resize(ids(), new Float64Array(act.box), new Float64Array([left, top,
            Math.max(left + 4, right + last[0] - from[0]), Math.max(top + 4, bottom + last[1] - from[1])]));
        after();
    } else if (tool === 'turn' && moved) {
        canvas.rotate(ids(), turned(act));
        after();
    } else if (tool === 'erase') {
        if (act.gone)
            after();
    } else if (tool === 'text') {
        writeAt(...from);
    } else if (tool === 'sticky') {
        const id = canvas.sticky(...from);

        open.picked = [id];
        use('select');
        after();
        write(id);
    } else if (SHAPES[tool]) {
        const path = tool === 'draw' ? act.path : moved ? [...from, ...last]
            : ['rect', 'ellipse', 'diamond', 'frame'].includes(tool) ? [from[0] - 60, from[1] - 40, from[0] + 60, from[1] + 40] : null;

        if (!path || path.length < 4)
            return;

        const id = canvas.draw_shape(SHAPES[tool], new Float64Array(path), JSON.stringify(open.look), open.tidy);

        // Drawing goes on; a shape is picked to work with.
        if (tool !== 'draw' && id) {
            open.picked = [id];
            use('select');
        }

        after();
    }
}

// ---- Writing -----------------------------------------------------------------------------------

function writeAt(x, y) {
    const hit = open.canvas.hit(x, y, 6 / open.view.scale);

    if (hit)
        write(hit);
    else
        write(null, x, y);
}

const ruler = document.createElement('canvas').getContext('2d');

// The room that words take, as the desktop has it: 1.25 times the size for a line.
function room(text, size) {
    ruler.font = `${size}px cursive`;

    const lines = text.split('\n');

    return [Math.max(10, ...lines.map(line => ruler.measureText(line).width)), lines.length * size * 1.25];
}

function write(id, x = 0, y = 0) {
    const {canvas, view} = open;
    const known = id ? JSON.parse(canvas.words(id)) : {text: '', size: 20};
    const box = id && canvas.around(JSON.stringify([id]));
    const words = field({tag: 'textarea', value: known.text, rows: 1}, 'on-board');
    const [left, top] = box ? [box[0], box[1]] : [x, y - known.size * 0.6];

    words.setAttribute('aria-label', 'Text');
    Object.assign(words.style, {left: `${Math.max(4, (left - view.x) * view.scale)}px`,
        top: `${Math.max(4, (top - view.y) * view.scale)}px`,
        width: `${Math.max(150, box ? (box[2] - box[0]) * view.scale : 220)}px`});
    open.over.append(words);
    words.focus();
    words.addEventListener('keydown', event => event.key === 'Escape' && words.blur());
    words.addEventListener('blur', () => {
        if (open?.canvas !== canvas)
            return;

        words.remove();

        if (words.value !== known.text) {
            const made = canvas.write(id ?? undefined, left, top, words.value, known.size, ...room(words.value, known.size),
                id ? INKS[0] : open.look.stroke);

            open.picked = made ? [made] : [];
        }

        if (open.tool === 'text')
            use('select');

        after();
    }, {once: true});
}

// ---- The bar -----------------------------------------------------------------------------------

function use(tool) {
    open.tool = tool;

    if (!['select', 'hand'].includes(tool))
        open.picked = [];

    marks();
    drawBar();
}

function style(set) {
    Object.assign(open.look, set);

    if (open.picked.length) {
        open.canvas.style(ids(), JSON.stringify(set));
        after();
    } else {
        drawBar();
    }
}

const palette = (title, colors, name) => titled(title, ...colors.map(color =>
    [swatch(color), NAMES[color], () => style({[name]: color}),
        open.look[name] === color ? 'on' : '']));

function drawBar() {
    if (!open.editable) {
        open.bar.replaceChildren();
        open.bar.hidden = true;
        return;
    }

    const {canvas, picked, look: seen} = open;
    const about = picked.length ? JSON.parse(canvas.about(ids())) : seen;
    const color = (name, label, colors) => {
        const made = button('round', swatch(about[name] ?? seen[name]), () => palette(label, colors, name));

        made.setAttribute('aria-label', label);
        return made;
    };
    const dress = [color('stroke', 'Color', INKS), color('background', 'Fill', GROUNDS),
        round('settings', 'Line', () => titled('Line', ...[[1, 'Thin'], [2, 'Normal'], [4, 'Bold'], [8, 'Very bold']]
            .map(([width, name]) => ['line', name, () => style({width}), about.width === width ? 'on' : '']),
        ...[['solid', 'Whole'], ['dashed', 'Dashes'], ['dotted', 'Dots']].map(([kind, name]) =>
            ['line', name, () => style({style: kind}), about.style === kind ? 'on' : '']),
        ...[[0, 'Straight'], [1, 'As by hand']].map(([roughness, name]) =>
            ['draw', name, () => style({roughness}), about.roughness === roughness ? 'on' : '']),
        ['rect', 'Round corners', () => style({round: true})], ['rect', 'Sharp corners', () => style({round: false})],
        ...[100, 60, 30].map(opacity => ['color', `${opacity}% solid`, () => style({opacity}),
            about.opacity === opacity ? 'on' : ''])))];
    const run = act => () => {
        act();
        after();
    };
    const tools = picked.length ? [
        ...dress,
        round('text', 'Write', () => write(picked[0])),
        round('copy', 'Duplicate', run(() => {
            open.picked = JSON.parse(canvas.copy(ids()));
        })),
        round('trash', 'Delete', run(() => canvas.remove(ids()))),
        round('more', 'More', () => menu(
            ['up', 'To the front', run(() => canvas.stack(ids(), false))],
            ['down', 'To the back', run(() => canvas.stack(ids(), true))],
            ['next', 'Next shape to the right', run(() => {
                const made = canvas.sprout(picked[0], false);

                open.picked = made ? [made] : picked;
            })],
            ['down', 'Next shape below', run(() => {
                const made = canvas.sprout(picked[0], true);

                open.picked = made ? [made] : picked;
            })],
            ...[16, 20, 28, 36].map(size => ['text', `Words: ${size}`, run(() =>
                canvas.style(ids(), JSON.stringify({fontSize: size})))]),
            about.canGroup && ['cards', 'Group', run(() => canvas.group(ids(), true))],
            about.hasGroup && ['cards', 'Ungroup', run(() => canvas.group(ids(), false))],
            ['frame', 'Frame around', run(() => canvas.frame(ids()))],
            ['lock', 'Lock', run(() => {
                canvas.lock(ids());
                open.picked = [];
            })])),
        round('done', 'Done', () => {
            open.picked = [];
            marks();
            drawBar();
        }, true),
    ] : [
        ...TOOLS.map(([name, label]) => round(name, label, () => use(name), open.tool === name)),
        round('picture', 'Picture', picture),
        ...['draw', 'rect', 'ellipse', 'diamond', 'arrow', 'line', 'text'].includes(open.tool) ? dress : [],
        open.tool === 'draw' ? round('graph', 'Make shapes of rough ones', () => {
            open.tidy = !open.tidy;
            say(open.tidy ? 'A rough circle or box becomes a real one' : 'Lines stay as drawn');
            drawBar();
        }, open.tidy) : null];
    const from = open.bar.querySelector('.tools')?.scrollLeft ?? 0;
    const box = make('div', 'tools', tools);

    open.bar.replaceChildren(box);
    box.scrollLeft = picked.length ? 0 : from;
}

async function picture() {
    const [file] = await pickFiles('image/*');
    const name = file && await keepFile(file);

    if (!name || !open)
        return;

    const seen = await createImageBitmap(file).catch(() => ({width: 300, height: 200}));
    const by = Math.min(1, 320 / Math.max(seen.width, seen.height));
    const {width, height} = size();
    const {x, y, scale} = open.view;
    const id = open.canvas.addPicture(name, typeOf(name), x + width / 2 / scale, y + height / 2 / scale,
        seen.width * by, seen.height * by);

    open.picked = [id];
    use('select');
    after();
    pictures();
}

