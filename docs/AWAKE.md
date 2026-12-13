# Awake

Keep the computer from sleeping: until you turn it off, or for a set time. The PowerToys tool
of the same name, for Linux.

## Using it

```
aujar awake on          # keep awake until you turn it off
aujar awake for 2h      # keep awake for two hours (30m, 1h30m, 1d; a bare number is minutes)
aujar awake status      # is it on, and for how long
aujar awake off         # let the computer sleep again
```

Or open Settings, Awake. A timed mode is 1 minute to 7 days; for longer, use `on`.

The setting **Keep the screen on too** (`[awake] keep_screen_on = true` in `settings.toml`) also
stops the screen from turning off and the session from locking. Without it only sleep is
prevented. It takes effect at once, even while Awake is running.

## How it works

The Aujar daemon asks the desktop not to sleep through the standard inhibit portal
(`org.freedesktop.portal.Inhibit`). The lock lives as long as the daemon's connection to the
desktop, so if the daemon stops or crashes the computer may sleep again: a crash can never leave
it unable to sleep.

- The mode is **remembered across restarts** in `state.toml` in the state directory
  (`~/.local/state/aujar/`, readable only by you). After a restart (or a reboot, once the daemon
  starts) Awake carries on; a timed mode that ran out meanwhile is simply off. A damaged
  `state.toml` is moved aside as `state.toml.bad` and Awake starts off.
- A timed mode **ends by itself**; nothing needs to stay running for that.
- If the desktop refuses (no portal), `aujar awake status` and the Settings page say so, and
  Aujar tries again every 30 seconds.
- An administrator policy can deny it: see the `inhibit_sleep` capability in
  [POLICY](POLICY.md). Looking at the status is always allowed.

Only Linux is supported for now; other platforms report that clearly.

## In GNOME's Quick Settings

With Aujar's GNOME Shell extension (`aujar gnome-extension install`, then log out and back in)
Awake is a tile in Quick Settings, beside Wi-Fi and Bluetooth: click it to keep the computer
awake until you turn it off, or open its menu for 30 minutes, 1, 2 or 4 hours. While it is on, an
eye shows in the top bar, with a timer's time left counting down next to it (`4:05`), and the
tile says how long is left. The tile runs `aujar awake ...
--json`, so it, the launcher (`awake 2h`) and the command line always agree. It replaces the
Caffeine extension: switch that off with `gnome-extensions disable caffeine@patapon.info`.


## While an app is open

Like Caffeine's app triggers: in Settings → Awake, "While these apps are open", add programs by
name (`vlc`, `zoom`, `obs`) or app id (`org.videolan.VLC`, `us.zoom.Zoom` for Flatpaks). Saved as
`[awake] apps = ["vlc"]`. Every five seconds the daemon looks at your own running programs (their
name, executable and command line; nothing else is read); while one of the apps runs it keeps
the computer awake, and lets it sleep again when the app closes. The status says
"While vlc is open". Your own modes are separate: a timer or "until I turn it off" carries on after
the app closes, and "Let it sleep" while the app is open is respected until it closes. Linux only
for now.
