// The button's little window: connecting to Aujar, and the entries for the page that is open.
'use strict';

const api = globalThis.browser ?? globalThis.chrome;
const main = document.getElementById('main');
const send = message => api.runtime.sendMessage(message).catch(() => ({answer: 'closed'}));

function make(tag, name, text) {
    const made = document.createElement(tag);

    made.className = name;
    made.textContent = text;
    return made;
}

function show(title, about, ...rest) {
    main.replaceChildren(make('h1', '', title), make('p', '', about), ...rest);
}

function button(name, text, act) {
    const made = make('button', name, text);

    made.addEventListener('click', act);
    return made;
}

const open = text => button('main', text, async () => {
    await send({kind: 'open'});
    window.close();
});

async function connect() {
    const hello = await send({kind: 'hello'});

    if (hello.answer !== 'waiting') {
        await start();
        return;
    }

    show('Compare the code', 'Aujar asks whether to let this browser in. Allow it if Aujar shows ' +
        'the same code.', make('p', 'code', hello.code));

    // Until the person has answered there.
    for (let turn = 0; turn < 120; turn++) {
        await new Promise(done => setTimeout(done, 1000));

        if (!['stranger', 'closed'].includes((await send({kind: 'state'})).answer)) {
            await start();
            return;
        }
    }
}

async function logins() {
    const [tab] = await api.tabs.query({active: true, currentWindow: true});

    if (!/^https?:/.test(tab?.url ?? '')) {
        show('Connected', 'Open a website to fill in its password.', open('Open the vault'));
        return;
    }

    const found = await send({kind: 'find', page: tab.url});

    if (!found.logins?.length) {
        show('Nothing for this website', new URL(tab.url).host, open('Open the vault'));
        return;
    }

    const rows = found.logins.map(login => {
        const row = button('row', '', async () => {
            const done = await api.tabs.sendMessage(tab.id, {kind: 'choose', id: login.id},
                {frameId: 0}).catch(() => false);

            if (done)
                window.close();
            else
                show('Not filled in', 'There are no fields for a sign-in on this page.');
        });

        row.append(make('b', '', login.title), make('span', '', login.username || 'No username'));
        return row;
    });

    show('Fill in', new URL(tab.url).host, ...rows);
}

async function start() {
    switch ((await send({kind: 'state'})).answer) {
    case 'closed':
        show('Aujar cannot be reached', 'Open Aujar. If it is open, go to Notes & Vault › ' +
            'Settings › Vault & Privacy and set up browsers there.',
        button('main', 'Try again', start));
        break;
    case 'stranger':
        show('Connect to Aujar', 'Passwords come from the vault on this computer.',
            // This little window closes when Aujar's comes up, and the code with it.
            button('main', 'Connect', () => {
                api.tabs.create({url: api.runtime.getURL('popup.html#connect')});
                window.close();
            }));
        break;
    case 'locked':
        show('The vault is locked', 'Unlock it in Aujar.', open('Unlock'));
        break;
    case 'none':
        show('There is no vault yet', 'Make one in Aujar.', open('Open Aujar'));
        break;
    default:
        await logins();
    }
}

if (location.hash === '#connect')
    connect();
else
    start();
