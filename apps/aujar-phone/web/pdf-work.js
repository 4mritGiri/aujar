// Works on PDFs and photos of paper beside the page, which stays quick meanwhile. Its wasm file is
// loaded with the first of them.

import init, {Book, Making, Photo} from './pdf.js';

const books = new Map();
const photos = new Map();
let ready = null;

const dots = made => {
    const {wide, high} = made;

    return {wide, high, dots: made.take()};
};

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
    // Where the paper is.
    photo(key, dots, wide, high) {
        const photo = new Photo(dots, wide, high);

        forget(photos, key);
        photos.set(key, photo);
        return photo.corners();
    },
    page: (key, corners, look, turns, largest) => dots(photos.get(key).page(corners, look, turns, largest)),
    done: key => forget(photos, key),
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
