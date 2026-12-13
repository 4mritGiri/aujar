// Aujar's GNOME Shell extension: what only the shell can do for Aujar.
//
//   - windows.js    the launcher's window switcher and Mouse Borders' pointer hiding
//                   (dev.aujar.Windows, dev.aujar.Pointer);
//   - clipboard.js  copies for Aujar's clipboard history, and its top-bar icon
//                   (dev.aujar.Clipboard; answers only Aujar's UI);
//   - awake.js      Awake in Quick Settings (keep the computer from sleeping);
//   - nepaliDate.js the Nepali (Bikram Sambat) date next to the clock, with a month calendar.
//
// Each part is started on its own, so one failing (an older GNOME, say) leaves the others.

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

import {AwakeIndicator} from './awake.js';
import {ClipboardService} from './clipboard.js';
import {addNepaliDate} from './nepaliDate.js';
import {WindowService} from './windows.js';

export default class AujarExtension extends Extension {
    enable() {
        this._parts = [];

        this._start('windows', () => {
            const service = new WindowService();

            service.enable();
            return () => service.disable();
        });
        this._start('clipboard', () => {
            const service = new ClipboardService(this);

            service.enable();
            return () => service.disable();
        });
        this._start('awake', () => {
            const indicator = new AwakeIndicator(this);

            return () => indicator.destroy();
        });
        this._start('nepali date', () => {
            const button = addNepaliDate();

            return () => button.destroy();
        });
    }

    disable() {
        for (const stop of (this._parts ?? []).reverse()) {
            try {
                stop();
            } catch (error) {
                logError(error, 'Aujar: stopping a part failed');
            }
        }

        this._parts = [];
    }

    _start(name, start) {
        try {
            this._parts.push(start());
        } catch (error) {
            logError(error, `Aujar: the ${name} part could not start`);
        }
    }
}
