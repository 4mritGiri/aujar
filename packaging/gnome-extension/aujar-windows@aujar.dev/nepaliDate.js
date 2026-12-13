// The Nepali (Bikram Sambat) date in the top bar, next to the clock, with a month calendar
// under it. The dates come from Aujar (`aujar nepali-date --json`, built on npdatetime), so
// the top bar, the launcher's `nepali date` and the command line always agree. Festivals,
// holidays and tithis are Hamro Patro's, fetched and kept for a week by Aujar.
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

import {runAujarJson} from './aujar.js';

const RECHECK_SECONDS = 30 * 60;
// Sunday's and Saturday's names are red, and Saturday's days (Nepal's weekly holiday), as on a
// printed patro.
const SUNDAY = 0;
const SATURDAY = 6;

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
        this._asked = 0;
        this._timer = 0;
        this._destroyed = false;

        this._buildMenu();
        this.menu.connect('open-state-changed', (_menu, open) => {
            if (open)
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
        const names = new St.BoxLayout({x_expand: true, y_align: Clutter.ActorAlign.CENTER,
            style_class: 'aujar-nepali-date-names'});

        this._title = new St.Label({y_align: Clutter.ActorAlign.CENTER, style_class: 'aujar-nepali-date-title'});
        this._span = new St.Label({y_align: Clutter.ActorAlign.CENTER, style_class: 'aujar-nepali-date-span'});
        names.add_child(this._title);
        names.add_child(this._span);

        this._todayButton = new St.Button({label: 'आज', can_focus: true,
            y_align: Clutter.ActorAlign.CENTER, style_class: 'aujar-nepali-date-today-button'});
        const previous = new St.Button({label: '‹', can_focus: true,
            y_align: Clutter.ActorAlign.CENTER, style_class: 'aujar-nepali-date-arrow'});
        const next = new St.Button({label: '›', can_focus: true,
            y_align: Clutter.ActorAlign.CENTER, style_class: 'aujar-nepali-date-arrow'});

        this._todayButton.connect('clicked', () =>
            this._showMonth(this._today ? [this._today.bs_year, this._today.bs_month] : null));
        previous.connect('clicked', () => this._shown && this._showMonth(this._shown.previous));
        next.connect('clicked', () => this._shown && this._showMonth(this._shown.next));

        header.add_child(names);
        header.add_child(this._todayButton);
        header.add_child(previous);
        header.add_child(next);

        this._gridLayout = new Clutter.GridLayout({column_homogeneous: true});
        this._grid = new St.Widget({layout_manager: this._gridLayout, style_class: 'aujar-nepali-date-grid'});

        // A month has many festivals: they scroll under the grid, in a capped height.
        this._festivals = new St.BoxLayout({vertical: true, style_class: 'aujar-nepali-date-festivals'});
        this._festivalScroll = new St.ScrollView({visible: false, overlay_scrollbars: true,
            hscrollbar_policy: St.PolicyType.NEVER, vscrollbar_policy: St.PolicyType.AUTOMATIC,
            style_class: 'aujar-nepali-date-festival-scroll'});
        this._festivalScroll.set_child(this._festivals);
        this._headline = new St.Label({style_class: 'aujar-nepali-date-headline'});
        this._details = new St.Label({style_class: 'aujar-nepali-date-details'});

        box.add_child(header);
        box.add_child(this._grid);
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
                this._label.text = day.short_np;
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
    _showMonth(which) {
        const args = which ? ['nepali-date', 'month', String(which[0]), String(which[1])]
            : ['nepali-date', 'month'];
        const ask = ++this._asked;

        runAujarJson([...args, '--offline'], (view, error) => {
            if (this._destroyed || error || !view || ask !== this._asked)
                return;

            this._render(view);

            if (view.festivals)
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

    _fillGrid(view) {
        this._grid.destroy_all_children();

        const here = this._today && this._today.bs_year === view.year && this._today.bs_month === view.month;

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
            const cell = new St.BoxLayout({vertical: true, style_class: 'aujar-nepali-date-day'});

            if (column === 0)
                cell.add_style_class_name('aujar-nepali-date-first');

            if (index < 7)
                cell.add_style_class_name('aujar-nepali-date-top');

            if (day) {
                const classes = ['aujar-nepali-date-number'];
                const red = view.festivals ? day.holiday : column === SATURDAY;

                if (red)
                    classes.push('aujar-nepali-date-holiday');

                if (!day.in_month)
                    cell.add_style_class_name('aujar-nepali-date-other');
                else if (day.today)
                    cell.add_style_class_name('aujar-nepali-date-today');

                cell.add_child(new St.Label({text: String(day.ad_day), x_align: Clutter.ActorAlign.END,
                    style_class: 'aujar-nepali-date-ad'}));
                const event = new St.Label({text: (day.events ?? [])[0] ?? '',
                    x_align: Clutter.ActorAlign.CENTER,
                    style_class: day.holiday && !day.weekend
                        ? 'aujar-nepali-date-event aujar-nepali-date-holiday' : 'aujar-nepali-date-event'});

                event.clutter_text.ellipsize = Pango.EllipsizeMode.END;
                cell.add_child(event);
                cell.add_child(new St.Label({text: day.day_np, x_align: Clutter.ActorAlign.CENTER,
                    style_class: classes.join(' ')}));
                cell.add_child(new St.Label({text: day.tithi ?? '', x_align: Clutter.ActorAlign.CENTER,
                    style_class: 'aujar-nepali-date-tithi'}));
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
