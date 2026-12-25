// Sticky notes on the desktop. On Wayland a program can neither put its window somewhere nor keep
// it above others, and is not told where it is. The shell does that for Aujar's notes:
//
//   object path  /dev/aujar/Stickies   (interface dev.aujar.Stickies, bus name dev.aujar.Windows)
//   Place(s title, b move, i x, i y, b above) -> u   find the window with that title; its id, or 0
//   SetAbove(u id, b above)                   -> b
//   Where(u id)                               -> (b found, i x, i y)
//
// A program reaches its own windows only: those of the process that asks.

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

const IFACE = `
<node>
  <interface name="dev.aujar.Stickies">
    <method name="Place">
      <arg type="s" direction="in" name="title"/>
      <arg type="b" direction="in" name="move"/>
      <arg type="i" direction="in" name="x"/>
      <arg type="i" direction="in" name="y"/>
      <arg type="b" direction="in" name="above"/>
      <arg type="u" direction="out" name="id"/>
    </method>
    <method name="SetAbove">
      <arg type="u" direction="in" name="id"/>
      <arg type="b" direction="in" name="above"/>
      <arg type="b" direction="out" name="ok"/>
    </method>
    <method name="Where">
      <arg type="u" direction="in" name="id"/>
      <arg type="b" direction="out" name="found"/>
      <arg type="i" direction="out" name="x"/>
      <arg type="i" direction="out" name="y"/>
    </method>
  </interface>
</node>`;

export class StickyService {
    enable() {
        this._service = Gio.DBusExportedObject.wrapJSObject(IFACE, this);
        this._service.export(Gio.DBus.session, '/dev/aujar/Stickies');
    }

    disable() {
        this._service?.unexport();
        this._service = null;
    }

    PlaceAsync([title, move, x, y, above], invocation) {
        this._answer(invocation, '(u)', [0], own => {
            const window = own.find(candidate => candidate.get_title() === title);

            if (!window)
                return [0];

            if (move)
                window.move_frame(true, x, y);

            this._setAbove(window, above);
            return [window.get_id()];
        });
    }

    SetAboveAsync([id, above], invocation) {
        this._answer(invocation, '(b)', [false], own => {
            const window = own.find(candidate => candidate.get_id() === id);

            if (window)
                this._setAbove(window, above);

            return [Boolean(window)];
        });
    }

    WhereAsync([id], invocation) {
        this._answer(invocation, '(bii)', [false, 0, 0], own => {
            const frame = own.find(candidate => candidate.get_id() === id)?.get_frame_rect();

            return frame ? [true, frame.x, frame.y] : [false, 0, 0];
        });
    }

    _setAbove(window, above) {
        if (above)
            window.make_above();
        else
            window.unmake_above();
    }

    // Call `act` with the windows of the program that asks, and send what it returns.
    _answer(invocation, type, nothing, act) {
        Gio.DBus.session.call('org.freedesktop.DBus', '/org/freedesktop/DBus',
            'org.freedesktop.DBus', 'GetConnectionUnixProcessID',
            new GLib.Variant('(s)', [invocation.get_sender()]), new GLib.VariantType('(u)'),
            Gio.DBusCallFlags.NONE, -1, null, (connection, result) => {
                let answer = nothing;

                try {
                    const [pid] = connection.call_finish(result).deepUnpack();
                    const own = global.get_window_actors()
                        .map(actor => actor.meta_window)
                        .filter(window => window?.get_pid() === pid);

                    answer = act(own);
                } catch (error) {
                    logError(error, 'Aujar: a sticky note could not be placed');
                }

                invocation.return_value(new GLib.Variant(type, answer));
            });
    }
}
