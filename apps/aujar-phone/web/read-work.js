// Reads the words on a page, beside the page of the app: Tesseract as wasm, with Latin letters and with
// Devanagari. Nothing is sent anywhere.

import {createOCREngine, supportsFastBuild} from './tesseract.js';

const engines = new Map();

async function file(name) {
    const got = await fetch(name);

    if (!got.ok)
        throw new Error('what reads the words could not be loaded');

    return got.arrayBuffer();
}

async function engine(language) {
    if (!supportsFastBuild())
        throw new Error('this phone or browser is too old to read words');

    const [wasmBinary, model] = await Promise.all([file('tesseract.wasm'), file(`${language}.traineddata`)]);
    const made = await createOCREngine({wasmBinary});

    made.loadModel(model);
    return made;
}

async function ready(language) {
    if (!engines.has(language))
        engines.set(language, engine(language));

    try {
        return await engines.get(language);
    } catch (fault) {
        // The next time it is tried again.
        engines.delete(language);
        throw fault;
    }
}

async function words(language, picture) {
    const reader = await ready(language);

    reader.loadImage(picture);

    const found = reader.getTextBoxes('word').map(({text, confidence, flags, rect}) => ({text, sure: confidence,
        start: (flags & 1) === 1, at: [rect.left, rect.top, rect.right, rect.bottom]}));

    reader.clearImage();
    return found;
}

// The strips of the page where the words are the least sure: some of it may be in other letters. At most
// two, each as high as its line and a little more.
function unsure(found, high) {
    const lines = [];

    for (const {text, sure, start, at: [, top,, bottom]} of found.filter(({text}) => text.trim())) {
        if (start || !lines.length)
            lines.push({top, bottom, all: 0, doubt: 0});

        const line = lines.at(-1);

        line.top = Math.min(line.top, top);
        line.bottom = Math.max(line.bottom, bottom);
        line.all += text.length;
        line.doubt += sure < 0.65 && text.length > 1 ? text.length : 0;
    }

    const sum = what => lines.reduce((all, line) => all + line[what], 0);

    if (sum('doubt') <= sum('all') * 0.02)
        return [];

    const strips = [];

    for (const {top, bottom} of lines.filter(({doubt}) => doubt).sort((one, two) => two.doubt - one.doubt)) {
        const more = Math.min(bottom - top, high / 40) / 2;
        const strip = [Math.max(0, Math.floor(top - more)), Math.min(high, Math.ceil(bottom + more))];

        // Not the same line again, and nothing that is as high as a drawing.
        if (strips.length < 2 && strip[1] - strip[0] < high / 8
            && strips.every(([from, to]) => strip[1] <= from || strip[0] >= to))
            strips.push(strip);
    }

    return strips;
}

const part = ({data, width}, [from, to]) => new ImageData(data.slice(from * width * 4, to * width * 4), width, to - from);
const isDevanagari = ({text, sure}) => sure >= 0.8 && text.match(/[\u0900-\u0963\u0970-\u097f]/g)?.length > 2;

// Reading a page twice takes twice as long: only when there is something for it.
async function other(picture, latin) {
    if (!latin.some(({text}) => text.trim()))
        return words('nep', picture);

    let many = 0;

    for (const strip of unsure(latin, picture.height)) {
        many += (await words('nep', part(picture, strip))).filter(isDevanagari).length;

        // A formula can look like one such word, not like two.
        if (many > 1)
            return words('nep', picture);
    }

    return [];
}

addEventListener('message', async ({data: [id, dots, wide, high]}) => {
    try {
        // Only to be ready.
        if (!dots) {
            await ready('eng');
            postMessage([id, null]);
            return;
        }

        const picture = new ImageData(new Uint8ClampedArray(dots.buffer, dots.byteOffset, dots.length), wide, high);
        const latin = await words('eng', picture);

        postMessage([id, [latin, await other(picture, latin)]]);
    } catch (fault) {
        postMessage([id, null, fault.message ?? String(fault)]);
    }
});
