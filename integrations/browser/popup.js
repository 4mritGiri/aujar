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

// `then` runs once the vault is open.
function unlock(then) {
    const form = make('form', '', '');
    const field = make('input', '', '');
    const bad = make('p', 'bad', '');
    const go = button('main', 'Unlock', () => {});

    field.type = 'password';
    field.placeholder = 'Master password';
    field.autocomplete = 'off';
    field.setAttribute('aria-label', 'Master password');
    form.append(field, bad, go);
    form.addEventListener('submit', async event => {
        event.preventDefault();

        if (!field.value || go.disabled)
            return;

        const tab = Number.parseInt(new URLSearchParams(location.search).get('tab') ?? '', 10);

        go.disabled = true;
        go.textContent = 'Unlocking\u2026';
        bad.textContent = '';

        const answer = await send({kind: 'unlock', password: field.value, tab});

        go.disabled = false;
        go.textContent = 'Unlock';

        if (answer.answer === 'ready') {
            field.value = '';
            then();
            return;
        }

        bad.textContent = answer.message && answer.answer === 'error' ? answer.message
            : 'Aujar cannot be reached';
        field.select();
    });
    show('Unlock the vault', 'With the master password of Aujar.', form,
        button('link', 'Unlock in Aujar instead', async () => {
            await send({kind: 'open'});
            window.close();
        }));
    field.focus();
}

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
        unlock(start);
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
else if (location.hash === '#unlock')
    unlock(() => window.close());
else
    start();
