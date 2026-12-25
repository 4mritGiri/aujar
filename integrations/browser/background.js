// Between the pages, the popup and Aujar. Pages are never believed: which page asks is taken from
// the browser, and passwords seen for "Save?" stay here, not in the page.
'use strict';

const api = globalThis.browser ?? globalThis.chrome;
const HOST = 'dev.aujar.vault';
// A sign-in that was seen is offered for saving this long.
const OFFER_MS = 3 * 60 * 1000;

async function token() {
    const kept = await api.storage.local.get('token');

    if (typeof kept.token === 'string')
        return kept.token;

    const bytes = crypto.getRandomValues(new Uint8Array(32));
    const made = Array.from(bytes, byte => byte.toString(16).padStart(2, '0')).join('');

    await api.storage.local.set({token: made});
    return made;
}

// Ask Aujar. `closed` when it is not set up or not running.
async function aujar(ask) {
    try {
        return await api.runtime.sendNativeMessage(HOST, {token: await token(), ...ask}) ??
            {answer: 'closed'};
    } catch (error) {
        return {answer: 'closed', message: String(error?.message ?? error)};
    }
}

function browserName() {
    const brands = navigator.userAgentData?.brands?.map(brand => brand.brand) ?? [];
    const known = ['Brave', 'Microsoft Edge', 'Opera', 'Vivaldi', 'Google Chrome', 'Chromium'];

    return known.find(name => brands.includes(name)) ??
        (navigator.userAgent.includes('Firefox/') ? 'Firefox' : 'A browser');
}

// What was signed in with, by tab. Kept in memory only (`storage.session`), as this script is
// stopped when it has nothing to do.
const offers = {
    key: tab => `offer-${tab}`,
    async get(tab) {
        const key = this.key(tab);
        const offer = (await api.storage.session.get(key))[key];

        if (!offer)
            return null;

        if (Date.now() - offer.at > OFFER_MS) {
            await this.drop(tab);
            return null;
        }

        return offer;
    },
    set(tab, offer) {
        return api.storage.session.set({[this.key(tab)]: offer});
    },
    drop(tab) {
        return api.storage.session.remove(this.key(tab));
    },
};

api.tabs.onRemoved.addListener(tab => offers.drop(tab));

// What the page's own script gets of an offer: no password.
const shown = offer => offer && {
    title: offer.title,
    username: offer.username,
    site: new URL(offer.page).host,
    changed: offer.state === 'changed',
    locked: offer.state === 'locked',
};

async function check(tab, offer) {
    const known = await aujar({
        ask: 'known',
        page: offer.page,
        username: offer.username,
        password: offer.password,
    });

    if (known.answer === 'locked')
        return {...offer, state: 'locked'};

    if (known.answer !== 'known' || known.state === 'same') {
        await offers.drop(tab);
        return null;
    }

    return {...offer, state: known.state, id: known.id ?? null, title: known.title};
}

// The master password or the PIN is typed in a window of the extension, never in a page.
async function askToUnlock(tab) {
    const {unlocking} = await api.storage.session.get('unlocking');

    if (unlocking) {
        const there = await api.windows.update(unlocking, {focused: true}).catch(() => null);

        if (there)
            return;
    }

    const made = await api.windows.create({
        type: 'popup',
        url: api.runtime.getURL(`popup.html?tab=${tab}#unlock`),
        width: 360,
        height: 300,
    });

    await api.storage.session.set({unlocking: made.id});
}

async function unlock({message}) {
    const answer = await aujar({ask: 'unlock', password: String(message.password)});

    // The page that asked for it goes on by itself.
    if (answer.answer === 'ready' && Number.isInteger(message.tab))
        api.tabs.sendMessage(message.tab, {kind: 'unlocked'}).catch(() => {});

    return answer;
}

const fromPage = {
    find: ({page}) => aujar({ask: 'find', page}),
    fill: ({page, message}) => aujar({ask: 'fill', page, id: String(message.id)}),
    password: () => aujar({ask: 'new'}),
    unlock: ({tab}) => askToUnlock(tab),
    cards: ({page}) => aujar({ask: 'cards', page}),
    card: ({page, message}) => aujar({ask: 'card', page, id: String(message.id)}),
    addresses: ({page}) => aujar({ask: 'addresses', page}),
    address: ({page, message}) => aujar({ask: 'address', page, id: String(message.id)}),

    // Someone signs in. Asked about once the next page is there.
    async seen({tab, page, message}) {
        const username = String(message.username ?? '').slice(0, 500);
        const password = String(message.password ?? '');

        if (!password || password.length > 500)
            return null;

        const before = await offers.get(tab);

        await offers.set(tab, {
            page,
            // On a second step only the password is there.
            username: username || (before?.page === page ? before.username : ''),
            password,
            title: '',
            state: '',
            at: Date.now(),
        });
        return null;
    },

    async offer({tab}) {
        const offer = await offers.get(tab);

        if (!offer)
            return null;

        const checked = await check(tab, offer);

        if (checked)
            await offers.set(tab, checked);

        return shown(checked);
    },

    async save({tab}) {
        const kept = await offers.get(tab);

        if (!kept)
            return {answer: 'error', message: 'This was too long ago'};

        const offer = await check(tab, kept);

        if (!offer)
            return {answer: 'saved'};

        if (offer.state === 'locked')
            return {answer: 'locked'};

        const answer = await aujar({
            ask: 'save',
            page: offer.page,
            username: offer.username,
            password: offer.password,
            id: offer.id,
        });

        if (answer.answer === 'saved')
            await offers.drop(tab);

        return answer;
    },

    dismiss: ({tab}) => offers.drop(tab),
};

const fromPopup = {
    hello: () => aujar({ask: 'hello', name: browserName()}),
    // Whether it was let in, without asking the person again.
    state: () => aujar({ask: 'find', page: 'https://aujar.invalid/'}),
    find: ({message}) => aujar({ask: 'find', page: String(message.page)}),
    open: () => aujar({ask: 'open'}),
    unlock,
    cards: ({message}) => aujar({ask: 'cards', page: String(message.page)}),
    card: ({message}) => aujar({ask: 'card', page: String(message.page), id: String(message.id)}),
    addresses: ({message}) => aujar({ask: 'addresses', page: String(message.page)}),
    address: ({message}) =>
        aujar({ask: 'address', page: String(message.page), id: String(message.id)}),
    scan: ({message: {width, height, pixels}}) => aujar({ask: 'scan', width, height, pixels}),
    keepcode: ({message: {page, id, key}}) => aujar({ask: 'keepcode', page, id: id ?? null, key}),
};

api.runtime.onMessage.addListener((message, sender, reply) => {
    if (sender.id !== api.runtime.id || typeof message?.kind !== 'string')
        return false;

    const inPage = Boolean(sender.tab) && !sender.url?.startsWith(api.runtime.getURL(''));
    const acts = inPage ? fromPage : fromPopup;

    if (!Object.hasOwn(acts, message.kind))
        return false;

    acts[message.kind]({message, page: sender.url, tab: sender.tab?.id})
        .then(answer => reply(answer ?? null), () => reply({answer: 'closed'}));
    return true;
});
