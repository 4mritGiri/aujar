// What a QR code says, and what can be done with it. Nothing is opened by itself.

import * as native from './native.js';
import {act, app, writable} from './store.js';
import {icon, make, say, titled} from './ui.js';

// `S:my \; net;` and the like: a sign after \ is only itself.
function parts(text) {
    const all = {};

    for (const [, name, value] of text.matchAll(/([A-Z]+):((?:\\.|[^\\;])*);?/gi))
        all[name.toUpperCase()] ??= value.replace(/\\(.)/g, '$1');

    return all;
}

// The lines of a visiting card that people read.
function contact(words) {
    const lines = words.replace(/\r?\n[ \t]/g, '').split(/\r?\n/);
    const all = name => lines.filter(line => new RegExp(`^(item\\d+\\.)?${name}[;:]`, 'i').test(line))
        .map(line => line.slice(line.indexOf(':') + 1).replace(/\\n/gi, ' ').replace(/\\(.)/g, '$1').trim());

    return {name: all('FN')[0] ?? all('N')[0]?.split(';').filter(Boolean).reverse().join(' ') ?? 'Contact',
        lines: [...all('ORG').map(text => text.replace(/;+/g, ' ')), ...all('TEL').map(text => text.replace(/^tel:/i, '')),
            ...all('EMAIL'), ...all('URL'), ...all('ADR').map(text => text.split(';').filter(Boolean).join(', '))]
            .filter(Boolean)};
}

// `{title, text, link, copy, secret}`
export function understand(words) {
    const text = words.trim();

    if (/^https?:\/\/\S+$/i.test(text))
        return {title: 'Link', text, link: [text, 'Open the link']};

    if (/^mailto:/i.test(text) || /^MATMSG:/i.test(text)) {
        const to = /^mailto:/i.test(text) ? text : `mailto:${parts(text.slice(7)).TO ?? ''}`;

        return {title: 'Mail address', text: to.slice(7).split('?')[0], link: [to, 'Write a mail']};
    }

    if (/^tel:[+\d\s().*#-]+$/i.test(text))
        return {title: 'Telephone number', text: text.slice(4), link: [text, 'Call']};

    if (/^WIFI:/i.test(text)) {
        const {S: name = '', P: password = '', T: kind = ''} = parts(text.slice(5));

        return {title: `Wi-Fi: ${name}`, text: password ? `Password: ${password}` : 'It has no password',
            note: [`Name: ${name}`, kind && `Kind: ${kind}`, password && `Password: ${password}`].filter(Boolean).join('\n\n'),
            copy: password && [password, 'Copy the password']};
    }

    if (/^BEGIN:VCARD/i.test(text)) {
        const {name, lines} = contact(text);

        return {title: name, text: lines.join('\n'), note: lines.join('\n\n')};
    }

    if (/^MECARD:/i.test(text)) {
        const {N: name = 'Contact', TEL, EMAIL, URL, ADR} = parts(text.slice(7));
        const lines = [TEL, EMAIL, URL, ADR].filter(Boolean);

        return {title: name.split(',').reverse().join(' ').trim(), text: lines.join('\n'), note: lines.join('\n\n')};
    }

    if (/^otpauth:/i.test(text))
        return {title: 'Key for sign-in codes', text: 'Whoever has it can make your codes. Add it to a login in Aujar\u2019s ' +
            'vault on your computer.', secret: true};

    if (/^AUJAR-/i.test(text))
        return {title: 'Code of a computer', text: 'It connects this phone: Settings \u203a Sync here has the place for it.',
            secret: true};

    return {title: 'QR code', text};
}

const copy = (text, said) => navigator.clipboard.writeText(text).then(() => say(said), () => say('It cannot be copied here'));

// `show(id)`: go to the note that was made of it.
export function showCode(words, {folder = '', show = null} = {}) {
    const {title, text, link, copy: other, note, secret} = understand(words);
    const box = titled(title,
        other && ['lock', other[1], () => copy(other[0], 'Copied')],
        ['copy', other ? 'Copy everything' : 'Copy', () => copy(link && title !== 'Link' ? text : words, 'Copied')],
        !secret && writable() && app.notes && ['notes', 'Make a note of it', () => {
            const id = act({do: 'add', note: {kind: 'document', folder, title: title === 'Link' ? '' : title,
                text: note ?? text}});

            if (id)
                say('Kept in a new note', show ? 'Show' : '', show && (() => show(id)));
        }],
        !secret && (native.isApp || navigator.share) && ['share', 'Share', () => native.share(title, words)]);

    box.querySelector('h2').after(make('p', 'code-words', text));

    if (link) {
        // A real link, so that the phone knows that it was tapped.
        const open = make('a', 'pick', icon('out'), make('span', '', link[1]));

        Object.assign(open, {href: link[0], target: '_blank', rel: 'noopener noreferrer'});
        open.addEventListener('click', () => setTimeout(() => box.close()));
        box.querySelector('.code-words').after(open);
    }

    return box;
}
