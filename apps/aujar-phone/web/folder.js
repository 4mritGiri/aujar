// The sync folder on the phone. Where the browser can write into folders both ways work; elsewhere
// the files are only read. The Android app opens folders itself, or uses that of a computer (`wifi.js`).

import * as kept from './kept.js';
import * as native from './native.js';

export const NAME = 'Aujar Sync';

export const canWrite = () => native.isApp || 'showDirectoryPicker' in window;
export const canRead = () => 'webkitdirectory' in HTMLInputElement.prototype;

async function bytes(file) {
    return new Uint8Array(await file.arrayBuffer());
}

// Not there: `null`. Anything else that goes wrong is an error.
async function orNull(work) {
    try {
        return await work();
    } catch (error) {
        if (error.name === 'NotFoundError' || error.name === 'TypeMismatchError')
            return null;

        throw error;
    }
}

// Let the user choose the folder. `null` when it is not one of Aujar.
export async function pick() {
    if (!native.isApp)
        return Folder.of(await showDirectoryPicker({mode: 'readwrite'}));

    const found = await native.pickFolder();

    if (found === 'left')
        throw new DOMException('', 'AbortError');

    return found === 'yes' ? new AppFolder() : null;
}

// The one the app was given.
export class AppFolder {
    writes = true;
    app = true;

    allow = async () => native.hasFolder();
    allowed = async () => native.hasFolder();

    async read(path) {
        const answer = await fetch(`folder/${path}`);

        return answer.ok ? new Uint8Array(await answer.arrayBuffer()) : null;
    }

    async #list(folder) {
        const answer = await fetch(`folder-list/${folder}`);

        if (!answer.ok)
            throw new Error('The sync folder cannot be read');

        return answer.json();
    }

    names = async folder => (await this.#list(folder)).map(([name]) => name);

    stamp = async self => (await this.#list('devices')).filter(([name]) => name !== self)
        .map(file => file.join(' ')).sort().join('\n');

    write = (path, content) => native.writeFile(path, content);
}

// No folder at all: only what the notes need beside them, encrypted, in the browser's own store.
export class Local {
    writes = true;
    local = true;

    allow = async () => true;
    allowed = async () => true;
    stamp = async () => '';
    names = async () => [];
    read = async path => await kept.get(`file:${path}`) ?? null;
    write = (path, content) => kept.put(`file:${path}`, content);
}

// A folder the browser gave a handle for.
export class Folder {
    writes = true;

    constructor(root) {
        this.root = root;
    }

    // `handle` is the sync folder, or the one it is in.
    static async of(handle) {
        if (await orNull(() => handle.getFileHandle('key')))
            return new Folder(handle);

        const inside = await orNull(() => handle.getDirectoryHandle(NAME));

        return inside && await orNull(() => inside.getFileHandle('key')) ? new Folder(inside) : null;
    }

    // Must be called from a tap. The browser forgets it when the page was closed.
    async allow() {
        const mode = {mode: 'readwrite'};

        if (await this.root.queryPermission?.(mode) === 'granted')
            return true;

        return await this.root.requestPermission?.(mode) === 'granted';
    }

    async allowed() {
        return await this.root.queryPermission?.({mode: 'readwrite'}) === 'granted';
    }

    async #inside(path, create = false) {
        const [folder, name] = path.split('/');

        return name ? [await this.root.getDirectoryHandle(folder, {create}), name] : [this.root, folder];
    }

    read(path) {
        return orNull(async () => {
            const [folder, name] = await this.#inside(path);

            return bytes(await (await folder.getFileHandle(name)).getFile());
        });
    }

    async names(folder) {
        const names = [];
        const inside = await orNull(() => this.root.getDirectoryHandle(folder));

        if (inside) {
            for await (const name of inside.keys())
                names.push(name);
        }

        return names;
    }

    // Changes when a computer has written something; what `self` wrote does not count.
    async stamp(self) {
        const parts = [];

        for (const name of (await this.names('devices')).sort()) {
            if (name === self)
                continue;

            const inside = await this.root.getDirectoryHandle('devices');
            const file = await orNull(async () => (await inside.getFileHandle(name)).getFile());

            parts.push(`${name} ${file?.size} ${file?.lastModified}`);
        }

        return parts.join('\n');
    }

    async write(path, content) {
        const [folder, name] = await this.#inside(path, true);
        const out = await (await folder.getFileHandle(name, {create: true})).createWritable();

        await out.write(content);
        await out.close();
    }
}

// Files chosen with a form: read once, and never written.
export class Files {
    writes = false;

    constructor(files, start) {
        this.files = new Map();

        for (const file of files) {
            if (file.webkitRelativePath.startsWith(start))
                this.files.set(file.webkitRelativePath.slice(start.length), file);
        }
    }

    static of(files) {
        const paths = Array.from(files, file => file.webkitRelativePath);
        const key = paths.find(path => path.endsWith('/key') &&
            paths.some(other => other.startsWith(`${path.slice(0, -3)}devices/`)));

        return key ? new Files(files, key.slice(0, -3)) : null;
    }

    allow = async () => true;
    allowed = async () => true;
    stamp = async () => 'once';

    async read(path) {
        const file = this.files.get(path);

        return file ? bytes(file) : null;
    }

    async names(folder) {
        return [...this.files.keys()].filter(path => path.startsWith(`${folder}/`))
            .map(path => path.slice(folder.length + 1));
    }
}
