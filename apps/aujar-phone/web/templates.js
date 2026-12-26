// Notes to begin with, beside the user's own in the folder Templates.

const day = date => date.toLocaleDateString([], {weekday: 'long', day: 'numeric', month: 'long', year: 'numeric'});

export const JOURNAL = 'Journal';
// The title of the journal of a day: the same everywhere, and in order.
export const journalOf = date => `Journal ${[date.getFullYear(), date.getMonth() + 1, date.getDate()]
    .map(part => String(part).padStart(2, '0')).join('-')}`;

export const journal = date => ({kind: 'document', folder: JOURNAL, title: journalOf(date),
    text: `*${day(date)}*\n\n## Today\n\n- [ ] \n\n## What happened\n\n\n\n## Good things\n\n- \n\n## For tomorrow\n\n- [ ] `});

export const meeting = date => ({kind: 'document', title: 'Meeting',
    text: `*${day(date)}*\n\n**With:** \n\n## What it is about\n\n- \n\n## Notes\n\n\n\n## Decided\n\n- \n\n## Who does what\n\n- [ ] `});

export const study = date => ({kind: 'document', title: 'Study notes',
    text: `*${day(date)}*\n\n**Subject:** \n\n## Main ideas\n\n- \n\n## Words and formulas\n\n| Word | What it means |\n| --- | --- |\n|  |  |\n\n`
        + '## Questions\n\n- [ ] \n\n## In short\n\n'});
