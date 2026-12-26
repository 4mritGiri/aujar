// What the reader and the scanner share: the worker, canvases, and where a file goes.

import * as native from './native.js';
import {app, keepFile, writable} from './store.js';
import {ask, make, say, sheet, titled} from './ui.js';

// Something that works beside the page, which stays quick meanwhile.
function helper(file) {
    let worker = null;
    let last = 0;
    const waiting = new Map();
    const stop = text => {
        worker?.terminate();
        worker = null;
        waiting.forEach(({fail}) => fail(new Error(text)));
        waiting.clear();
    };

    function ask(...given) {
        if (!worker) {
            worker = new Worker(file, {type: 'module'});
            worker.addEventListener('message', ({data: [id, value, fault]}) => {
                const {done, fail} = waiting.get(id);

                waiting.delete(id);

                if (fault)
                    fail(new Error(fault));
                else
                    done(value);
            });
            worker.addEventListener('error', event => stop(event.message || 'This needs more memory than there is'));
        }

        last += 1;

        const id = last;

        return new Promise((done, fail) => {
            waiting.set(id, {done, fail});
            worker.postMessage([id, ...given]);
        });
    }

    return {ask, stop};
}

const papers = helper('pdf-work.js');
// Of its own: what the camera sees does not wait until the last photo is clean.
const eyes = helper('pdf-work.js');
const readers = [helper('read-work.js'), helper('read-work.js')];
// Each of them needs memory and a processor of its own.
const isTwice = (navigator.hardwareConcurrency ?? 1) >= 4 && (navigator.deviceMemory ?? 4) >= 2;

// Have `pdf-work.js` do something.
export const work = papers.ask;
export const see = eyes.ask;
export const stopSeeing = () => eyes.stop('stopped');

// A row between two lines near the middle of a page, to read what is above and below at the same time. `0` when
// there is none, and when there are columns: they are read one after the other.
export function halfway(dots, wide, high) {
    const rows = new Uint16Array(high);
    const columns = new Uint16Array(wide);
    const each = act => {
        for (let y = 0; y < high; y += 1) {
            for (let x = 0; x < wide; x += 2) {
                if (dots[(y * wide + x) * 4 + 1] < 150)
                    act(x, y);
            }
        }
    };

    each(x => columns[x] += 1);
    // What is dark nearly all the way down is the edge of the paper or the table beside it.
    each((x, y) => rows[y] += columns[x] < high * 0.2);

    const longest = (from, to, isFree) => {
        let [start, best, at] = [from, 0, 0];

        for (let on = from; on <= to; on += 1) {
            if (on < to && isFree(on))
                continue;

            if (on - start > best)
                [best, at] = [on - start, Math.round((start + on) / 2)];

            start = on + 1;
        }

        return [best, at];
    };
    const [apart] = longest(Math.round(wide * 0.3), Math.round(wide * 0.7), x => x % 2 || columns[x] < high * 0.004);

    if (apart > wide * 0.015)
        return 0;

    const [free, at] = longest(Math.round(high * 0.35), Math.round(high * 0.65), y => rows[y] <= wide * 0.002);

    return free >= high * 0.006 ? at : 0;
}

// The words on a page as `{text, words, wide, high}`: a text as Markdown, and each word with its place.
export async function readWords({dots, wide, high}) {
    const middle = isTwice ? halfway(dots, wide, high) : 0;
    const parts = middle ? [[0, middle], [middle, high]] : [[0, high]];
    const read = await Promise.all(parts.map(async ([from, to], at) => {
        const found = await readers[at].ask(dots.slice(from * wide * 4, to * wide * 4), wide, to - from);

        return found.map(words => words.map(word => {
            const [left, top, right, bottom] = word.at;

            return {...word, at: [left, top + from, right, bottom + from]};
        }));
    }));

    return {...await work('text', read.map(([latin]) => latin), read.map(([, other]) => other), wide), wide, high};
}

// What reads is large: loaded before there is a page, it does not keep anyone waiting. A phone with little
// memory needs it for the camera.
export const prepareReading = () => (navigator.deviceMemory ?? 4) >= 4 && readers[0].ask(null).catch(() => {});

// Enough processors to read while the camera is on.
export const readsBeside = isTwice && navigator.hardwareConcurrency >= 8;

// It needs much memory: not longer than the scanner is open.
export const stopReading = () => readers.forEach(({stop}) => stop('stopped'));

export const newKey = () => crypto.randomUUID();

// A canvas with these dots, turned `turns` quarters to the right.
export function canvasOf({wide, high, dots}, turns = 0) {
    const flat = make('canvas');

    Object.assign(flat, {width: wide, height: high});
    flat.getContext('2d').putImageData(new ImageData(new Uint8ClampedArray(dots.buffer, dots.byteOffset, dots.length),
        wide, high), 0, 0);
    return turned(flat, turns);
}

export function turned(from, turns) {
    if (turns % 4 === 0)
        return from;

    const made = make('canvas');
    const lies = turns % 2 === 1;

    Object.assign(made, {width: lies ? from.height : from.width, height: lies ? from.width : from.height});

    const pen = made.getContext('2d');

    pen.translate(made.width / 2, made.height / 2);
    pen.rotate(turns * Math.PI / 2);
    pen.drawImage(from, -from.width / 2, -from.height / 2);
    return made;
}

export const jpegOf = async (canvas, quality = 0.82) => {
    const blob = await new Promise(done => canvas.toBlob(done, 'image/jpeg', quality));

    if (!blob)
        throw new Error('the picture cannot be used');

    return new Uint8Array(await blob.arrayBuffer());
};

// All that the camera gives where there is memory for it.
const LARGEST = (navigator.deviceMemory ?? 4) >= 4 ? 4000 : 3000;

// A photo as a canvas, no larger than an old phone can bear.
export async function photoOf(file, largest = LARGEST) {
    const image = await createImageBitmap(file);
    const by = Math.min(1, largest / Math.max(image.width, image.height));
    const made = make('canvas');

    Object.assign(made, {width: Math.round(image.width * by), height: Math.round(image.height * by)});
    made.getContext('2d', {willReadFrequently: true}).drawImage(image, 0, 0, made.width, made.height);
    image.close();
    return made;
}

export const today = () => new Date().toLocaleDateString([], {day: 'numeric', month: 'short', year: 'numeric'});

// A view over all of the page. `left` says whether it may close; without it, it does.
export function wholePage(name, children, {left = null, closed = null} = {}) {
    const box = sheet('', children, closed);

    box.classList.add('large', 'paper', name);

    if (left) {
        // Also for the back button of the phone: see `closeTop`.
        box.leave = async () => {
            if (await left())
                box.close();
        };
        box.addEventListener('cancel', event => {
            event.preventDefault();
            box.leave();
        });
    }

    return box;
}

export const mayLeave = changed => () => !changed() || ask('Leave without saving?', 'What you changed here is lost.',
    'Leave', true);

export const NO_NOTE = 'Your notes cannot be changed here';

// A file in a new note of its own.
export async function noteOfFile(name, mime, bytes, folder = '', more = '', labels = []) {
    if (!writable()) {
        say(NO_NOTE);
        return false;
    }

    const path = await keepFile(new File([bytes], name, {type: mime}));

    if (!path)
        return false;

    // Nothing in the name may end the link.
    const words = name.replace(/[[\]\n]/g, ' ');

    app.make({kind: 'document', folder, labels, title: name.replace(/\.\w+$/, ''), text: [`[${words}](${path})`, more].filter(Boolean).join('\n\n')});
    say('Kept in a new note');
    return true;
}

// Another app does it: what it gets leaves this one, so it is asked.
export async function translate(text) {
    if (!text.trim())
        say('There are no words to translate');
    else if (await ask('Translate in another app?', 'The text is handed to the app for translating on this phone, '
        + 'for example Google Translate. It may send it to its maker.', 'Translate') && !native.translate(text.slice(0, 50_000)))
        say('This phone has no app for translating');
}

export const sendOrSave = (name, mime, bytes) => titled(name,
    native.canShareFiles(name, mime) && ['share', 'Share', () => native.shareFile(name, mime, bytes)
        .catch(fault => say(fault.message))],
    ['save', 'Save a copy', () => native.save(name, mime, bytes).catch(fault => say(fault.message))]);
