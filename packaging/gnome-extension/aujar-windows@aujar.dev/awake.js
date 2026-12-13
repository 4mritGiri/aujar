// Awake in Quick Settings: a tile that keeps the computer from sleeping (Aujar's Awake), with
// timed choices in its menu, and an icon in the top bar while it is on.
//
// The state lives in the Aujar daemon (`aujar awake ...`), so the tile, the launcher's
// `awake 2h` and the command line always agree. The tile asks for the state when the shell
// starts, when its menu opens, after each change, and every half minute while it is on (for
// the time left) or every two minutes while it is off (for changes made elsewhere). While a
// timer runs, the time left counts down next to the eye in the top bar, every second, from
// the daemon's last answer. While one of the chosen apps keeps it awake, the tile names it.

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';
import * as QuickSettings from 'resource:///org/gnome/shell/ui/quickSettings.js';
import St from 'gi://St';

import {extensionIcon, runAujarJson} from './aujar.js';

const CHOICES = [
    ['Until I turn it off', ['on']],
    ['30 minutes', ['for', '30m']],
    ['1 hour', ['for', '1h']],
    ['2 hours', ['for', '2h']],
    ['4 hours', ['for', '4h']],
];

const REFRESH_ON_SECONDS = 30;
const REFRESH_OFF_SECONDS = 120;

// `45 min left`, `1 h 20 min left`.
function timeLeft(seconds) {
    const minutes = Math.max(1, Math.ceil(seconds / 60));

    if (minutes < 60)
        return `${minutes} min left`;

    const hours = Math.floor(minutes / 60);
    const rest = minutes % 60;

    return rest ? `${hours} h ${rest} min left` : `${hours} h left`;
}

// The countdown in the top bar: `4:05` under an hour, `1:20:07` above.
function clock(seconds) {
    const total = Math.max(0, Math.floor(seconds));
    const hours = Math.floor(total / 3600);
    const minutes = Math.floor(total / 60) % 60;
    const rest = String(total % 60).padStart(2, '0');

    return hours ? `${hours}:${String(minutes).padStart(2, '0')}:${rest}` : `${minutes}:${rest}`;
}

const AwakeToggle = GObject.registerClass(
class AwakeToggle extends QuickSettings.QuickMenuToggle {
    _init(indicator, icon) {
        super._init({title: 'Awake', gicon: icon, toggleMode: false});

        this._owner = indicator;
        this.menu.setHeader(icon, 'Awake', 'Keep the computer from sleeping');

        for (const [label, args] of CHOICES)
            this.menu.addAction(label, () => this._owner.change(args));

        this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
        this._offItem = this.menu.addAction('Let it sleep', () => this._owner.change(['off']));

        this.connect('clicked', () => this._owner.change(this.checked ? ['off'] : ['on']));
        this.menu.connect('open-state-changed', (_menu, open) => {
            if (open)
                this._owner.refresh();
        });
    }

    show(status, error) {
        this.checked = Boolean(status?.active);
        this._offItem.visible = this.checked;

        if (error)
            this.subtitle = 'Aujar is not running';
        else if (status?.error)
            this.subtitle = status.error;
        else if (status?.mode === 'timed' && status.remaining_seconds != null)
            this.subtitle = timeLeft(status.remaining_seconds);
        else if (this.checked && status.app)
            this.subtitle = `While ${status.app} is open`;
        else if (this.checked)
            this.subtitle = status.keep_screen_on ? 'Screen stays on' : 'Until turned off';
        else
            this.subtitle = null;
    }
});

export const AwakeIndicator = GObject.registerClass(
class AwakeIndicator extends QuickSettings.SystemIndicator {
    _init(extension) {
        super._init();

        const icon = extensionIcon(extension, 'aujar-awake-symbolic');

        this._indicator = this._addIndicator();
        this._indicator.gicon = icon;
        this._indicator.visible = false;

        // The time left, next to the eye.
        this._time = new St.Label({visible: false, y_align: Clutter.ActorAlign.CENTER,
            style_class: 'aujar-awake-time'});
        this.add_child(this._time);
        this._deadline = 0;
        this._ticker = 0;

        this._toggle = new AwakeToggle(this, icon);
        this.quickSettingsItems.push(this._toggle);

        Main.panel.statusArea.quickSettings.addExternalIndicator(this);

        this._timer = 0;
        this._destroyed = false;
        this.refresh();
    }

    // Ask the daemon to change the mode (`on`, `off`, `for 1h`), then show the result.
    change(args) {
        runAujarJson(['awake', ...args], (status, error) => this._show(status, error));
    }

    refresh() {
        runAujarJson(['awake', 'status'], (status, error) => this._show(status, error));
    }

    _show(status, error) {
        if (this._destroyed)
            return;

        this._toggle.show(status, error);
        this._indicator.visible = Boolean(status?.active);

        const timed = status?.active && status.mode === 'timed' && status.remaining_seconds != null;

        this._deadline = timed ? GLib.get_monotonic_time() / 1e6 + status.remaining_seconds : 0;
        this._tick();
        this._schedule(status?.active ? REFRESH_ON_SECONDS : REFRESH_OFF_SECONDS);
    }

    // Show the time left; while a timer runs, again every second.
    _tick() {
        if (!this._paint())
            this._stopTicker();
        else if (!this._ticker)
            this._ticker = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 1, () => {
                if (this._paint())
                    return GLib.SOURCE_CONTINUE;

                this._ticker = 0;
                return GLib.SOURCE_REMOVE;
            });
    }

    // The label for now; false when there is no time to show.
    _paint() {
        const left = this._deadline - GLib.get_monotonic_time() / 1e6;

        this._time.visible = this._deadline > 0 && left > 0;

        if (this._time.visible)
            this._time.text = clock(left);

        return this._time.visible;
    }

    _stopTicker() {
        if (this._ticker) {
            GLib.source_remove(this._ticker);
            this._ticker = 0;
        }
    }

    _schedule(seconds) {
        if (this._timer)
            GLib.source_remove(this._timer);

        this._timer = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, seconds, () => {
            this._timer = 0;
            this.refresh();
            return GLib.SOURCE_REMOVE;
        });
    }

    destroy() {
        this._destroyed = true;

        if (this._timer) {
            GLib.source_remove(this._timer);
            this._timer = 0;
        }

        this._stopTicker();
        this.quickSettingsItems.forEach(item => item.destroy());
        super.destroy();
    }
});
