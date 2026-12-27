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

// A row between two lines near the middle of the writing on a page, to read what is above and below at the same time.
// `0` when there is none, and when there are columns of text: they are read one after the other. `tables` has the
// top and the bottom of each.
export function halfway(dots, wide, high, tables = []) {
    const rows = new Uint16Array(high);
    const columns = new Uint16Array(wide);
    const inTable = new Uint8Array(high);
    const each = act => {
        for (let y = 0; y < high; y += 1) {
            for (let x = 0; x < wide; x += 2) {
                if (dots[(y * wide + x) * 4 + 1] < 150)
                    act(x, y);
            }
        }
    };

    for (let at = 0; at < tables.length; at += 2)
        inTable.fill(1, Math.max(0, Math.floor(tables[at])), Math.ceil(tables[at + 1]));

    each(x => columns[x] += 1);
    // What is dark nearly all the way down is the edge of the paper or the table beside it.
    each((x, y) => rows[y] += columns[x] < high * 0.2);

    if (tables.length) {
        columns.fill(0);
        each((x, y) => columns[x] += !inTable[y]);
    }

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
    const isWritten = y => rows[y] > wide * 0.002;
    const [apart] = longest(Math.round(wide * 0.3), Math.round(wide * 0.7), x => x % 2 || columns[x] < high * 0.004);
    const text = rows.reduce((all, _, y) => all + (!inTable[y] && isWritten(y)), 0);

    // With only a heading beside a table nothing can be said about columns, and there are none.
    if (apart > wide * 0.015 && (!tables.length || text > high * 0.06))
        return 0;

    const ink = rows.reduce((all, row) => all + row, 0);
    // The row above which so much of the ink is.
    const part = share => {
        let left = ink * share;

        return rows.findIndex(row => (left -= row) <= 0);
    };
    const [free, at] = longest(part(0.35), part(0.65), y => !isWritten(y));

    // The rows of a table are close together.
    return free >= high * (inTable[at] ? 0.002 : 0.006) ? at : 0;
}

const turnsOf = (many, each) => Promise.all(Array.from({length: many}, (_, at) => each(at)));

// The words in Latin letters, line after line. The app has a program for it, which is much faster than wasm.
async function latinOf(page) {
    const {dots, wide, high} = page;

    if (native.canRead) {
        try {
            return await native.readPicture(await jpegOf(canvasOf(page), 0.92));
        } catch {
            // Slower, but it works everywhere.
        }
    }

    const {lines, each} = await readers[0].ask('find', dots, wide, high);
    const count = lines.length / each;
    const many = isTwice && count > 1 ? 2 : 1;
    // Every other line, so that both have as much to do.
    const parts = await turnsOf(many, at => readers[at].ask('words', dots, wide, high,
        lines.filter((_, index) => Math.floor(index / each) % many === at)));

    return Array.from({length: count}, (_, at) => parts[at % many][Math.floor(at / many)]).flat();
}

// What was found but not read has no sureness at all.
const known = words => words.filter(({sure}) => sure > 0);

// The words on a page as `{text, words, sums, wide, high}`: a text as Markdown, each word with its place, and
// whether the sums in its tables fit. `page` is clean; `photo` is the same with all its shades, in which faint
// strokes are not lost.
export async function readWords(page, photo) {
    const key = newKey();

    try {
        const [found, {dots, wide, high, tables}] = await Promise.all([latinOf(photo),
            work('paper', key, page.dots, page.wide, page.high)]);
        const latin = found.map(word => ({...word, at: word.at.map((side, at) => side * (at % 2 ? high / photo.high : wide / photo.wide))}));
        const middle = isTwice ? halfway(dots, wide, high, tables) : 0;
        const parts = middle ? [[0, middle], [middle, high]] : [[0, high]];
        const isIn = ([from, to], [, top,, bottom]) => (top + bottom) / 2 >= from && (top + bottom) / 2 < to;
        const others = await turnsOf(parts.length, async at => {
            const [from, to] = parts[at];
            const moved = (words, by) => words.map(({at: [left, top, right, bottom], ...word}) => ({...word,
                at: [left, top + by, right, bottom + by]}));

            return moved(await readers[at].ask('other', dots.slice(from * wide * 4, to * wide * 4), wide, to - from,
                moved(latin.filter(word => isIn(parts[at], word.at)), -from)), from);
        });
        const rest = await work('words', key, parts.map(part => known(latin.filter(word => isIn(part, word.at)))), others);

        const more = rest && (rest.isDevanagari ? await readers[0].ask('devanagari', rest.dots, rest.wide, rest.high)
            : known(await latinOf(rest)));

        return {...await work('text', key, more), wide, high};
    } catch (fault) {
        work('forget', key).catch(() => {});
        throw fault;
    }
}

// What reads is large: loaded before there is a page, it does not keep anyone waiting. A phone with little
// memory needs it for the camera, and the app has a program for it.
export const prepareReading = () => !native.canRead && (navigator.deviceMemory ?? 4) >= 4 && readers[0].ask('wake').catch(() => {});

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
