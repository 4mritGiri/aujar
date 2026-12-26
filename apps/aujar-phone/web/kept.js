// What stays on the phone: the encrypted copy of the notes, and which folder it was.

const open = new Promise((done, fail) => {
    const asked = indexedDB.open('aujar-notes', 1);

    asked.onupgradeneeded = () => asked.result.createObjectStore('kept');
    asked.onsuccess = () => done(asked.result);
    asked.onerror = () => fail(asked.error);
});

async function ask(mode, act) {
    const store = (await open).transaction('kept', mode).objectStore('kept');
    const asked = act(store);

    return new Promise((done, fail) => {
        asked.onsuccess = () => done(asked.result);
        asked.onerror = () => fail(asked.error);
    });
}

export const get = name => ask('readonly', store => store.get(name));
export const put = (name, value) => ask('readwrite', store => store.put(value, name));
export const drop = name => ask('readwrite', store => store.delete(name));

// All of it or nothing, also when the phone goes off in the middle.
export async function swap(set, gone) {
    const deal = (await open).transaction('kept', 'readwrite');
    const store = deal.objectStore('kept');

    for (const [name, value] of Object.entries(set))
        store.put(value, name);

    for (const name of gone)
        store.delete(name);

    return new Promise((done, fail) => {
        deal.oncomplete = () => done();
        deal.onabort = () => fail(deal.error);
    });
}

export const clear = () => ask('readwrite', store => store.clear());

// The key of the notes, for who stays signed in. It is encrypted with one that the browser keeps
// and does not give out, so a copy of the page's files alone is not enough.
export async function seal(key) {
    const lock = await crypto.subtle.generateKey({name: 'AES-GCM', length: 256}, false,
        ['encrypt', 'decrypt']);
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const sealed = await crypto.subtle.encrypt({name: 'AES-GCM', iv}, lock, key);

    return {lock, iv, sealed};
}

export const putKey = async key => put('key', await seal(key));

export const getKey = () => unseal('key');

// What `seal` made, kept as `name`; `null` when it is not there or cannot be read.
export async function unseal(name) {
    const kept = await get(name);

    if (!kept)
        return null;

    try {
        return new Uint8Array(await crypto.subtle.decrypt({name: 'AES-GCM', iv: kept.iv}, kept.lock,
            kept.sealed));
    } catch {
        return null;
    }
}

// The pictures of notes that had no sync folder.
export async function dropFiles() {
    const names = await ask('readonly', store => store.getAllKeys());

    for (const name of names.filter(name => String(name).startsWith('file:')))
        await drop(name);
}
