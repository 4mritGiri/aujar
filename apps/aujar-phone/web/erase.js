// Taking away what does not belong on a scanned page: a finger is drawn over it, and it becomes paper.

import {wholePage} from './paper.js';
import {button, make} from './ui.js';

// As parts of the longer side of the page.
const SIZES = [['Small', 0.012], ['Medium', 0.028], ['Large', 0.06]];

const far = (one, two) => Math.hypot(one[0] - two[0], one[1] - two[1]);

// The color of the paper around the first place of it: most of what is there is not written on.
function paperAt(pen, {size, points}) {
    const {width, height} = pen.canvas;
    const wide = size * Math.max(width, height);
    const found = [];

    for (const [x, y] of points.filter((_, at) => at % Math.ceil(points.length / 12) === 0)) {
        for (let turn = 0; turn < 12; turn += 1) {
            const at = [x * width + Math.cos(turn * Math.PI / 6) * wide * 0.8, y * height + Math.sin(turn * Math.PI / 6) * wide * 0.8]
                .map(Math.round);

            if (at[0] >= 0 && at[1] >= 0 && at[0] < width && at[1] < height)
                found.push(pen.getImageData(...at, 1, 1).data);
        }
    }

    found.sort((one, two) => one[0] + one[1] + one[2] - two[0] - two[1] - two[2]);

    const [red, green, blue] = found[Math.floor(found.length * 0.7)] ?? [255, 255, 255];

    return `rgb(${red} ${green} ${blue})`;
}

function draw(pen, {size, points, color}) {
    const {width, height} = pen.canvas;

    pen.strokeStyle = color;
    pen.lineWidth = size * Math.max(width, height);
    pen.lineCap = pen.lineJoin = 'round';
    pen.beginPath();
    // A dot too, where it was only touched.
    pen.moveTo(points[0][0] * width, points[0][1] * height + 0.01);
    points.forEach(([x, y]) => pen.lineTo(x * width, y * height));
    pen.stroke();
}

// The page without what was erased, as its dots.
export function mend(canvas, marks) {
    const pen = canvas.getContext('2d', {willReadFrequently: true});

    marks.forEach(mark => draw(pen, {...mark, color: paperAt(pen, mark)}));
    return pen.getImageData(0, 0, canvas.width, canvas.height);
}

// Where they are after the page was turned a quarter to the left.
export const turnMarks = marks => marks.map(mark => ({...mark, points: mark.points.map(([x, y]) => [y, 1 - x])}));

// `done` gets what was erased.
export function erase(page, done) {
    const marks = [];
    let size = SIZES[1][1];
    const canvas = make('canvas');
    const pen = canvas.getContext('2d', {willReadFrequently: true});
    const spot = make('i', 'spot');
    const stage = make('div', 'crop erasing', canvas, spot);
    const undo = button('', 'Undo', () => {
        marks.pop();
        redraw();
    });
    const sizes = make('div', 'rubbers', SIZES.map(([name, of], at) => {
        const one = button('', make('i'), () => {
            size = of;
            show();
        });

        one.setAttribute('aria-label', name);
        one.style.setProperty('--dot', `${8 + at * 8}px`);
        one.dataset.size = of;
        return one;
    }));
    const save = button('main', 'Done', () => {
        box.close();
        done(marks);
    });
    const box = wholePage('cut', [make('div', 'stage', stage), sizes,
        make('div', 'cut-acts', button('', 'Cancel', () => box.close()), undo, save)]);

    function show() {
        [...sizes.children].forEach(one => one.setAttribute('aria-pressed', Number(one.dataset.size) === size));
        undo.disabled = save.disabled = !marks.length;
    }

    function redraw() {
        pen.drawImage(page, 0, 0);
        marks.forEach(mark => draw(pen, mark));
        show();
    }

    Object.assign(canvas, {width: page.width, height: page.height});
    stage.style.aspectRatio = `${page.width} / ${page.height}`;
    stage.style.setProperty('--shape', page.width / page.height);
    spot.hidden = true;

    stage.addEventListener('pointerdown', event => {
        // One finger at a time.
        if (!event.isPrimary)
            return;

        event.preventDefault();
        stage.setPointerCapture(event.pointerId);

        const {left, top, width, height} = stage.getBoundingClientRect();
        const at = ({clientX, clientY}) => [(clientX - left) / width, (clientY - top) / height];
        const mark = {size, points: [at(event)]};
        const follow = event => {
            const now = at(event);

            if (far(now, mark.points.at(-1)) > size / 5) {
                mark.points.push(now);
                draw(pen, mark);
            }

            place(event);
        };
        const place = event => {
            const [x, y] = at(event);

            Object.assign(spot.style, {left: `${x * 100}%`, top: `${y * 100}%`, width: `${size * Math.max(width, height)}px`});
        };

        mark.color = paperAt(pen, mark);
        draw(pen, mark);
        marks.push(mark);
        spot.hidden = false;
        place(event);
        stage.addEventListener('pointermove', follow);
        stage.addEventListener('lostpointercapture', () => {
            stage.removeEventListener('pointermove', follow);
            spot.hidden = true;
            show();
        }, {once: true});
    });

    redraw();
}
