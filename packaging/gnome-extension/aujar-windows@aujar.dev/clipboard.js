// The clipboard, seen from inside the shell, for Aujar's clipboard history.
//
//   object path  /dev/aujar/Clipboard          (interface dev.aujar.Clipboard, bus name
//                                                dev.aujar.Windows)
//   Wait(u serial) -> s  JSON {serial, entries: [{text | image, app}]}: the copies after
//                        `serial`, waiting up to 30 s for one. `Wait(0)` answers at once with
//                        the current number only. A `serial` above the current number is from
//                        before this extension restarted (the screen lock restarts extensions):
//                        it answers at once with every copy kept.
//
// GNOME lets no ordinary program watch the clipboard on Wayland; the shell sees every copy.
// This keeps the last few in memory for Aujar's UI to collect, which stores the history.
//
// What it will not do:
//   - answer anyone but Aujar's UI: the caller's program must be `aujar-ui`;
//   - pass on a copy a password manager marks as secret (`x-kde-passwordManagerHint`);
//   - keep anything on disk except a copied picture, briefly, in $XDG_RUNTIME_DIR/aujar-clipboard
//     (owner-only), until Aujar takes it.
//
// A top-bar icon opens the history in the launcher (`aujar launcher clipboard`).

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import St from 'gi://St';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';

import {extensionIcon, runAujar} from './aujar.js';

const IFACE = `
<node>
  <interface name="dev.aujar.Clipboard">
    <method name="Wait">
      <arg type="u" direction="in" name="serial"/>
      <arg type="s" direction="out" name="batch"/>
    </method>
  </interface>
</node>`;

// Copies kept for collection; Aujar collects them within a moment.
const KEEP = 20;
const WAIT_SECONDS = 30;
const MAX_TEXT_CHARS = 20000;
const MAX_IMAGE_BYTES = 12 * 1024 * 1024;
const SECRET_HINT = 'x-kde-passwordManagerHint';
const PICTURES = [['image/png', 'png'], ['image/jpeg', 'jpg'], ['image/webp', 'webp']];

export class ClipboardService {
    constructor(extension) {
        this._extension = extension;
        // Counted from the clock, so the numbers keep going up across restarts and Aujar's UI,
        // still holding the last number it saw, takes the copies made since.
        this._serial = Math.floor(Date.now() / 1000);
        this._entries = [];
        this._waiting = [];
        this._button = null;
    }

    enable() {
        this._service = Gio.DBusExportedObject.wrapJSObject(IFACE, this);
        this._service.export(Gio.DBus.session, '/dev/aujar/Clipboard');

        this._selection = global.display.get_selection();
        this._ownerChanged = this._selection.connect('owner-changed',
            (_selection, type, source) => this._onOwnerChanged(type, source));

        this._folder = GLib.build_filenamev([GLib.get_user_runtime_dir(), 'aujar-clipboard']);
        GLib.mkdir_with_parents(this._folder, 0o700);

        this._button = new ClipboardButton(this._extension);
        Main.panel.addToStatusArea('aujar-clipboard', this._button);
    }

    disable() {
        if (this._ownerChanged) {
            this._selection.disconnect(this._ownerChanged);
            this._ownerChanged = 0;
        }

        for (const waiter of this._waiting)
            this._answer(waiter, []);

        this._waiting = [];
        this._entries = [];

        if (this._service) {
            this._service.unexport();
            this._service = null;
        }

        this._button?.destroy();
        this._button = null;
    }

    _onOwnerChanged(type, source) {
        if (type !== Meta.SelectionType.SELECTION_CLIPBOARD || !source)
            return;

        const mimetypes = source.get_mimetypes();

        if (mimetypes.includes(SECRET_HINT))
            return;

        const app = this._focusedApp();
        const picture = PICTURES.find(([mime]) => mimetypes.includes(mime));
        const hasText = mimetypes.some(mime => mime.startsWith('text/plain') ||
            mime === 'UTF8_STRING' || mime === 'STRING' || mime === 'TEXT');

        if (hasText) {
            St.Clipboard.get_default().get_text(St.ClipboardType.CLIPBOARD, (_clipboard, text) => {
                if (text && text.trim() && text.length <= MAX_TEXT_CHARS)
                    this._add({text, app});
            });
        } else if (picture) {
            const [mime, extension] = picture;

            St.Clipboard.get_default().get_content(St.ClipboardType.CLIPBOARD, mime,
                (_clipboard, bytes) => this._savePicture(bytes, extension, app));
        }
    }

    _savePicture(bytes, extension, app) {
        const size = bytes?.get_size() ?? 0;

        if (size === 0 || size > MAX_IMAGE_BYTES)
            return;

        const path = GLib.build_filenamev([this._folder, `${this._serial + 1}-${Date.now()}.${extension}`]);

        try {
            const file = Gio.File.new_for_path(path);
            const stream = file.replace(null, false, Gio.FileCreateFlags.PRIVATE, null);

            stream.write_bytes(bytes, null);
            stream.close(null);
            this._add({image: path, app});
        } catch (error) {
            logError(error, 'Aujar: cannot keep a copied picture');
        }
    }

    _focusedApp() {
        const window = global.display.focus_window;
        const app = window ? Shell.WindowTracker.get_default().get_window_app(window) : null;

        return app?.get_id() ?? window?.get_wm_class() ?? null;
    }

    _add(entry) {
        this._serial += 1;
        this._entries.push({...entry, serial: this._serial});

        while (this._entries.length > KEEP) {
            const old = this._entries.shift();

            // A picture nobody collected.
            if (old.image)
                GLib.unlink(old.image);
        }

        const waiting = this._waiting;

        this._waiting = [];

        for (const waiter of waiting)
            this._answer(waiter, this._after(waiter.serial));
    }

    _after(serial) {
        return this._entries.filter(entry => entry.serial > serial)
            .map(({text, image, app}) => ({text, image, app}));
    }

    _answer(waiter, entries) {
        if (waiter.timer)
            GLib.source_remove(waiter.timer);

        waiter.invocation.return_value(new GLib.Variant('(s)',
            [JSON.stringify({serial: this._serial, entries})]));
    }

    // Called by GJS with the D-Bus invocation, so the answer can wait for the next copy.
    WaitAsync([serial], invocation) {
        this._callerIsAujar(invocation.get_sender(), allowed => {
            if (!allowed) {
                invocation.return_dbus_error('org.freedesktop.DBus.Error.AccessDenied',
                    'Only Aujar’s UI may read the clipboard history');
                return;
            }

            const restarted = serial > this._serial;
            const ready = serial === 0 ? [] : this._after(restarted ? 0 : serial);

            if (serial === 0 || restarted || ready.length > 0) {
                this._answer({invocation}, ready);
                return;
            }

            const waiter = {invocation, serial};

            waiter.timer = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, WAIT_SECONDS, () => {
                waiter.timer = 0;
                this._waiting = this._waiting.filter(other => other !== waiter);
                this._answer(waiter, []);
                return GLib.SOURCE_REMOVE;
            });
            this._waiting.push(waiter);
        });
    }

    // Whether the D-Bus `sender` is Aujar's UI: its program is `aujar-ui`.
    _callerIsAujar(sender, done) {
        Gio.DBus.session.call('org.freedesktop.DBus', '/org/freedesktop/DBus',
            'org.freedesktop.DBus', 'GetConnectionUnixProcessID',
            new GLib.Variant('(s)', [sender]), new GLib.VariantType('(u)'),
            Gio.DBusCallFlags.NONE, -1, null, (connection, result) => {
                try {
                    const [pid] = connection.call_finish(result).deepUnpack();
                    const exe = GLib.file_read_link(`/proc/${pid}/exe`).replace(/ \(deleted\)$/, '');

                    done(GLib.path_get_basename(exe) === 'aujar-ui');
                } catch (error) {
                    done(false);
                }
            });
    }
}

// The top-bar icon: opens the clipboard history in the launcher.
const ClipboardButton = GObject.registerClass(
class ClipboardButton extends PanelMenu.Button {
    _init(extension) {
        super._init(0.5, 'Aujar clipboard', true);

        this.add_child(new St.Icon({
            gicon: extensionIcon(extension, 'aujar-clipboard-symbolic'),
            style_class: 'system-status-icon',
        }));

        this.connect('button-press-event', () => {
            runAujar(['launcher', 'clipboard']);
            return true;
        });
        this.connect('touch-event', (_actor, event) => {
            if (event.type() === Clutter.EventType.TOUCH_BEGIN)
                runAujar(['launcher', 'clipboard']);
            return false;
        });
    }
});
