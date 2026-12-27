// Do the sums in the tables of a scan fit? Marks them in the text, and says under each table what does not.

import {button, icon, make} from './ui.js';

const LONGEST = 40;

const short = text => text.length > LONGEST ? `${text.slice(0, LONGEST - 1).trim()}\u2026` : text;

// `text` has the tables, `sums` are `aujar_pdf::totals::Check`. `put(guess, table)` changes a number.
export function markSums(text, sums, put) {
    const tables = [...text.querySelectorAll('table')];

    for (const [at, table] of tables.entries()) {
        const all = sums.filter(sum => sum.table === at);

        if (!all.length)
            continue;

        const cell = ({row, column}) => table.rows[row + 1]?.cells[column];
        const wrong = all.filter(({fits}) => !fits);

        for (const sum of all.filter(({fits, is_across: isAcross}) => fits && !isAcross))
            cell(sum)?.classList.add('sum-fits');

        for (const sum of wrong) {
            cell(sum)?.classList.remove('sum-fits');
            cell(sum)?.classList.add('sum-off');

            if (sum.guess)
                cell(sum.guess)?.classList.add('sum-off');
        }

        table.after(says(all.length, wrong, guess => put(guess, at)));
    }
}

function says(many, wrong, put) {
    if (!wrong.length) {
        return make('p', 'sum-says', icon('done'), many === 1 ? 'The sum in this table fits'
            : `All ${many} sums in this table fit`);
    }

    // Two sums can be wrong for the same number: it is offered once.
    const offered = new Set();
    const rows = wrong.map(({name, of, printed, sum, off, is_across: isAcross, guess}) => {
        const key = guess && `${guess.row} ${guess.column} ${guess.text}`;
        const isSame = guess && offered.has(key);
        const title = make('b', '', [name || 'Total', of].filter(Boolean).map(short).join(' \u00b7 '));

        offered.add(key);

        if (isSame)
            return make('li', '', title, make('span', '', 'Because of the same number.'));

        return make('li', '', title, make('span', '', `${printed} is printed, but the ${isAcross ? 'columns' : 'rows'} make ${sum}: ${off} apart.`),
            guess && button('soft-pill', guess.was ? `Change ${guess.was} to ${guess.text}` : `Write ${guess.text} in the empty cell`,
                () => put(guess)));
    });

    return make('div', 'sum-says off', make('p', '', `${wrong.length} of ${many} sums ${wrong.length === 1 ? 'does' : 'do'} not fit. Compare with the paper.`),
        make('ul', '', rows));
}
