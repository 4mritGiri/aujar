// The Nepali (Bikram Sambat) date in the top bar, next to the clock, with a month calendar
// under it. The dates come from Aujar (`aujar nepali-date --json`, built on npdatetime), so
// the top bar, the launcher's `nepali date` and the command line always agree. Festivals,
// holidays and tithis are Hamro Patro's, fetched and kept for a week by Aujar; the Patro
// settings decide what is shown and what the top bar says.
//
// The month's name opens "go to a date" (BS or AD). Clicking a day shows its festivals and
// your events and notes, with a box to add one (`aujar nepali-date note`, the same notes as
// the launcher's).
//
// The label is renewed just after local midnight (and every half hour, in case the computer
// slept through midnight or the clock changed).

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Pango from 'gi://Pango';
import St from 'gi://St';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';

import {runAujar, runAujarJson} from './aujar.js';

const RECHECK_SECONDS = 30 * 60;
// Sunday's and Saturday's names are red, and Saturday's days (Nepal's weekly holiday), as on a
// printed patro.
const SUNDAY = 0;
const SATURDAY = 6;
const MONTHS_NP = ['बैशाख', 'जेठ', 'असार', 'साउन', 'भदौ', 'असोज', 'कात्तिक', 'मंसिर', 'पुष', 'माघ', 'फागुन', 'चैत'];
const MONTHS_AD = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
const DIGITS_NP = '०१२३४५६७८९';
// Years the steppers stay within (npdatetime's BS tables, and their AD years).
const BS_YEARS = [1975, 2100];
const AD_YEARS = [1918, 2043];

function devanagari(number) {
    return String(number).replace(/[0-9]/g, digit => DIGITS_NP[Number(digit)]);
}

function iso(year, month, day) {
    return `${year}-${String(month).padStart(2, '0')}-${String(day).padStart(2, '0')}`;
}

function parseIso(text) {
    const parts = String(text ?? '').split('-').map(Number);

    return parts.length === 3 && parts.every(Number.isFinite) ? parts : null;
}

function button(label, styleClass) {
    return new St.Button({label, can_focus: true, y_align: Clutter.ActorAlign.CENTER, style_class: styleClass});
}

export const NepaliDateButton = GObject.registerClass(
class NepaliDateButton extends PanelMenu.Button {
    _init() {
        super._init(0.5, 'Nepali date');

        this._label = new St.Label({
            text: '…',
            y_align: Clutter.ActorAlign.CENTER,
            style_class: 'aujar-nepali-date-label',
        });
        this.add_child(this._label);

        this._today = null;
        this._shown = null;
        this._picked = null;
        this._jump = null;
        this._lengths = new Map();
        this._kind = 'event';
        this._asked = 0;
        this._timer = 0;
        this._destroyed = false;

        this._buildMenu();
        this.menu.connect('open-state-changed', (_menu, open) => {
            if (!open)
                return;

            this._closeJump();
            this._picked = this._today ? [this._today.bs_year, this._today.bs_month, this._today.bs_day] : null;
            this._showMonth(this._today ? [this._today.bs_year, this._today.bs_month] : null);
        });

        this._refreshToday();
    }

    // Laid out like a printed patro: the month's name with its AD months, आज and the arrows,
    // then full weekday names over lined day cells (the AD day in each corner). The weeks are
    // filled with the neighbouring months' days, faded; Saturdays are red and today green.
    _buildMenu() {
        const top = new PopupMenu.PopupBaseMenuItem({reactive: false, can_focus: false});
        const box = new St.BoxLayout({vertical: true, x_expand: true, style_class: 'aujar-nepali-date-box'});

        const header = new St.BoxLayout({style_class: 'aujar-nepali-date-header'});
        const names = new St.BoxLayout({style_class: 'aujar-nepali-date-names'});

        this._title = new St.Label({y_align: Clutter.ActorAlign.CENTER, style_class: 'aujar-nepali-date-title'});
        this._span = new St.Label({y_align: Clutter.ActorAlign.CENTER, style_class: 'aujar-nepali-date-span'});
        this._caret = new St.Label({text: '⌄', y_align: Clutter.ActorAlign.CENTER, style_class: 'aujar-nepali-date-span'});
        names.add_child(this._title);
        names.add_child(this._span);
        names.add_child(this._caret);

        // The month's name opens "go to a date".
        const titleButton = new St.Button({child: names, x_expand: true, can_focus: true,
            x_align: Clutter.ActorAlign.START, style_class: 'aujar-nepali-date-title-button'});

        titleButton.connect('clicked', () => (this._jump ? this._closeJump() : this._openJump()));

        this._todayButton = button('आज', 'aujar-nepali-date-today-button');
        const previous = button('‹', 'aujar-nepali-date-arrow');
        const next = button('›', 'aujar-nepali-date-arrow');

        this._todayButton.connect('clicked', () => {
            if (!this._today)
                return;

            this._picked = [this._today.bs_year, this._today.bs_month, this._today.bs_day];
            this._showMonth([this._today.bs_year, this._today.bs_month]);
        });
        previous.connect('clicked', () => this._shown && this._showMonth(this._shown.previous));
        next.connect('clicked', () => this._shown && this._showMonth(this._shown.next));

        header.add_child(titleButton);
        header.add_child(this._todayButton);
        header.add_child(previous);
        header.add_child(next);

        this._jumpBox = this._buildJump();

        this._gridLayout = new Clutter.GridLayout({column_homogeneous: true});
        this._grid = new St.Widget({layout_manager: this._gridLayout, style_class: 'aujar-nepali-date-grid'});

        this._dayBox = this._buildDay();

        // A month has many festivals: they scroll under the grid, in a capped height.
        this._festivals = new St.BoxLayout({vertical: true, style_class: 'aujar-nepali-date-festivals'});
        this._festivalScroll = new St.ScrollView({visible: false, overlay_scrollbars: true,
            hscrollbar_policy: St.PolicyType.NEVER, vscrollbar_policy: St.PolicyType.AUTOMATIC,
            style_class: 'aujar-nepali-date-festival-scroll'});
        this._festivalScroll.set_child(this._festivals);
        this._headline = new St.Label({style_class: 'aujar-nepali-date-headline'});
        this._details = new St.Label({style_class: 'aujar-nepali-date-details'});

        box.add_child(header);
        box.add_child(this._jumpBox);
        box.add_child(this._grid);
        box.add_child(this._dayBox);
        box.add_child(this._festivalScroll);
        box.add_child(this._headline);
        box.add_child(this._details);
        top.add_child(box);
        this.menu.addMenuItem(top);

        this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
        this.menu.addAction('Copy today’s date', () => {
            if (this._today)
                St.Clipboard.get_default().set_text(St.ClipboardType.CLIPBOARD, this._today.bs);
        });
    }

    // "Go to a date": BS or AD, then the year, month and day with ‹ ›, then छान्नुहोस्.
    _buildJump() {
        const panel = new St.BoxLayout({vertical: true, visible: false, style_class: 'aujar-nepali-date-jump'});
        const calendars = new St.BoxLayout({style_class: 'aujar-nepali-date-jump-row'});

        this._jumpBs = button('BS', 'aujar-nepali-date-switch');
        this._jumpAd = button('AD', 'aujar-nepali-date-switch');
        this._jumpBs.connect('clicked', () => this._switchJump(false));
        this._jumpAd.connect('clicked', () => this._switchJump(true));
        calendars.add_child(this._jumpBs);
        calendars.add_child(this._jumpAd);

        const steppers = new St.BoxLayout({style_class: 'aujar-nepali-date-jump-row'});

        this._jumpLabels = [];
        this._jumpValues = [];

        ['year', 'month', 'day'].forEach((field, index) => {
            const column = new St.BoxLayout({vertical: true, x_expand: true});
            const name = new St.Label({style_class: 'aujar-nepali-date-jump-label'});
            const row = new St.BoxLayout({style_class: 'aujar-nepali-date-stepper'});
            const less = button('‹', 'aujar-nepali-date-step');
            const value = new St.Label({x_expand: true, x_align: Clutter.ActorAlign.CENTER,
                y_align: Clutter.ActorAlign.CENTER, style_class: 'aujar-nepali-date-step-value'});
            const more = button('›', 'aujar-nepali-date-step');

            less.connect('clicked', () => this._stepJump(field, -1));
            more.connect('clicked', () => this._stepJump(field, 1));
            row.add_child(less);
            row.add_child(value);
            row.add_child(more);
            column.add_child(name);
            column.add_child(row);
            steppers.add_child(column);
            this._jumpLabels[index] = name;
            this._jumpValues[index] = value;
        });

        const actions = new St.BoxLayout({style_class: 'aujar-nepali-date-jump-row'});
        const cancel = new St.Button({label: 'रद्द गर्नुहोस्', x_expand: true, can_focus: true,
            style_class: 'aujar-nepali-date-cancel'});
        const go = new St.Button({label: 'छान्नुहोस्', x_expand: true, can_focus: true,
            style_class: 'aujar-nepali-date-go'});

        cancel.connect('clicked', () => this._closeJump());
        go.connect('clicked', () => this._finishJump());
        actions.add_child(cancel);
        actions.add_child(go);

        panel.add_child(calendars);
        panel.add_child(steppers);
        panel.add_child(actions);

        return panel;
    }

    _openJump() {
        if (!this._shown)
            return;

        const picked = this._picked && this._picked[0] === this._shown.year && this._picked[1] === this._shown.month
            ? this._picked[2] : 1;

        this._jump = {ad: false, year: this._shown.year, month: this._shown.month, day: picked};
        this._jumpBox.visible = true;
        this._caret.text = '⌃';
        this._paintJump();
    }

    _closeJump() {
        this._jump = null;
        this._jumpBox.visible = false;
        this._caret.text = '⌄';
    }

    // Days in the chosen month: AD from GLib, BS from `aujar nepali-date lengths` (kept per year).
    _monthLength(jump, done) {
        if (jump.ad) {
            done(GLib.Date.get_days_in_month(jump.month, jump.year));
            return;
        }

        const kept = this._lengths.get(jump.year);

        if (kept) {
            done(kept[jump.month - 1] ?? 30);
            return;
        }

        runAujarJson(['nepali-date', 'lengths', String(jump.year)], (lengths, error) => {
            if (!error && Array.isArray(lengths))
                this._lengths.set(jump.year, lengths);

            done(Array.isArray(lengths) ? lengths[jump.month - 1] ?? 30 : 32);
        });
    }

    _stepJump(field, delta) {
        const jump = this._jump;

        if (!jump)
            return;

        const [low, high] = jump.ad ? AD_YEARS : BS_YEARS;

        if (field === 'year') {
            jump.year = Math.min(high, Math.max(low, jump.year + delta));
        } else if (field === 'month') {
            const index = jump.month - 1 + delta;
            const year = jump.year + Math.floor(index / 12);

            if (year >= low && year <= high) {
                jump.year = year;
                jump.month = ((index % 12) + 12) % 12 + 1;
            }
        }

        this._monthLength(jump, length => {
            if (jump !== this._jump)
                return;

            if (field === 'day')
                jump.day = ((jump.day - 1 + delta) % length + length) % length + 1;
            else if (jump.day > length)
                jump.day = length;

            this._paintJump();
        });
    }

    // The same day in the other calendar.
    _switchJump(ad) {
        const jump = this._jump;

        if (!jump || jump.ad === ad)
            return;

        const from = ad ? 'bs' : 'ad';

        runAujarJson(['nepali-date', 'convert', from, iso(jump.year, jump.month, jump.day)], (answer, error) => {
            if (jump !== this._jump)
                return;

            // BS to AD gives the AD date in `date`; AD to BS gives the BS date in `bs`.
            const date = parseIso(error ? null : ad ? answer.date : answer.bs);

            jump.ad = ad;

            if (date)
                [jump.year, jump.month, jump.day] = date;

            this._paintJump();
        });
    }

    _paintJump() {
        const jump = this._jump;

        if (!jump)
            return;

        const names = jump.ad ? ['Year', 'Month', 'Day'] : ['वर्ष', 'महिना', 'गते'];
        const values = jump.ad
            ? [String(jump.year), MONTHS_AD[jump.month - 1], String(jump.day)]
            : [devanagari(jump.year), MONTHS_NP[jump.month - 1], devanagari(jump.day)];

        names.forEach((name, index) => {
            this._jumpLabels[index].text = name;
            this._jumpValues[index].text = values[index];
        });

        for (const [switchButton, on] of [[this._jumpBs, !jump.ad], [this._jumpAd, jump.ad]]) {
            if (on)
                switchButton.add_style_pseudo_class('checked');
            else
                switchButton.remove_style_pseudo_class('checked');
        }
    }

    _finishJump() {
        const jump = this._jump;

        if (!jump)
            return;

        const show = bs => {
            this._closeJump();

            if (!bs)
                return;

            this._picked = bs;
            this._showMonth([bs[0], bs[1]]);
        };

        if (!jump.ad) {
            show([jump.year, jump.month, jump.day]);
            return;
        }

        runAujarJson(['nepali-date', 'convert', 'ad', iso(jump.year, jump.month, jump.day)],
            (answer, error) => show(error ? null : parseIso(answer.bs)));
    }

    // The picked day: its date and tithi, festivals, your events and notes, and a box to add one.
    _buildDay() {
        const panel = new St.BoxLayout({vertical: true, visible: false, style_class: 'aujar-nepali-date-day-panel'});

        this._dayTitle = new St.Label({style_class: 'aujar-nepali-date-day-title'});
        this._dayUnder = new St.Label({style_class: 'aujar-nepali-date-details'});
        this._dayFestivals = new St.Label({style_class: 'aujar-nepali-date-festival-text'});
        this._dayFestivals.clutter_text.line_wrap = true;
        this._dayNotes = new St.BoxLayout({vertical: true, style_class: 'aujar-nepali-date-notes'});

        const add = new St.BoxLayout({style_class: 'aujar-nepali-date-add'});

        this._kindEvent = button('Event', 'aujar-nepali-date-switch');
        this._kindNote = button('Note', 'aujar-nepali-date-switch');
        this._kindEvent.connect('clicked', () => this._setKind('event'));
        this._kindNote.connect('clicked', () => this._setKind('note'));

        this._entry = new St.Entry({hint_text: 'What is it? ( | then a longer note)', can_focus: true,
            x_expand: true, style_class: 'aujar-nepali-date-entry'});
        this._entry.clutter_text.connect('activate', () => this._saveNote());

        const save = button('Save', 'aujar-nepali-date-go aujar-nepali-date-save');

        save.connect('clicked', () => this._saveNote());

        add.add_child(this._kindEvent);
        add.add_child(this._kindNote);
        add.add_child(this._entry);
        add.add_child(save);

        this._dayError = new St.Label({visible: false, style_class: 'aujar-nepali-date-error'});

        panel.add_child(this._dayTitle);
        panel.add_child(this._dayUnder);
        panel.add_child(this._dayFestivals);
        panel.add_child(this._dayNotes);
        panel.add_child(add);
        panel.add_child(this._dayError);
        this._setKind('event');

        return panel;
    }

    _setKind(kind) {
        this._kind = kind;

        for (const [kindButton, on] of [[this._kindEvent, kind === 'event'], [this._kindNote, kind === 'note']]) {
            if (on)
                kindButton.add_style_pseudo_class('checked');
            else
                kindButton.remove_style_pseudo_class('checked');
        }
    }

    _pickedCell() {
        if (!this._shown || !this._picked)
            return null;

        const bs = iso(...this._picked);

        return (this._shown.cells ?? []).find(day => day && day.bs === bs) ?? null;
    }

    _fillDay() {
        const day = this._pickedCell();

        this._dayBox.visible = Boolean(day && this._shown);

        if (!day)
            return;

        const [year, month] = this._picked;
        const under = [day.ad];

        if (day.tithi)
            under.push(day.tithi);

        this._dayTitle.text = `${day.day_np} ${MONTHS_NP[month - 1]} ${devanagari(year)}`;
        this._dayUnder.text = under.join('  ·  ');
        this._dayFestivals.text = (day.events ?? []).join(' / ');
        this._dayFestivals.visible = (day.events ?? []).length > 0;

        if (day.holiday && !day.weekend)
            this._dayFestivals.add_style_class_name('aujar-nepali-date-holiday');
        else
            this._dayFestivals.remove_style_class_name('aujar-nepali-date-holiday');

        this._dayNotes.destroy_all_children();

        for (const note of day.notes ?? []) {
            const row = new St.BoxLayout({style_class: 'aujar-nepali-date-note'});
            const words = new St.BoxLayout({vertical: true, x_expand: true});
            const title = new St.Label({text: note.title, style_class: note.kind === 'event'
                ? 'aujar-nepali-date-note-title aujar-nepali-date-mine' : 'aujar-nepali-date-note-title'});

            title.clutter_text.line_wrap = true;
            words.add_child(title);

            if (note.text) {
                const text = new St.Label({text: note.text, style_class: 'aujar-nepali-date-details'});

                text.clutter_text.line_wrap = true;
                words.add_child(text);
            }

            const yearly = button('↻', 'aujar-nepali-date-switch aujar-nepali-date-small');
            const remove = button('✕', 'aujar-nepali-date-switch aujar-nepali-date-small aujar-nepali-date-delete');

            if (note.yearly)
                yearly.add_style_pseudo_class('checked');

            yearly.connect('clicked', () =>
                this._changeNote(['edit', note.id, '--yearly', note.yearly ? 'false' : 'true']));
            // Deleting asks first: the first click turns ✕ into a solid red "Delete?", the
            // second deletes. Moving the pointer away puts the ✕ back.
            remove.connect('clicked', () => {
                if (!remove.has_style_pseudo_class('armed')) {
                    remove.add_style_pseudo_class('armed');
                    remove.label = 'Delete?';
                    return;
                }

                this._changeNote(['remove', note.id]);
            });
            remove.connect('leave-event', () => {
                remove.remove_style_pseudo_class('armed');
                remove.label = '✕';
                return Clutter.EVENT_PROPAGATE;
            });

            row.add_child(words);
            row.add_child(yearly);
            row.add_child(remove);
            this._dayNotes.add_child(row);
        }
    }

    _saveNote() {
        const typed = this._entry.get_text().trim();

        if (!typed || !this._picked)
            return;

        const cut = typed.indexOf('|');
        const title = (cut < 0 ? typed : typed.slice(0, cut)).trim();
        const text = cut < 0 ? '' : typed.slice(cut + 1).trim();

        if (!title)
            return;

        this._changeNote(['add', `--kind=${this._kind}`, `--text=${text}`, iso(...this._picked), '--', title], () =>
            this._entry.set_text(''));
    }

    // `aujar nepali-date note <args>`, then the month again (the picked day stays).
    _changeNote(args, done = () => {}) {
        runAujar(['nepali-date', 'note', ...args], (_stdout, error) => {
            if (this._destroyed)
                return;

            this._dayError.visible = Boolean(error);
            this._dayError.text = error ?? '';

            if (!error)
                done();

            if (this._shown)
                this._showMonth([this._shown.year, this._shown.month], true);
        });
    }

    _refreshToday() {
        runAujarJson(['nepali-date', 'today'], (day, error) => {
            if (this._destroyed)
                return;

            if (error) {
                this._today = null;
                this._label.text = 'BS ?';
                this._headline.text = 'Aujar could not work out the date';
                this._details.text = error;
            } else {
                this._today = day;
                this._label.text = day.label ?? day.short_np;
                this._headline.text = day.text_np;
                this._details.text = `${day.text_en}  ·  ${day.ad_text}  ·  FY ${day.fiscal_year}`;
            }

            this._schedule();
        });
    }

    // Again just after local midnight, or in half an hour, whichever comes first.
    _schedule() {
        if (this._timer)
            GLib.source_remove(this._timer);

        const now = GLib.DateTime.new_now_local();
        const secondsToday = now.get_hour() * 3600 + now.get_minute() * 60 + now.get_second();
        const untilMidnight = 86400 - secondsToday + 5;

        this._timer = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT,
            Math.min(untilMidnight, RECHECK_SECONDS), () => {
                this._timer = 0;
                this._refreshToday();
                return GLib.SOURCE_REMOVE;
            });
    }

    // Show the BS month `[year, month]`, or this month for `null`: at once with the festivals
    // kept from Hamro Patro, then again once they are fetched (when none were kept).
    // `offlineOnly` skips the second step (after a note changed).
    _showMonth(which, offlineOnly = false) {
        const args = which ? ['nepali-date', 'month', String(which[0]), String(which[1])]
            : ['nepali-date', 'month'];
        const ask = ++this._asked;

        runAujarJson([...args, '--offline'], (view, error) => {
            if (this._destroyed || error || !view || ask !== this._asked)
                return;

            this._render(view);

            if (view.festivals || offlineOnly)
                return;

            runAujarJson(args, (fresh, freshError) => {
                if (!this._destroyed && !freshError && fresh && ask === this._asked)
                    this._render(fresh);
            });
        });
    }

    _render(view) {
        this._shown = view;
        this._title.text = view.title_np;
        this._span.text = `${view.title_en.split(' ')[0]} · ${view.ad_short ?? view.ad_span}`;
        this._fillGrid(view);
        this._fillDay();
        this._fillFestivals(view);
    }

    // The month's festivals in full, a line each; holidays in red.
    _fillFestivals(view) {
        this._festivals.destroy_all_children();

        const days = (view.days ?? []).filter(day => (day.events ?? []).length > 0);

        this._festivalScroll.visible = days.length > 0;

        for (const day of days) {
            const row = new St.BoxLayout({style_class: 'aujar-nepali-date-festival'});
            const red = day.holiday && !day.weekend;

            row.add_child(new St.Label({text: day.day_np,
                style_class: red ? 'aujar-nepali-date-festival-day aujar-nepali-date-holiday'
                    : 'aujar-nepali-date-festival-day'}));

            const text = new St.Label({text: day.events.join(' / '), x_expand: true,
                style_class: red ? 'aujar-nepali-date-festival-text aujar-nepali-date-holiday'
                    : 'aujar-nepali-date-festival-text'});

            text.clutter_text.line_wrap = true;
            row.add_child(text);
            this._festivals.add_child(row);
        }
    }

    _pick(day) {
        const date = parseIso(day.bs);

        if (!date)
            return;

        this._picked = date;
        this._closeJump();

        // A neighbouring month's day shows its own month.
        if (!day.in_month)
            this._showMonth([date[0], date[1]]);
        else
            this._render(this._shown);
    }

    _fillGrid(view) {
        this._grid.destroy_all_children();

        const here = this._today && this._today.bs_year === view.year && this._today.bs_month === view.month;
        const picked = this._picked ? iso(...this._picked) : null;

        if (here)
            this._todayButton.add_style_pseudo_class('checked');
        else
            this._todayButton.remove_style_pseudo_class('checked');

        (view.weekdays_long ?? view.weekdays).forEach((name, column) => {
            const head = new St.Label({text: name, x_align: Clutter.ActorAlign.CENTER,
                style_class: column === SUNDAY || column === SATURDAY
                    ? 'aujar-nepali-date-head aujar-nepali-date-holiday' : 'aujar-nepali-date-head'});

            this._gridLayout.attach(head, column, 0, 1, 1);
        });

        (view.cells ?? []).forEach((day, index) => {
            const column = index % 7;
            const inner = new St.BoxLayout({vertical: true, x_expand: true});
            const cell = new St.Button({child: inner, can_focus: Boolean(day), reactive: Boolean(day),
                x_expand: true, style_class: 'aujar-nepali-date-day'});

            if (day) {
                const classes = ['aujar-nepali-date-number'];
                const red = view.festivals ? day.holiday : column === SATURDAY;
                const notes = day.notes ?? [];
                const mine = notes.find(note => note.kind === 'event');
                const festival = view.cell_events === false ? '' : (day.events ?? [])[0] ?? '';

                if (red)
                    classes.push('aujar-nepali-date-holiday');

                if (!day.in_month)
                    cell.add_style_class_name('aujar-nepali-date-other');
                else if (day.today)
                    cell.add_style_class_name('aujar-nepali-date-today');

                if (day.bs === picked && !(day.today && day.in_month))
                    cell.add_style_class_name('aujar-nepali-date-picked');

                // The corner: a dot for your notes, the AD day.
                const corner = new St.BoxLayout();

                corner.add_child(new St.Label({text: notes.length ? '●' : '', x_expand: true,
                    style_class: 'aujar-nepali-date-dot'}));
                corner.add_child(new St.Label({text: String(day.ad_day), style_class: 'aujar-nepali-date-ad'}));
                inner.add_child(corner);

                // Your event's title comes before the day's festival.
                const event = new St.Label({text: mine ? mine.title : festival,
                    x_align: Clutter.ActorAlign.CENTER,
                    style_class: mine ? 'aujar-nepali-date-event aujar-nepali-date-mine'
                        : day.holiday && !day.weekend
                            ? 'aujar-nepali-date-event aujar-nepali-date-holiday' : 'aujar-nepali-date-event'});

                event.clutter_text.ellipsize = Pango.EllipsizeMode.END;
                inner.add_child(event);
                inner.add_child(new St.Label({text: day.day_np, x_align: Clutter.ActorAlign.CENTER,
                    style_class: classes.join(' ')}));
                inner.add_child(new St.Label({text: day.tithi ?? '', x_align: Clutter.ActorAlign.CENTER,
                    style_class: 'aujar-nepali-date-tithi'}));

                cell.connect('clicked', () => this._pick(day));
            }

            this._gridLayout.attach(cell, column, 1 + Math.floor(index / 7), 1, 1);
        });
    }

    destroy() {
        this._destroyed = true;

        if (this._timer) {
            GLib.source_remove(this._timer);
            this._timer = 0;
        }

        super.destroy();
    }
});

// Put the date just right of the clock.
export function addNepaliDate() {
    const button = new NepaliDateButton();

    Main.panel.addToStatusArea('aujar-nepali-date', button, 1, 'center');

    return button;
}
