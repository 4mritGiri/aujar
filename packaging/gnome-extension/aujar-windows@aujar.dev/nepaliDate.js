// The Nepali (Bikram Sambat) date in the top bar, next to the clock, with a month calendar
// under it. The dates come from Aujar (`aujar nepali-date --json`, built on npdatetime), so
// the top bar, the launcher's `nepali date` and the command line always agree.
//
// The label is renewed just after local midnight (and every half hour, in case the computer
// slept through midnight or the clock changed).

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import St from 'gi://St';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';

import {runAujarJson} from './aujar.js';

const RECHECK_SECONDS = 30 * 60;
// Saturday is Nepal's weekly holiday: drawn in red, as on a printed patro.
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
        this._timer = 0;
        this._destroyed = false;

        this._buildMenu();
        this.menu.connect('open-state-changed', (_menu, open) => {
            if (open)
                this._showMonth(this._today ? [this._today.bs_year, this._today.bs_month] : null);
        });

        this._refreshToday();
    }

    _buildMenu() {
        const top = new PopupMenu.PopupBaseMenuItem({reactive: false, can_focus: false});
        const box = new St.BoxLayout({vertical: true, x_expand: true, style_class: 'aujar-nepali-date-box'});

        this._headline = new St.Label({style_class: 'aujar-nepali-date-headline'});
        this._details = new St.Label({style_class: 'aujar-nepali-date-details'});

        const nav = new St.BoxLayout({style_class: 'aujar-nepali-date-nav'});
        const previous = new St.Button({label: '‹', style_class: 'aujar-nepali-date-arrow', can_focus: true});
        const next = new St.Button({label: '›', style_class: 'aujar-nepali-date-arrow', can_focus: true});

        this._title = new St.Label({x_expand: true, x_align: Clutter.ActorAlign.CENTER,
            y_align: Clutter.ActorAlign.CENTER, style_class: 'aujar-nepali-date-title'});
        previous.connect('clicked', () => this._shown && this._showMonth(this._shown.previous));
        next.connect('clicked', () => this._shown && this._showMonth(this._shown.next));
        nav.add_child(previous);
        nav.add_child(this._title);
        nav.add_child(next);

        this._span = new St.Label({x_align: Clutter.ActorAlign.CENTER, style_class: 'aujar-nepali-date-span'});

        this._gridLayout = new Clutter.GridLayout({column_homogeneous: true});
        this._grid = new St.Widget({layout_manager: this._gridLayout, style_class: 'aujar-nepali-date-grid'});

        box.add_child(this._headline);
        box.add_child(this._details);
        box.add_child(nav);
        box.add_child(this._span);
        box.add_child(this._grid);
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

    // Show the BS month `[year, month]`, or this month for `null`.
    _showMonth(which) {
        const args = which ? ['nepali-date', 'month', String(which[0]), String(which[1])]
            : ['nepali-date', 'month'];

        runAujarJson(args, (view, error) => {
            if (this._destroyed || error || !view)
                return;

            this._shown = view;
            this._title.text = view.title_np;
            this._span.text = view.ad_span;
            this._fillGrid(view);
        });
    }

    _fillGrid(view) {
        this._grid.destroy_all_children();

        view.weekdays.forEach((name, column) => {
            const head = new St.Label({text: name, x_align: Clutter.ActorAlign.CENTER,
                style_class: column === SATURDAY ? 'aujar-nepali-date-head aujar-nepali-date-holiday'
                    : 'aujar-nepali-date-head'});

            this._gridLayout.attach(head, column, 0, 1, 1);
        });

        let row = 1;

        for (const day of view.days) {
            const cell = new St.BoxLayout({vertical: true, x_align: Clutter.ActorAlign.CENTER,
                style_class: 'aujar-nepali-date-day'});
            const classes = ['aujar-nepali-date-number'];

            if (day.weekday === SATURDAY)
                classes.push('aujar-nepali-date-holiday');

            if (day.today)
                cell.add_style_class_name('aujar-nepali-date-today');

            cell.add_child(new St.Label({text: day.day_np, x_align: Clutter.ActorAlign.CENTER,
                style_class: classes.join(' ')}));
            cell.add_child(new St.Label({text: String(day.ad_day), x_align: Clutter.ActorAlign.CENTER,
                style_class: 'aujar-nepali-date-ad'}));

            this._gridLayout.attach(cell, day.weekday, row, 1, 1);

            if (day.weekday === SATURDAY)
                row += 1;
        }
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
