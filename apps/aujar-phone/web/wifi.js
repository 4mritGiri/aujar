// The sync folder of a computer on the same Wi-Fi, used like one on the phone (`folder.js`). The app
// carries the bytes; what is in them is encrypted here, once for the way and once as in the folder.
// Without the computer near, the notes are those the phone has, and the pictures those seen before.

import {Wifi, filesOf} from './notes.js';
import * as kept from './kept.js';
import * as native from './native.js';

// So many files are asked for at once.
const AT_ONCE = 100;
// An answer that did not come is not asked for again at once.
const REST = 15_000;
const STRANGER = /does not know this phone/;

// The app has one call at a time, also while one goes from a computer to another: whose it is, and
// what was asked last.
let caller = null;
let turn = Promise.resolve();

export class Away extends Error {
    constructor(cause) {
        super('Your computer cannot be reached. Both have to be on the same Wi-Fi, and Aujar has to run there', {cause});
    }
}

export class Computer {
    writes = true;
    wifi = true;
    // It was taken off the list on the computer.
    stranger = false;
    name = '';

    #wifi;
    #rest = 0;
    #saved = '';

    // `known` is the text of the QR code, or what `keep` gave.
    constructor(known, name = '') {
        this.#wifi = new Wifi(known);
        this.name = name;
    }

    // The one from the last time.
    static async again() {
        const known = await kept.unseal('wifi');

        return known && new Computer(new TextDecoder().decode(known), await kept.get('wifiName') ?? '');
    }

    // To be kept: how to call it, encrypted.
    seal = () => kept.seal(new TextEncoder().encode(this.#wifi.keep()));

    async save() {
        const known = this.#wifi.keep();

        if (known === this.#saved)
            return;

        await kept.put('wifi', await this.seal());
        await kept.put('wifiName', this.name);
        this.#saved = known;
    }

    // Ask to be let in with the code. Gives the key file of the folder and the code that opens it.
    async join(called) {
        const [name, lock, code] = this.#wifi.welcome(await this.#ask(() => this.#wifi.join(called)));

        caller = null;
        this.name = name;
        return [lock, code];
    }

    allow = async () => !this.stranger;
    allowed = async () => !this.stranger;

    // Look for it now, also when it did not answer a moment ago.
    hurry() {
        this.#rest = 0;
    }

    async stamp(self) {
        return (await this.#list('devices')).filter(([name]) => name !== self)
            .map(file => file.join(' ')).sort().join('\n');
    }

    names = async folder => (await this.#list(folder)).map(([name]) => name);

    async #list(folder) {
        return JSON.parse(new TextDecoder().decode(await this.#ask(() => this.#wifi.list(folder))));
    }

    read = async path => (await this.readMany([path]))[0];

    // In the order asked for, `null` for one that is not there. `tell` hears how many came.
    async readMany(paths, tell = () => {}) {
        const files = [];

        while (files.length < paths.length) {
            const some = paths.slice(files.length, files.length + AT_ONCE);
            const got = filesOf(await this.#ask(() => this.#wifi.read(some)));

            if (!got.length)
                throw new Error('the computer sent nothing');

            files.push(...got);
            tell(files.length);
        }

        return files;
    }

    write = (path, bytes) => this.#ask(() => this.#wifi.write(path, bytes));
    leave = () => this.#ask(() => this.#wifi.leave());

    // ---- Pictures and files of notes, also while the computer is away --------------------------

    async file(path) {
        const here = await kept.get(`file:${path}`);

        if (here)
            return here;

        // It would not give it out.
        if (this.stranger)
            return null;

        try {
            const bytes = await this.read(path);

            if (bytes)
                await kept.put(`file:${path}`, bytes);

            return bytes;
        } catch (fault) {
            if (fault instanceof Away)
                return null;

            throw fault;
        }
    }

    // Keep one made here, until the computer has it.
    async keep(path, bytes) {
        await kept.put(`file:${path}`, bytes);
        await kept.put('out', [...await kept.get('out') ?? [], path]);
    }

    async sendKept() {
        for (const path of await kept.get('out') ?? []) {
            const bytes = await kept.get(`file:${path}`);

            if (bytes)
                await this.write(path, bytes);

            // Others may have come meanwhile.
            await kept.put('out', (await kept.get('out') ?? []).filter(other => other !== path));
        }
    }

    // ---- The call ------------------------------------------------------------------------------

    // One after the other: what is said is counted. `say` gives the words when it is their turn.
    #ask(say) {
        const said = turn.then(() => this.#askNow(say));

        turn = said.catch(() => {});
        return said;
    }

    async #askNow(say) {
        // One that rested too long has ended: call again, once.
        const answer = caller === this && await native.wifiAsk(say()).catch(() => null) || await this.#callAndAsk(say);

        try {
            const said = this.#wifi.open(answer);

            if (said === undefined)
                throw new Error('the answer was not from your computer');

            return said;
        } catch (fault) {
            caller = null;
            this.stranger ||= STRANGER.test(fault.message);
            throw fault;
        }
    }

    async #callAndAsk(say) {
        caller = null;

        if (Date.now() < this.#rest)
            throw new Away();

        try {
            await this.#call();
            caller = this;
            this.stranger = false;
            this.#rest = 0;
            return await native.wifiAsk(say());
        } catch (fault) {
            caller = null;

            if (STRANGER.test(fault.message)) {
                this.stranger = true;
                throw fault;
            }

            this.#rest = Date.now() + REST;
            throw new Away(fault);
        }
    }

    async #call() {
        const wifi = this.#wifi;
        const at = async addresses => {
            const address = await native.wifiOpen(addresses, wifi.port());

            wifi.answered(await native.wifiAsk(wifi.hello()));
            wifi.reached(address);
        };

        try {
            await at(wifi.addresses());
        } catch (fault) {
            // It may have another address now, and another computer its old one.
            const [address, words] = await native.wifiFind(wifi.find(), wifi.port()) ?? [];

            if (!address || !wifi.found(address, words))
                throw fault;

            await at([address]);
        }

        // Not before it let this phone in.
        if (!this.name)
            return;

        // First something short: it takes nothing long from who has not shown that it knows the secret.
        if (wifi.open(await native.wifiAsk(wifi.read([]))) === undefined)
            throw new Error('the answer was not from your computer');

        // Where it was, for the next time.
        await this.save();
    }
}
