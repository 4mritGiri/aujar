# Lookups, window switching, drag-out

## Lookups (dictionary, weather, stocks, sports)

Each lookup runs only when you type its trigger, sends only what you typed to one service,
and can be switched off in Settings (`[plugins] dictionary / weather / stocks / sports`).

| Trigger | Service | Notes |
|---|---|---|
| `define word`, `meaning of word`, `what does word mean`, Ctrl+L | dictionaryapi.dev | English. Enter opens the entry on Wiktionary. |
| `weather paris`, `weather in new york`, `oslo forecast` | Open-Meteo (geocoding + forecast) | No key. `[weather] imperial = true` for °F and mph. |
| `stock aapl`, `$tsla`, `msft share price`, `quote brk-b` | Yahoo Finance chart endpoint | Unofficial and keyless: it may rate-limit or change. Delayed quotes, for information only. |
| `nepse nabil`, `nabil nepse`, `nepse nic asia` (part of a symbol or company name), `nepse`, `nepse gainers`, `nepse losers`, `nepse open`, `nepse sectors`, `nepse holidays`, `nepse depth nabil`, `nepse news nabil` | Fintech Nepal NEPSE API (`warehouse.fintechnepal.com.np`) | Needs an API key: paste it in Settings > Search plugins > NEPSE API key (saved with owner-only permissions in `~/.config/aujar/nepse.key`), or set `AUJAR_NEPSE_KEY`. Sent only to that host. The API documents its paths but not its answers, so parsing is tolerant; `[plugins] nepse = false` turns it off. `nepse` lists the NEPSE Index (with today's graph) and under it every other index and sector sub-index, each with its own card. An exact symbol (`nepse nabil`) also draws daily candles from the warehouse's public OHLC history (`/api/trading/ohlc/history/`, sent without the key): it opens on the last six months, and 1M / 3M / 6M / 1Y buttons pick a span (a year is fetched). Its card also lists the company's five latest news headlines with their date and kind, and a book close notice's dividend (from the same `/company/news/symbol/` as `nepse news nabil`, which lists up to 40). A click on a headline opens its detail screen inside the preview: the headline, the dividend figures (cash, bonus, right shares, book close date), the text when it says more than the headline, and the official document's pages drawn right there (fetched from nepalstock.com.np only when you open it, without the key, at most 20 MB, kept in `~/.cache/aujar/nepse-docs`; ten pages at a time, "Show more pages" for the rest). The ← Back button, Esc, or Backspace in an empty search returns to the card as it was. Drawing pages needs poppler's `pdftoppm` (package `poppler-utils`); without it, "Open the document elsewhere" opens it in the default program. Charts work like a trading chart: the pointer draws a crosshair with the price at its height on the scale and the time or date on the axis (and the point's price, or the candle's open, high, low and close); the wheel zooms around the pointer, dragging or scrolling sideways pans, and a double-click resets. The ⤢ button in the preview's corner gives the chart the whole card. |
| `nepali date`, `miti`, `aaja`, `bs`, `bs 2082-08-27`, `2082/8/27 to ad`, `ad 2026-12-13`, `2026-12-13 to bs`, Devanagari digits (`२०८२-०८-२७`) | Worked out on this computer with [npdatetime](https://crates.io/crates/npdatetime) | Today in Bikram Sambat (`२७ मंसिर २०८३, आइतबार`, with the English spelling, AD date and fiscal year), or a date converted either way; Enter copies the date (`2083-08-27`). Dates are year first; one without `bs` or `ad` is read as BS from year 2046 on, as AD before. Uses the computer's local day (npdatetime's own `today()` uses UTC, a day behind before 5:45 in Nepal). `plugins.nepali_date = false` turns it off. `aujar nepali-date` (alias `aujar bs`) prints today, `aujar nepali-date month [YEAR MONTH]` a month grid, `... convert bs 2082-08-27` a conversion, each with `--json`. With Aujar's GNOME Shell extension the date shows next to the clock, with the month calendar (Saturdays in red, AD days underneath, ‹ › for other months, "Copy today's date") under it. |
| `nba`, `nfl scores`, `premier league`, `nba lakers`, `ucl` | ESPN public scoreboard | Unofficial and keyless. Leagues: NBA, WNBA, NFL, MLB, NHL, Premier League, La Liga, Bundesliga, Serie A, Ligue 1, MLS, Champions League. |

How it stays fast: a keystroke never waits on the network. The provider answers at once from
its cache, or with a "Looking up..." placeholder while a worker thread runs `curl`; the UI asks
again every 450 ms (up to about 20 s) and the real answer replaces the placeholder. Failures
(offline, rate limited) are shown as a message, not hidden. Requests are HTTPS only, use `curl`
(no shell), and inputs are validated and percent-encoded.

## Window switching

`< firefox`, `win term`, `switch to mail`, or `<` alone for every window.

| Session | Backend | Setup |
|---|---|---|
| GNOME (Wayland or X11) | Aujar's GNOME Shell extension over D-Bus (`dev.aujar.Windows`) | `aujar gnome-extension install`, then log out and back in. `aujar gnome-extension status` checks it. |
| Sway | `swaymsg -t get_tree` | none |
| Hyprland | `hyprctl clients -j` | none |
| X11 window managers | `wmctrl` | install `wmctrl` |

GNOME gives applications no view of other windows, so the extension runs inside the shell. It
exposes `List()` and `Activate(id)`: it can read window titles/app names and focus a window; it
cannot close, move or type into windows. It also offers `SetHidden(bool)` (`dev.aujar.Pointer`)
so Mouse Borders can hide the mouse pointer while you control another computer; the pointer
comes back by itself unless that request is renewed within a minute. Any process in your session can call it, so
window titles are visible to your own session's programs (the same trust boundary as the
session bus). Remove it with `aujar gnome-extension remove`.

Not verified on real desktops: the parsers are unit-tested against sample output of each tool,
but only a real session can confirm each backend end to end.

## Drag a file out

File and folder results can be dragged into a file manager, chat or mail window (GPUI hands the
drag to the compositor when the pointer leaves the launcher). This is implemented for Wayland;
on X11 GPUI has no outbound drag, so dragging does nothing outside the window. While a drag is
in flight the window ignores focus loss, and closes itself 30 s after the drag leaves.

## Actions menu

Right-click a result, or press Ctrl+K / Shift+F10: Open (Enter), Show in Folder (Ctrl+Enter),
Copy (Ctrl+C), Look Up (Ctrl+L), Search the Web (Ctrl+B; not on files and folders). Pictures (files and copied ones) also
offer Edit in Snip.

Files and folders add what a file manager offers:

- **Open With ›** (Linux) lists the applications that open the file, the desktop's default first
  (from `mimeapps.list`), then your added associations and every application whose `.desktop`
  file declares the type or a broader one (`text/x-rust` → plain text). → opens the list, ← goes
  back. Terminal programs are left out.
- **Open in File Manager** (Shift+Enter) for a folder, since Enter and a double-click go into it
  right in the launcher.
- **Open in Terminal** (Ctrl+.) opens the folder (a file's folder; the folder you are browsing
  when nothing is selected) in a terminal. Linux uses `$TERMINAL`, then the desktop's own
  (Konsole on KDE, Xfce Terminal on Xfce), then the first one installed of Ptyxis, GNOME
  Console, GNOME Terminal, Konsole, Xfce Terminal, MATE Terminal, Terminator, WezTerm, kitty,
  Alacritty, foot, `xdg-terminal-exec`, `x-terminal-emulator` and xterm. Windows uses Windows
  Terminal, else PowerShell; macOS uses Terminal. On an `ssh://` or `sftp://` server it starts
  `ssh [-p port] user@host` instead.
- **Cut** (Ctrl+X), **Copy** (Ctrl+C), **Paste** (Ctrl+V while browsing a folder with nothing
  typed) and **Paste Into Folder**. The files also go on the system clipboard, so the file
  manager can paste them, and files copied in the file manager paste here. A cut moves the
  files on the first paste. **Copy Path** is Ctrl+Shift+C.
- **Rename…** (F2): the search field holds the name, with the part before the extension
  selected. Enter renames, Esc cancels. **New Folder** (Ctrl+Shift+N, while browsing) makes
  "New Folder" and starts renaming it. **Duplicate** (Ctrl+D) makes "name (copy)".
- **Compress to ZIP** (with `zip`, `bsdtar`, `7z` or `python3` on Linux, `ditto` on macOS,
  Windows' own `tar`) and **Extract Here** for archives (`unzip`, `bsdtar`, `7z` or `tar`)
  into a new folder named after the archive.
- **Properties** (Alt+Enter): the file manager's own window (Files, Dolphin, Nemo and Caja over
  `org.freedesktop.FileManager1`; Finder's Info window; Explorer's Properties).
- Nothing is overwritten: a pasted, duplicated or extracted name that is taken becomes
  "name (copy)", "name (copy 2)", ….
- **Move to Trash** (Delete, in red) asks on the red bar first, then uses `gio trash`
  (or `trash-put`), so it can be restored. Your home folder and `/` are refused. On macOS it asks
  Finder, on Windows it uses the Recycle Bin.
- **Delete Permanently** (Shift+Delete, in red, last) asks on the red bar too, then deletes
  without the Trash.

With the mouse, one click selects a row or tile and shows its preview; a double-click opens it,
like Finder and Spotlight.
