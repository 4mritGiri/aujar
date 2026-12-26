// All pages of a scan beside each other: a tap goes to one, and held it moves to another place.

import * as native from './native.js';
import {wholePage} from './paper.js';
import {button, make, round} from './ui.js';

const HELD = 280;

// Changes the order in `pages` itself.
export function arrange(pages, {picked, moved}) {
    const grid = make('div', 'all-of-them');
    const box = wholePage('all-pages', [make('div', 'top', round('back', 'Back', () => box.close()),
        make('b', 'grow', `${pages.length} pages`)), grid, make('p', 'count-of', 'Hold a page to move it')]);

    let dropped = -HELD * 2;

    function put(page, to) {
        const from = pages.indexOf(page);

        if (from === to || to < 0 || to >= pages.length)
            return false;

        pages.splice(from, 1);
        pages.splice(to, 0, page);
        moved();
        return true;
    }

    const leaves = new Map(pages.map(page => {
        const small = make('canvas');
        const leaf = button('of-all', [make('span', 'thumb-of', small), make('b')], () => {
            // Letting go is no tap.
            if (performance.now() - dropped < 300)
                return;

            box.close();
            picked(page);
        });

        if (page.small) {
            const by = 360 / Math.max(page.small.width, page.small.height);

            Object.assign(small, {width: page.small.width * by, height: page.small.height * by});
            small.getContext('2d').drawImage(page.small, 0, 0, small.width, small.height);
        }

        leaf.addEventListener('pointerdown', event => event.isPrimary && hold(event, page, leaf));
        leaf.addEventListener('contextmenu', event => event.preventDefault());
        leaf.addEventListener('keydown', event => {
            const by = {ArrowLeft: -1, ArrowRight: 1}[event.key];

            if (by && put(page, pages.indexOf(page) + by)) {
                event.preventDefault();
                draw();
                leaf.focus();
            }
        });
        return [page, leaf];
    }));

    function draw() {
        pages.forEach((page, at) => {
            const leaf = leaves.get(page);

            leaf.lastChild.textContent = at + 1;
            leaf.setAttribute('aria-label', `Page ${at + 1}, the arrows move it`);

            if (grid.children[at] !== leaf)
                grid.insertBefore(leaf, grid.children[at] ?? null);
        });
    }

    // The others go softly to their new places.
    function shift(page, to) {
        const before = new Map([...leaves.values()].map(leaf => [leaf, [leaf.offsetLeft, leaf.offsetTop]]));

        if (!put(page, to))
            return;

        draw();
        before.forEach(([left, top], leaf) => {
            const [x, y] = [left - leaf.offsetLeft, top - leaf.offsetTop];

            if ((x || y) && leaf !== leaves.get(page))
                leaf.animate([{transform: `translate(${x}px, ${y}px)`}, {transform: 'none'}], {duration: 180, easing: 'ease-out'});
        });
    }

    function hold(event, page, leaf) {
        const start = [event.clientX, event.clientY];
        let place = null;
        const timer = setTimeout(() => {
            place = [leaf.offsetLeft, leaf.offsetTop - grid.scrollTop];
            leaf.classList.add('held');
            native.tick();
        }, HELD);
        const move = now => {
            const by = [now.clientX - start[0], now.clientY - start[1]];

            if (!place) {
                // It is scrolled.
                if (Math.hypot(...by) > 10)
                    end();

                return;
            }

            // By where their places are: the pages themselves may still be on their way.
            const {left: edge, top} = grid.getBoundingClientRect();
            const [x, y] = [now.clientX - edge, now.clientY - top + grid.scrollTop];
            const over = [...grid.children].findIndex(({offsetLeft, offsetTop, offsetWidth, offsetHeight}) =>
                x >= offsetLeft && x < offsetLeft + offsetWidth && y >= offsetTop && y < offsetTop + offsetHeight);

            if (over >= 0)
                shift(page, over);

            const lies = [leaf.offsetLeft, leaf.offsetTop - grid.scrollTop];

            leaf.style.transform = `translate(${place[0] + by[0] - lies[0]}px, ${place[1] + by[1] - lies[1]}px) scale(1.06)`;
        };
        // Else the grid would scroll with it.
        const stay = event => place && event.preventDefault();
        const end = () => {
            clearTimeout(timer);
            removeEventListener('pointermove', move);
            grid.removeEventListener('touchmove', stay);

            for (const name of ['pointerup', 'pointercancel'])
                removeEventListener(name, end);

            if (place) {
                leaf.style.transform = '';
                leaf.classList.remove('held');
                dropped = performance.now();
            }
        };

        addEventListener('pointermove', move);
        grid.addEventListener('touchmove', stay, {passive: false});

        for (const name of ['pointerup', 'pointercancel'])
            addEventListener(name, end);
    }

    draw();
}
