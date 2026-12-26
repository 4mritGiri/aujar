// What the reader and the scanner share: the worker, canvases, and where a file goes.

import * as native from './native.js';
import {app, keepFile, writable} from './store.js';
import {ask, make, say, sheet, titled} from './ui.js';

let worker = null;
let last = 0;
const waiting = new Map();

// Have `pdf-work.js` do something.
export function work(act, ...given) {
    if (!worker) {
        worker = new Worker('pdf-work.js', {type: 'module'});
        worker.addEventListener('message', ({data: [id, value, fault]}) => {
            const {done, fail} = waiting.get(id);

            waiting.delete(id);

            if (fault)
                fail(new Error(fault));
            else
                done(value);
        });
        worker.addEventListener('error', event => {
            waiting.forEach(({fail}) => fail(new Error(event.message || 'This needs more memory than there is')));
            waiting.clear();
            worker = null;
        });
    }

    last += 1;

    const id = last;

    return new Promise((done, fail) => {
        waiting.set(id, {done, fail});
        worker.postMessage([id, act, ...given]);
    });
}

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

// A photo as a canvas, no larger than an old phone can bear.
export async function photoOf(file, largest = 3000) {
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
export async function noteOfFile(name, mime, bytes, folder = '') {
    if (!writable()) {
        say(NO_NOTE);
        return false;
    }

    const path = await keepFile(new File([bytes], name, {type: mime}));

    if (!path)
        return false;

    // Nothing in the name may end the link.
    const words = name.replace(/[[\]\n]/g, ' ');

    app.make({kind: 'document', folder, title: name.replace(/\.\w+$/, ''), text: `[${words}](${path})`});
    say('Kept in a new note');
    return true;
}

export const sendOrSave = (name, mime, bytes) => titled(name,
    native.canShareFiles(name, mime) && ['share', 'Share', () => native.shareFile(name, mime, bytes)
        .catch(fault => say(fault.message))],
    ['save', 'Save a copy', () => native.save(name, mime, bytes).catch(fault => say(fault.message))]);
