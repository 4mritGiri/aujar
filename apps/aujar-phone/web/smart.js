// What a scanned paper is, the sum and the day on a receipt, and whether something is there already. All of
// it by its words, here on the phone.

// Two of them, or one near the start, say what it is.
const KINDS = [
    ['Receipt', /\breceipts?\b|cash memo|change due|\bcashier\b|thank you for (?:shopping|your (?:purchase|visit))|रसिद/gi],
    ['Invoice', /\binvoice\b|\bbill to\b|due date|\bVAT\b|\bPAN\b|unit price|बिजक/gi],
    ['Bill', /electricity|water supply|internet service|meter reading|units consumed|consumer (?:no|id)|billing period|महसुल|विद्युत/gi],
    ['Certificate', /\bcertificate\b|certify that|\bawarded\b|successfully completed|character of|प्रमाण ?पत्र|प्रमाणित/gi],
    ['ID', /citizenship|passport|driving licen[cs]e|identity card|date of birth|\bnationality\b|नागरिकता|राहदानी|जन्म मिति/gi],
    ['Assignment', /\bassignment\b|\bhomework\b|submitted (?:by|to)|\broll no\b|full marks|गृहकार्य/gi],
    ['Contract', /\bagreement\b|\bhereby\b|\blandlord\b|\btenant\b|terms and conditions|witness(?:es)?\b|सम्झौता/gi],
];
const START = 160;

// `null` when nothing says it clearly.
export function kindOf(text) {
    const [best] = KINDS.map(([kind, words]) => {
        const found = new Set([...text.matchAll(words)].map(([word]) => word.toLowerCase()));

        return [kind, found.size + (text.slice(0, START).search(words) >= 0 ? 1 : 0)];
    }).sort((one, two) => two[1] - one[1]);

    return best[1] > 1 ? best[0] : null;
}

const digits = text => text.replace(/[०-९]/g, digit => '०१२३४५६७८९'.indexOf(digit));

// `1,25,000.50` as a number. A place for thousands is not one for parts.
const NUMBER = /\d[\d,]*(?:\.\d{1,2})?(?![\d/-])/g;
const numbersIn = line => (line.match(NUMBER) ?? []).map(text => Number(text.replaceAll(',', ''))).filter(value => value > 0);
const MONEY = /(?:Rs\.?|NPR|INR|USD|EUR|GBP|रु\.?|₹|\$|€|£)/i;
const SIGNS = [[/Rs|NPR|रु/i, 'Rs'], [/₹|INR/i, '₹'], [/\$|USD/i, '$'], [/€|EUR/i, '€'], [/£|GBP/i, '£']];

// What was paid, as `[amount, sign]`, or `null`.
export function sumOf(text) {
    const lines = digits(text).split('\n');
    const sign = SIGNS.find(([means]) => means.test(text.match(MONEY)?.[0] ?? ''))?.[1] ?? '';

    for (const means of [/grand total|net (?:amount|total|payable)|amount (?:due|paid|payable)|total (?:due|paid|payable|amount)|कुल जम्मा/i,
        /(?<!sub[ -]?)\btotal\b|जम्मा/i]) {
        for (const line of lines.filter(line => means.test(line)).reverse()) {
            const found = numbersIn(line.slice(line.search(means)));

            if (found.length)
                return [found.at(-1), sign];
        }
    }

    // No word for it: the most money that is named as money.
    const named = lines.filter(line => MONEY.test(line)).flatMap(line => numbersIn(line.slice(line.search(MONEY))));

    return named.length ? [Math.max(...named), sign] : null;
}

const MONTHS = ['jan', 'feb', 'mar', 'apr', 'may', 'jun', 'jul', 'aug', 'sep', 'oct', 'nov', 'dec'];

function dayOf(year, month, day, fromNepali) {
    const full = year < 100 ? 2000 + year : year;

    // These years are of the Nepali calendar.
    if (year >= 2060 && year < 2100) {
        const there = fromNepali?.(year, month, day);

        return there ? there.map(part => String(part).padStart(2, '0')).join('-') : null;
    }

    const date = new Date(Date.UTC(full, month - 1, day));

    return full > 1990 && full < 2060 && date.getUTCMonth() === month - 1 && date.getUTCDate() === day
        ? date.toISOString().slice(0, 10) : null;
}

// The first day that is named, as `2026-12-24`, or `null`. Of `3/4/2026` the day is first, as in most countries.
// `fromNepali(year, month, day)` gives the same day in the other calendar; without it a Nepali day is none.
export function dateOf(text, fromNepali) {
    const plain = digits(text);
    const ways = [
        [/\b(\d{4})[-/.](\d{1,2})[-/.](\d{1,2})\b/g, ([, year, month, day]) => dayOf(+year, +month, +day, fromNepali)],
        [/\b(\d{1,2})[-/.](\d{1,2})[-/.](\d{4}|\d{2})\b/g, ([, one, two, year]) => dayOf(+year, +two, +one, fromNepali)
                ?? dayOf(+year, +one, +two, fromNepali)],
        [/\b(\d{1,2})(?:st|nd|rd|th)?[ -]([a-z]{3})[a-z]*\.?,?[ -](\d{4})\b/gi,
            ([, day, month, year]) => dayOf(+year, MONTHS.indexOf(month.toLowerCase()) + 1, +day)],
        [/\b([a-z]{3})[a-z]*\.? (\d{1,2})(?:st|nd|rd|th)?,? (\d{4})\b/gi,
            ([, month, day, year]) => dayOf(+year, MONTHS.indexOf(month.toLowerCase()) + 1, +day)],
    ];

    return ways.flatMap(([means, read]) => [...plain.matchAll(means)].map(found => [found.index, read(found)]))
        .filter(([, day]) => day).sort((one, two) => one[0] - two[0])[0]?.[1] ?? null;
}

// Who it is from: the first line with words that is not what the paper is called.
export function shopOf(text) {
    const line = text.split('\n').map(line => line.replace(/[#*_|\\]/g, ' ').replace(/\s+/g, ' ').trim())
        .find(line => (line.match(/\p{L}/gu) ?? []).length > 2
            && !/^(?:tax |vat |abbreviated )*(?:invoice|receipt|bill|cash memo|रसिद|बिजक)\b/i.test(line));

    return line?.slice(0, 60) ?? '';
}

// ---- The same again ----------------------------------------------------------------------------

export const wordsOf = text => new Set(text.toLowerCase().match(/[\p{L}\p{M}\p{N}]{3,}/gu) ?? []);

// Too few words say nothing.
const LEAST = 8;

// How much of all their words both have, from 0 to 1.
export function alike(one, two) {
    const [few, many] = one.size < two.size ? [one, two] : [two, one];

    // It cannot be more than that.
    if (few.size < LEAST || few.size < many.size * 0.4)
        return 0;

    let both = 0;

    for (const word of few)
        both += many.has(word);

    return both / (few.size + many.size - both);
}

// Notes that say the same, in groups. `notes` are `[id, words]`.
export function doubles(notes, least = 0.85) {
    const all = notes.filter(([, words]) => words.size >= LEAST).sort((one, two) => one[1].size - two[1].size);
    const often = new Map();

    all.forEach(([, words]) => words.forEach(word => often.set(word, (often.get(word) ?? 0) + 1)));

    // Two that are so alike have one of their rarest words in common: only those are compared.
    const having = new Map();
    const groups = new Map();

    all.forEach(([id, words], at) => {
        const rare = [...words].sort((one, two) => often.get(one) - often.get(two) || (one < two ? -1 : 1))
            .slice(0, words.size - Math.ceil(words.size * least) + 1);
        const near = new Set(rare.flatMap(word => having.get(word) ?? []));
        const same = [...near].sort((one, two) => one - two).find(other => alike(all[other][1], words) >= least);

        if (same === undefined) {
            // Each is compared with the first of a group.
            rare.forEach(word => having.get(word)?.push(at) ?? having.set(word, [at]));
            groups.set(at, [id]);
        } else {
            groups.get(same).push(id);
        }
    });

    return [...groups.values()].filter(group => group.length > 1);
}
