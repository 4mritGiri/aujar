// In every page and frame, before content.js: which fields want a card or an address, and how to
// fill in a field. A payment page often has its card fields in a frame of another website; there
// only this script is at work, and only for what was chosen in the extension's own window.
'use strict';

globalThis.aujarFields = (() => {
    const api = globalThis.browser ?? globalThis.chrome;

    // As it is written: Firefox leaves out of `field.autocomplete` what it does not know itself.
    const hint = field => (field.getAttribute('autocomplete') ?? '').toLowerCase();
    const isField = field => field instanceof HTMLSelectElement ||
        field instanceof HTMLTextAreaElement || field instanceof HTMLInputElement &&
        ['text', 'tel', 'number', 'password', 'email', 'month', 'search', ''].includes(field.type);
    const words = field => [field.name, field.id, field.placeholder,
        field.getAttribute('aria-label'), field.labels?.[0]?.textContent?.slice(0, 80)]
        .filter(Boolean).join(' ').toLowerCase().replace(/[-_\[\].]+/g, ' ');

    // Whether a person can see it: a page could have more fields than it shows.
    function isSeen(field) {
        const box = field.getBoundingClientRect();

        return !field.disabled && !field.readOnly && box.width > 20 && box.height > 8 &&
            box.right + scrollX > 0 && box.bottom + scrollY > 0 &&
            field.checkVisibility({opacityProperty: true, visibilityProperty: true,
                contentVisibilityAuto: false});
    }

    const HINTS = {
        card: {
            'cc-number': 'number', 'cc-name': 'holder', 'cc-given-name': 'given',
            'cc-family-name': 'family', 'cc-exp': 'until', 'cc-exp-month': 'month',
            'cc-exp-year': 'year', 'cc-csc': 'code',
        },
        address: {
            'name': 'name', 'given-name': 'given', 'family-name': 'family',
            'organization': 'company', 'street-address': 'street', 'address-line1': 'street',
            'address-line2': 'more', 'address-level2': 'city', 'address-level1': 'state',
            'postal-code': 'code', 'country': 'country', 'country-name': 'country',
            'tel': 'phone', 'tel-national': 'phone', 'email': 'email',
        },
    };
    // For fields without one. The first that fits.
    const WORDS = {
        card: [
            [/gift|loyalty|member|library|citizen|\bid card|sim card/, null],
            [/card ?(number|num|no)\b|\bcc ?(number|num|no)\b|\bpan\b/, 'number'],
            [/\bcv[cv]2?\b|\bcsc\b|card (security|verification)/, 'code'],
            [/card ?holder|name on (the )?card|\bcc ?name\b/, 'holder'],
            [/\bmm ?\/ ?y{2,4}\b/, 'until'],
            [/exp\w*( date)? ?(month|mm)\b|card ?month/, 'month'],
            [/exp\w*( date)? ?(year|yy|yyyy)\b|card ?year/, 'year'],
            [/\bexp(iry|iration|ires|date)?\b|valid (until|thru|to)/, 'until'],
        ],
        address: [
            [/user ?name|search|coupon|card/, null],
            [/e ?mail/, 'email'],
            [/first ?name|given ?name|\bfname\b/, 'given'],
            [/last ?name|family ?name|surname|\blname\b/, 'family'],
            [/company|organi[sz]ation|business ?name/, 'company'],
            [/full ?name|your name|recipient|^name( name)*\b/, 'name'],
            [/address ?(line)? ?2|apartment|\bapt\b|suite|landmark/, 'more'],
            [/street|address ?(line)? ?1|\baddress\b/, 'street'],
            [/\b(city|town|locality|municipality)\b/, 'city'],
            [/\b(state|province|region|district)\b/, 'state'],
            [/\bzip|post(al)? ?code|pin ?code/, 'code'],
            [/country/, 'country'],
            [/phone|mobile|\btel\b/, 'phone'],
        ],
    };

    // Which part of a card or an address a field wants, and whether it says so itself.
    function partOf(kind, field) {
        if (!isField(field))
            return null;

        const said = hint(field).split(/\s+/).filter(Boolean);
        const told = HINTS[kind][said.at(-1)] ?? null;

        if (told)
            return {part: told, sure: true};

        // It wants something else.
        if (said.some(word => !['on', 'off', 'nope', 'new-password'].includes(word)) ||
            field.type === 'password' && kind === 'address')
            return null;

        const text = words(field);
        const found = WORDS[kind].find(([fits]) => fits.test(text));

        return found?.[1] ? {part: found[1], sure: false} : null;
    }

    // `billing` and `shipping` are two addresses in one form.
    const side = field => hint(field).split(/\s+/)
        .find(word => ['billing', 'shipping'].includes(word)) ?? '';

    // The fields of a card or an address: by their part, those beside `near` or on the whole page.
    // `null` when there are too few to be one.
    function find(kind, near = null) {
        const root = near?.form ?? near?.getRootNode() ?? document;
        const found = new Map();
        let sure = false;

        for (const field of root.querySelectorAll('input, select, textarea')) {
            const what = partOf(kind, field);

            if (!what || !isSeen(field) || near && side(field) !== side(near))
                continue;

            sure ||= what.sure;

            const before = found.get(what.part);

            // A number in four boxes; otherwise the first field, or the one that is asked about.
            if (before && kind === 'card' && what.part === 'number' && field.maxLength === 4)
                before.push(field);
            else if (!before || field === near)
                found.set(what.part, [field]);
        }

        const enough = kind === 'card'
            ? found.has('number') || found.has('code') || sure
            : found.size >= 3 && (found.has('street') || found.has('city') || found.has('code'));

        return enough && found.size ? found : null;
    }

    // --- Filling in ----------------------------------------------------------------------------

    const state = {filling: false};

    function put(field, value) {
        const type = field instanceof HTMLSelectElement ? HTMLSelectElement
            : field instanceof HTMLTextAreaElement ? HTMLTextAreaElement : HTMLInputElement;

        // While fields are filled in, going to them is not the person's doing.
        state.filling = true;
        field.focus();
        Object.getOwnPropertyDescriptor(type.prototype, 'value').set.call(field, value);
        field.dispatchEvent(new Event('input', {bubbles: true}));
        field.dispatchEvent(new Event('change', {bubbles: true}));
        state.filling = false;
    }

    const plain = text => text.normalize('NFKD').replace(/\p{M}/gu, '').toLowerCase()
        .replace(/[^\p{L}\p{N}]+/gu, ' ').trim();

    // Put the first of `values` that fits: any in a text field, one of its choices in a list.
    function putOne(field, values) {
        const wanted = values.filter(Boolean).map(String);

        if (!wanted.length)
            return;

        if (!(field instanceof HTMLSelectElement)) {
            put(field, wanted[0]);
            return;
        }

        const choices = [...field.options].filter(choice => !choice.disabled && choice.value);
        const same = (value, test) => choices.find(choice =>
            test(plain(choice.value), plain(value)) || test(plain(choice.text), plain(value)));

        for (const test of [(a, b) => a === b, (a, b) => a.startsWith(`${b} `)]) {
            for (const value of wanted) {
                const choice = plain(value) && same(value, test);

                if (choice) {
                    put(field, choice.value);
                    return;
                }
            }
        }
    }

    // `Nepal` and `NP`, whichever of them was typed.
    function countries(text) {
        const names = new Intl.DisplayNames(['en'], {type: 'region', fallback: 'none'});
        const letters = [...'ABCDEFGHIJKLMNOPQRSTUVWXYZ'];
        const code = letters.flatMap(a => letters.map(b => a + b))
            .find(code => code === text.trim().toUpperCase() ||
                plain(names.of(code) ?? '') === plain(text));

        return [text, code && names.of(code), code];
    }

    const two = number => String(number).padStart(2, '0');

    function cardValues(card, part, field) {
        const {month, year} = card;
        const name = String(card.holder ?? '').trim().split(/\s+/);

        switch (part) {
        case 'number':
            return [card.number];
        case 'code':
            return [card.code];
        case 'holder':
            return [card.holder];
        case 'given':
            return [name.slice(0, -1).join(' ') || name[0]];
        case 'family':
            return [name.length > 1 && name.at(-1)];
        case 'month':
            return month ? [two(month), month, new Date(2000, month - 1, 1)
                .toLocaleString('en', {month: 'long'}), new Date(2000, month - 1, 1)
                .toLocaleString('en', {month: 'short'})] : [];
        case 'year':
            return !year ? [] : field.maxLength === 2 || /^yy$/i.test(field.placeholder ?? '')
                ? [two(year % 100)] : [year, two(year % 100)];
        default:
            if (!month || !year)
                return [];

            if (field.type === 'month')
                return [`${year}-${two(month)}`];

            return [/yyyy/i.test(field.placeholder ?? '') ? `${two(month)}/${year}`
                : `${two(month)}/${two(year % 100)}`];
        }
    }

    function addressValues(address, part, field, found) {
        const name = String(address.name ?? '').trim().split(/\s+/);

        switch (part) {
        case 'given':
            return [name.slice(0, -1).join(' ') || name[0]];
        case 'family':
            return [name.length > 1 && name.at(-1)];
        case 'street':
            // Its second line has no field of its own.
            return [found.has('more') ? address.street
                : [address.street, address.more].filter(Boolean)
                    .join(field instanceof HTMLTextAreaElement ? '\n' : ', ')];
        case 'country':
            return address.country ? countries(address.country) : [];
        default:
            return [address[part]];
        }
    }

    function fill(kind, kept, found) {
        for (const [part, fields] of found) {
            const [field] = fields;

            if (part === 'number' && fields.length > 1) {
                fields.forEach((box, at) =>
                    putOne(box, [String(kept.number ?? '').slice(at * 4, at * 4 + 4)]));
                continue;
            }

            putOne(field, kind === 'card' ? cardValues(kept, part, field)
                : addressValues(kept, part, field, found));
        }
    }

    // --- From the popup ------------------------------------------------------------------------

    // Tells this page from one that takes its place in the same frame.
    const me = Array.from(crypto.getRandomValues(new Uint8Array(16)),
        byte => byte.toString(16).padStart(2, '0')).join('');

    api.runtime.onMessage.addListener((message, sender, reply) => {
        if (sender.id !== api.runtime.id || sender.tab)
            return false;

        // Every frame with such fields says so by itself; an answer would come from one only.
        if (message?.kind === 'which') {
            const [card, address] = ['card', 'address'].map(kind => find(kind));

            if (card || address)
                api.runtime.sendMessage({
                    kind: 'fields',
                    me,
                    card: card && [...card.keys()],
                    address: Boolean(address),
                }).catch(() => {});
        } else if (message?.kind === 'put' && message.me === me) {
            const found = find(message.what);

            if (found)
                fill(message.what, message.kept, found);

            reply(Boolean(found));
        }

        return false;
    });

    return {partOf, find, fill, put, state, hint, isSeen};
})();
