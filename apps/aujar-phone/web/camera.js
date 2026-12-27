// The camera, inside the page: it shows where the paper is while you point at it, takes the photo by
// itself when you hold still, and reads QR codes. Each picture is looked at here and nowhere else.

import {understand} from './code.js';
import * as native from './native.js';
import {live} from './live.js';
import {see, stopSeeing, wholePage} from './paper.js';
import {SHARP, believed, isCut, onPart, steady} from './steady.js';
import {app, setPrefs} from './store.js';
import {button, chip, make, round, svg, icon} from './ui.js';

const MODES = {paper: 'Paper', card: 'ID card', code: 'QR code'};
// Dots along the longer side, for the paper and for codes.
const SMALL = 384;
const FINE = 960;
// Looks for codes beside the paper, not at every look.
const CODES_EACH = 450;
// Where looking for one takes long, it rests so many times as long: the paper comes first.
const CODES_REST = 8;
const DARK = 42;
// More alike than that: the same page. Measured on pages of books: blurred and with a shaking outline the
// same one is mostly over 0.35, others are under 0.25. Another one has to be there this long.
const SAME = 0.28;
// The writing inside the outline, where it was on the last photo or a little beside it: a hand moves. The same
// page is mostly over 0.5 there, others are under 0.35, and it does not matter whether the outline is right.
const SAME_WRITING = 0.4;
// The whole picture, moved by so much: in a hand the same is over 0.73, others are under 0.5.
const SAME_NEARBY = 0.62;
const NEARBY = [0, -0.025, 0.025, -0.05, 0.05, -0.075, 0.075];
// Just before a photo the page is still and sharp: then it is told more surely, and a little beside its place too.
const SAME_STILL = 0.5;
const BESIDE = [0, -0.015, 0.015, -0.03, 0.03];
// When it is not where it was either, and that so long, it was put away: what comes then is new.
const AWAY = 300;
const OTHER = 400;
const GONE = 120;
// Not sharp after so long: the camera is told where the paper is.
const HELP = 1200;
// So long it waits for a page that runs out of the picture. Then it is meant that way.
const CUT = 2500;
// The finder loses such a page now and then. So long it may be gone without the time starting again.
const CUT_GONE = 1200;
// A camera that needs longer for a photo is slow: the page is turned before it is there. What is on its screen is
// as good then, when its shorter side has so many dots.
const SLOW = 1200;
const ENOUGH = 1400;
// So many pictures are looked at for the sharpest.
const TURNS = 4;
// So large at most the picture of what is seen is drawn anew without its shadows.
const DRAWN = 1280;
// As near as the zoom of the page goes, where the camera has none.
const NEAREST = 5;
// The shapes the picture can have: the short side against the long one. `Full` is that of the screen.
const SHAPES = {'4:3': 3 / 4, '16:9': 9 / 16, '1:1': 1};
const FULL = 'Full';
const ALL = [[0, 0], [1, 0], [1, 1], [0, 1]];

const CAMERA = {ideal: 1920};
const wait = time => new Promise(done => setTimeout(done, time));
const frame = () => new Promise(done => requestAnimationFrame(done));
const pairs = flat => [0, 2, 4, 6].map(at => [flat[at], flat[at + 1]]);
const far = (one, two) => Math.max(...one.map(([x, y], at) => Math.hypot(x - two[at][0], y - two[at][1])));
const middle = four => [0, 1].map(side => four.reduce((sum, at) => sum + at[side], 0) / 4);
const area = four => Math.abs(four.reduce((sum, [x, y], at) => {
    const [next, down] = four[(at + 1) % 4];

    return sum + x * down - next * y;
}, 0)) / 2;

// The same corners in the order nearest to `old`: turned paper has no clear first one.
function alike(four, old) {
    if (!old)
        return four;

    return [0, 1, 2, 3].map(by => four.map((_, at) => four[(at + by) % 4]))
        .reduce((best, now) => far(now, old) < far(best, old) ? now : best);
}

// What is on the paper, very small and without its shadows, to know the same page again.
const ACROSS = 24;
const DOWN = 32;

function printOf({data, width, height}, four) {
    const [a, b, c, d] = four;
    const cells = [];

    for (let y = 0; y < DOWN * 3; y += 1) {
        for (let x = 0; x < ACROSS * 3; x += 1) {
            const [u, v] = [0.04 + 0.92 * (x + 0.5) / ACROSS / 3, 0.04 + 0.92 * (y + 0.5) / DOWN / 3];
            const at = side => (a[side] * (1 - u) + b[side] * u) * (1 - v) + (d[side] * (1 - u) + c[side] * u) * v;
            const column = Math.max(0, Math.min(width - 1, Math.round(at(0) * width)));
            const row = Math.max(0, Math.min(height - 1, Math.round(at(1) * height)));
            const cell = Math.floor(y / 3) * ACROSS + Math.floor(x / 3);

            cells[cell] = (cells[cell] ?? 0) + data[(row * width + column) * 4 + 1] / 9;
        }
    }

    // Each against those around it.
    return cells.map((cell, at) => {
        const [x, y] = [at % ACROSS, Math.floor(at / ACROSS)];
        let [sum, many] = [0, 0];

        for (let row = Math.max(0, y - 2); row <= Math.min(DOWN - 1, y + 2); row += 1) {
            for (let column = Math.max(0, x - 2); column <= Math.min(ACROSS - 1, x + 2); column += 1) {
                sum += cells[row * ACROSS + column];
                many += 1;
            }
        }

        return cell * many / (sum + many) - 1;
    });
}

// From 1, the same, to 0 and less.
function sameness(one, two) {
    const long = print => Math.hypot(...print);

    return one.reduce((sum, cell, at) => sum + cell * two[at], 0) / (long(one) * long(two) || 1);
}

// How sharp the writing on the paper is: the largest step from dot to dot beside the whole way from light to
// dark, in three places of it. About 0.4 and more is sharp, under 0.2 is not. `null` when nothing is written there.
// `by` is how many dots of the source one of the camera's is.
const PATCH = 224;
const patch = document.createElement('canvas').getContext('2d', {willReadFrequently: true});

// `left` and `top`: where the part of the source begins that `wide`, `high` and `four` are about.
function sharpness(source, wide, high, four, by = 1, left = 0, top = 0) {
    const [a, b, c, d] = four;
    const size = PATCH * by;
    let [sum, many] = [0, 0];

    Object.assign(patch.canvas, {width: PATCH, height: PATCH});

    for (const [u, v] of [[0.35, 0.25], [0.42, 0.5], [0.35, 0.72]]) {
        const at = side => (a[side] * (1 - u) + b[side] * u) * (1 - v) + (d[side] * (1 - u) + c[side] * u) * v;

        patch.drawImage(source, left + Math.max(0, Math.min(wide - size, at(0) * wide - size / 2)),
            top + Math.max(0, Math.min(high - size, at(1) * high - size / 2)), size, size, 0, 0, PATCH, PATCH);

        const {data} = patch.getImageData(0, 0, PATCH, PATCH);

        for (let y = 1; y < PATCH; y += 3) {
            for (let x = 0; x + 16 < PATCH; x += 6) {
                let [least, most, step, last] = [255, 0, 0, -1];

                for (let on = x; on <= x + 16; on += 1) {
                    const value = data[(y * PATCH + on) * 4 + 1];

                    least = Math.min(least, value);
                    most = Math.max(most, value);
                    step = last < 0 ? 0 : Math.max(step, Math.abs(value - last));
                    last = value;
                }

                if (most - least > 24) {
                    sum += step / (most - least);
                    many += 1;
                }
            }
        }
    }

    return many < 40 ? null : sum / many;
}

// Left, top, right and bottom of what is between the corners.
function around(four) {
    const [across, down] = [0, 1].map(axis => four.map(corner => Math.max(0, Math.min(1, corner[axis]))));

    return [Math.min(...across), Math.min(...down), Math.max(...across), Math.max(...down)];
}

// From a square to these corners, seen in perspective: three times three numbers.
function toCorners([a, b, c, d]) {
    const [one, two] = [[b[0] - c[0], b[1] - c[1]], [d[0] - c[0], d[1] - c[1]]];
    const sum = [a[0] - b[0] + c[0] - d[0], a[1] - b[1] + c[1] - d[1]];
    const all = one[0] * two[1] - two[0] * one[1];
    const g = (sum[0] * two[1] - two[0] * sum[1]) / all;
    const h = (one[0] * sum[1] - sum[0] * one[1]) / all;

    return [b[0] - a[0] + g * b[0], d[0] - a[0] + h * d[0], a[0],
        b[1] - a[1] + g * b[1], d[1] - a[1] + h * d[1], a[1], g, h, 1];
}

// The CSS that moves the corners `from` to the corners `to`.
function seenAs(from, to) {
    const [a, b, c, d, e, f, g, h, i] = toCorners(from);
    const back = [e * i - f * h, c * h - b * i, b * f - c * e, f * g - d * i, a * i - c * g, c * d - a * f,
        d * h - e * g, b * g - a * h, a * e - b * d];
    const there = toCorners(to);
    const all = [0, 1, 2].flatMap(row => [0, 1, 2].map(column =>
        [0, 1, 2].reduce((sum, at) => sum + there[row * 3 + at] * back[at * 3 + column], 0)));
    const [p, q, r, s, t, u, v, w] = all.map(value => value / all[8]);

    return `matrix3d(${[p, s, 0, v, q, t, 0, w, 0, 0, 1, 0, r, u, 0, 1].map(value => value.toFixed(7)).join()})`;
}

// What the button for a code says.
function nameOf(words) {
    const {title, text} = understand(words);

    return ['Link', 'QR code'].includes(title) ? text.slice(0, 80) : title;
}

export const hasCamera = () => Boolean(navigator.mediaDevices?.getUserMedia);

function problem(fault) {
    if (!hasCamera() || ['NotFoundError', 'OverconstrainedError'].includes(fault?.name))
        return 'No camera can be used here.';

    if (['NotAllowedError', 'SecurityError'].includes(fault.name))
        return 'The camera is not allowed. You can allow it for this app in the settings of your phone or browser.';

    if (fault.name === 'NotReadableError')
        return 'Another app is using the camera.';

    return `The camera does not start: ${fault.message}`;
}

// `modes`: some of the names in `MODES`. `taken(picture, corners, mode)` gets a photo as a file or a
// canvas and, when they are known, where the corners are. `found(words, box)` gets the words of a code.
// `about(mode)` says what to point at. `gallery(box)` and `type(box)` are buttons, when they are given.
// `once`: closes with the first photo.
export function camera({modes = ['paper'], taken = null, found = null, about = null, gallery = null, type = null,
    once = false, count = 0, closed = null}) {
    let mode = modes[0];
    let stream = null;
    let track = null;
    let facing = 'environment';
    let torch = false;
    // Not every camera takes photos that are larger than what is on the screen.
    let photos = null;
    let busy = false;
    // Corners as they are and as they are shown, which follows softly.
    let paper = null;
    let shown = null;
    const still = steady();
    const outline = believed();
    // After a photo another page has to come first, else the same would be taken again.
    let fresh = true;
    let before = null;
    let changed = 0;
    // Hands over what was seen, while the photo is not there yet.
    let handOver = null;
    // Whether the last photo was not sharp.
    let blurred = false;
    let code = null;
    let zoom = null;
    // The camera was told once to make this paper sharp.
    let helped = false;

    const video = Object.assign(make('video'), {playsInline: true, muted: true});
    const shape = svg('polygon');
    const drawing = svg('svg', {viewBox: '0 0 1 1', preserveAspectRatio: 'none', 'aria-hidden': 'true'});
    // Lies over the paper: the same picture at the same time, white and without its shadows.
    const sun = make('canvas', 'sun');
    const white = live(sun);
    const lens = make('div', 'lens', video, sun, drawing);
    const hint = make('p', 'hint');
    const seen = make('div', 'seen');
    const zooms = make('div', 'zooms');
    const clear = make('p', 'clear', icon('light'), 'Shadow removed');
    const finder = make('div', 'finder', lens, clear, hint, seen, zooms);
    const light = round('light', 'Light', () => shine(!torch));
    const other = round('sync', 'The other camera', () => {
        facing = facing === 'environment' ? 'user' : 'environment';
        start();
    });
    const auto = chip('Auto', () => {
        setPrefs({autoShot: !app.prefs.autoShot});
        still.clear();
        fresh = true;
        drawAuto();
    });
    const shapes = chip('', () => {
        const all = offered();

        setPrefs({shape: all[(all.indexOf(drawShape()) + 1) % all.length]});
        drawShape();
        paper = shown = null;
        lens.classList.remove('shaded');
        outline.clear();
        still.clear();
    });
    const shutter = button('shutter', '', () => shoot());
    const last = button('last', '', () => box.close());
    const chips = make('div', 'chips');
    const pick = gallery && round('picture', 'Choose pictures', () => gallery(box));
    const glass = make('canvas');
    const pen = glass.getContext('2d', {willReadFrequently: true});
    const whole = make('canvas').getContext('2d', {willReadFrequently: true});
    // Where the paper is on that.
    let onWhole = null;
    let allSeen = null;
    // Since when no paper is there.
    let gone = 0;

    shutter.setAttribute('aria-label', 'Take the photo');
    hint.setAttribute('role', 'status');
    drawing.append(shape);

    const box = wholePage('camera', [make('div', 'top', round('close', 'Close', () => box.close()),
        make('span', 'grow'), light, other, shapes, auto), finder, chips,
    make('div', 'shots', make('span', '', pick), make('span', '', shutter), make('span', '', type
        ? button('', 'Type it', () => type(box)) : last))], {closed() {
        document.removeEventListener('visibilitychange', away);
        stop();
        stopSeeing();
        handOver?.();
        white?.end();
        closed?.(count);
    }});

    const away = () => document.hidden ? stop() : start();
    // Something lies over it.
    const isTop = () => box.open && [...document.querySelectorAll('dialog[open]')].at(-1) === box;

    function drawAuto() {
        auto.classList.toggle('on', app.prefs.autoShot);
        auto.setAttribute('aria-pressed', app.prefs.autoShot);
    }

    function drawMode() {
        chips.replaceChildren(...modes.length > 1 ? modes.map(id => chip(MODES[id], () => {
            mode = id;
            paper = shown = code = null;
            fresh = true;
            outline.clear();
            still.clear();
            drawMode();
        }, id === mode)) : []);
        box.dataset.mode = mode;
        auto.hidden = shapes.hidden = shutter.hidden = mode === 'code';
        seen.replaceChildren();
        tell('');
    }

    function drawLast(from = null, four = null) {
        if (type)
            return;

        last.hidden = !count;

        if (from) {
            const small = make('canvas');
            // Only the paper, about as it will be.
            const [left, top, right, bottom] = four ? around(four) : [0, 0, 1, 1];
            const part = [left * from.width, top * from.height, (right - left) * from.width, (bottom - top) * from.height];
            const by = 96 / Math.min(part[2], part[3]);

            Object.assign(small, {width: part[2] * by, height: part[3] * by});
            small.getContext('2d').drawImage(from, ...part, 0, 0, small.width, small.height);
            last.replaceChildren(small, make('span', '', once ? '' : 'Done'));
            fly(from, four ?? ALL);
        }

        last.querySelector('b')?.remove();
        if (!last.firstChild)
            last.append(make('span', '', 'Done'));

        last.append(make('b', '', `${count}`));
        last.setAttribute('aria-label', `Done, ${count} taken`);
    }

    // The page comes out of the picture, straight, and goes to where the others are.
    function fly(from, four) {
        if (matchMedia('(prefers-reduced-motion: reduce)').matches)
            return;

        const [lies, end] = [lens, last].map(part => part.getBoundingClientRect());
        const page = make('canvas', 'flying');
        const by = 480 / Math.max(from.width, from.height);

        Object.assign(page, {width: from.width * by, height: from.height * by});
        page.getContext('2d').drawImage(from, 0, 0, page.width, page.height);
        Object.assign(page.style, {left: `${lies.left}px`, top: `${lies.top}px`, width: `${lies.width}px`,
            height: `${lies.height}px`, clipPath: `polygon(${four.map(([x, y]) => `${x * 100}% ${y * 100}%`).join()})`});
        box.append(page);

        const start = four.map(([x, y]) => [x * lies.width, y * lies.height]);
        const side = (one, two) => Math.hypot(start[one][0] - start[two][0], start[one][1] - start[two][1]);
        const [wide, high] = [side(0, 1) + side(3, 2), side(0, 3) + side(1, 2)];
        const fits = Math.min(lies.width / wide, lies.height / high) * 0.8;
        const square = (x, y, wide, high) => [[x - wide, y - high], [x + wide, y - high], [x + wide, y + high], [x - wide, y + high]];
        const straight = square(lies.width / 2, lies.height / 2, wide * fits / 2, high * fits / 2);
        const small = square(end.left - lies.left + 21, end.top - lies.top + end.height / 2, 13, 17);
        const soft = part => part * part * (3 - 2 * part);
        const steps = Array.from({length: 25}, (_, at) => {
            const [one, two] = [soft(Math.min(1, at / 10)), soft(Math.max(0, (at - 14) / 10))];

            return {transform: seenAs(start, start.map((_, corner) => [0, 1].map(axis => {
                const lies = start[corner][axis] + (straight[corner][axis] - start[corner][axis]) * one;

                return lies + (small[corner][axis] - lies) * two;
            }))), opacity: 1 - two * 0.3};
        });

        page.animate(steps, {duration: 680}).finished.finally(() => page.remove());
    }

    const tell = text => {
        if (hint.textContent !== text)
            hint.textContent = text;
    };

    function stop() {
        stream?.getTracks().forEach(track => track.stop());
        stream = track = null;
        video.srcObject = null;
    }

    let starting = 0;

    async function start() {
        const turn = starting += 1;

        stop();
        torch = false;
        paper = shown = zoom = null;
        drawZooms();
        finder.classList.remove('without');
        light.hidden = other.hidden = true;

        try {
            if (!hasCamera())
                throw new Error('none');

            const got = await navigator.mediaDevices.getUserMedia({audio: false,
                video: {facingMode: {ideal: facing}, width: CAMERA, height: {ideal: 1440}}});

            if (turn !== starting || !box.open || document.hidden) {
                got.getTracks().forEach(track => track.stop());
                return;
            }

            stream = got;
            track = got.getVideoTracks()[0];
            track.addEventListener('ended', () => stream === got && fail(new Error('it was stopped')));
            video.srcObject = got;
            await video.play();

            const can = track.getCapabilities?.() ?? {};

            light.hidden = !can.torch;
            light.classList.remove('on');
            // Not every browser lets a page zoom with the camera: then only the middle of the picture is used.
            zoom = can.zoom?.max > can.zoom?.min ? {...can.zoom, now: track.getSettings().zoom ?? can.zoom.min}
                : {min: 1, max: NEAREST, now: 1, isOurs: true};
            video.style.transform = '';
            other.hidden = (await navigator.mediaDevices.enumerateDevices())
                .filter(({kind}) => kind === 'videoinput').length < 2;
            photos = photosOf(track);
            drawZooms();
            still.clear();
            watch(got);
            follow(got);
        } catch (fault) {
            if (turn === starting && box.open && fault.name !== 'AbortError')
                fail(fault);
        }
    }

    function fail(fault) {
        stop();
        finder.classList.add('without');
        tell(`${problem(fault)}${pick ? ' You can choose pictures instead.' : ''}`);
        seen.replaceChildren(button('chip on', 'Try again', start));
    }

    function zoomTo(to) {
        const old = zoom.now;

        zoom.now = Math.max(zoom.min, Math.min(zoom.max, to));

        if (zoom.isOurs)
            video.style.transform = zoom.now > 1 ? `scale(${zoom.now})` : '';
        else
            track?.applyConstraints({advanced: [{zoom: zoom.now}]}).catch(() => {});

        // The outline goes with the paper until it is looked at again.
        const nearer = four => four?.map(at => at.map(side => 0.5 + (side - 0.5) * zoom.now / old)) ?? null;

        [paper, shown] = [nearer(paper), nearer(shown)];
        lens.classList.remove('shaded');
        drawZooms();
    }

    // The part of the picture that is used: left, top, width and height. All of it, until a shape is chosen.
    // `isWhole`: as if none was.
    function part(wide, high, isWhole = false) {
        const by = zoom?.isOurs ? zoom.now : 1;

        if (isWhole)
            return [(wide - wide / by) / 2, (high - high / by) / 2, wide / by, high / by];

        const short = SHAPES[app.prefs.shape];
        const isFull = app.prefs.shape && !offered().includes(app.prefs.shape) || app.prefs.shape === FULL;
        const shape = isFull ? box.clientWidth / box.clientHeight : !short ? wide / high : wide > high ? 1 / short : short;
        const [across, down] = [Math.min(wide, high * shape) / by, Math.min(high, wide / shape) / by];

        return [(wide - across) / 2, (high - down) / 2, across, down];
    }

    const seenPart = isWhole => part(video.videoWidth || 3, video.videoHeight || 4, isWhole);

    // On an upright screen only those that go from side to side.
    const offered = () => [...Object.keys(SHAPES).filter(name => box.clientWidth > box.clientHeight
        || box.clientHeight * SHAPES[name] >= box.clientWidth - 1), FULL];

    // The picture is as wide as the screen. Where it is too high for the place between the buttons, they lie on it.
    function drawShape() {
        const [,, wide, high] = seenPart();
        const [all, free] = [box, finder].map(part => part.getBoundingClientRect());
        const width = Math.min(all.width, all.height * wide / high);
        const height = width * high / wide;
        const under = all.bottom - free.top;
        const top = height <= free.height ? (free.height - height) / 2 : Math.max(all.top - free.top, Math.min(0, under - height));

        Object.assign(lens.style, {width: `${width}px`, height: `${height}px`, top: `${top}px`, left: `${(all.width - width) / 2}px`});
        box.classList.toggle('on-picture', height > free.height + 1);
        // So much is free under a low picture: what lies on it goes up with it.
        finder.style.setProperty('--low', `${Math.max(0, free.height - top - height)}px`);

        const now = Math.min(wide, high) / Math.max(wide, high);
        const near = Object.keys(SHAPES).reduce((best, one) =>
            Math.abs(SHAPES[one] - now) < Math.abs(SHAPES[best] - now) ? one : best);
        const name = !app.prefs.shape ? near : offered().includes(app.prefs.shape) ? app.prefs.shape : FULL;

        if (shapes.textContent !== name) {
            shapes.textContent = name;
            shapes.setAttribute('aria-label', `Shape of the picture: ${name}`);
        }

        return name;
    }

    // Like on the phone's own camera; below 1 is the wide lens, where there is one.
    function drawZooms() {
        const all = zoom ? [zoom.min < 0.9 && zoom.min, 1, 2, 5].filter(by => by && by >= zoom.min && by <= zoom.max) : [];
        const on = all.findLast(by => by <= zoom.now + 0.05);
        const say = by => `${Number(by.toFixed(1))}`.replace(/^0/, '');

        zooms.hidden = all.length < 2;
        finder.classList.toggle('zooms-too', !zooms.hidden);
        zooms.style.setProperty('--turned', Math.log2(zoom?.now ?? 1));

        if (zooms.hidden)
            return;

        // The same buttons stay, as a finger may be on them.
        if (zooms.childElementCount !== all.length)
            zooms.replaceChildren(...all.map(by => button('', '', () => !turned && zoomTo(by))));

        all.forEach((by, at) => {
            const one = zooms.children[at];

            one.textContent = by === on ? `${say(zoom.now)}\u00d7` : say(by);
            one.setAttribute('aria-label', `Zoom ${say(by)} times`);
            one.setAttribute('aria-pressed', by === on);
        });
    }

    // A finger that goes over the buttons turns the zoom like a wheel.
    let wheel = null;
    let turned = false;

    zooms.addEventListener('pointerdown', event => {
        wheel = {x: event.clientX, from: zoom.now};
        turned = false;
        event.stopPropagation();
    });
    zooms.addEventListener('pointermove', event => {
        if (!wheel || !turned && Math.abs(event.clientX - wheel.x) < 8)
            return;

        if (!turned) {
            turned = true;
            zooms.setPointerCapture(event.pointerId);
            finder.classList.add('wheeling');
        }

        zoomTo(wheel.from * 2 ** ((wheel.x - event.clientX) / 70));
    });

    for (const end of ['pointerup', 'pointercancel']) {
        zooms.addEventListener(end, () => {
            wheel = null;
            finder.classList.remove('wheeling');
        });
    }

    async function shine(on) {
        try {
            await track?.applyConstraints({advanced: [{torch: on}]});
            torch = on;
            light.classList.toggle('on', on);
        } catch {
            light.hidden = true;
        }
    }

    // What is seen now, at most so large.
    function grab(largest) {
        const from = seenPart();
        const [,, wide, high] = from;
        const by = Math.min(1, largest / Math.max(wide, high, 1));
        const size = [Math.round(wide * by), Math.round(high * by)];

        if (!size[0] || !size[1])
            return null;

        Object.assign(glass, {width: size[0], height: size[1]});
        pen.drawImage(video, ...from, 0, 0, ...size);
        return [pen.getImageData(0, 0, ...size).data, ...size];
    }

    // All the camera sees, when the shape shows less of it: there the edges of the paper are, also those that are
    // not in sight. Then what is seen, taken from it. `null` when it shows all.
    function grabAll() {
        const [from, all] = [seenPart(), seenPart(true)];

        if (`${from}` === `${all}`)
            return null;

        const by = Math.min(1, SMALL / Math.max(all[2], all[3], 1));
        const near = Math.min(1, SMALL / Math.max(from[2], from[3], 1));

        Object.assign(whole.canvas, {width: Math.round(all[2] * by), height: Math.round(all[3] * by)});
        whole.drawImage(video, ...all, 0, 0, whole.canvas.width, whole.canvas.height);
        Object.assign(glass, {width: Math.round(from[2] * near), height: Math.round(from[3] * near)});
        pen.drawImage(whole.canvas, (from[0] - all[0]) * by, (from[1] - all[1]) * by, from[2] * by, from[3] * by,
            0, 0, glass.width, glass.height);

        const got = canvas => [canvas.getContext('2d').getImageData(0, 0, canvas.width, canvas.height).data, canvas.width, canvas.height];

        return {all: got(whole.canvas), seen: got(glass), part: [(from[0] - all[0]) / all[2], (from[1] - all[1]) / all[3],
            from[2] / all[2], from[3] / all[3]]};
    }

    // Look again and again, as fast as the phone can.
    async function watch(mine) {
        let codes = 0;
        let rest = CODES_EACH;

        while (stream === mine) {
            await frame();

            if (busy || !isTop() || video.readyState < 2) {
                await wait(80);
                still.clear();
                continue;
            }

            try {
                const now = performance.now();

                drawShape();

                if (mode !== 'code') {
                    const was = `${seenPart()}`;

                    // Where it was says which of the shapes there is the paper.
                    const large = grabAll();
                    const [light, corners, shade, all] = large
                        ? await see('look', ...large.seen, paper && onWhole || [], large.all, large.part)
                        : await see('look', ...grab(SMALL), paper?.flat() ?? []);

                    // Meanwhile it was zoomed or got another shape: that is somewhere else now.
                    if (stream !== mine || mode === 'code' || `${seenPart()}` !== was)
                        continue;

                    allSeen = large && {data: large.all[0], width: large.all[1], height: large.all[2]};
                    onWhole = all ?? (paper && large ? onWhole : null);

                    if (!busy)
                        judge(light, corners.length ? pairs(corners) : null);

                    lighten(shade);
                }

                // Not while a page is about to be taken.
                if (found && (mode === 'code' || now - codes > rest && !shares)) {
                    const from = performance.now();

                    read(await see('code', ...grab(FINE), mode === 'code'), mine);
                    codes = performance.now();
                    rest = Math.max(CODES_EACH, (codes - from) * CODES_REST);
                }

                // It can rest a little: the phone stays cool.
                await wait(mode === 'code' ? 120 : 30);
            } catch (fault) {
                if (stream === mine)
                    fail(fault);
            }
        }
    }

    // What was looked at and where the page is on it: all of the page, also when the shape shows less.
    const pageSeen = () => allSeen && (onWhole || !paper) ? {view: allSeen, four: onWhole && pairs(onWhole)}
        : {view: pen.getImageData(0, 0, glass.width, glass.height), four: paper};

    // Is it surely the page that was taken last?
    function isSame() {
        if (!before || before.isAway)
            return false;

        const {view, four} = pageSeen();
        const print = printOf(view, four);

        return BESIDE.some(x => BESIDE.some(y =>
            sameness(printOf(before.view, before.four.map(at => [at[0] + x, at[1] + y])), print) > SAME_STILL));
    }

    // Is another page there than the one that was taken last? Without any paper: is it gone from where it
    // was? Then the next one is new, even when it looks the same. The glass still has what was looked at.
    function isOther() {
        const {view: now, four} = pageSeen();

        if (!before)
            return true;

        // A hand moves a little: it is the same picture when it is so beside its place.
        if (!paper)
            return NEARBY.every(x => NEARBY.every(y =>
                sameness(before.all, printOf(now, ALL.map(at => [at[0] + x, at[1] + y]))) < SAME_NEARBY));

        const print = printOf(now, four);

        return sameness(before.page, print) < SAME && NEARBY.every(x => NEARBY.every(y =>
            sameness(printOf(before.view, four.map(at => [at[0] + x, at[1] + y])), print) < SAME_WRITING));
    }

    // How light the paper is now. `whiten` takes that away from every picture that comes.
    function lighten([share, dots]) {
        // A little shade in a corner goes without a word.
        finder.classList.toggle('shaded', share > 8);

        if (!dots)
            return;

        if (!white)
            return;

        white.light(new ImageData(dots, glass.width, glass.height));
        lens.classList.add('shaded');
    }

    function sharpSeen(four) {
        const [left, top, wide, high] = seenPart();

        return sharpness(video, wide, high, four, 1, left, top);
    }

    // `from` is when the page was first seen to run out of the picture, `at` when it was last.
    let cutting = null;
    // How much of the time the page was held still.
    let shares = 0;
    // How sharp its writing was then.
    let seenSharp = 0;

    function judge(bright, four) {
        const now = performance.now();

        const {four: likely, sure} = outline.look(now, four && alike(four, paper));

        paper = likely;

        const isElse = Boolean(before) && (!fresh || !paper) && isOther();

        gone = paper || !isElse ? 0 : gone || now;

        if (gone && now - gone > AWAY)
            before.isAway = true;

        if (!fresh && (isElse || !before)) {
            changed ||= now;
            fresh = now - changed > (paper ? OTHER : GONE);
        } else {
            changed = 0;
        }

        const small = paper && area(paper) < (mode === 'card' ? 0.06 : 0.16);
        const ready = paper && !small && fresh && bright >= DARK;
        const held = still.look(now, fresh && sure ? paper : null);
        const cut = ready && isCut(paper);

        if (!fresh || cutting && now - cutting.at > CUT_GONE)
            cutting = null;

        if (cut)
            cutting = {from: cutting?.from ?? now, at: now};

        const waits = cut && now - cutting.from < CUT;
        const share = app.prefs.autoShot && ready ? Math.min(held, waits ? 0.9 : 1) : 0;
        const sharp = share > 0.35 ? sharpSeen(paper) : null;

        shares = share;
        seenSharp = sharp ?? 0;

        const isSharp = share > 0.35 && still.isSharp(now, sharp);

        if (!still.since(now))
            helped = false;
        else if (!helped && share === 1 && !isSharp && still.since(now) > HELP && (sharp ?? 0) < SHARP) {
            helped = true;
            sharpen(middle(paper));
        }

        shutter.style.setProperty('--share', isSharp ? share : Math.min(share, 0.9));
        shape.classList.toggle('ready', Boolean(ready));

        if (bright < DARK)
            tell(light.hidden ? 'It is dark here' : 'It is dark here: turn on the light');
        else if (!paper)
            tell(about?.(mode) ?? 'Point at the paper, with all four corners in sight');
        else if (small)
            tell('Closer');
        else if (!fresh)
            tell(mode === 'card' ? about?.(mode) ?? '' : blurred ? 'Not sharp. Tap to take it again' : 'Taken. Show the next page');
        else if (cut)
            tell('Move back a little');
        else if (share === 1 && !isSharp)
            tell('Getting sharp');
        else
            tell(app.prefs.autoShot ? 'Hold still' : 'Tap to take it');

        if (share === 1 && isSharp) {
            if (isSame()) {
                fresh = false;
                changed = 0;
            } else {
                shoot();
            }
        }
    }

    function read(got, mine) {
        const now = performance.now();

        if (stream !== mine || !box.open)
            return;

        if (!got) {
            if (code && now - code.at > 2500) {
                code = null;
                seen.replaceChildren();
            }

            if (mode === 'code') {
                paper = null;
                tell(about?.(mode) ?? 'Point at a QR code');
            }

            return;
        }

        const known = code?.words === got.words;

        code = {words: got.words, at: now};

        if (mode === 'code') {
            paper = alike(pairs(got.corners), paper);
            shape.classList.add('ready');

            if (!known)
                found(got.words, box);
        } else if (!known) {
            seen.replaceChildren(button('chip on', nameOf(got.words), () => found(got.words, box)));
        }
    }

    function whiten() {
        if (!white || !shown || !lens.classList.contains('shaded') || video.readyState < 2)
            return;

        const by = Math.min(1, DRAWN / Math.max(lens.clientWidth, lens.clientHeight, 1) / devicePixelRatio) * devicePixelRatio;
        const [width, height] = [lens.clientWidth, lens.clientHeight].map(side => Math.round(side * by));

        if (sun.width !== width || sun.height !== height)
            Object.assign(sun, {width, height});

        white.draw(video, seenPart(), shown);
    }

    // The outline goes softly to where the paper is.
    async function follow(mine) {
        let drawn = '';
        let at = -1;

        while (stream === mine) {
            await frame();

            if (paper) {
                shown = shown ? alike(paper, shown).map(([x, y], at) => [shown[at][0] + (x - shown[at][0]) * 0.35,
                    shown[at][1] + (y - shown[at][1]) * 0.35]) : paper;

                const points = shown.flat().map(at => at.toFixed(4)).join(' ');

                // Drawing the same again costs a slow phone what it needs for looking.
                if (points !== drawn) {
                    shape.setAttribute('points', points);
                    drawn = points;
                }
            } else {
                shown = null;
            }

            // Once for each picture of the camera.
            if (paper && video.currentTime !== at) {
                at = video.currentTime;
                whiten();
            }

            if (lens.classList.contains('on') !== Boolean(paper))
                lens.classList.toggle('on', Boolean(paper));
        }
    }

    // How large its photos are, asked once: it takes a while. `null` when it takes none.
    async function photosOf(track) {
        if (!window.ImageCapture)
            return null;

        try {
            const taking = new ImageCapture(track);
            const {imageWidth} = await Promise.race([taking.getPhotoCapabilities(), wait(1500).then(() => ({}))]);

            return {taking, size: imageWidth?.max ? {imageWidth: Math.min(imageWidth.max, 4000)} : {}};
        } catch {
            return null;
        }
    }

    // As large as the camera can. Not with the light on: taking a photo would turn it off.
    async function photograph() {
        const isEnough = Math.min(video.videoWidth, video.videoHeight) >= ENOUGH;
        const how = !torch && !(app.prefs.slowPhotos && isEnough) && await photos;

        if (!how)
            return null;

        const from = performance.now();

        try {
            const photo = await Promise.race([how.taking.takePhoto(how.size), wait(4000)]);

            if (performance.now() - from > SLOW)
                setPrefs({slowPhotos: true});

            if (photo?.size)
                return photo;
        } catch {
            // Some cameras only have what is on the screen.
        }

        photos = null;
        return null;
    }

    // What was seen, out of the whole photo: it can be nearer, or have another shape.
    async function partOf(photo) {
        const picture = await createImageBitmap(photo);
        const from = part(picture.width, picture.height);
        const out = make('canvas');

        Object.assign(out, {width: Math.round(from[2]), height: Math.round(from[3])});
        out.getContext('2d').drawImage(picture, ...from, 0, 0, out.width, out.height);
        picture.close();
        return out;
    }

    async function shoot() {
        if (busy || !stream || !video.videoWidth)
            return;

        busy = true;
        shutter.style.setProperty('--share', 0);
        finder.classList.remove('flash');
        void finder.offsetWidth;
        finder.classList.add('flash');
        native.tick();

        try {
            const now = make('canvas');
            const four = paper;
            const corners = four?.flat() ?? null;
            // From when the outline was found, not from now: a hand moves.
            const page = paper && pageSeen();

            const from = seenPart();

            Object.assign(now, {width: Math.round(from[2]), height: Math.round(from[3])});

            // A hand moves between the look and the photo: the sharpest of the next few pictures is it.
            let live = null;

            for (let turn = 0; turn < TURNS; turn += 1) {
                if (turn)
                    await wait(50);

                if (!stream || !box.open)
                    return;

                const sharp = four && sharpSeen(four);

                if (!turn || sharp > live) {
                    now.getContext('2d').drawImage(video, ...from, 0, 0, now.width, now.height);
                    live = sharp;
                }

                if (sharp === null || live >= Math.max(SHARP, seenSharp * 0.9))
                    break;
            }

            blurred = live !== null && live < SHARP * 0.8;
            // It counts at once: a photo can take its time.
            count += 1;
            fresh = false;
            changed = 0;
            before = page && {...page, page: printOf(page.view, page.four), all: printOf(page.view, ALL)};
            // White, as it will be.
            whiten();
            drawLast(four && white && lens.classList.contains('shaded') ? sun : now, four);

            const mine = mode;

            handOver = (picture = now) => {
                handOver = null;
                taken(picture, corners, mine);
            };

            let photo = await photograph();

            if (photo && (from[0] || from[1]))
                photo = await partOf(photo);

            // Taking the photo can move the lens or the hand: then what was seen is better.
            if (photo && live && handOver) {
                const picture = await createImageBitmap(photo);
                const took = sharpness(picture, picture.width, picture.height, four, picture.width / now.width);

                picture.close();

                if (took !== null && took < live * 0.8 && Math.min(video.videoWidth, video.videoHeight) >= 1000)
                    photo = null;
                else if (took !== null)
                    blurred = took < SHARP * 0.8;
            }

            handOver?.(photo ?? now);

            if (once)
                box.close();
        } catch (fault) {
            tell(`Not taken: ${fault.message}`);
        } finally {
            busy = false;
            outline.clear();
            still.clear();
        }
    }

    // Two fingers zoom; a tap makes it sharp there.
    const fingers = new Map();
    let apart = 0;

    finder.addEventListener('pointerdown', event => {
        fingers.set(event.pointerId, [event.clientX, event.clientY]);
        apart = 0;

        if (fingers.size === 1 && event.target.closest('.lens'))
            focus(event);
    });
    finder.addEventListener('pointermove', event => {
        if (!fingers.has(event.pointerId))
            return;

        fingers.set(event.pointerId, [event.clientX, event.clientY]);

        if (fingers.size !== 2 || !zoom)
            return;

        const [[x, y], [right, down]] = [...fingers.values()];
        const now = Math.hypot(x - right, y - down);

        if (apart) {
            zoomTo(zoom.now * now / apart);
        }

        apart = now;
    });

    for (const end of ['pointerup', 'pointercancel', 'pointerleave'])
        finder.addEventListener(end, event => fingers.delete(event.pointerId));

    function focus(event) {
        const {left, top, width, height} = lens.getBoundingClientRect();

        sharpen([(event.clientX - left) / width, (event.clientY - top) / height]);
    }

    // Sharp and light enough there, then again by itself.
    async function sharpen([x, y]) {
        const can = track?.getCapabilities?.() ?? {};

        if (!can.focusMode?.includes('single-shot') || !('pointsOfInterest' in can))
            return;

        const ring = make('i', 'ring');

        ring.style.left = `${x * 100}%`;
        ring.style.top = `${y * 100}%`;
        lens.append(ring);
        setTimeout(() => ring.remove(), 900);

        const mine = track;

        try {
            const [left, top, wide, high] = seenPart();
            const at = {x: (left + x * wide) / video.videoWidth, y: (top + y * high) / video.videoHeight};

            await mine.applyConstraints({advanced: [{pointsOfInterest: [at], focusMode: 'single-shot'}]});
            await wait(4000);

            if (track === mine && can.focusMode.includes('continuous'))
                await mine.applyConstraints({advanced: [{focusMode: 'continuous'}]});
        } catch {
            // It stays as it is.
        }
    }

    new ResizeObserver(drawShape).observe(finder);
    document.addEventListener('visibilitychange', away);
    drawAuto();
    drawShape();
    drawMode();
    drawLast();
    tell('Starting the camera\u2026');
    start();
    return box;
}
