// Opens files: PDFs, e-books, office documents, texts and pictures.

import {Epub, page_of, words_of} from './notes.js';
import {canvasOf, jpegOf, mayLeave, newKey, noteOfFile, photoOf, sendOrSave, wholePage, work}
    from './paper.js';
import {scan} from './scan.js';
import {app, changed, now, pickFiles, places, typeOf, writable} from './store.js';
import * as kept from './kept.js';
import {ask, askFor, button, dot, during, make, round, say, svg, titled} from './ui.js';

const OFFICE = ['docx', 'xlsx', 'xlsm', 'pptx', 'odt', 'ods', 'odp'];
const TEXTS = ['md', 'markdown', 'txt', 'csv', 'log', 'json', 'xml', 'html', 'htm', 'yml', 'yaml', 'toml', 'ini'];
const PICTURES = ['png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp', 'avif', 'svg'];

const endingOf = name => name.split('.').at(-1).toLowerCase();

export const canRead = name => ['pdf', 'epub', ...OFFICE, ...TEXTS, ...PICTURES].includes(endingOf(name));

// `keep` puts a changed file in the place of the old one. `inNote`: it is in the notes already.
export async function read({name, bytes, folder = '', keep = null, inNote = false}) {
    const ending = endingOf(name);

    try {
        if (ending === 'pdf')
            await readPdf(name, bytes, folder, inNote, keep);
        else if (ending === 'epub')
            await readBook(name, bytes, folder, inNote);
        else if (PICTURES.includes(ending))
            readPicture(name, bytes, folder, inNote);
        else
            readText(name, ending, bytes, folder, inNote);
    } catch (fault) {
        say(`${name}: ${fault.message}`);
    }
}

const moreRows = (name, bytes, folder, inNote) => [!inNote && writable() && ['notes', 'Keep it in a note',
    () => noteOfFile(name, typeOf(name), bytes, folder)], ['share', 'Share or save', () => sendOrSave(name, typeOf(name), bytes)]];

const shortName = name => name.replace(/\.\w+$/, '');

// ---- Texts and pictures ------------------------------------------------------------------------

function readPicture(name, bytes, folder, inNote) {
    const address = URL.createObjectURL(new Blob([bytes], {type: typeOf(name)}));
    const box = wholePage('seen', [head(name, () => box.close(), round('more', 'More', () => titled(name,
        ...moreRows(name, bytes, folder, inNote)))), make('div', 'view', Object.assign(make('img'), {src: address, alt: name}))],
    {closed: () => URL.revokeObjectURL(address)});
}

const head = (name, leave, ...tools) => make('div', 'top', round('back', 'Back', leave),
    make('h1', 'title grow', shortName(name)), ...tools);

function readText(name, ending, bytes, folder, inNote) {
    let text = '';

    if (OFFICE.includes(ending)) {
        text = words_of(ending, bytes);
    } else {
        text = new TextDecoder().decode(bytes);

        // As it is written, but for the kinds that are meant to be seen otherwise.
        if (!['md', 'markdown', 'txt', 'csv'].includes(ending))
            text = `\`\`\`${ending}\n${text.replaceAll('```', '\u02cb\u02cb\u02cb')}\n\`\`\``;
    }

    const page = make('div', 'text reading');

    if (ending === 'csv') {
        page.append(make('pre', '', text));
    } else {
        for (const {html} of JSON.parse(page_of(text, ...places()))) {
            const box = make('div', 'block');

            // Only tags that `aujar_vault::notes::html` writes.
            box.innerHTML = html;
            page.append(box);
        }
    }

    const box = wholePage('seen', [head(name, () => box.close(),
        writable() ? round('pen', 'Make a note of it', () => {
            box.close();

            try {
                const id = ['csv', 'md', 'markdown', 'txt', ...OFFICE].includes(ending)
                    ? app.notes.takeFile(name, bytes, folder, now()) : null;

                if (id) {
                    changed();
                    app.go({view: 'note', id});
                } else {
                    app.make({kind: 'document', folder, title: shortName(name), text});
                }
            } catch (fault) {
                say(fault.message);
            }
        }) : null, round('more', 'More', () => titled(name, ...moreRows(name, bytes, folder, inNote)))), page]);
}

// ---- E-books -----------------------------------------------------------------------------------

async function readBook(name, bytes, folder, inNote) {
    const book = new Epub(bytes);
    const chapters = book.chapters();
    const title = book.title || shortName(name);
    // Where one was reading, and how large the letters are.
    const known = await kept.get('reading') ?? {};
    let [at, size] = known[title] ?? [0, 18];
    const addresses = [];
    const page = make('div', 'text reading book');
    const place = make('span', 'grow dim');
    const keepPlace = () => {
        known[title] = [at, size];
        kept.put('reading', known);
    };
    const nameOf = index => chapters[index] || `Part ${index + 1}`;

    function show(to, spot = '') {
        at = Math.max(0, Math.min(chapters.length - 1, to));
        addresses.splice(0).forEach(address => URL.revokeObjectURL(address));

        try {
            // Only tags that `aujar_vault::notes::epub` lets through.
            page.innerHTML = book.chapter(at);
        } catch (fault) {
            page.replaceChildren(make('p', 'quiet', fault.message));
        }

        for (const image of page.querySelectorAll('img[data-in-book]')) {
            const path = image.dataset.inBook;
            const picture = book.picture(path);

            if (picture) {
                const address = URL.createObjectURL(new Blob([picture], {type: typeOf(path)}));

                addresses.push(address);
                image.src = address;
            } else {
                image.remove();
            }
        }

        page.style.fontSize = `${size}px`;
        place.textContent = `${at + 1} of ${chapters.length}`;
        page.scrollTop = 0;
        keepPlace();

        if (spot)
            [...page.querySelectorAll('[data-id]')].find(one => one.dataset.id === spot)?.scrollIntoView();
    }

    page.addEventListener('click', event => {
        const link = event.target.closest('a[data-chapter]');

        if (link) {
            event.preventDefault();
            show(Number(link.dataset.chapter), link.dataset.place);
        }
    });

    const larger = by => {
        size = Math.max(12, Math.min(32, size + by));
        page.style.fontSize = `${size}px`;
        keepPlace();
    };
    const box = wholePage('seen', [head(title, () => box.close(),
        round('list', 'Chapters', () => titled(book.author ? `${title}, ${book.author}` : title,
            ...chapters.map((_, index) => ['notes', nameOf(index), () => show(index), index === at ? 'on' : '']))),
        round('more', 'More', () => titled(title, ['plus', 'Larger letters', () => larger(2)],
            ['minus', 'Smaller letters', () => larger(-2)], ...moreRows(name, bytes, folder, inNote)))), page,
    make('div', 'acts turning', round('back', 'Chapter before', () => show(at - 1)), place,
        round('next', 'Next chapter', () => show(at + 1)))], {closed: () => {
        addresses.forEach(address => URL.revokeObjectURL(address));
        book.free();
    }});

    show(at);
}

// ---- PDFs --------------------------------------------------------------------------------------

const INKS = ['#1e1e1e', '#e03131', '#1971c2', '#2f9e44'];
const TOOLS = [['hand', 'hand', 'Move pages'], ['pen', 'draw', 'Pen'], ['marker', 'mark', 'Highlighter'],
    ['words', 'text', 'Write'], ['move', 'select', 'Move what was added'], ['rubber', 'erase', 'Eraser']];
const HIGHLIGHT = '#ffe100';

async function openPdf(name, bytes) {
    const key = newKey();
    let password = '';

    for (;;) {
        try {
            // The worker gets a copy: the bytes are needed again for saving.
            return {key, password, sizes: await work('open', key, bytes, password)};
        } catch (fault) {
            if (fault.message !== 'a password is needed')
                throw fault;

            const given = await askFor(password ? 'That was not the password' : `Password of ${name}`, '', {type: 'password'});

            if (given === null)
                return null;

            password = given;
        }
    }
}

// A page and its size, after its turns.
const sizeOf = page => page.turn % 2 ? [page.size[1], page.size[0]] : page.size;

async function readPdf(name, bytes, folder, inNote, keep) {
    const first = await openPdf(name, bytes);

    if (!first)
        return;

    const files = [{...first, bytes}];
    const pictures = [];
    const pagesOf = (file, {sizes}) => Array.from({length: sizes.length / 2}, (_, at) =>
        ({from: [file, at], turn: 0, marks: [], size: [sizes[at * 2], sizes[at * 2 + 1]]}));
    let pages = pagesOf(0, first);
    const start = JSON.stringify(pages);
    const past = [];
    let zoom = 1;
    let tool = 'hand';
    let ink = INKS[0];
    let editing = false;
    let saved = start;
    const isChanged = () => JSON.stringify(pages) !== saved;
    const list = make('div', 'pages');
    const bar = make('div', 'acts wrap tools-of');
    const place = make('span', 'dim');
    const boxes = new Map();

    // ---- Showing

    // Pages are drawn when they come into sight, and let go when they are far.
    const seen = new IntersectionObserver(rows => {
        for (const {target, isIntersecting} of rows) {
            if (isIntersecting)
                drawPage(target).catch(fault => say(fault.message));
            else
                target.querySelector('canvas')?.remove();
        }
    }, {root: list, rootMargin: '100% 0px'});

    async function drawPage(box) {
        const {page} = box;
        const wide = Math.min(3000, Math.round(box.clientWidth * Math.min(devicePixelRatio, 2.5)));
        const round = box.round = (box.round ?? 0) + 1;

        if (page.picture !== undefined || !page.from)
            return;

        const [file, at] = page.from;
        const canvas = canvasOf(await work('draw', files[file].key, at, page.turn % 2 ? wide * page.size[0] / page.size[1]
            : wide), page.turn);

        if (round === box.round && box.isConnected) {
            box.querySelector('canvas')?.remove();
            box.prepend(canvas);
        }
    }

    const lookOf = ({from, turn}) => JSON.stringify([from, turn]);

    function marksOf(page) {
        const [wide, high] = sizeOf(page);
        const made = svg('svg', {viewBox: `0 0 ${wide} ${high}`});

        if (page.picture !== undefined) {
            const [w, h] = page.size;

            made.append(svg('image', {href: pictures[page.picture].address, width: w, height: h, preserveAspectRatio: 'none',
                transform: ['', `translate(${h}) rotate(90)`, `translate(${w} ${h}) rotate(180)`,
                    `translate(0 ${w}) rotate(270)`][page.turn]}));
        }

        page.marks.forEach((mark, at) => {
            const {line, picture} = mark;
            const shape = line ? svg('polyline', {points: line.points.map(([x, y]) => `${x * wide},${y * high}`).join(' '),
                stroke: line.color, 'stroke-width': line.wide * wide, 'stroke-opacity': line.solid})
                : svg('image', {href: pictures[picture.picture].address, x: picture.at[0] * wide, y: picture.at[1] * high,
                    width: picture.at[2] * wide, height: picture.at[3] * high, preserveAspectRatio: 'none'});

            shape.dataset.mark = at;
            made.append(shape);
        });
        return made;
    }

    function draw() {
        const before = list.scrollTop;

        const drawn = new Map([...boxes.values()].map(box => [lookOf(box.page), box.querySelector('canvas')]));

        seen.disconnect();
        boxes.clear();
        list.replaceChildren(...pages.map((page, at) => {
            const [wide, high] = sizeOf(page);
            const box = make('div', 'page', marksOf(page), editing ? round('more', `Page ${at + 1}`, () => pageMenu(page)) : null);

            const old = drawn.get(lookOf(page));

            // Until it is drawn anew.
            if (old)
                box.prepend(old);

            drawn.delete(lookOf(page));
            box.page = page;
            box.style.aspectRatio = `${wide} / ${high}`;
            box.style.width = `${zoom * 100}%`;
            box.setAttribute('role', 'group');
            box.setAttribute('aria-label', `Page ${at + 1} of ${pages.length}`);
            boxes.set(page, box);
            seen.observe(box);

            if (editing)
                box.addEventListener('pointerdown', event => touch(event, box));

            return box;
        }));
        list.dataset.tool = editing ? tool : 'hand';
        list.scrollTop = before;
        tell();
    }

    const redraw = page => boxes.get(page)?.querySelector('svg').replaceWith(marksOf(page));

    function tell() {
        const middle = list.scrollTop + list.clientHeight / 2;
        const at = pages.findIndex(page => {
            const box = boxes.get(page);

            return box && box.offsetTop - list.offsetTop + box.clientHeight > middle;
        });

        place.textContent = `${(at < 0 ? pages.length - 1 : at) + 1} of ${pages.length}`;
    }

    // The middle stays in the middle. Sharp again with the next `draw`.
    function widen(to) {
        const old = zoom;
        const middle = (at, long) => (at + long / 2) * to / old - long / 2;

        zoom = Math.max(1, Math.min(4, to));
        to = zoom;

        const spot = [middle(list.scrollLeft, list.clientWidth), middle(list.scrollTop, list.clientHeight)];

        boxes.forEach(box => {
            box.style.width = `${zoom * 100}%`;
        });
        [list.scrollLeft, list.scrollTop] = spot;
    }

    function closer(by) {
        widen(zoom * by);
        draw();
    }

    // Two fingers.
    let pinch = null;
    const apart = ([a, b]) => Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY);

    list.addEventListener('touchstart', event => {
        pinch = event.touches.length === 2 ? [apart(event.touches), zoom] : null;
    }, {passive: true});
    list.addEventListener('touchmove', event => {
        if (pinch && event.touches.length === 2) {
            event.preventDefault();
            widen(pinch[1] * apart(event.touches) / pinch[0]);
        }
    }, {passive: false});
    list.addEventListener('touchend', () => {
        if (pinch)
            draw();

        pinch = null;
    });

    // ---- Changing

    function step() {
        past.push(JSON.stringify(pages));

        if (past.length > 100)
            past.shift();
    }

    function change(act) {
        step();
        act();
        draw();
        drawBar();
    }

    function pageMenu(page) {
        const at = pages.indexOf(page);
        const put = made => made.length && change(() => pages.splice(at + 1, 0, ...made));
        const swap = by => change(() => {
            pages.splice(at, 1);
            pages.splice(at + by, 0, page);
        });

        titled(`Page ${at + 1}`,
            ['redo', 'Turn', () => change(() => {
                page.turn = (page.turn + 1) % 4;
                // What was added turns along. A picture of words is turned itself when the file is made.
                page.marks = page.marks.map(mark => mark.line
                    ? {line: {...mark.line, wide: mark.line.wide * sizeOf(page)[1] / sizeOf(page)[0],
                        points: mark.line.points.map(([x, y]) => [1 - y, x])}}
                    : turnPicture(mark.picture));
            })],
            at > 0 && ['up', 'Move up', () => swap(-1)],
            at < pages.length - 1 && ['down', 'Move down', () => swap(1)],
            ['notes', 'Empty page after it', () => put([{turn: 0, marks: [], size: [595.28, 841.89]}])],
            ['scan', 'Scan or photo after it', () => scan({done: async made => put(await Promise.all(made.map(pictureJpeg))
                .then(all => all.map(pictureAsPage)))})],
            ['file', 'Pages of another PDF after it', async () => {
                const [file] = await pickFiles('.pdf,application/pdf');

                if (!file)
                    return;

                try {
                    const bytes = new Uint8Array(await file.arrayBuffer());
                    const opened = await openPdf(file.name, bytes);

                    if (opened) {
                        files.push({...opened, bytes});
                        put(pagesOf(files.length - 1, opened));
                    }
                } catch (fault) {
                    say(`${file.name}: ${fault.message}`);
                }
            }],
            ['copy', 'Copy this page', () => put([structuredClone(page)])],
            pages.length > 1 && ['trash', 'Delete this page', () => {
                change(() => pages.splice(at, 1));
                say('Page deleted', 'Undo', undo);
            }, 'loss']);
    }

    function pictureJpeg({jpeg, wide, high}) {
        pictures.push({jpeg, wide, high, address: URL.createObjectURL(new Blob([jpeg], {type: 'image/jpeg'}))});
        return pictures.length - 1;
    }

    // As large as a sheet of paper, as in `edit.rs`.
    function pictureAsPage(picture) {
        const {wide, high} = pictures[picture];
        const most = wide > high ? [841.89, 595.28] : [595.28, 841.89];
        const by = Math.min(most[0] / wide, most[1] / high);

        return {picture, turn: 0, marks: [], size: [wide * by, high * by]};
    }

    function pictureOf(canvas) {
        const {width: wide, height: high} = canvas;
        const {data} = canvas.getContext('2d').getImageData(0, 0, wide, high);

        pictures.push({dots: new Uint8Array(data.buffer), wide, high, canvas, address: canvas.toDataURL()});
        return pictures.length - 1;
    }

    function turnPicture({picture, at: [x, y, wide, high]}) {
        return {picture: {picture: pictureOf(turnedPicture(pictures[picture])), at: [1 - y - high, x, high, wide]}};
    }

    function undo() {
        if (past.length) {
            pages = JSON.parse(past.pop());
            draw();
            drawBar();
        }
    }

    async function write(page, [x, y]) {
        const text = await askFor('Write on the page', '', {long: true, verb: 'Put it there'});

        if (!text?.trim())
            return;

        const [wide, high] = sizeOf(page);
        // Four dots a point are sharp on paper too.
        const by = 4;
        const letters = 14;
        const canvas = make('canvas');
        const pen = canvas.getContext('2d');
        const font = `${letters * by}px system-ui, "Noto Sans Devanagari", sans-serif`;
        const lines = text.trimEnd().split('\n');

        pen.font = font;
        canvas.width = Math.ceil(Math.max(...lines.map(line => pen.measureText(line).width)) + 2 * by);
        canvas.height = Math.ceil(lines.length * letters * 1.45 * by);
        Object.assign(pen, {font, fillStyle: ink, textBaseline: 'middle'});
        lines.forEach((line, at) => pen.fillText(line, by, (at + 0.5) * letters * 1.45 * by));

        const share = Math.min(1, (1 - x) * wide * by / canvas.width);
        const size = [canvas.width / by / wide * share, canvas.height / by / high * share];

        change(() => page.marks.push({picture: {picture: pictureOf(canvas), at: [x, Math.max(0, y - size[1] / 2), ...size]}}));
        tool = 'move';
        drawBar();
    }

    async function stamp() {
        const [file] = await pickFiles('image/*');

        if (!file)
            return;

        const canvas = await photoOf(file, 1600);
        const middle = list.scrollTop + list.clientHeight / 2;
        const page = pages.find(page => boxes.get(page).offsetTop - list.offsetTop + boxes.get(page).clientHeight > middle) ?? pages[0];
        const [wide, high] = sizeOf(page);

        change(() => page.marks.push({picture: {picture: pictureOf(canvas),
            at: [0.3, 0.4, 0.4, 0.4 * wide * canvas.height / canvas.width / high]}}));
        tool = 'move';
        drawBar();
    }

    function touch(event, box) {
        const {page} = box;

        if (tool === 'hand' || !event.isPrimary || event.target.closest('button'))
            return;

        const at = event => {
            const {left, top, width, height} = box.getBoundingClientRect();

            return [(event.clientX - left) / width, (event.clientY - top) / height]
                .map(value => Math.round(Math.max(0, Math.min(1, value)) * 1e5) / 1e5);
        };
        const spot = at(event);
        // A finger is wider than a line.
        const hit = event => {
            for (const [x, y] of [[0, 0], [-8, 0], [8, 0], [0, -8], [0, 8]]) {
                const mark = document.elementFromPoint(event.clientX + x, event.clientY + y)?.closest?.('[data-mark]');

                if (mark)
                    return mark;
            }

            return null;
        };
        const mine = mark => mark && box.contains(mark) ? Number(mark.dataset.mark) : -1;

        event.preventDefault();

        if (tool === 'words') {
            write(page, spot);
            return;
        }

        let act = null;

        step();

        if (tool === 'pen' || tool === 'marker') {
            const line = tool === 'pen' ? {color: ink, wide: 0.0035, solid: 1, points: [spot]}
                : {color: HIGHLIGHT, wide: 0.026, solid: 0.45, points: [spot]};

            page.marks.push({line});
            act = event => {
                for (const one of event.getCoalescedEvents?.() ?? [event])
                    line.points.push(at(one));
            };
        } else if (tool === 'rubber') {
            act = event => {
                const found = mine(hit(event));

                if (found >= 0)
                    page.marks.splice(found, 1);
            };
            act(event);
        } else {
            const found = page.marks[mine(hit(event))];
            const before = structuredClone(found);

            act = event => {
                if (!found)
                    return;

                const [x, y] = at(event);
                const by = [x - spot[0], y - spot[1]];

                if (found.line)
                    found.line.points = before.line.points.map(([x, y]) => [x + by[0], y + by[1]]);
                else
                    found.picture.at = [before.picture.at[0] + by[0], before.picture.at[1] + by[1],
                        ...before.picture.at.slice(2)];
            };
        }

        redraw(page);
        box.setPointerCapture(event.pointerId);

        const move = event => {
            act(event);
            redraw(page);
        };

        box.addEventListener('pointermove', move);
        box.addEventListener('lostpointercapture', () => {
            box.removeEventListener('pointermove', move);

            if (past.at(-1) === JSON.stringify(pages))
                past.pop();

            drawBar();
        }, {once: true});
    }

    // ---- Keeping

    async function built() {
        return work('make', {files: files.map(({bytes, password}) => ({bytes, password})),
            pictures: pictures.map(({jpeg, dots, wide, high}) => ({jpeg, dots, wide, high})),
            plan: {pages: pages.map(({from, picture, turn, marks}) => ({from, picture, turn, marks}))}});
    }

    async function save() {
        if (!isChanged() && keep) {
            say('Nothing was changed');
            return;
        }

        await during('Saving\u2026', async () => {
            const made = await built();

            if (keep) {
                if (!await keep(made))
                    return;

                saved = JSON.stringify(pages);
                box.close();
                say('Saved');
                return;
            }

            titled(name, writable() && ['notes', 'Keep it in a note', async () => {
                saved = JSON.stringify(pages);
                box.close();
                await noteOfFile(name, typeOf(name), made, folder);
            }], ['share', 'Share or save', () => {
                saved = JSON.stringify(pages);
                sendOrSave(name, typeOf(name), made);
            }]);
        }).catch(fault => say(`Not saved: ${fault.message}`));
    }

    function drawBar() {
        list.dataset.tool = editing ? tool : 'hand';
        bar.replaceChildren(...editing ? [
            ...TOOLS.map(([id, name, label]) => round(name, label, () => {
                tool = id;
                drawBar();
            }, tool === id)),
            round('color', 'Color', () => titled('Color', ...INKS.map((color, at) => {
                return [dot(color), ['Black', 'Red', 'Blue', 'Green'][at], () => {
                    ink = color;
                }, color === ink ? 'on' : ''];
            }))),
            round('picture', 'Add a picture or signature', () => stamp().catch(fault => say(fault.message))),
            Object.assign(round('undo', 'Undo', undo), {disabled: !past.length}),
            button('on', 'Save', save),
        ] : [round('minus', 'Smaller', () => closer(1 / 1.4)), place, round('plus', 'Larger', () => closer(1.4))]);
    }

    const top = head(name, () => box.leave(),
        round('pen', 'Edit', () => {
            editing = !editing;
            tool = 'hand';
            draw();
            drawBar();

            if (editing)
                say(files[0].password ? 'What you save will have no password' : 'Draw and write with the tools below. '
                    + 'The dots on a page turn, move and add pages');
        }),
        round('more', 'More', () => titled(name, ...isChanged() ? [['undo', 'Take back all changes', async () => {
            if (await ask('Take back all changes?', 'The file becomes what it was when you opened it.', 'Take Back', true))
                change(() => {
                    pages = JSON.parse(start);
                });
        }]] : moreRows(name, bytes, folder, inNote), ['picture', 'Page as a picture', async () => {
            const at = Number(place.textContent.split(' ')[0]) - 1;
            const {from, turn} = pages[at];

            if (!from) {
                say('Save the file first');
                return;
            }

            const canvas = canvasOf(await work('draw', files[from[0]].key, from[1], 1800), turn);

            sendOrSave(`${shortName(name)} ${at + 1}.jpg`, 'image/jpeg', await jpegOf(canvas, 0.9));
        }])));
    const box = wholePage('pdf', [top, list, bar], {left: mayLeave(isChanged), closed: () => {
        seen.disconnect();
        files.forEach(({key}) => work('close', key));
        pictures.forEach(({address}) => URL.revokeObjectURL(address));
    }});

    list.addEventListener('scroll', tell, {passive: true});
    draw();
    drawBar();
}

// A picture that was added, a quarter to the right.
function turnedPicture({canvas, wide, high}) {
    const made = make('canvas');

    Object.assign(made, {width: high, height: wide});

    const pen = made.getContext('2d');

    pen.translate(high, 0);
    pen.rotate(Math.PI / 2);
    pen.drawImage(canvas, 0, 0);
    return made;
}

// ---- Choosing one ------------------------------------------------------------------------------

export async function openFiles(folder = '') {
    const [file] = await pickFiles();

    if (file)
        await openFile(file.name, new Uint8Array(await file.arrayBuffer()), folder);
}

export async function openFile(name, bytes, folder = '') {
    if (canRead(name))
        await read({name, bytes, folder});
    else
        titled(`${name} cannot be shown here`, ...moreRows(name, bytes, folder, false));
}
