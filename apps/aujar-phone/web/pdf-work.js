// Works on PDFs and photos of paper beside the page, which stays quick meanwhile. Its wasm file is
// loaded with the first of them.

import init, {Book, Making, Paper, Photo, look, put_number, read_code, shade, sums} from './pdf.js';
import {onPart} from './steady.js';

const books = new Map();
const photos = new Map();
const papers = new Map();
let ready = null;

const dots = made => {
    const {wide, high} = made;

    return {wide, high, dots: made.take()};
};

const pairs = flat => [0, 2, 4, 6].map(at => [flat[at], flat[at + 1]]);

const forget = (all, key) => {
    all.get(key)?.free();
    all.delete(key);
};

const ACTS = {
    open(key, bytes, password) {
        const book = new Book(bytes, password);

        forget(books, key);
        books.set(key, book);
        return book.sizes();
    },
    draw: (key, at, wide) => dots(books.get(key).draw(at, wide)),
    close: key => forget(books, key),
    // What the camera sees: how light it is, then the corners of paper when it is in sight.
    // Then what makes the paper white: how much of it is in a shadow, and the dots of a picture. `before` is
    // where it was the last time. `all` is more of the picture, of which this is only the `part`: then the paper is
    // looked for there, `before` is there too, and where it is there comes last.
    look(dots, wide, high, before, all, part) {
        const [bright, ...found] = all ? look(...all, before) : look(dots, wide, high, before);
        const corners = all && found.length ? onPart(pairs(found), part)?.flat() ?? [] : found;
        const white = corners.length ? shade(dots, wide, high, corners) : [];

        return [bright, corners, white.length ? [white[0], new Uint8ClampedArray(white.buffer.slice(1))] : [],
            all && corners.length ? found : null];
    },
    // `too`: also a white one on black.
    code(dots, wide, high, too) {
        const code = read_code(dots, wide, high, too);
        const got = code && {words: code.words, corners: code.corners};

        code?.free();
        return got ?? null;
    },
    // Where the paper is. `hint` is where the camera saw it.
    photo(key, dots, wide, high, hint) {
        const photo = new Photo(dots, wide, high);

        forget(photos, key);
        photos.set(key, photo);
        return photo.corners(hint ?? undefined);
    },
    page: (key, corners, look, turns, largest) => dots(photos.get(key).page(corners, look, turns, largest)),
    done: key => forget(photos, key),
    // A page as `read-work.js` reads it best, and from where to where its tables go down.
    paper(key, given, wide, high) {
        const paper = new Paper(given, wide, high);

        forget(papers, key);
        papers.set(key, paper);
        return {...dots(paper.page()), tables: [...paper.tables()]};
    },
    // What was read of it. Gives what has to be read once more, or nothing.
    words(key, latin, devanagari) {
        const paper = papers.get(key);
        const more = paper.read(JSON.stringify(latin), JSON.stringify(devanagari));

        return more ? {...dots(more), isDevanagari: paper.is_devanagari()} : null;
    },
    // One text of all that was read, its words and its sums.
    text(key, more) {
        const paper = papers.get(key);

        if (more)
            paper.more(JSON.stringify(more));

        const reading = paper.reading();
        const got = {text: reading.text, words: JSON.parse(reading.words), sums: JSON.parse(sums(reading.text))};

        reading.free();
        forget(papers, key);
        return got;
    },
    forget: key => forget(papers, key),
    // Another number in a table of a text.
    number(text, {row, column, text: number}, table) {
        const made = put_number(text, table, row, column, number);

        return {text: made, sums: JSON.parse(sums(made))};
    },
    make({files, pictures, plan}) {
        const making = new Making();

        for (const {bytes, password} of files)
            making.file(bytes, password);

        for (const {jpeg, dots, wide, high} of pictures) {
            if (jpeg)
                making.jpeg(jpeg);
            else
                making.dots(dots, wide, high);
        }

        return making.finish(JSON.stringify(plan));
    },
};

addEventListener('message', async ({data: [id, act, ...given]}) => {
    try {
        ready ??= init();
        await ready;

        const value = ACTS[act](...given);
        const large = value?.dots ?? value;

        postMessage([id, value], large instanceof Uint8Array ? [large.buffer] : []);
    } catch (fault) {
        postMessage([id, null, fault.message ?? String(fault)]);
    }
});
