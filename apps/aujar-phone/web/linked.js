// The computers of this phone, reached directly (Aujar Link). The app has a folder of its own that looks like the
// sync folder. It brings what the computers have into it and carries out what is written there, also while this
// page is closed. Here the notes are put together, as with any other folder (`store.js`).

import * as native from './native.js';

export class Linked {
    writes = true;
    linked = true;

    // Its keys cannot be read any more, as after the phone was put back from a backup.
    get stranger() {
        return !native.linkOn();
    }

    // The keys of the notes, one after the other. There is a new one when a device was removed.
    keys = () => native.linkKeys();

    allow = async () => native.linkOn();
    allowed = async () => native.linkOn();

    async #list(folder) {
        const answer = await fetch(`link-list/${folder}`);

        if (!answer.ok)
            throw new Error('What came from your computers cannot be read');

        return answer.json();
    }

    names = async folder => (await this.#list(folder)).map(([name]) => name);

    async read(path) {
        const answer = await fetch(`link/${path}`);

        return answer.ok ? new Uint8Array(await answer.arrayBuffer()) : null;
    }

    // Changes when something came, or when there is another key.
    async stamp(self) {
        const [sheets, parted] = [await this.#list('devices'), await this.#list('parted')];

        return [this.keys().length, ...[...sheets.filter(([name]) => name !== self), ...parted].map(file => file.join(' ')).sort()]
            .join('\n');
    }

    write = (path, bytes) => native.linkWrite(path, bytes);

    hurry = () => native.linkHurry();
    leave = () => native.linkLeave();

    devices = () => native.linkView()?.devices ?? [];
    computers = () => this.devices().filter(device => !device.phone);

    get name() {
        return this.computers().map(({name}) => name).join(', ');
    }

    // Call the computers, and wait until one has answered. Whether one did.
    async reach() {
        const last = () => Math.max(0, ...this.computers().map(({seen}) => seen));
        const from = Math.floor(Date.now() / 1000);

        this.hurry();

        for (let at = 0; at < 24; at += 1) {
            if (last() >= from)
                return true;

            await new Promise(done => setTimeout(done, 250));
        }

        return false;
    }
}
