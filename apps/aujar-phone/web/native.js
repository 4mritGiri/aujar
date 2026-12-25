// What the Android app does for the page. In a browser there is none of it.

const phone = window.AujarPhone;
const waiting = new Map();
let last = 0;

export const isApp = Boolean(phone);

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

const text = value => new TextEncoder().encode(value);

export const pickFolder = () => call('pickFolder');
export const forgetFolder = () => phone?.forgetFolder();
export const hasFolder = () => phone.hasFolder();
export const writeFile = (path, bytes) => call('write', path, base64(bytes));
export const askToNotify = () => call('askToNotify');
export const mayNotify = () => phone?.mayNotify() ?? false;
export const remind = rows => phone?.remind(JSON.stringify(rows));
// The color around the page: behind the clock, and at the next start.
export const paint = color => phone?.paint?.(color);
export const clear = id => phone?.clear(id);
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
