// Paper with the camera. Each photo is cut to its paper, made straight and clean; its words are read,
// so that the paper becomes a PDF that can be searched and a text that can be changed.

import {arrange} from './arrange.js';
import {camera} from './camera.js';
import {showCode} from './code.js';
import {erase, mend, turnMarks} from './erase.js';
import {from_nepali, page_of} from './notes.js';
import {canvasOf, jpegOf, mayLeave, newKey, noteOfFile, photoOf, prepareReading, readWords, readsBeside, sendOrSave,
    stopReading, today, translate, wholePage, work} from './paper.js';
import * as native from './native.js';
import {alike, dateOf, kindOf, shopOf, sumOf, wordsOf} from './smart.js';
import {app, changed, now, pickFiles, places, writable} from './store.js';
import {markSums} from './sums.js';
import {ask, button, during, field, icon, make, round, say, segments, sheet, svg, titled} from './ui.js';

const PDF = 'application/pdf';
const EXPENSES = 'Expenses';
// Not `image/*`: with that the phone offers its own camera too.
const PICTURES = 'image/jpeg,image/png,image/webp,image/avif,image/gif';
const LOOKS = [['clean', 'Clean'], ['photo', 'Original'], ['gray', 'Gray'], ['ink', 'Ink']];
// 210 dots an inch on A4, and 300 where there is memory for it.
const LARGEST = (navigator.deviceMemory ?? 4) >= 4 ? 3508 : 2480;
// So many photos are ready to be worked on: each is as large as all else together.
const READY = 2;
// Enough for small letters, and quick.
const READ = 2000;
const SHOWN = 1200;
// Both sides of a card are on one A4 sheet, as large as they are: 300 dots an inch.
const SHEET = [2480, 3508];
const CARD = 1011;

// What was on paper stays as it is: a sum with this sign, which nobody sees, gets no answer.
// Not in the lines that say where the words under them stand.
const printed = text => text.replace(/^(?!<!-- aujar ).*$/gm, line => line.replaceAll('=', '\u2060='));
const alone = text => text.replace(/^<!-- aujar .*-->\n/gm, '');

const whole = [0, 0, 1, 0, 1, 1, 0, 1];

const tool = (name, text, act, kind = '') => button(`tool ${kind}`, [icon(name), make('span', '', text)], act);

// `done` gets the pages as JPEGs with their sizes; without it they are kept or sent.
export function scan({folder = '', done = null} = {}) {
    const pages = [];
    let look = 'clean';
    let changed = false;
    let shown = 'paper';
    let isFiltering = false;
    const row = make('div', 'scan-pages');
    const count = button('count-of', '', () => arrange(pages, {picked: page => goTo(pages.indexOf(page), 'instant'),
        moved() {
            changed = true;
            draw();
        }}));
    const filters = make('div', 'filters');
    const tools = make('div', 'tools-of');
    const ways = segments('What is shown', [['paper', 'Scan'], ['text', 'Text']], shown, id => {
        shown = id;
        isFiltering = false;
        draw();
    });
    const save = button('save', done ? 'Add' : 'Save', finish);
    const box = wholePage('scan', [make('div', 'top', round('back', 'Back', () => box.leave()),
        make('div', 'grow', done ? make('b', '', 'Scan') : ways), save), row, count, filters, tools],
    {left: mayLeave(() => changed && pages.length), closed: () => {
        pages.forEach(({key}) => work('done', key));
        stopReading();
    }});

    // ---- The pages -------------------------------------------------------------------------

    // The page as it will be, small or whole.
    async function made(page, largest, look = page.look) {
        await prepare(page);

        const dots = await work('page', page.key, page.corners, look, page.turns, largest);

        if (!page.marks.length)
            return dots;

        const {data, width, height} = mend(canvasOf(dots), page.marks);

        return {dots: data, wide: width, high: height};
    }

    // Which photos the worker has, the one that was used last at the end.
    const ready = new Map();

    // `hint`: where the camera saw the paper. Gives where it is on the photo.
    function prepare(page, hint = null) {
        const {key} = page;
        const has = ready.get(key) ?? give(page, hint).catch(fault => {
            ready.delete(key);
            throw fault;
        });

        ready.delete(key);
        ready.set(key, has);

        for (const old of [...ready.keys()].slice(0, -READY)) {
            ready.delete(old);
            work('done', old);
        }

        return has;
    }

    async function give({key, file}, hint) {
        const photo = await photoOf(file);
        const {data} = photo.getContext('2d').getImageData(0, 0, photo.width, photo.height);

        return work('photo', key, data, photo.width, photo.height, hint);
    }

    const isHere = page => pages.includes(page) && box.isConnected;
    const at = () => Math.max(0, Math.min(pages.length - 1, Math.round(row.scrollLeft / Math.max(1, row.clientWidth))));
    const here = () => pages[at()];

    // `isNew`: another part of the photo, or turned, so its words are read again.
    async function renew(page, isNew = true) {
        const round = page.round = (page.round ?? 0) + 1;

        if (isNew)
            page.reading = page.read = null;

        const canvas = canvasOf(await made(page, SHOWN));

        if (round !== page.round || !isHere(page))
            return;

        page.small = canvas;
        draw();

        readNext();
    }

    // Most phones need all they have for the camera: there words are read once it is closed.
    function readNext() {
        if (!done && (readsBeside || !document.querySelector('dialog.camera[open]')))
            pages.filter(page => page.small && !page.fault).forEach(page => read(page).catch(() => {}));
    }

    // One page after the other.
    let reading = Promise.resolve();

    function read(page) {
        if (!page.reading) {
            const mine = page.reading = reading.then(async () => {
                if (!isHere(page) || page.reading !== mine)
                    return null;

                const got = await readWords(await made(page, READ, 'clean'), await made(page, READ, 'photo'));

                if (page.reading === mine && isHere(page)) {
                    page.read = got;
                    page.fault = null;
                    draw();
                }

                return got;
            }).catch(fault => {
                if (page.reading === mine && isHere(page)) {
                    page.reading = null;
                    page.fault = fault.message;
                    draw();
                }

                throw fault;
            });

            page.fault = null;
            reading = mine.catch(() => {});
        }

        return page.reading;
    }

    // The sides of a card that belong together, else each page alone.
    const sheets = () => pages.reduce((all, page) => {
        const other = page.pair && all.find(sheet => sheet.length === 1 && sheet[0].pair === page.pair);

        if (other)
            other.push(page);
        else
            all.push([page]);

        return all;
    }, []);

    // `hint`: where the camera saw the paper.
    async function load(page, picture, hint = null) {
        page.file = picture instanceof HTMLCanvasElement ? await new Promise(give => picture.toBlob(give, 'image/jpeg', 0.95))
            : picture;
        page.marks = [];
        ready.delete(page.key);
        page.corners = [...await prepare(page, hint)];
        // Enough to see where the edges are.
        page.photo = await photoOf(page.file, 1600);
        changed = true;
        await renew(page);
    }

    // One after the other: a photo needs much memory.
    let before = Promise.resolve();

    function take(picture, hint = null, pair = null) {
        // A card has a photo and colors of its own.
        const page = {key: newKey(), look: pair ? 'photo' : look, turns: 0, pair, marks: []};

        // Now, as the next thing that is wanted are the words.
        if (!done)
            prepareReading();

        pages.push(page);
        draw();
        before = before.then(async () => {
            if (!isHere(page))
                return;

            try {
                await load(page, picture, hint);
            } catch (fault) {
                pages.splice(pages.indexOf(page), 1);
                draw();
                say(`${picture.name ?? 'The photo'}: ${fault.message}`);
            }
        });
        return page;
    }

    // ---- What is seen ----------------------------------------------------------------------

    function textOf(page) {
        if (page.fault) {
            return make('div', 'page-says', make('p', '', `Not read: ${page.fault}`),
                button('soft-pill', 'Try again', () => {
                    read(page).catch(() => {});
                    draw();
                }));
        }

        if (!page.read)
            return make('div', 'page-says busy', make('i', 'spinner'), make('p', '', 'Reading the words\u2026'));

        if (!page.read.text)
            return make('div', 'page-says', make('p', '', 'No words were found on this page'));

        const words = make('div', 'text');

        for (const {html} of JSON.parse(page_of(printed(page.read.text), ...places()))) {
            const part = make('div', 'block');

            // Only tags that `aujar_vault::notes::html` writes.
            part.innerHTML = html;
            words.append(part);
        }

        markSums(words, page.read.sums, (guess, table) => putNumber(page, guess, table));
        return words;
    }

    // A number in a table that was read wrong.
    async function putNumber(page, guess, table) {
        const old = page.read;
        const show = read => {
            const top = leaves.get(page)?.querySelector('.sheet-of')?.scrollTop ?? 0;

            page.read = read;
            changed = true;
            draw();
            leaves.get(page)?.querySelector('.sheet-of')?.scrollTo(0, top);
        };

        try {
            const made = await work('number', old.text, guess, table);

            if (page.read !== old || !isHere(page))
                return;

            show({...old, ...made});
            say(`Changed to ${guess.text}`, 'Undo', () => isHere(page) && page.read.text === made.text && show(old));
        } catch (fault) {
            say(fault.message);
        }
    }

    // Each page keeps its place on the screen while others change: a new one under the finger would end the
    // swipe, and a text would jump to its start.
    const leaves = new Map();

    function leafOf(page) {
        const leaf = leaves.get(page) ?? make('div');
        const has = shown === 'text' ? page.fault ?? page.read : page.small;

        if (!leaves.has(page))
            leaf.setAttribute('role', 'group');
        else if (leaf.shows === shown && leaf.has === has)
            return leaf;

        leaves.set(page, leaf);
        Object.assign(leaf, {shows: shown, has, className: `one-page ${shown}`});
        leaf.replaceChildren(shown === 'text' ? make('div', 'sheet-of', textOf(page))
            : has ?? make('div', 'page-says busy', make('i', 'spinner')));
        return leaf;
    }

    function draw() {
        const old = row.scrollLeft;
        const now = pages.map(leafOf);
        const isSame = now.length === row.children.length && now.every((leaf, at) => leaf === row.children[at]);

        now.forEach((leaf, at) => leaf.setAttribute('aria-label', `Page ${at + 1}`));
        [...leaves.keys()].filter(page => !pages.includes(page)).forEach(page => leaves.delete(page));

        if (!isSame) {
            row.replaceChildren(...now);
            row.scrollLeft = old;
        }

        save.disabled = !pages.length;
        drawCount();
        drawTools();
    }

    function drawCount() {
        const page = here();

        count.disabled = pages.length < 2;

        const side = page?.pair && sheets().find(sheet => sheet.includes(page)).indexOf(page);

        const text = !page ? '' : [pages.length > 1 ? `${at() + 1} of ${pages.length}` : '',
            page.pair ? side ? 'Back of the card' : 'Front of the card' : ''].filter(Boolean).join(' \u00b7 ');

        count.replaceChildren(text, ...pages.length > 1 ? [icon('grid')] : []);
        count.title = pages.length > 1 ? 'Show all pages' : '';
    }

    function drawTools() {
        const page = here();
        const isReady = Boolean(page?.small);
        const now = [shown, page?.key, isReady, isFiltering, pages.some(page => page.read?.text)].join();

        // A button that is pressed right now has to stay.
        if (tools.dataset.now === now) {
            drawFilters(page);
            return;
        }

        tools.dataset.now = now;
        tools.replaceChildren(...shown === 'text' ? [tool('copy', 'Copy', copy), tool('share', 'Share', () => shareText()),
            ...native.canTranslate ? [tool('translate', 'Translate', () => translate(allText()))] : []] : [
            tool('plus', 'Add', add), tool('looks', 'Filter', () => {
                isFiltering = !isFiltering;
                drawTools();
            }, isFiltering ? 'on' : ''), tool('crop', 'Crop', () => crop(page)),
            tool('turn', 'Rotate', () => {
                page.turns = (page.turns + 3) % 4;
                page.marks = turnMarks(page.marks);
                changed = true;
                renew(page).catch(fault => say(fault.message));
            }), tool('eraser', 'Erase', () => erase(page.small, marks => {
                page.marks = [...page.marks, ...marks];
                changed = true;
                renew(page).catch(fault => say(fault.message));
            })), tool('trash', 'Delete', () => remove(page)), tool('more', 'More', () => more(page))]);
        [...tools.children].forEach((one, at) => {
            one.disabled = shown === 'text' ? !pages.some(page => page.read?.text) : at > 0 && !isReady;
        });
        drawFilters(page);
    }

    // Each look as it is on this page.
    async function drawFilters(page) {
        filters.hidden = !isFiltering || !page?.small;

        const key = `${page?.key} ${page?.round}`;

        if (filters.hidden || filters.dataset.key === key) {
            [...filters.children].forEach(one => one.setAttribute('aria-pressed', one.dataset.look === page?.look));
            return;
        }

        filters.dataset.key = key;
        filters.replaceChildren(...LOOKS.map(([id, text]) => {
            const one = button('filter', [make('i', 'filter-of'), make('span', '', text)], () => {
                page.look = id;
                changed = true;
                look = page.pair ? look : id;
                renew(page, false).catch(fault => say(fault.message));
            });

            one.dataset.look = id;
            one.setAttribute('aria-pressed', id === page.look);
            made(page, 150, id).then(dots => one.firstChild.replaceWith(canvasOf(dots)), () => {});
            return one;
        }), pages.length > 1 ? button('filter all', [icon('all'), make('span', '', 'Use for all')], () => {
            pages.forEach(other => {
                if (other.look !== page.look) {
                    other.look = page.look;
                    renew(other, false).catch(fault => say(fault.message));
                }
            });
            say('Used for all pages');
        }) : '');
    }

    let settled = 0;

    row.addEventListener('scroll', () => {
        clearTimeout(settled);
        drawCount();
        settled = setTimeout(drawTools, 120);
    }, {passive: true});

    const goTo = (index, behavior = 'smooth') => row.scrollTo({left: index * row.clientWidth, behavior});

    // ---- What is done with a page ----------------------------------------------------------

    async function remove(page) {
        if (!await ask('Delete this page?', 'The photo it was made of is gone too, unless you chose it from your pictures.',
            'Delete', true))
            return;

        pages.splice(pages.indexOf(page), 1);
        ready.delete(page.key);
        work('done', page.key);
        draw();

        if (!pages.length)
            add();
    }

    function more(page) {
        const at = pages.indexOf(page);
        const swap = by => {
            pages.splice(at, 1);
            pages.splice(at + by, 0, page);
            draw();
            goTo(at + by, 'instant');
        };

        titled(`Page ${at + 1}`,
            ['scan', 'Take it again', () => camera({once: true, closed: readNext, taken: (picture, seen) => {
                page.small = null;
                page.turns = 0;
                page.marks = [];
                draw();
                before = before.then(() => load(page, picture, seen)).catch(fault => say(fault.message));
            }})],
            at > 0 && ['back', 'Move to the left', () => swap(-1)],
            at < pages.length - 1 && ['next', 'Move to the right', () => swap(1)],
            ['picture', 'Add pictures', () => choose(box, false)]);
    }

    async function choose(over, closes = true) {
        const files = await pickFiles(PICTURES, true);

        if (files.length && over.open) {
            files.forEach(file => take(file));

            if (closes)
                over.close();
            else
                goTo(pages.length - 1);
        }
    }

    // The side of a card that comes next.
    const front = () => {
        const cards = sheets().filter(([page]) => page.pair);

        return !cards.length || cards.at(-1).length === 2 || cards.at(-1)[0] !== pages.at(-1);
    };

    function add() {
        const had = pages.length;

        camera({
            modes: ['paper', 'card', 'code'],
            count: pages.length,
            about: mode => mode === 'card' ? front() ? 'The front of the card' : 'Now the back of the card'
                : mode === 'code' ? 'Point at a QR code' : 'Point at the paper',
            taken: (picture, corners, mode) => take(picture, corners,
                mode === 'card' ? front() ? newKey() : pages.at(-1).pair : null),
            found: (words, over) => showCode(words, {folder, show: !pages.length && !done && (id => {
                over.close();
                app.go({view: 'note', id});
            })}),
            gallery: choose,
            closed: () => {
                if (!pages.length)
                    box.close();
                else if (had && pages.length > had)
                    goTo(had, 'instant');

                readNext();
            },
        });
    }

    // The corners on the photo, with a glass over the one that is moved.
    function crop(page) {
        const {photo} = page;
        let corners = [...page.corners];
        const stage = make('div', 'crop');
        const glass = make('canvas', 'glass');
        const drawing = svg('svg', {viewBox: '0 0 1 1', preserveAspectRatio: 'none', 'aria-hidden': 'true'});
        const shade = svg('path', {class: 'shade', 'fill-rule': 'evenodd'});
        const shape = svg('polygon');
        const inside = value => Math.max(0, Math.min(1, value));
        const handles = [0, 1, 2, 3].map(corner => {
            const handle = make('div', 'corner');
            const move = (x, y) => {
                corners[corner * 2] = inside(x);
                corners[corner * 2 + 1] = inside(y);
                place();
            };

            handle.tabIndex = 0;
            handle.setAttribute('role', 'button');
            handle.setAttribute('aria-label', `${['Top left', 'Top right', 'Bottom right', 'Bottom left'][corner]} corner, arrows move it`);
            handle.addEventListener('pointerdown', event => {
                event.preventDefault();
                handle.setPointerCapture(event.pointerId);

                // Not where the finger is but by as much as it moves: the corner does not jump.
                const start = [corners[corner * 2], corners[corner * 2 + 1], event.clientX, event.clientY];
                const {width, height} = stage.getBoundingClientRect();
                const follow = event => {
                    move(start[0] + (event.clientX - start[2]) / width, start[1] + (event.clientY - start[3]) / height);
                    look(corner);
                };

                look(corner);
                handle.addEventListener('pointermove', follow);
                handle.addEventListener('lostpointercapture', () => {
                    handle.removeEventListener('pointermove', follow);
                    glass.hidden = true;
                }, {once: true});
            });
            handle.addEventListener('keydown', event => {
                const by = {ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1]}[event.key];

                if (by) {
                    event.preventDefault();
                    move(corners[corner * 2] + by[0] / 200, corners[corner * 2 + 1] + by[1] / 200);
                }
            });
            return handle;
        });

        // What is under the finger, twice as large, on the other side of the photo.
        function look(corner) {
            const [x, y] = [corners[corner * 2], corners[corner * 2 + 1]];
            const pen = glass.getContext('2d');
            const part = photo.width * 0.16;

            Object.assign(glass, {width: 240, height: 240, hidden: false});
            glass.classList.toggle('right', x < 0.5);
            pen.fillStyle = '#000';
            pen.fillRect(0, 0, 240, 240);
            pen.drawImage(photo, x * photo.width - part / 2, y * photo.height - part / 2, part, part, 0, 0, 240, 240);

            const to = at => [(corners[at * 2] - x) * photo.width / part * 240 + 120,
                (corners[at * 2 + 1] - y) * photo.height / part * 240 + 120];

            pen.strokeStyle = '#ffd60a';
            pen.lineWidth = 4;
            pen.beginPath();
            pen.moveTo(...to((corner + 3) % 4));
            pen.lineTo(120, 120);
            pen.lineTo(...to((corner + 1) % 4));
            pen.stroke();
        }

        function place() {
            const points = [0, 1, 2, 3].map(at => `${corners[at * 2]} ${corners[at * 2 + 1]}`);

            shape.setAttribute('points', corners.join(' '));
            shade.setAttribute('d', `M0 0H1V1H0ZM${points.join('L')}Z`);
            handles.forEach((handle, corner) => {
                handle.style.left = `${corners[corner * 2] * 100}%`;
                handle.style.top = `${corners[corner * 2 + 1] * 100}%`;
            });
        }

        const found = [...page.corners];
        const inner = wholePage('cut', [make('div', 'stage', stage), make('div', 'cut-acts',
            button('', 'Cancel', () => inner.close()),
            button('', 'Whole photo', event => {
                const isWhole = corners.every((side, at) => side === whole[at]);

                corners = [...isWhole ? found : whole];
                event.currentTarget.textContent = isWhole ? 'Whole photo' : 'Only the paper';
                place();
            }),
            button('main', 'Done', () => {
                page.corners = corners;
                // They were for the page as it was.
                page.marks = [];
                page.small = null;
                changed = true;
                inner.close();
                draw();
                renew(page).catch(fault => say(fault.message));
            }))]);

        glass.hidden = true;
        drawing.append(shade, shape);
        stage.append(photo, drawing, ...handles, glass);
        stage.style.aspectRatio = `${photo.width} / ${photo.height}`;
        stage.style.setProperty('--shape', photo.width / photo.height);
        place();
    }

    // ---- Its words -------------------------------------------------------------------------

    const madeText = () => pages.map(page => page.read?.text).filter(Boolean).join('\n\n');
    const allText = () => alone(madeText());

    async function copy() {
        try {
            await navigator.clipboard.writeText(allText());
            say('Copied');
        } catch {
            say('It cannot be copied here');
        }
    }

    const shareText = (name = nameOfIt()) => titled('The text', (native.isApp || navigator.share) && ['share', 'Share', () => native.share(name, allText())],
        ['save', 'Save as Markdown', () => native.save(`${name}.md`, 'text/markdown', new TextEncoder().encode(allText()))
            .catch(fault => say(fault.message))]);

    // The heading of the first page is what it is called.
    function nameOfIt() {
        const [, name] = /^#{1,2} (.+)$/m.exec(pages[0]?.read?.text.slice(0, 600) ?? '') ?? [];

        return name?.replace(/[\\/:*?"<>|[\]#]/g, ' ').replace(/\s+/g, ' ').trim().slice(0, 60).trim() || `Scan ${today()}`;
    }

    // ---- The end ---------------------------------------------------------------------------

    // The pages as pictures, with the words on each as parts of it.
    async function pictures(tell) {
        const out = [];
        const all = sheets();

        for (const [at, sheet] of all.entries()) {
            tell(`Making page ${at + 1} of ${all.length}\u2026`);

            const sides = [];

            for (const page of sheet)
                sides.push(canvasOf(await made(page, page.pair ? CARD : LARGEST)));

            const {canvas, at: spots} = sheet[0].pair ? onSheet(sides) : {canvas: sides[0], at: [[0, 0, 1, 1]]};
            const words = sheet.flatMap(({read}, side) => (read?.words ?? []).map(({text, at: [left, top, right, bottom]}) => {
                const [x, y, wide, high] = spots[side];

                return [text, [x + left / read.wide * wide, y + top / read.high * high, (right - left) / read.wide * wide,
                    (bottom - top) / read.high * high]];
            }));

            out.push({jpeg: await jpegOf(canvas, sheet.some(page => page.look === 'photo') ? 0.85 : 0.72),
                wide: canvas.width, high: canvas.height, words});
        }

        return out;
    }

    async function pdf(name, tell) {
        const made = await pictures(tell);

        return work('make', {files: [], pictures: made, plan: {title: name,
            pages: made.map(({words}, picture) => ({picture, words}))}});
    }

    // The words of all pages. A page that cannot be read does not hold up the others.
    async function readAll(tell) {
        for (const [at, page] of pages.entries()) {
            if (!page.read) {
                tell(`Reading page ${at + 1} of ${pages.length}\u2026`);
                await read(page).catch(() => {});
            }
        }
    }

    async function finish() {
        if (!pages.length || pages.some(page => !page.small)) {
            say('One moment: the pages are not ready');
            return;
        }

        if (!done) {
            keep();
            return;
        }

        await during('Making the pages\u2026', async tell => {
            await done(await pictures(tell));
            box.close();
        }).catch(fault => say(`Not made: ${fault.message}`));
    }

    function keep() {
        let kind = 'both';
        const name = field({value: nameOfIt(), maxLength: 80, enterKeyHint: 'done'});
        const about = make('p', 'dim');
        // What it is, by its words, once they are read. A tap on it takes it back.
        const seen = make('div', 'chips known');
        const known = {};
        const understand = async () => {
            await readAll(() => {});

            const text = allText();

            if (!asked.open || !text)
                return;

            const kindIs = kindOf(text);
            const paid = ['Receipt', 'Invoice', 'Bill'].includes(kindIs) && sumOf(text);
            const row = (name, act) => {
                const one = button('chip on', name, () => {
                    const on = one.classList.toggle('on');

                    one.setAttribute('aria-pressed', on);
                    act(on);
                });

                one.setAttribute('aria-pressed', true);
                act(true);
                return one;
            };
            const twin = likeThese(text);
            const shop = paid && shopOf(text);

            // Not when the user or the paper named it.
            if (shop && name.value === `Scan ${today()}`)
                name.value = `${shop} ${kindIs.toLowerCase()}`;

            seen.replaceChildren(...[
                kindIs && row(`#${kindIs}`, on => known.label = on && kindIs),
                paid && row(`Add ${paid[1]} ${paid[0].toLocaleString([], {minimumFractionDigits: paid[0] % 1 ? 2 : 0})} to ${EXPENSES}`.replace('  ', ' '), on => known.paid = on
                    && {shop: shopOf(text), date: dateOf(text, from_nepali) ?? '', sum: paid[0], kind: kindIs}),
                twin && make('p', 'dim', 'You may have this already: ', button('plain', twin.title, async () => {
                    if (await mayLeave(() => true)()) {
                        asked.close();
                        box.close();
                        app.go({view: 'note', id: twin.id});
                    }
                }))].filter(Boolean));
        };
        const tell = () => {
            about.textContent = {both: 'The scan as a PDF, and its words under it as text you can change.',
                pdf: 'Looks like the paper. Its words can be searched and copied.',
                text: 'A digital copy: headings, lists and tables as text you can change.'}[kind];
        };
        const run = act => during('One moment\u2026', async tell => {
            const title = name.value.trim() || `Scan ${today()}`;

            asked.close();
            await readAll(tell);

            // It was left meanwhile.
            if (!box.isConnected)
                return;

            if (kind === 'text' && !allText()) {
                say('No words were found on these pages');
                return;
            }

            await act(title, tell);
        }).catch(fault => say(`Not made: ${fault.message}`));
        // Without the heading that is the title already.
        const textFor = title => madeText().replace(/^(?:<!-- aujar .*-->\n)?#{1,2} (.+)\n*/, (all, heading) => heading === title ? '' : all);
        const toNotes = () => run(async (title, tell) => {
            const bytes = kind === 'text' ? null : await pdf(title, tell);

            if (!box.isConnected)
                return;

            const text = kind === 'pdf' ? '' : printed(textFor(title));
            const labels = known.label ? [known.label] : [];

            if (known.paid)
                addExpense(title, known.paid);

            if (bytes) {
                // First, as the note is shown when it is made.
                changed = false;
                box.close();
                await noteOfFile(`${title}.pdf`, PDF, bytes, folder, text, labels);
            } else {
                changed = false;
                box.close();
                app.make({kind: 'document', folder, title, text, labels});
                say('Kept in a new note');
            }
        });
        const asFile = () => run(async (title, tell) => {
            if (kind === 'text')
                shareText(title);
            else
                sendOrSave(`${title}.pdf`, PDF, await pdf(title, tell));

            changed = false;
        });
        const asked = sheet('Save', [name, segments('What is kept', [['both', 'PDF and text'], ['pdf', 'PDF'], ['text', 'Text']],
            kind, id => {
                kind = id;
                tell();
            }), about, seen, writable() ? button('big', 'Save in Notes', toNotes) : null,
        button('big soft', 'Share or Save a File', asFile)]);

        asked.classList.add('keeping');
        // Not the name: the keyboard would come up.
        asked.tabIndex = -1;
        asked.focus();
        name.setAttribute('aria-label', 'Name');
        name.addEventListener('keydown', event => event.key === 'Enter' && name.blur());
        tell();
        understand().catch(console.warn);
    }

    draw();
    add();
}

// The note that says the same, if there is one. What is read from paper has mistakes, so it need not be all.
function likeThese(text) {
    const words = wordsOf(text);
    let best = [0.6, null];

    for (const note of JSON.parse(app.notes.list(JSON.stringify({place: 'notes', deep: true, order: 'edited'})))) {
        const same = alike(words, wordsOf(app.notes.plainText(note.id) ?? ''));

        if (same > best[0])
            best = [same, note];
    }

    return best[1];
}

// A row in the database for them, which is made with the first one.
function addExpense(title, {shop, date, sum, kind}) {
    const id = app.notes.find(EXPENSES);
    const values = [shop || title, date, String(sum), kind, title];
    const names = ['From', 'Date', 'Amount', 'Kind', 'Scan'];
    const quoted = cells => cells.map(cell => `"${cell.replaceAll('"', '""')}"`).join();

    try {
        if (!id) {
            const made = app.notes.takeFile(`${EXPENSES}.csv`, new TextEncoder().encode(`${quoted(names)}\n${quoted(values)}\n`), '', now());
            const {fields} = JSON.parse(app.notes.table(made, 0));

            // Also when the first one has no day.
            for (const [at, kind] of [[1, 'date'], [2, 'number'], [3, 'select']]) {
                if (fields[at].kind !== kind)
                    app.notes.actTable(made, JSON.stringify({do: 'kindField', field: fields[at].id, kind}), now());
            }
        } else {
            const {fields} = JSON.parse(app.notes.table(id, 0));
            const row = app.notes.actTable(id, JSON.stringify({do: 'addRow', view: 0, group: ''}), now());

            // By their names: the user may have moved or renamed some.
            names.forEach((name, at) => {
                const field = fields.find(field => field.name === name) ?? (at ? null : fields[0]);

                if (field && values[at])
                    app.notes.actTable(id, JSON.stringify({do: 'set', row, field: field.id, value: values[at]}), now());
            });
        }

        changed();
    } catch (fault) {
        say(`Not added to ${EXPENSES}: ${fault.message}`);
    }
}

// The sides of a card under each other on white paper, and where each is as parts of it.
function onSheet(sides) {
    const canvas = make('canvas');

    Object.assign(canvas, {width: SHEET[0], height: SHEET[1]});

    const pen = canvas.getContext('2d');

    pen.fillStyle = '#fff';
    pen.fillRect(0, 0, ...SHEET);

    const at = sides.map((side, at) => {
        const by = CARD / Math.max(side.width, side.height);
        const [wide, high] = [side.width * by, side.height * by];
        const middle = SHEET[1] * (sides.length === 1 ? 0.5 : at === 0 ? 0.32 : 0.68);
        const place = [(SHEET[0] - wide) / 2, middle - high / 2, wide, high];

        pen.drawImage(side, ...place);
        return place.map((part, at) => part / SHEET[at % 2]);
    });

    return {canvas, at};
}
