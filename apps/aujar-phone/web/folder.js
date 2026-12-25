// The sync folder on the phone. Where the browser can write into folders both ways work; elsewhere
// the files are only read.

export const NAME = 'Aujar Sync';

export const canWrite = () => 'showDirectoryPicker' in window;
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
