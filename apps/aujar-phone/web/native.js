// What the Android app does for the page. In a browser there is none of it.

const phone = window.AujarPhone;
const waiting = new Map();
let last = 0;

export const isApp = Boolean(phone);
// What the page runs on, as it is called in what it says. A tablet is meant too.
export const HERE = isApp || matchMedia('(pointer: coarse)').matches ? 'phone' : 'browser';
export const DEVICE = HERE === 'phone' ? 'phone' : 'computer';

// The app answers here.
window.aujarAnswer = (id, value, error) => {
    const wait = waiting.get(id);

    waiting.delete(id);

    if (error)
        wait?.fail(new Error(error));
    else
        wait?.done(value);
};

function call(name, ...given) {
    return new Promise((done, fail) => {
        last += 1;
        waiting.set(last, {done, fail});
        phone[name](last, ...given);
    });
}

// In parts: all at once would be too many arguments.
export function base64(bytes) {
    let text = '';

    for (let at = 0; at < bytes.length; at += 0x8000)
        text += String.fromCharCode(...bytes.subarray(at, at + 0x8000));

    return btoa(text);
}

export const unbase64 = text => Uint8Array.from(atob(text), letter => letter.charCodeAt(0));

const text = value => new TextEncoder().encode(value);

export const pickFolder = () => call('pickFolder');
export const forgetFolder = () => phone?.forgetFolder();
export const hasFolder = () => phone.hasFolder();
export const writeFile = (path, bytes) => call('write', path, base64(bytes));

// Calls to a computer on the same Wi-Fi: see `wifi.js`.
export const canCall = Boolean(phone?.wifiOpen);
export const called = () => phone?.called?.() ?? '';
export const wifiOpen = (addresses, port) => call('wifiOpen', addresses.join('/'), port);

export async function wifiAsk(bytes) {
    const answer = await fetch(await call('wifiAsk', base64(bytes)));

    if (!answer.ok)
        throw new Error('the answer was lost');

    return new Uint8Array(await answer.arrayBuffer());
}

// Where it is now and what it said, or `null`.
export async function wifiFind(bytes, port) {
    const [address, words] = (await call('wifiFind', base64(bytes), port)).split(' ');

    return words ? [address, unbase64(words)] : null;
}

// The words in a picture, as `modules/ocr` gives them. Not every processor can run its program.
export const canRead = Boolean(phone?.canRead?.());
export const readPicture = async jpeg => JSON.parse(await call('readPicture', base64(jpeg)));

export const askToNotify = () => call('askToNotify');
export const mayNotify = () => phone?.mayNotify() ?? false;
export const remind = rows => phone?.remind(JSON.stringify(rows));
// The color around the page: behind the clock, and at the next start.
export const paint = color => phone?.paint?.(color);
export const clear = id => phone?.clear(id);
// The lock of the phone in front of the app: `on`, `off`, or nothing where the phone has none.
export const appLock = () => phone?.appLock?.() ?? '';
export const setAppLock = on => call('setAppLock', on);
// An icon on the home screen that begins a note.
export const canPin = Boolean(phone?.pinNew);
export const pinNew = () => phone.pinNew();
// Another app translates it; `false` when there is none.
export const canTranslate = Boolean(phone?.translate);
export const translate = text => phone.translate(text);
// A small tap that the hand feels.
export const tick = () => phone ? phone.tick?.() : navigator.vibrate?.(12);
export const answers = () => JSON.parse(phone?.answers() ?? '[]');
export const incoming = () => JSON.parse(phone?.incoming() ?? 'null');

// Keep a file where the user says.
export async function save(name, mime, content) {
    const bytes = typeof content === 'string' ? text(content) : content;

    if (isApp)
        return call('save', name, mime, base64(bytes));

    const address = URL.createObjectURL(new Blob([bytes], {type: mime}));

    Object.assign(document.createElement('a'), {href: address, download: name}).click();
    setTimeout(() => URL.revokeObjectURL(address), 60_000);
    return true;
}

const asFile = (name, mime, bytes) => new File([bytes], name, {type: mime});

export const canShareFiles = (name, mime) => isApp ? Boolean(phone.shareFile)
    : navigator.canShare?.({files: [asFile(name, mime, new Uint8Array(1))]}) ?? false;

export async function shareFile(name, mime, bytes) {
    if (isApp)
        return call('shareFile', name, mime, base64(bytes));

    try {
        await navigator.share({title: name, files: [asFile(name, mime, bytes)]});
    } catch (fault) {
        if (fault.name !== 'AbortError')
            throw fault;
    }

    return true;
}

// Paper, or a PDF: the phone and the browser ask which.
export const print = name => {
    if (phone?.print) {
        phone.print(name);
        return;
    }

    const title = document.title;

    // It becomes the name of the file.
    document.title = name;
    window.print();
    document.title = title;
};

// Give words to another app; `false` when that cannot be done here.
export async function share(title, words) {
    if (isApp) {
        phone.share(title, words);
        return true;
    }

    if (!navigator.share)
        return false;

    try {
        await navigator.share({title, text: words});
    } catch (fault) {
        if (fault.name !== 'AbortError')
            throw fault;
    }

    return true;
}
