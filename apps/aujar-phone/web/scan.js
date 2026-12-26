// Paper with the camera: each photo is cut to its paper, made straight and clean, and all become
// one PDF.

import {canvasOf, jpegOf, mayLeave, newKey, noteOfFile, photoOf, sendOrSave, today, wholePage, work}
    from './paper.js';
import {pickFiles} from './store.js';
import {ask, button, chip, during, make, round, say, svg, titled} from './ui.js';

const PDF = 'application/pdf';
const LOOKS = [['clean', 'Clean'], ['photo', 'Photo'], ['gray', 'Gray'], ['ink', 'Black and white']];
// About 210 dots an inch on A4.
const LARGEST = 2480;

const whole = [0, 0, 1, 0, 1, 1, 0, 1];

// `done` gets the pages as JPEGs with their sizes; without it they are kept or sent as a PDF.
export async function scan({folder = '', done = null} = {}) {
    const files = await pickFiles('image/*', true);

    if (!files.length)
        return;

    const pages = [];
    let look = 'clean';
    let changed = false;
    const list = make('div', 'sheets');
    const box = wholePage('scan', [make('div', 'top', round('back', 'Back', () => box.leave()),
        make('h1', 'title grow', 'Scan'), round('more', 'More', () => titled('All pages',
            ...LOOKS.map(([id, text]) => ['color', text, () => all(id), look === id ? 'on' : ''])))), list,
    make('div', 'acts', button('', 'Add pages', add), button('on', done ? 'Add' : 'Done', finish))],
    {left: mayLeave(() => changed && pages.length), closed: () => pages.forEach(({key}) => work('done', key))});

    // The page as it will be, small or whole.
    const made = (page, largest) => work('page', page.key, page.corners, page.look, page.turns, largest);

    async function renew(page) {
        const round = page.round = (page.round ?? 0) + 1;
        const canvas = canvasOf(await made(page, 700));

        if (round === page.round) {
            page.small = canvas;
            draw();
        }
    }

    function draw() {
        list.replaceChildren(...pages.map((page, at) => {
            const card = button('sheet-card', [page.small ?? make('p', 'quiet', 'Looking for the paper\u2026'),
                make('small', 'dim', String(at + 1))], () => page.small && edit(page));

            card.setAttribute('aria-label', `Page ${at + 1}`);
            return card;
        }));
    }

    async function take(files) {
        for (const file of files) {
            const page = {key: newKey(), look, turns: 0};

            pages.push(page);
            draw();

            try {
                const photo = await photoOf(file);
                const {data} = photo.getContext('2d').getImageData(0, 0, photo.width, photo.height);

                page.corners = [...await work('photo', page.key, data, photo.width, photo.height)];
                // Enough to see where the edges are.
                page.photo = await photoOf(await new Promise(give => photo.toBlob(give, 'image/jpeg', 0.8)), 1200);
                changed = true;
                await renew(page);
            } catch (fault) {
                pages.splice(pages.indexOf(page), 1);
                draw();
                say(`${file.name}: ${fault.message}`);
            }
        }

        if (!pages.length)
            box.close();
    }

    async function add() {
        await take(await pickFiles('image/*', true));
    }

    function all(id) {
        look = id;
        pages.forEach(page => {
            page.look = id;
            renew(page).catch(fault => say(fault.message));
        });
    }

    function edit(page) {
        const at = pages.indexOf(page);
        let {corners, turns} = structuredClone({corners: page.corners, turns: page.turns});
        const stage = make('div', 'crop');
        const looks = make('div', 'chips');
        const drawing = svg('svg', {viewBox: '0 0 1 1', preserveAspectRatio: 'none', 'aria-hidden': 'true'});
        const shape = svg('polygon');
        const handles = [0, 1, 2, 3].map(corner => {
            const handle = make('div', 'corner');

            handle.setAttribute('role', 'slider');
            handle.setAttribute('aria-label', ['Top left', 'Top right', 'Bottom right', 'Bottom left'][corner]);
            handle.addEventListener('pointerdown', event => {
                event.preventDefault();
                handle.setPointerCapture(event.pointerId);

                const move = event => {
                    const {left, top, width, height} = stage.getBoundingClientRect();
                    const inside = value => Math.max(0, Math.min(1, value));

                    corners[corner * 2] = inside((event.clientX - left) / width);
                    corners[corner * 2 + 1] = inside((event.clientY - top) / height);
                    place();
                };

                handle.addEventListener('pointermove', move);
                handle.addEventListener('lostpointercapture', () => handle.removeEventListener('pointermove', move),
                    {once: true});
            });
            return handle;
        });

        function place() {
            shape.setAttribute('points', corners.join(' '));
            handles.forEach((handle, corner) => {
                handle.style.left = `${corners[corner * 2] * 100}%`;
                handle.style.top = `${corners[corner * 2 + 1] * 100}%`;
            });
        }

        const drawLooks = () => looks.replaceChildren(...LOOKS.map(([id, text]) => chip(text, () => {
            page.look = id;
            drawLooks();
        }, page.look === id)));
        const {photo} = page;
        const again = () => {
            changed = true;
            page.corners = corners;
            page.turns = turns;
            page.small = null;
            draw();
            renew(page).catch(fault => say(fault.message));
        };
        const swap = by => {
            pages.splice(at, 1);
            pages.splice(at + by, 0, page);
            inner.close();
        };
        const inner = wholePage('cut', [make('div', 'top', round('back', 'Back', () => inner.close()),
            make('h1', 'title grow', `Page ${at + 1}`),
            round('frame', 'The whole photo', () => {
                corners = [...whole];
                place();
            }), round('redo', 'Turn', () => {
                turns = (turns + 1) % 4;
                say(['Not turned', 'Turned right', 'Upside down', 'Turned left'][turns]);
            }), round('more', 'More', () => titled(`Page ${at + 1}`,
                at > 0 && ['up', 'Move up', () => swap(-1)],
                at < pages.length - 1 && ['down', 'Move down', () => swap(1)],
                ['trash', 'Delete this page', async () => {
                    if (await ask('Delete this page?', 'The photo it was made of stays on your phone.', 'Delete', true)) {
                        pages.splice(at, 1);
                        work('done', page.key);
                        inner.close();
                    }
                }, 'loss']))), make('div', 'stage', stage), looks], {closed: () => pages.includes(page) ? again() : draw()});

        drawing.append(shape);
        stage.append(photo, drawing, ...handles);
        stage.style.aspectRatio = `${photo.width} / ${photo.height}`;
        stage.style.setProperty('--shape', photo.width / photo.height);
        place();
        drawLooks();
    }

    async function finish() {
        if (!pages.length || pages.some(page => !page.small)) {
            say('One moment: the pages are not ready');
            return;
        }

        await during('Making the pages\u2026', async tell => {
            const pictures = [];

            for (const [at, page] of pages.entries()) {
                tell(`Making page ${at + 1} of ${pages.length}\u2026`);

                const canvas = canvasOf(await made(page, LARGEST));

                pictures.push({jpeg: await jpegOf(canvas, page.look === 'photo' ? 0.85 : 0.72), wide: canvas.width,
                    high: canvas.height});
            }

            if (done) {
                await done(pictures);
                box.close();
                return;
            }

            const name = `Scan ${today()}.pdf`;
            const bytes = await work('make', {files: [], pictures, plan: {title: name.slice(0, -4),
                pages: pictures.map((_, picture) => ({picture}))}});

            // It was left meanwhile.
            if (!box.isConnected)
                return;

            changed = false;
            titled(name, ['notes', 'Keep it in a note', async () => {
                box.close();
                await noteOfFile(name, PDF, bytes, folder);
            }], ['share', 'Share or save', () => sendOrSave(name, PDF, bytes)]);
        }).catch(fault => say(`Not made: ${fault.message}`));
    }

    draw();
    await take(files);
}
