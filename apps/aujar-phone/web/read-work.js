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

async function words(language, picture) {
    if (!engines.has(language))
        engines.set(language, engine(language));

    let reader = null;

    try {
        reader = await engines.get(language);
    } catch (fault) {
        // The next time it is tried again.
        engines.delete(language);
        throw fault;
    }

    reader.loadImage(picture);

    const found = reader.getTextBoxes('word').map(({text, confidence, flags, rect}) => ({text, sure: confidence,
        start: (flags & 1) === 1, at: [rect.left, rect.top, rect.right, rect.bottom]}));

    reader.clearImage();
    return found;
}

// Whether some of it may be in other letters.
function isUnsure(found) {
    const long = words => words.reduce((sum, {text}) => sum + text.length, 0);

    return long(found.filter(({sure, text}) => sure < 0.65 && text.length > 1)) > long(found) * 0.02;
}

addEventListener('message', async ({data: [id, dots, wide, high]}) => {
    try {
        const picture = new ImageData(new Uint8ClampedArray(dots.buffer, dots.byteOffset, dots.length), wide, high);
        const latin = await words('eng', picture);

        postMessage([id, [latin, isUnsure(latin) ? await words('nep', picture) : []]]);
    } catch (fault) {
        postMessage([id, null, fault.message ?? String(fault)]);
    }
});
