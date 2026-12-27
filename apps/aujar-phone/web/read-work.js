// Reads the words on a page, beside the page of the app: Latin letters and numbers with the networks of
// `modules/ocr`, Devanagari with Tesseract, both as wasm. Nothing is sent anywhere.

import init, {Eyes} from './ocr.js';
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

    if (language === 'latin') {
        const [, ...models] = await Promise.all([init(), ...['find', 'quick', 'sure', 'numerals'].map(name => file(`${name}.onnx`))]);

        return new Eyes(...models.map(model => new Uint8Array(model)));
    }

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
    if (!latin.some(({sure}) => sure > 0))
        return latin.length ? words('nep', picture) : [];

    let many = 0;

    for (const strip of unsure(latin, picture.height)) {
        many += (await words('nep', part(picture, strip))).filter(isDevanagari).length;

        // A formula can look like one such word, not like two.
        if (many > 1)
            return words('nep', picture);
    }

    return [];
}

const pictureOf = (dots, wide, high) => new ImageData(new Uint8ClampedArray(dots.buffer, dots.byteOffset, dots.length), wide, high);

const ACTS = {
    // Only to be ready.
    async wake() {
        await ready('latin');
    },
    // Where lines are, the same many numbers for each.
    find: async (dots, wide, high) => ({lines: (await ready('latin')).find(dots, wide, high), each: Eyes.each()}),
    // The words of each of those lines.
    words: async (dots, wide, high, lines) => JSON.parse((await ready('latin')).words(dots, wide, high, lines)),
    // The words in Devanagari, when what was read has room for some.
    other: (dots, wide, high, latin) => other(pictureOf(dots, wide, high), latin),
    devanagari: (...page) => words('nep', pictureOf(...page)),
};

addEventListener('message', async ({data: [id, act, ...given]}) => {
    try {
        postMessage([id, await ACTS[act](...given)]);
    } catch (fault) {
        postMessage([id, null, fault.message ?? String(fault)]);
    }
});
