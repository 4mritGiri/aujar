// The camera, inside the page: it shows where the paper is while you point at it, takes the photo by
// itself when you hold still, and reads QR codes. Each picture is looked at here and nowhere else.

import {understand} from './code.js';
import {wholePage, work} from './paper.js';
import {app, setPrefs} from './store.js';
import {button, chip, make, round, svg, icon} from './ui.js';

const MODES = {paper: 'Paper', card: 'ID card', code: 'QR code'};
// Dots along the longer side, for the paper and for codes.
const SMALL = 384;
const FINE = 960;
// Looks for codes beside the paper, not at every look.
const CODES_EACH = 450;
// So long it is held still.
const STILL = 900;
const DARK = 42;
// More alike than that: the same page. Another one has to be there this long.
const SAME = 0.45;
const OTHER = 400;
const GONE = 120;
// So sharp it has to be to be taken by itself, unless it does not get better for so long.
const SHARP = 0.25;
const PATIENCE = 3500;
// The same for paper without any writing to see: it is empty, or very blurred.
const BLANK = 1500;
const ALL = [[0, 0], [1, 0], [1, 1], [0, 1]];

const CAMERA = {ideal: 1920};
const wait = time => new Promise(done => setTimeout(done, time));
const frame = () => new Promise(done => requestAnimationFrame(done));
const pairs = flat => [0, 2, 4, 6].map(at => [flat[at], flat[at + 1]]);
const far = (one, two) => Math.max(...one.map(([x, y], at) => Math.hypot(x - two[at][0], y - two[at][1])));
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

function sharpness(source, wide, high, four, by = 1) {
    const [a, b, c, d] = four;
    const size = PATCH * by;
    let [sum, many] = [0, 0];

    Object.assign(patch.canvas, {width: PATCH, height: PATCH});

    for (const [u, v] of [[0.35, 0.25], [0.42, 0.5], [0.35, 0.72]]) {
        const at = side => (a[side] * (1 - u) + b[side] * u) * (1 - v) + (d[side] * (1 - u) + c[side] * u) * v;

        patch.drawImage(source, Math.max(0, Math.min(wide - size, at(0) * wide - size / 2)),
            Math.max(0, Math.min(high - size, at(1) * high - size / 2)), size, size, 0, 0, PATCH, PATCH);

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
    let still = true;
    let busy = false;
    // Corners as they are and as they are shown, which follows softly.
    let paper = null;
    let shown = null;
    let since = 0;
    // After a photo another page has to come first, else the same would be taken again.
    let fresh = true;
    let before = null;
    let changed = 0;
    // How sharp it was lately, and whether the last photo was not.
    let sharps = [];
    let blurred = false;
    let code = null;
    let zoom = null;

    const video = Object.assign(make('video'), {playsInline: true, muted: true});
    const shape = svg('polygon');
    const drawing = svg('svg', {viewBox: '0 0 1 1', preserveAspectRatio: 'none', 'aria-hidden': 'true'});
    // Lies over the paper and takes its shadow away: see `shade` in the pdf crate.
    const sun = make('canvas', 'sun');
    const lens = make('div', 'lens', video, sun, drawing);
    const hint = make('p', 'hint');
    const seen = make('div', 'seen');
    const clear = make('p', 'clear', icon('light'), 'Shadow removed');
    const finder = make('div', 'finder', lens, clear, hint, seen);
    const light = round('light', 'Light', () => shine(!torch));
    const other = round('sync', 'The other camera', () => {
        facing = facing === 'environment' ? 'user' : 'environment';
        start();
    });
    const auto = chip('Auto', () => {
        setPrefs({autoShot: !app.prefs.autoShot});
        since = performance.now();
        fresh = true;
        drawAuto();
    });
    const shutter = button('shutter', '', () => shoot());
    const last = button('last', '', () => box.close());
    const chips = make('div', 'chips');
    const pick = gallery && round('picture', 'Choose pictures', () => gallery(box));
    const glass = make('canvas');
    const pen = glass.getContext('2d', {willReadFrequently: true});

    shutter.setAttribute('aria-label', 'Take the photo');
    hint.setAttribute('role', 'status');
    drawing.append(shape);

    const box = wholePage('camera', [make('div', 'top', round('close', 'Close', () => box.close()),
        make('span', 'grow'), light, other, auto), finder, chips,
    make('div', 'shots', make('span', '', pick), make('span', '', shutter), make('span', '', type
        ? button('', 'Type it', () => type(box)) : last))], {closed() {
        document.removeEventListener('visibilitychange', away);
        stop();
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
            drawMode();
        }, id === mode)) : []);
        box.dataset.mode = mode;
        auto.hidden = shutter.hidden = mode === 'code';
        seen.replaceChildren();
        tell('');
    }

    function drawLast(from = null) {
        if (type)
            return;

        last.hidden = !count;

        if (from) {
            const small = make('canvas');
            const by = 96 / Math.min(from.width, from.height);

            Object.assign(small, {width: from.width * by, height: from.height * by});
            small.getContext('2d').drawImage(from, 0, 0, small.width, small.height);
            last.replaceChildren(small, make('span', '', once ? '' : 'Done'));
            fly(from);
        }

        last.querySelector('b')?.remove();
        if (!last.firstChild)
            last.append(make('span', '', 'Done'));

        last.append(make('b', '', `${count}`));
        last.setAttribute('aria-label', `Done, ${count} taken`);
    }

    // The page goes to where the others are.
    function fly(from) {
        if (matchMedia('(prefers-reduced-motion: reduce)').matches)
            return;

        const [start, end] = [lens, last].map(part => part.getBoundingClientRect());
        const page = make('canvas', 'flying');
        const by = 360 / Math.max(from.width, from.height);

        Object.assign(page, {width: from.width * by, height: from.height * by});
        page.getContext('2d').drawImage(from, 0, 0, page.width, page.height);
        Object.assign(page.style, {left: `${start.left}px`, top: `${start.top}px`, width: `${start.width}px`,
            height: `${start.height}px`});
        box.append(page);

        const move = `translate(${end.left - start.left}px, ${end.top - start.top}px) scale(${40 / start.width})`;

        page.animate([{transform: 'none', opacity: 1}, {transform: move, opacity: 0.6}],
            {duration: 420, easing: 'cubic-bezier(.4, 0, .2, 1)'}).finished.finally(() => page.remove());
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
        paper = shown = null;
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
            zoom = can.zoom?.max > can.zoom?.min ? {...can.zoom, now: track.getSettings().zoom ?? can.zoom.min} : null;
            other.hidden = (await navigator.mediaDevices.enumerateDevices())
                .filter(({kind}) => kind === 'videoinput').length < 2;
            since = performance.now();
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
        const {videoWidth: wide, videoHeight: high} = video;
        const by = Math.min(1, largest / Math.max(wide, high, 1));
        const size = [Math.round(wide * by), Math.round(high * by)];

        if (!size[0] || !size[1])
            return null;

        Object.assign(glass, {width: size[0], height: size[1]});
        pen.drawImage(video, 0, 0, ...size);
        return [pen.getImageData(0, 0, ...size).data, ...size];
    }

    // Look again and again, as fast as the phone can.
    async function watch(mine) {
        let codes = 0;

        while (stream === mine) {
            await frame();

            if (busy || !isTop() || video.readyState < 2) {
                await wait(80);
                since = performance.now();
                continue;
            }

            try {
                const now = performance.now();

                lens.style.setProperty('--shape', video.videoWidth / video.videoHeight);

                if (mode !== 'code') {
                    const [bright, corners, shade] = await work('look', ...grab(SMALL));

                    if (stream === mine && mode !== 'code' && !busy)
                        judge(bright, corners.length ? pairs(corners) : null);

                    lighten(stream === mine && mode !== 'code' ? shade : []);
                }

                if (found && (mode === 'code' || now - codes > CODES_EACH)) {
                    codes = now;
                    read(await work('code', ...grab(FINE)), mine);
                }

                // It can rest a little: the phone stays cool.
                await wait(mode === 'code' ? 120 : 30);
            } catch (fault) {
                if (stream === mine)
                    fail(fault);
            }
        }
    }

    // Is another page there than the one that was taken last? Without any paper: is it gone from where it
    // was? Then the next one is new, even when it looks the same. The glass still has what was looked at.
    function isOther() {
        const now = pen.getImageData(0, 0, glass.width, glass.height);

        return !before || sameness(paper ? before.page : before.all, printOf(now, paper ?? ALL)) < SAME;
    }

    function lighten([wide, high, share, ...dots]) {
        lens.classList.toggle('shaded', Boolean(wide));
        // A little shade in a corner goes without a word.
        finder.classList.toggle('shaded', share > 8);

        if (!wide)
            return;

        if (sun.width !== wide || sun.height !== high)
            Object.assign(sun, {width: wide, height: high});

        sun.getContext('2d').putImageData(new ImageData(new Uint8ClampedArray(dots), wide, high), 0, 0);
    }

    // Sharp enough, and no longer changing.
    function getsSharp(now) {
        const sharp = sharpness(video, video.videoWidth, video.videoHeight, paper);

        if (now - since > STILL + (sharp === null ? BLANK : PATIENCE))
            return true;

        if (sharp === null) {
            sharps = [];
            return false;
        }

        sharps = [...sharps.filter(({at}) => now - at < 500), {at: now, sharp}];

        const all = sharps.map(one => one.sharp);

        return all.length > 2 && sharp >= SHARP && Math.min(...all) > Math.max(...all) * 0.85;
    }

    function judge(bright, four) {
        const now = performance.now();
        const old = paper;

        paper = four && alike(four, old);

        // One corner may jump, where the page is round or something dark lies beside it.
        const moved = paper && old
            ? paper.map(([x, y], at) => Math.hypot(x - old[at][0], y - old[at][1])).sort((one, two) => one - two)[2] : 1;

        if (!fresh && isOther()) {
            changed ||= now;
            fresh = now - changed > (paper ? OTHER : GONE);
        } else {
            changed = 0;
        }

        if (moved > 0.015)
            since = now;

        const small = paper && area(paper) < (mode === 'card' ? 0.06 : 0.16);
        const ready = paper && !small && fresh && bright >= DARK;
        const share = app.prefs.autoShot && ready ? Math.min(1, (now - since) / STILL) : 0;

        // The camera may still be looking for the right distance.
        const isSharp = share > 0.35 && getsSharp(now);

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
        else if (share === 1 && !isSharp)
            tell('Getting sharp');
        else
            tell(app.prefs.autoShot ? 'Hold still' : 'Tap to take it');

        if (share === 1 && isSharp)
            shoot();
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

    // The outline goes softly to where the paper is.
    async function follow(mine) {
        while (stream === mine) {
            await frame();

            if (paper) {
                shown = shown ? alike(paper, shown).map(([x, y], at) => [shown[at][0] + (x - shown[at][0]) * 0.35,
                    shown[at][1] + (y - shown[at][1]) * 0.35]) : paper;
                shape.setAttribute('points', shown.flat().join(' '));
                sun.style.clipPath = `polygon(${shown.map(([x, y]) => `${x * 100}% ${y * 100}%`).join()})`;
            } else {
                shown = null;
            }

            lens.classList.toggle('on', Boolean(paper));
        }
    }

    // As large as the camera can. Not with the light on: taking a photo would turn it off.
    async function photograph() {
        if (window.ImageCapture && still && !torch) {
            try {
                const taking = new ImageCapture(track);
                const {imageWidth} = await Promise.race([taking.getPhotoCapabilities(), wait(1500).then(() => ({}))]);
                const photo = await Promise.race([
                    taking.takePhoto(imageWidth?.max ? {imageWidth: Math.min(imageWidth.max, 4000)} : {}), wait(4000)]);

                if (photo?.size)
                    return photo;
            } catch {
                // Some cameras only have what is on the screen.
            }

            still = false;
        }

        return null;
    }

    async function shoot() {
        if (busy || !stream || !video.videoWidth)
            return;

        busy = true;
        shutter.style.setProperty('--share', 0);
        finder.classList.remove('flash');
        void finder.offsetWidth;
        finder.classList.add('flash');

        try {
            const now = make('canvas');
            const four = paper;
            const corners = four?.flat() ?? null;
            const small = paper && grab(SMALL);
            const view = small && {data: small[0], width: small[1], height: small[2]};

            Object.assign(now, {width: video.videoWidth, height: video.videoHeight});
            now.getContext('2d').drawImage(video, 0, 0);

            let photo = await photograph();

            if (!box.open)
                return;

            const live = four && sharpness(now, now.width, now.height, four);

            blurred = live !== null && live < SHARP * 0.8;

            // Taking the photo can move the lens or the hand: then what was seen is better.
            if (photo && live) {
                const picture = await createImageBitmap(photo);
                const took = sharpness(picture, picture.width, picture.height, four, picture.width / now.width);

                picture.close();

                if (took !== null && took < live * 0.8 && Math.min(now.width, now.height) >= 1000)
                    photo = null;
                else if (took !== null)
                    blurred = took < SHARP * 0.8;
            }

            count += 1;
            fresh = false;
            changed = 0;
            before = view && {page: printOf(view, four), all: printOf(view, ALL)};
            drawLast(now);
            taken(photo ?? now, corners, mode);

            if (once)
                box.close();
        } catch (fault) {
            tell(`Not taken: ${fault.message}`);
        } finally {
            busy = false;
            since = performance.now();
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
            zoom.now = Math.max(zoom.min, Math.min(zoom.max, zoom.now * now / apart));
            track?.applyConstraints({advanced: [{zoom: zoom.now}]}).catch(() => {});
        }

        apart = now;
    });

    for (const end of ['pointerup', 'pointercancel', 'pointerleave'])
        finder.addEventListener(end, event => fingers.delete(event.pointerId));

    async function focus(event) {
        const can = track?.getCapabilities?.() ?? {};

        if (!can.focusMode?.includes('single-shot') || !('pointsOfInterest' in can))
            return;

        const {left, top, width, height} = lens.getBoundingClientRect();
        const ring = make('i', 'ring');
        const at = {x: (event.clientX - left) / width, y: (event.clientY - top) / height};

        ring.style.left = `${at.x * 100}%`;
        ring.style.top = `${at.y * 100}%`;
        lens.append(ring);
        setTimeout(() => ring.remove(), 900);

        const mine = track;

        try {
            await mine.applyConstraints({advanced: [{pointsOfInterest: [at], focusMode: 'single-shot'}]});
            await wait(4000);

            if (track === mine && can.focusMode.includes('continuous'))
                await mine.applyConstraints({advanced: [{focusMode: 'continuous'}]});
        } catch {
            // It stays as it is.
        }
    }

    document.addEventListener('visibilitychange', away);
    drawAuto();
    drawMode();
    drawLast();
    tell('Starting the camera\u2026');
    start();
    return box;
}
