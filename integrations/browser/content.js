// In every page: finds the fields of a sign-in, shows what fits under them, and fills in what is
// chosen. Nothing is filled in by itself, and a password is only asked for once it was clicked.
'use strict';

(() => {
    // Not in a frame of another website: the person cannot see whose fields those are. (Card
    // fields there are filled in from the popup, which says whose they are.)
    try {
        if (window.top.location.origin !== location.origin)
            return;
    } catch {
        return;
    }

    const api = globalThis.browser ?? globalThis.chrome;
    const tools = globalThis.aujarFields;
    const send = message => api.runtime.sendMessage(message).catch(() => null);
    // A click sooner than this after something appeared was meant for what was there before.
    const SETTLE_MS = 350;

    // --- Fields ------------------------------------------------------------------------------

    const {hint, put} = tools;
    const hasHint = (field, name) => hint(field).split(/\s+/).includes(name);
    const words = field => [hint(field), field.name, field.id, field.placeholder,
        field.getAttribute('aria-label')].join(' ').toLowerCase();
    const isShown = field => {
        const box = field.getBoundingClientRect();

        return !field.disabled && !field.readOnly && box.width > 20 && box.height > 8 &&
            getComputedStyle(field).visibility === 'visible';
    };
    const isText = field => field instanceof HTMLInputElement &&
        ['text', 'email', 'tel', ''].includes(field.type);
    const isPassword = field => field instanceof HTMLInputElement && field.type === 'password';
    const isCode = field => field instanceof HTMLInputElement &&
        ['text', 'tel', 'number', 'password', ''].includes(field.type) &&
        (hasHint(field, 'one-time-code') ||
            /\b(otp|totp|2fa|mfa|one.?time|verification.?code|auth.?code)\b/.test(`${words(field)} ${field.className}`.toLowerCase()));
    const isName = field => isText(field) && !isCode(field) &&
        (/\b(username|email|webauthn)\b/.test(hint(field)) || field.type === 'email' ||
            /user|login|e-?mail|account|signin|identifier/.test(words(field)));

    // The fields that belong together: a form, or the whole page when there is none.
    function group(field) {
        const root = field.form ?? field.getRootNode();
        const fields = [...(field.form?.elements ?? root.querySelectorAll('input'))]
            .filter(other => other instanceof HTMLInputElement && isShown(other));
        const passwords = fields.filter(other => isPassword(other) && !isCode(other));
        const first = passwords[0] ? fields.indexOf(passwords[0]) : fields.length;
        const before = fields.slice(0, first).filter(isText);
        const name = before.filter(isName).at(-1) ??
            (passwords.length ? before.at(-1) : fields.find(isName)) ?? null;

        return {fields, passwords, name};
    }

    // The fields where a password is thought up: of a new account, or a changed one.
    function fresh({passwords, fields}) {
        const said = passwords.filter(field => hasHint(field, 'new-password'));

        if (said.length)
            return said;

        const rest = passwords.filter(field => !hasHint(field, 'current-password') &&
            !/current|old/.test(words(field)));

        if (passwords.length > 1)
            return rest;

        const form = passwords[0]?.form;
        const about = form ? `${form.id} ${form.name} ${form.getAttribute('action')}` : '';

        return fields.length > 1 && /sign.?up|register|join|create/i.test(about) ? rest : [];
    }

    // A code is often asked for in boxes of one digit: all of them, in order.
    function digits(field) {
        if (field.maxLength !== 1)
            return [];

        const {fields} = group(field);
        const at = fields.indexOf(field);
        const isBox = other => other.maxLength === 1 && other.type === field.type;
        let [from, to] = [at, at + 1];

        while (from > 0 && isBox(fields[from - 1]))
            from--;

        while (to < fields.length && isBox(fields[to]))
            to++;

        return fields.slice(from, to);
    }

    function putCode(field, code) {
        const boxes = digits(field);

        if (boxes.length > 1)
            boxes.slice(0, code.length).forEach((box, at) => put(box, code[at]));
        else
            put(field, code);
    }

    // --- What is shown over the page -----------------------------------------------------------

    const STYLE = `
        :host { all: initial; }
        .box { font: 13px/1.4 system-ui, sans-serif; color: #0f1115; background: #fff;
            border: 1px solid #0f111526; border-radius: 10px; padding: 5px; overflow: hidden;
            box-shadow: 0 8px 28px #0003; box-sizing: border-box; }
        button { all: unset; box-sizing: border-box; cursor: pointer; border-radius: 7px; }
        .row { display: block; width: 100%; padding: 6px 9px; }
        .row:hover, .row:focus-visible, .row.on { background: #0b62d61f; }
        .title { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
        .about { color: #555963; font-size: 12px; overflow: hidden; text-overflow: ellipsis;
            white-space: nowrap; }
        .code { font-family: ui-monospace, monospace; white-space: normal; word-break: break-all; }
        .ask { padding: 10px 11px; }
        .acts { display: flex; justify-content: flex-end; gap: 7px; padding-top: 10px; }
        .acts button { padding: 5px 12px; border: 1px solid #0f111526; }
        .acts .main { background: #0b62d6; color: #fff; border-color: #0b62d6; }
        .bad { color: #dc2626; }
        @media (prefers-color-scheme: dark) {
            .box { color: #eceef2; background: #1d1f24; border-color: #fff3; }
            .about { color: #a3a8b4; }
            .acts button { border-color: #fff3; }
        }`;

    function make(tag, name, text, ...children) {
        const made = document.createElement(tag);

        made.className = name;

        if (text)
            made.textContent = text;

        made.append(...children);
        return made;
    }

    // A box above everything in the page, which the page can neither read nor press.
    class Box {
        #host = document.createElement('div');
        #since = 0;
        #acts = new Map();
        body = make('div', 'box');

        constructor() {
            const root = this.#host.attachShadow({mode: 'closed'});
            const style = document.createElement('style');

            style.textContent = STYLE;
            root.append(style, this.body);
            this.#host.popover = 'manual';
            this.#host.style.cssText = `all: initial !important; position: fixed !important;
                margin: 0 !important; padding: 0 !important; border: 0 !important;
                background: transparent !important; overflow: visible !important;`;
            // Keys pressed in it are not the page's.
            for (const kind of ['keydown', 'keyup', 'keypress'])
                this.#host.addEventListener(kind, event => event.stopPropagation());
        }

        show(...children) {
            for (const button of this.#acts.keys()) {
                button.classList.remove('on');

                if (!children.some(child => child.contains(button)))
                    this.#acts.delete(button);
            }

            this.body.replaceChildren(...children);

            if (!this.#host.isConnected) {
                document.documentElement.append(this.#host);
                this.#host.showPopover();
            }

            this.#since = performance.now();
        }

        place(style) {
            for (const [name, value] of Object.entries(style))
                this.#host.style.setProperty(name, value, 'important');
        }

        close() {
            this.#host.remove();
        }

        get open() {
            return this.#host.isConnected;
        }

        has(event) {
            return event.composedPath().includes(this.#host);
        }

        // A page can fade the box out, move it or lay it under the pointer: then a click is no
        // answer.
        #honest(event) {
            if (!event.isTrusted || performance.now() - this.#since < SETTLE_MS)
                return false;

            for (const part of [this.#host, document.documentElement]) {
                const style = getComputedStyle(part);

                if (style.opacity !== '1' || style.visibility !== 'visible' ||
                    style.filter !== 'none' || style.transform !== 'none' ||
                    style.clipPath !== 'none' || style.maskImage !== 'none')
                    return false;
            }

            const box = this.#host.getBoundingClientRect();
            const [x, y] = [box.left + box.width / 2, box.top + box.height / 2];

            return this.#host.matches(':popover-open') &&
                document.elementFromPoint(x, y) === this.#host;
        }

        // Up, down and Enter in the field. Whether it was for the list.
        key(event) {
            const buttons = [...this.#acts.keys()];
            const at = buttons.findIndex(button => button.classList.contains('on'));
            const step = {ArrowDown: 1, ArrowUp: -1}[event.key];

            if (step) {
                const next = at < 0 && step < 0 ? buttons.length - 1
                    : (at + step + buttons.length) % buttons.length;

                buttons[at]?.classList.remove('on');
                buttons[next]?.classList.add('on');
                return true;
            }

            if (event.key !== 'Enter' || at < 0)
                return false;

            if (this.#honest(event))
                this.#acts.get(buttons[at])();

            return true;
        }

        press(button, act) {
            this.#acts.set(button, act);
            // The field keeps the caret.
            button.addEventListener('mousedown', event => event.preventDefault());
            button.addEventListener('click', event => {
                event.stopPropagation();

                if (this.#honest(event))
                    act();
            });
            return button;
        }
    }

    // --- Under a field ---------------------------------------------------------------------------

    const list = new Box();
    let near = null;

    function closeList() {
        list.close();
        near = null;
    }

    function follow() {
        if (!near)
            return;

        const box = near.getBoundingClientRect();

        if (!near.isConnected || box.bottom < 0 || box.top > innerHeight) {
            closeList();
            return;
        }

        const wide = Math.min(Math.max(box.width, 230), 360, innerWidth - 8);

        list.place({
            left: `${Math.max(4, Math.min(box.left, innerWidth - wide - 4))}px`,
            top: `${box.bottom + 4}px`,
            right: 'auto',
            bottom: 'auto',
            width: `${wide}px`,
            height: 'auto',
        });
    }

    const row = (title, about, act, look = '') => list.press(make('button', 'row', '',
        make('div', 'title', title), make('div', `about ${look}`, about)), act);

    async function fill(field, login) {
        const secret = await send({kind: 'fill', id: login.id});

        if (secret?.answer !== 'filled') {
            offerFor(field);
            return;
        }

        closeList();

        if (isCode(field)) {
            if (secret.code)
                putCode(field, secret.code);

            return;
        }

        const {name, passwords} = group(field);
        const old = passwords.filter(other => !fresh({passwords, fields: []}).includes(other));
        const place = isPassword(field) ? field : old[0];

        if (name && secret.username && name !== place)
            put(name, secret.username);

        if (place)
            put(place, secret.password);
    }

    async function suggest(field) {
        const made = await send({kind: 'password'});

        if (made?.answer !== 'password' || near !== field)
            return null;

        const about = make('div', 'about code', made.password);
        const button = make('button', 'row', '', make('div', 'title', 'Use a strong password'),
            about);

        return list.press(button, () => {
            closeList();

            for (const other of fresh(group(field)))
                put(other, made.password);
        });
    }

    // Of what kind the field is, when it is one of a card or an address.
    function walletOf(field) {
        // Nobody gets a card over a line others can read.
        const kinds = isSecureContext ? ['card', 'address'] : ['address'];

        return kinds.find(kind => tools.partOf(kind, field) &&
            [...tools.find(kind, field)?.values() ?? []].flat().includes(field)) ?? null;
    }

    async function fillWallet(field, kind, choice) {
        const kept = await send({kind, id: choice.id});

        if (kept?.answer !== kind) {
            offerFor(field);
            return;
        }

        closeList();

        const found = tools.find(kind, field);

        if (found)
            tools.fill(kind, kept, found);
    }

    async function walletRows(field, kind) {
        const found = await send({kind: kind === 'card' ? 'cards' : 'addresses'});

        if (found?.answer !== 'choices' || near !== field)
            return [];

        return found.choices.map(choice => row(choice.title, choice.about,
            () => fillWallet(field, kind, choice)));
    }

    // Where the vault was locked: once it is not, its logins are offered there.
    let locked = null;

    async function offerFor(field) {
        const parts = group(field);
        const isNew = fresh(parts).includes(field);
        const wallet = walletOf(field);
        const code = isCode(field) && wallet !== 'card';
        const login = wallet !== 'card' && (isNew || code || isPassword(field) ||
            field === parts.name);

        if (!login && !wallet) {
            closeList();
            return;
        }

        near = field;

        const found = await send({kind: 'find'});

        // Another field meanwhile.
        if (near !== field)
            return;

        const rows = [];

        if (found?.answer === 'locked')
            rows.push(row('Unlock Aujar', 'The vault is locked', () => {
                closeList();
                locked = field;
                send({kind: 'unlock'});
            }));

        if (login && isNew && ['logins', 'locked'].includes(found?.answer))
            rows.push(await suggest(field));

        if (login && !isNew && found?.answer === 'logins') {
            for (const login of found.logins.filter(login => !code || login.codes)) {
                rows.push(row(login.title, code ? 'One-time code' : login.username || 'No username',
                    () => fill(field, login)));
            }
        }

        if (wallet && found?.answer === 'logins')
            rows.push(...await walletRows(field, wallet));

        if (near !== field)
            return;

        // Aujar was not asked to help here, or has nothing: the page is left alone.
        if (!rows.some(Boolean)) {
            closeList();
            return;
        }

        list.show(...rows.filter(Boolean));
        follow();
    }

    const isOurs = field => isPassword(field) || isCode(field) || isText(field) ||
        field instanceof Element && Boolean(walletOf(field));

    document.addEventListener('focusin', event => {
        const field = event.composedPath()[0];

        if (list.has(event) || tools.state.filling)
            return;

        if (isOurs(field) && event.isTrusted && isShown(field))
            offerFor(field);
        else
            closeList();
    }, true);
    document.addEventListener('mousedown', event => {
        const field = event.composedPath()[0];

        if (list.has(event))
            return;

        // Clicked again after it was closed.
        if (event.isTrusted && field === document.activeElement && isOurs(field) && !list.open)
            offerFor(field);
        else if (field !== near)
            closeList();
    }, true);
    document.addEventListener('keydown', event => {
        if (!list.open || !event.isTrusted || event.composedPath()[0] !== near)
            return;

        if (event.key === 'Escape')
            closeList();
        else if (!list.key(event))
            return;

        event.preventDefault();
        event.stopImmediatePropagation();
    }, true);
    document.addEventListener('input', event => {
        // Typing by hand: the list would be in the way.
        if (event.isTrusted && event.composedPath()[0] === near)
            closeList();
    }, true);
    // A page for a code often goes to its field before this script is there.
    if (isCode(document.activeElement) && isShown(document.activeElement))
        offerFor(document.activeElement);

    addEventListener('scroll', follow, {capture: true, passive: true});
    addEventListener('resize', follow, {passive: true});

    // --- Saving --------------------------------------------------------------------------------

    let last = '';

    function note(field) {
        const parts = group(field);
        const made = fresh(parts);
        const password = (made[0] ?? parts.passwords[0])?.value ?? '';
        const username = parts.name?.value ?? '';
        const key = JSON.stringify([username, password]);

        // The two new ones differ: the page will say so.
        if (!password || made.length > 1 && made[0].value !== made[1].value || key === last)
            return;

        last = key;
        send({kind: 'seen', username, password}).then(() => {
            // Pages that sign in without loading another one.
            setTimeout(ask, 2500);
        });
    }

    const anyPassword = within => [...within.querySelectorAll('input[type=password]')]
        .find(field => field.value && isShown(field));

    document.addEventListener('submit', event => {
        const field = event.target instanceof HTMLFormElement && anyPassword(event.target);

        if (field)
            note(field);
    }, true);
    document.addEventListener('keydown', event => {
        const field = event.composedPath()[0];

        if (event.isTrusted && event.key === 'Enter' && isPassword(field))
            note(field);
    }, true);
    document.addEventListener('click', event => {
        const button = event.composedPath().find(part => part instanceof Element &&
            part.matches('button, input[type=submit], input[type=button], [role=button]'));
        const field = event.isTrusted && button && !list.has(event) &&
            anyPassword(button.closest('form') ?? document);

        if (field)
            note(field);
    }, true);

    const banner = new Box();

    banner.place({top: '14px', right: '14px', bottom: 'auto', left: 'auto', width: '310px',
        height: 'auto'});

    async function ask() {
        // Once, by the page itself.
        if (window.top !== window || banner.open)
            return;

        const offer = await send({kind: 'offer'});

        if (!offer || banner.open)
            return;

        const title = offer.changed ? `Change the password of “${offer.title}”?`
            : 'Save this password in Aujar?';
        const about = make('div', 'about', [offer.username, offer.site].filter(Boolean).join(' · '));
        const no = banner.press(make('button', '', 'Not now'), () => {
            banner.close();
            send({kind: 'dismiss'});
        });
        const yes = banner.press(make('button', 'main', offer.changed ? 'Change' : 'Save'),
            async () => {
                const answer = await send({kind: 'save'});

                if (answer?.answer === 'saved') {
                    about.textContent = 'Saved in Aujar';
                    acts.remove();
                    setTimeout(() => banner.close(), 1600);
                } else if (answer?.answer === 'locked') {
                    about.textContent = 'Unlock Aujar, then press the button again';
                    send({kind: 'unlock'});
                } else {
                    about.className = 'about bad';
                    about.textContent = answer?.message ?? 'Aujar cannot be reached';
                }
            });
        const acts = make('div', 'acts', '', no, yes);

        banner.show(make('div', 'ask', '', make('div', 'title', title), about, acts));
    }

    ask();

    // --- From the popup ----------------------------------------------------------------------------

    api.runtime.onMessage.addListener((message, sender, reply) => {
        if (sender.id === api.runtime.id && message?.kind === 'unlocked') {
            if (locked?.isConnected)
                offerFor(locked);

            locked = null;
            return false;
        }

        if (sender.id !== api.runtime.id || sender.tab || window.top !== window)
            return false;

        // The first code of a key that was just kept, for the page that wants to see one.
        if (message?.kind === 'code') {
            const field = [...document.querySelectorAll('input')].filter(isShown).find(isCode);

            if (field)
                putCode(field, String(message.code));

            reply(Boolean(field));
            return false;
        }

        if (message?.kind !== 'choose')
            return false;

        const fields = [...document.querySelectorAll('input')].filter(isShown);
        const field = fields.find(isCode) ?? fields.find(isPassword) ??
            fields.find(isName);

        if (field)
            fill(field, {id: message.id});

        reply(Boolean(field));
        return false;
    });
})();
