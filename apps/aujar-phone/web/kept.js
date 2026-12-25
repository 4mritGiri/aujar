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
export const clear = () => ask('readwrite', store => store.clear());

// The key of the notes, for who stays signed in. It is encrypted with one that the browser keeps
// and does not give out, so a copy of the page's files alone is not enough.
export async function putKey(key) {
    const lock = await crypto.subtle.generateKey({name: 'AES-GCM', length: 256}, false,
        ['encrypt', 'decrypt']);
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const sealed = await crypto.subtle.encrypt({name: 'AES-GCM', iv}, lock, key);

    await put('key', {lock, iv, sealed});
}

export async function getKey() {
    const kept = await get('key');

    if (!kept)
        return null;

    try {
        return new Uint8Array(await crypto.subtle.decrypt({name: 'AES-GCM', iv: kept.iv}, kept.lock,
            kept.sealed));
    } catch {
        return null;
    }
}
