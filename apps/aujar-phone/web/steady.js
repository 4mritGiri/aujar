// When the camera takes a photo by itself: the paper is held still enough, and its writing is sharp. A slow
// phone looks only a few times a second and a hand is never quite still, so all of it goes by time and
// not by how often it was looked, and a small shake takes back a little of the time, not all of it.

// So long it is held still, in thousandths of a second.
const HOLD = 420;
// What still is: so many parts of the picture a second, and what the finder is wrong by from look to look.
const SPEED = 0.16;
const NOISE = 0.012;
const MOST = 0.04;
// Further than that it is pointed at something else.
const AWAY = 0.15;
// So long the paper may be out of sight and is still the same.
const LOST = 700;
// So sharp the writing has to be, until it does not get better for so long.
export const SHARP = 0.25;
const PATIENCE = 3500;
// The same for paper without any writing to see: it is empty, or very blurred.
const BLANK = 1200;
// The sharpest it was lately says how sharp it can be.
const LATELY = 2500;
// While it gets sharper this fast it is worth to wait, but not forever.
const NEAR = 350;
const SETTLED = 1500;

// So long the last outline stays while the looks do not agree.
const DOUBT = 600;

// One look alone can be wrong: a shadow, a hand, a page that is turned. What is suddenly elsewhere or gone
// is only believed when the next look says the same.
export function believed() {
    let last = null;
    let odd = null;

    const moved = (one, two) => one.map(([x, y], at) => Math.hypot(x - two[at][0], y - two[at][1]))
        .sort((one, two) => one - two)[2];

    return {
        clear() {
            last = odd = null;
        },

        // `four` is where the paper is taken to be, `sure` whether that was seen just now.
        look(now, four) {
            const isSame = four && (!last || moved(four, last.four) <= AWAY);
            const isNew = four && odd && moved(four, odd) <= AWAY;

            if (isSame || isNew || !last || now - last.at > DOUBT) {
                last = four && {four, at: now};
                odd = null;
                return {four, sure: Boolean(four)};
            }

            odd = four;
            return {four: last.four, sure: false};
        },
    };
}

// Whether the page runs out of the picture at a side: both corners there are at its end.
const END = 0.03;

export const isCut = four => four.some((one, at) => {
    const two = four[(at + 1) % 4];

    return [0, 1].some(way => Math.max(one[way], two[way]) < END || Math.min(one[way], two[way]) > 1 - END);
});

// Where paper is on a part of the picture, which begins at `left` and `top` and is so `wide` and `high`, all as
// parts of the whole. Sides that run out of it end where it ends. `null` when hardly anything of it is there.
export function onPart(four, [left, top, wide, high]) {
    const on = four.map(([x, y]) => [(x - left) / wide, (y - top) / high]);

    // Along the side that leads there: across to the corner beside it, down to that below.
    for (const [axis, other] of [[1, [3, 2, 1, 0]], [0, [1, 0, 3, 2]]]) {
        const from = on.map(at => [...at]);

        on.forEach((at, corner) => {
            const to = from[other[corner]];
            const end = Math.max(0, Math.min(1, from[corner][axis]));

            if (end !== from[corner][axis] && to[axis] !== from[corner][axis]) {
                const by = Math.min(1, (end - from[corner][axis]) / (to[axis] - from[corner][axis]));

                at[0] += (to[0] - at[0]) * Math.max(0, by);
                at[1] += (to[1] - at[1]) * Math.max(0, by);
            }
        });
    }

    const seen = on.map(at => at.map(side => Math.max(0, Math.min(1, side))));
    const size = Math.abs(seen.reduce((sum, [x, y], at) => {
        const [next, down] = seen[(at + 1) % 4];

        return sum + x * down - next * y;
    }, 0)) / 2;

    return size < 0.05 ? null : seen;
}

export function steady() {
    let last = null;
    let held = 0;
    let first = 0;
    let sharps = [];

    const clear = () => {
        last = null;
        held = 0;
        sharps = [];
    };

    return {
        clear,

        // How much of the time it was held still, from 0 to 1. `four` are the corners, or `null`.
        look(now, four) {
            if (!four) {
                if (last && now - last.at > LOST)
                    clear();

                // Not enough for a photo until it is seen again.
                return Math.min(held / HOLD, 0.99);
            }

            if (!last) {
                last = {four, at: now};
                first = now;
                return 0;
            }

            const past = now - last.at;
            // One corner may jump, where the page is round or something dark lies beside it.
            const moved = four.map(([x, y], at) => Math.hypot(x - last.four[at][0], y - last.four[at][1]))
                .sort((one, two) => one - two)[2];

            last = {four, at: now};

            if (moved > AWAY) {
                held = 0;
                first = now;
                sharps = [];
            } else if (moved <= Math.min(MOST, NOISE + SPEED * past / 1000)) {
                // Between two looks far apart much can happen.
                held = Math.min(HOLD, held + Math.min(past, 300));
            } else {
                held = Math.max(0, held - past);
            }

            return held / HOLD;
        },

        // So long it is looked at the same paper.
        since: now => last ? now - first : 0,

        // Whether it is as sharp as it gets. `sharp` is `null` where nothing is written.
        isSharp(now, sharp) {
            const age = now - first;

            if (sharp === null)
                return age > BLANK;

            sharps = [...sharps.filter(({at}) => now - at < LATELY), {at: now, sharp}];

            const near = sharps.filter(({at}) => now - at < NEAR).map(one => one.sharp);

            // The camera is still looking for the right distance.
            if (sharps.length < 2 || age < SETTLED && sharp > Math.min(...near) * 1.15)
                return false;

            const best = Math.max(...sharps.map(one => one.sharp));

            // The longer it takes, the less has to be good enough.
            return (sharp >= SHARP || age > PATIENCE) && sharp >= best * (0.9 - 0.3 * Math.min(1, age / PATIENCE));
        },
    };
}
