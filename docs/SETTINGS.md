# Settings and launcher features

Settings open **inside the launcher**, in place of the results. Any of these shows them:

- **Ctrl+,** in the launcher (press it again to go back to search),
- the gear button at the right end of the search bar,
- the "..." menu → Settings, or typing `aujar settings` and pressing Enter,
- `aujar launcher settings` from a terminal (opens the launcher if it is closed).

Changes save immediately to `~/.config/aujar/settings.toml`, and the launcher restyles itself
as you change them: theme, accent, opacity, corner radius, width and blur apply at once (the
sliders preview while you drag and save when you let go). The daemon reloads its plugins when
the file changes (no restart).

## Settings in the launcher

| Part | What it does |
| --- | --- |
| Search field | Filters the pages; the best match opens as you type (`blur` opens Appearance, `pg_dump` opens Backup) |
| Chips under the field | All, Workspace, Utilities, Network, Data |
| Sidebar | Pages under Workspace, Utilities & Network, and Data & Resilience, each with its current value (`720px`, `14/17`, `HEX`, `Subnet`, `3 jobs`) |
| Footer | The settings keys, and `Ready`, `Saved` or why saving failed |

Keys: Up/Down move between pages, Alt+Left/Right between groups. Esc undoes one thing at a
time: a detail view (one backup job's settings), then the filter, then the group, then it goes
back to search. Backspace in an empty field closes a detail view, then goes back to search.

Settings need room for the sidebar, so they are drawn at least 720 × 440 px even if the
launcher is set smaller.

## Resizing the launcher

Drag the launcher's right edge to change its width, the results card's bottom edge to change
its height, or the card's bottom-right corner (a grip appears when you point at it) for both. A
small `820 × 580` label shows the size while you drag. The size is saved when you let go
(`appearance.width`, 480–1000, and `appearance.height`, 300–900) and the launcher opens at that
size from then on. Double-click an edge or the corner to go back to the default 720 × 500. The
Launcher Width and Results Height sliders on the Appearance page set the same values.

The launcher grows to the right and downwards, from its top-left corner.

## Weather: places and effects

Typing `weather ` (or `forecast `) turns the word into a token: it leaves the field, the
magnifier becomes the weather icon (the sky of the place shown) and the field asks for a city.
Backspace in the empty field puts the word back as text. See "Tokens" below for every word.

Type `weather` alone and the launcher suggests places: the ones you looked up lately, then
the list in `[weather] places` (Kathmandu, Pokhara, Biratnagar, London, New York and Tokyo
unless you change it). While you type a name (`weather par`), the best match shows its weather
and other places with that name are listed below it (Paraná, Parma, Paris in Texas...). Enter on
a suggestion fills it in, with the region and country, so the right Paris is used.
Moving onto a suggestion previews that place's weather in the preview pane (looked up in the
background where the selection stops), with its region and country under the name.

With **Weather effects** on (Appearance, needs Animations), a rainy, snowy or stormy result
makes the weather fall across the whole launcher, as hard as it really falls there (light,
moderate, heavy or violent, from the forecast's weather code):

The weather is simulated with real physics, frame by frame:

- rain falls under gravity against air drag (near drops fast, far ones slower) and is carried
  by a gusting wind, so it slants more when it pours; drops hit the rows or the water and
  splash: a ripple, and droplets thrown up that fall back;
- water gathers along the bottom **for as long as the launcher stays open** (faster when it is
  heavy), until the card is nine-tenths full. It flows like real shallow water: drops dent it,
  and waves spread and die down;
- rain beads on the glass; a bead stays stuck until it is heavy enough, then runs down,
  sweeping up the beads in its way and leaving a wet trail, and joins the water;
- snow rides swirling air, settles on the rows and melts, and piles up along the bottom. The
  pile keeps its slope (snow has friction) and slumps where it gets too steep;
- storms add lightning: a bright flash and a branching bolt.

**Moving the window moves the weather.** Fling the launcher and the water sloshes to one side,
climbs the wall and sprays, then runs back level; snow is shoved into a bank and stays there;
beads run sideways; what is falling swings with the jolt. This needs to know where the window
is on screen, which X11 tells apps and GNOME on Wayland does not.

**Or shake it by hand, anywhere (Wayland too).** Hold the left mouse button over the results
and move the pointer back and forth: the weather feels it as if the window were shaken. Clicks
and drags still do what they always did.

Water and snow start fresh each time the launcher opens or a different weather is shown. Rain
over the list is fainter so it stays readable.

## Tokens: every utility from the launcher

A word at the start of the field followed by a space (or the symbols `<` and `>`) becomes a
token with its own icon and hint. Aujar's own utilities run from here too.

| Type | Icon | What you get |
| --- | --- | --- |
| `weather `, `forecast ` | the sky | Weather for a place, city suggestions |
| `stock `, `quote ` | chart | A stock quote |
| `nepse ` | chart | A NEPSE company; empty: the index |
| `define ` | book | A dictionary entry |
| `snip `, `screenshot ` | crop | Aujar Snip (now, in 5 s, or `snip 10`) |
| `ocr ` | text | Text Extractor (area, or as one line) |
| `pick ` | eyedropper | Pick a color, or open the color editor |
| `awake `, `caffeine ` | timer | Keep awake: until off, 30 min, 1 h, 2 h, `awake 45m`, `awake off` |
| `backup ` | database | Run every backup, or `backup <job>` |
| `mwb ` | mouse | Mouse Borders settings |
| `rdp `, `nexdesk ` | monitor | Saved remote desktop connections |
| `clip `, `cb ` | clipboard | Search the clipboard history |
| `note ` | note | Add a note, or open one ([NOTES_AND_VAULT](NOTES_AND_VAULT.md)) |
| `notes ` | note | Search your notes |
| `pw `, `vault ` | lock | See and copy a login from the vault |
| `<` | window | Switch windows |
| `>` | terminal | Run a shell command |
| your web shortcut (`g `, `yt `...) | globe | Search that site |

Each needs its plugin (Aujar's own utilities are always there). Settings actions (`backup` →
Backup settings) open in the launcher.

## Quick settings on a result

Some results carry their own settings in the preview pane, so you can change them where you
see the effect. A weather result has **Units: °C | °F**: click one and it is saved
(`weather.imperial`), and the forecast is fetched again in the new units a moment later.
**All settings ›** opens the settings page with the rest. The list of quick settings per kind
of result lives in `aujar-settings-model` (`QuickSetting`), so other results can gain some.

## Resizing and moving the preview pane

Drag the line between the results and the preview pane to make the pane wider or narrower
(220–560 px; the list always keeps at least 280 px). Double-click the line to go back to 304 px.
Point at the pane and click the ⇄ button in its bottom corner to move it to the other side of the
list. Both are saved at once (`appearance.preview_width`, `appearance.preview_side`), and the
Appearance page has a Preview Width slider and a Preview side choice for the same values.

The ⤢ button above it makes the pane fill the whole card, for example to give a stock chart
room: the results list is hidden (the arrow keys still move through it), and the same button
brings it back. This lasts while Aujar runs and is not saved.

A stock or NEPSE chart can be made taller: drag the short bar under it down (or up), 100–460
px; double-click the bar for the default 132 px. It is saved at once (`appearance.chart_height`).

The rules behind the panel (pages, groups, filtering, badges, Esc and Backspace) live in the
`aujar-settings-model` crate and are unit-tested without a window.

## What you can type in the launcher

| You type | You get |
| --- | --- |
| `fire` | Applications (with icons), then files and folders |
| `2*(3+4)`, `2^10` | Calculator answer card. Enter copies it |
| `10 km to mi`, `100 f to c`, `2 gb to mb` | Unit conversion (length, mass, volume, time, data, speed, area, temperature) |
| `kind:pdf`, `kind:pdf invoice`, `kind:image`, `kind:folder`, `ext:rs` | Filter files by type (newest first when you type no name). Also `document`, `audio`, `video`, `archive`, `code`, and `file` (everything). A search with a `kind:` filter lists up to 40 results; each file row shows its kind, size, age and folder |
| `kind:recent` | Your file history, from the desktop's recently-used list (the empty launcher shows it as "Recent Files") |
| `report` | Files and folders by name (Ctrl+Enter shows the file in its folder, Ctrl+C copies the file, Ctrl+Shift+C its path, Ctrl+. opens a terminal there, F2 renames) |
| A folder: Enter or double-click | Browse it inside the launcher, like a file manager: folders first, then A to Z (hidden files left out), with the folder as a token in the search bar; type to narrow it, use the file-type chips, and go deeper. Backspace on the empty field, Alt+Up or a click on the token goes up a level (not above the indexed roots, `files.roots`). Shift+Enter opens it in the file manager. The query sent is `in:<folder>` (the path percent-encoded) |
| Any setting's name or keyword: `android`, `adb`, `appearance`, `patro`, `backup` | Opens that settings page in the launcher, so every Aujar utility is reachable from the search field |
| `lock`, `sleep`, `restart`, `shut down`, `log out` | System commands (restart, shut down and log out ask for a second Enter) |
| `> ls -la` | Run a shell command (off by default, enable in Settings -> Search plugins) |
| `github.com/rust-lang` | Open a URL |
| `g rust lifetimes`, `yt lofi`, `gh aujar`, `w linux`, `maps pokhara` | Web shortcuts |
| `? anything` | Search with your default engine |
| `100 usd to eur`, `$50 in npr` | Currency conversion (opt-in: downloads rates with `curl`; rates by [Exchange Rate API](https://www.exchangerate-api.com)) |
| `wifi off`, `bluetooth on`, `mute`, `dark mode` | More system commands (shown only when `nmcli`, `bluetoothctl`, `wpctl`/`pactl`, `gsettings` exist) |
| `kind:app`, `kind:action`, `kind:recent` | List every application (A to Z, shown as an icon grid with group chips), every action, or your recent files. The round buttons next to the search field turn these on as a scope: the field shows the button's title, and text you type searches inside it (`kind:app fire`, `kind:action lock`); Backspace on an empty field removes the scope |
| `wifi`, `bluetooth`, `display`, `sound`, `mouse`, `printer`, `wallpaper`... (also with "settings" after) | Open that page of GNOME Settings, e.g. `wifi` opens the Wi-Fi page. Needs `gnome-control-center`; `system.rs` keeps the quick toggles (Wi-Fi on/off, mute, dark mode) beside them |
| `rdp`, `rdp office`, `nexdesk office` | Your saved NexDesk connections; Enter opens NexDesk's password prompt for it (see [NEXDESK](NEXDESK.md)) |
| `clip`, `cb foo` | Clipboard history (opt-in, kept in memory only) |
| `miti`, `bs 2083-08-27`, `ad 2026-12-13` | Nepali date, with its month's calendar in the preview (see Patro below) |
| `event 2083-08-27 Wedding \| at 4 pm`, `note today Pay rent`, `note 2083-08-27 ...` | Add an event or note to the patro (Enter saves it). With a date first, `note` is the patro's |
| `note buy milk #home` | Add a quick note (Enter saves it); `#home` labels it. See [NOTES_AND_VAULT](NOTES_AND_VAULT.md) |
| `notes`, `notes rent` | Your notes, or those with these words; Enter opens one. With the `notes` plugin off: your coming patro events and notes |
| `pw mail`, `vault mail` | Logins in the vault, with their details; Enter copies the password, and it leaves the clipboard after 30 seconds. Asks for the master password first |
| *(empty box)* | Recent and frequently used items |
| anything | A "Search the web" row at the bottom |

The right-hand preview pane shows details of the selected result: size and modified time
for files, the first lines of text files, image thumbnails, and clipboard text.

Clipboard history (`[clipboard]`, switched on with `plugins.clipboard`): `clip` in the launcher,
Super+Shift+V (`aujar clipboard shortcut-install`), or the clipboard icon in GNOME's top bar.

- **Recording.** On X11 (`xclip`) and wlroots/KDE Wayland (`wl-clipboard`) a background watcher
  records every copy. GNOME's Wayland session lets no program watch the clipboard, so there Aujar's
  GNOME Shell extension does it from inside the shell (`aujar gnome-extension install`, then log
  out and back in) and hands each copy to Aujar's UI over D-Bus (`dev.aujar.Clipboard`), answering
  no other program. Without the extension the history only gains what is on the clipboard when the
  launcher opens.
- **Never recorded:** copies a password manager marks as secret (KeePassXC, and others that set
  `x-kde-passwordManagerHint`), copies made in `excluded_apps` (password managers by default; add
  desktop ids such as `org.gnome.Terminal`), and anything copied while **Pause** in the clipboard
  view is on.
- **Kept:** `max_entries` (200) entries, `max_images` (30) of them pictures, for `keep_days` (30;
  0 means until the list is full). **Pinned** entries (Pin in the entry's menu, Ctrl+K) stay on top
  and are never trimmed, expired or cleared by "Clear history".
- **In the clipboard view:** hovering a row (or selecting it) shows Pin, Copy and Remove. The
  preview's text and the entry's name (its title) can be edited in place and are saved as you
  type; Esc leaves the field. Ctrl+click or Shift+click rows (or the Select button, or
  Shift+Up/Down) to mark several, then Delete removes them after asking. A copied picture can be
  opened in the Snip editor (Edit in Snip).
- **Where:** with `remember = true` (the default) in `~/.local/state/aujar/clipboard/`
  (`history.json` and `images/`, readable by you alone), so the history survives logging out.
  `remember = false` keeps it in memory only and deletes the saved one when the UI restarts.

Patro, the Nepali calendar (`[patro]`, Settings → Patro). The launcher's date answers and the
GNOME top bar's date show the BS month like a printed patro.

- **Festivals, holidays and tithis** come from Hamro Patro (`festivals`): only the BS year and
  month are sent, and each month is kept for a week in `~/.cache/aujar/patro/`. `show_tithi` and
  `show_events` hide the tithi and the festival name in each day's cell.
- **Go to a date:** click the month's name, choose BS or AD, step the year, month and day, then
  छान्नुहोस्.
- **Your events and notes:** click a day, then + Event / + Note (the launcher fills
  `event 2083-08-27 ` in the search field; type what it is and press Enter), or type it in the
  top bar's box. `|` separates a longer note. ↻ repeats it every year on the same BS day
  (birthdays and anniversaries kept by the Nepali calendar), ✕ removes it. They are kept in
  `~/.local/share/aujar/patro/notes.json` (readable by you alone) and also through
  `aujar nepali-date note add|list|edit|remove`.
- **Top bar** (`top_bar`): `day_month` (२७ मंसिर), `day_month_tithi` (२७ मंसिर · चतुर्थी) or
  `full` (२७ मंसिर २०८३, आइतबार).

File results show a small picture instead of the generic icon: pictures a reduced copy, PDFs their
first page, videos a frame (cached in `~/.cache/aujar/thumbs`). The preview reads the file in place
and scrolls (wheel or PgUp/PgDn; the ⤢ button gives it the whole window): a picture at the pane's
width with its dimensions, a PDF's pages (three at first, "Show more pages" ten at a time; needs
`pdftoppm` from poppler-utils; the last 60 documents are kept in `~/.cache/aujar/file-pages`), or
the first 400 lines of a text file. **Copy text** on a PDF or a picture puts its text on the
clipboard: a PDF's own text (`pdftotext`), or for a scan or a picture the Text Extractor's OCR with
its language setting (a scan's first ten pages).

Copied pictures and files copied in the file manager appear in the clipboard history as thumbnails (captured when the launcher opens; pictures are kept for this session only, in `~/.cache/aujar/clips`). The Files button shows your recent files as a grid ("Suggestions": the ones you open most from Aujar; "Recents"); typing or a file type chip gives the detailed list, and the chip you chose appears as a token in the bar (Backspace removes it). Videos, PDFs and documents get a picture in the preview and in the Files grid when the tools for it are
installed: `ffmpegthumbnailer` or `ffmpeg` for videos, `pdftoppm` for PDFs, and the desktop's own
`*.thumbnailer` programs for documents. Alt+Left / Alt+Right switch the chips under the search bar; hovering an icon-only button shows what
it does.

The "..." button in the search bar offers the grid/list switch for Applications, **Tips & shortcuts**
(also F1 or Ctrl+/) and Settings. In the Files view, the chips under the bar (Documents, PDFs, Images,
Videos, Audio, Archives, Code, Folders) are the same as typing `kind:pdf` and so on.

One click on a row or tile selects it and shows its preview; a double-click opens it (Finder and
Spotlight do the same). On a file or folder, Delete moves it to the Trash after asking (only when
the caret is at the end of the query, so editing the text is unaffected).

Editing the query: Shift+Left/Right/Home/End select; Ctrl+Left/Right jump words and
Ctrl+Shift+Left/Right select words; Ctrl+A selects all; Ctrl+C/X/V copy, cut, paste (Ctrl+C with
nothing selected copies the selected result; on a file, the file itself); Ctrl+Z / Ctrl+Shift+Z or Ctrl+Y undo and redo.
With the mouse: click to place the caret, drag to select, double-click a word, triple-click
everything. Ctrl+B searches the web for the query, Ctrl+, shows settings, Esc clears then closes.

The preview's text (a clipboard entry, a text file, a PDF or picture under "Text") is selectable
the same way: drag, double-click a word, triple-click a line, Shift+arrows, Ctrl+A, Ctrl+C. Ctrl+F
finds in it: every match is highlighted, Enter or Down goes to the next, Up to the previous, Esc
closes the bar. A PDF shown as pages switches to its text for the search.

Keys: Left/Right/Home/End/Delete edit the query (Ctrl+E end);
Up/Down/Tab/Shift+Tab or Ctrl+N/P/J/K move; Enter runs; Alt+1..9 runs that row;
Ctrl+U clears; Ctrl+W deletes a word; Ctrl+V pastes; Esc clears, then closes.

## Config file reference

```toml
[appearance]
launcher_shortcut = "CTRL+ALT+space" # ALT+space on macOS; Settings › General › Global shortcuts
theme = "dark"        # "dark" | "light"
accent = "blue"       # blue | purple | pink | orange | green | teal
width = 860           # 480..1000; drag the launcher's right edge
height = 500          # 300..900, the results card; drag its bottom edge
preview_width = 304   # 220..560; drag the line beside the preview pane
chart_height = 132    # 100..460; drag the bar under a stock chart
preview_side = "right" # "left" | "right"; the ⇄ button on the pane
max_results = 6       # 3..12
show_icons = true
icons = "system"       # "system": the desktop's icon theme, Aujar's where it has none | "aujar"
show_footer = true
animations = true      # fade the launcher in and out
weather_effects = true # rain, snow and lightning across the launcher for weather results
show_preview = true
show_recents = true
close_on_blur = true

[weather]
imperial = false       # °F and mph instead of °C and km/h (also the °C/°F switch on the card)
places = ["Kathmandu", "Pokhara", "Biratnagar", "London", "New York", "Tokyo"]  # suggested for `weather`

[patro]
festivals = true       # festivals, holidays and tithis from Hamro Patro (BS year and month sent)
show_tithi = true
show_events = true     # the first festival in each day's cell
show_notes = true      # your events and notes on the calendar
top_bar = "day_month"  # "day_month" | "day_month_tithi" | "full"

[plugins]
applications = true
calculator = true
units = true
currency = false      # downloads exchange rates
clipboard = false     # records what you copy (memory only)
files = true
system = true
shell = false         # runs arbitrary commands
nexdesk = true        # `rdp name` lists saved NexDesk connections
settings_panels = true # `wifi`, `bluetooth`... open that page of GNOME Settings
emoji = true          # `:fire`, `emoji heart`: emoji and symbols to copy (built in)
snippets = true       # `;keyword` copies a snippet below
notes = true          # `note buy milk`, `notes milk`: quick notes
vault = true          # `pw mail`: passwords from the encrypted vault

[vault]
lock_minutes = 5      # 1..240; lock the vault after this long without use
clear_seconds = 30    # 10..300; take a copied password off the clipboard after this
ask_in_launcher = true # the launcher asks for the master password before it shows or copies a
                      # secret, once per opening; false: only when the vault is locked
check_leaks = false   # ask haveibeenpwned.com whether your passwords are in known leaks; it gets
                      # the first 5 of the 40 digits of each one's hash

[snip]
ruler_shortcut = "CTRL+SHIFT+SUPER+M" # Screen Ruler; CTRL+SHIFT+M on macOS

[files]
roots = ["~"]         # directories to index
max_depth = 4

[web]
engine = "duckduckgo" # duckduckgo | google | brave | bing | startpage

[[web.shortcuts]]
keyword = "g"
name = "Google"
url = "https://www.google.com/search?q="

# `;sig` in the launcher copies this text. {date}, {time}, {datetime}, {year}, {bs} (today's
# Nepali date) and {clipboard} are filled in when it is copied.
[[snippets]]
keyword = "sig"
text = """Regards,
Sita"""
```
