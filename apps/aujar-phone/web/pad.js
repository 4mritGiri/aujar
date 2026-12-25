// The drawing pad under a note: pen, marker, shapes and rubber on a sheet 640 dots wide.

import {sketch_erase, sketch_svg} from './notes.js';
import {act, dark} from './store.js';
import {ask, askFor, button, drawn, make, round, sheet, titled} from './ui.js';

const WIDE = 640;
const TOOLS = [['draw', 'pen', 'Pen'], ['mark', 'highlighter', 'Highlighter'], ['erase', 'erase', 'Eraser'],
    ['rect', 'rect', 'Rectangle'], ['ellipse', 'ellipse', 'Ellipse'], ['diamond', 'diamond', 'Diamond'],
    ['arrow', 'arrow', 'Arrow'], ['line', 'line', 'Line'], ['text', 'text', 'Text']];
const INKS = [null, 0xe03131, 0x2f9e44, 0x1971c2, 0xf08c00, 0x6741d9];

// What was drawn on a wide page is not cut off.
const wide = sketch => Math.max(WIDE, ...sketch.shapes.flatMap(shape => shape.points.map(([x]) => x / 10 + 8)));

function picture(sketch) {
    const made = drawn(sketch_svg(JSON.stringify(sketch), Math.ceil(wide(sketch)), dark.matches));

    made.removeAttribute('width');
    made.removeAttribute('height');
    made.classList.add('sketch');
    return made;
}

export function show(note, editable, again) {
    if (!note.sketch?.shapes.length)
        return null;

    const box = make('div', 'pad', picture(note.sketch));

    if (editable)
        box.addEventListener('click', () => edit(note, again));

    return box;
}

export function edit(note, again) {
    let sketch = structuredClone(note.sketch ?? {height: 420, shapes: []});
    let tool = 'pen';
    let color = null;
    let shape = null;
    const past = [];
    const room = make('div', 'pad open');
    const bar = make('div', 'tools');
    const draw = () => room.replaceChildren(picture(shape ? {...sketch, shapes: [...sketch.shapes, shape]} : sketch));
    const step = () => past.push(JSON.stringify(sketch));
    const at = event => {
        const {left, top, width} = room.getBoundingClientRect();
        const by = wide(sketch) / width * 10;

        return [Math.round((event.clientX - left) * by), Math.round((event.clientY - top) * by)];
    };
    const erase = spot => {
        sketch = JSON.parse(sketch_erase(JSON.stringify(sketch), ...spot, 120));
        draw();
    };
    const tools = () => bar.replaceChildren(...TOOLS.map(([icon, name, label]) => round(icon, label, () => {
        tool = name;
        tools();
    }, tool === name)), round('color', 'Color', () => titled('Color', ...INKS.map(ink => {
        const hue = make('span', 'hue');

        hue.style.background = ink === null ? 'currentColor' : `#${ink.toString(16).padStart(6, '0')}`;
        return [hue, ink === null ? 'As the text' : '', () => {
            color = ink;
        }, ink === color ? 'on' : ''];
    }))), round('undo', 'Undo', () => {
        if (past.length)
            sketch = JSON.parse(past.pop());

        draw();
    }));

    room.addEventListener('pointerdown', async event => {
        event.preventDefault();

        const spot = at(event);

        if (tool === 'text') {
            const text = await askFor('Text');

            if (text?.trim()) {
                step();
                sketch.shapes.push({tool, color, width: 25, points: [spot], text: text.trim()});
                draw();
            }

            return;
        }

        room.setPointerCapture(event.pointerId);
        step();

        if (tool === 'erase') {
            shape = null;
            room.dataset.on = 'erase';
            erase(spot);
        } else {
            shape = {tool, color, width: tool === 'highlighter' ? 140 : 25, points: [spot], text: ''};
        }
    });
    room.addEventListener('pointermove', event => {
        if (room.dataset.on === 'erase') {
            erase(at(event));
        } else if (shape) {
            const spot = at(event);

            if (['pen', 'highlighter'].includes(shape.tool))
                shape.points.push(spot);
            else
                shape.points = [shape.points[0], spot];

            draw();
        }
    });

    const stop = () => {
        if (shape?.points.length > 1)
            sketch.shapes.push(shape);

        shape = null;
        delete room.dataset.on;
        draw();
    };

    room.addEventListener('pointerup', stop);
    room.addEventListener('pointercancel', stop);

    const was = JSON.stringify(note.sketch);
    let keep = true;
    const box = sheet('', [bar, room, make('div', 'acts',
        note.sketch ? button('loss', 'Delete', async () => {
            if (await ask('Delete the drawing?', 'It cannot be brought back.', 'Delete', true)) {
                keep = false;
                act({do: 'sketch', id: note.id, sketch: null});
                box.close();
            }
        }) : null,
        button('on', 'Done', () => box.close()))], () => {
        // Going back keeps it too.
        if (keep && JSON.stringify(sketch) !== was && (sketch.shapes.length || note.sketch))
            act({do: 'sketch', id: note.id, sketch});

        again();
    });

    box.classList.add('large');
    tools();
    draw();
}
