# Aujar Snip

Aujar's own snipping tool. You drag an area (or pick a window, the screen, or a pixel) and copy
it, copy the text in it, redact, pin or save it. On Windows and macOS the toolbar appears at once
over the live screen and the screen is captured once you have chosen; on Linux the screen freezes
first (see below).

**On GNOME, Snip uses GNOME's own screenshot tool by default** (`[snip] overlay = "auto"`): its
tools appear at once. The picture you take is copied, and opens in a small window with Aujar's
actions: Copy (Ctrl+C, Enter), Extract Text (T, the text in a side panel), Auto-Redact (R, again
to undo; Copy then copies the redacted picture), Backdrop (B), Pin (P) and Save (Ctrl+S); Esc
closes it. Mark-up tools down its left side change the picture (see [Marking up](#marking-up)). `aujar text` (Super+Shift+T)
copies the text of what you take instead, with no window. Set
`overlay = "aujar"` (Settings > Text Extractor > Aujar Snip > Selection) for Aujar's overlay with
Auto-Redact, Pin, QR codes, Color and Window mode; `overlay = "desktop"` uses the desktop's
selection on any Linux desktop (`slurp` on Sway/Hyprland, `maim`/`scrot` on X11).

```bash
aujar snip allow                # GNOME, once: let Aujar take screenshots without asking
aujar snip                      # open the overlay and select (needs the Aujar UI running)
aujar snip shortcut-install     # GNOME: Super+Shift+S runs `aujar snip` (or --keys CTRL+SHIFT+S)
```

## In the overlay

Every monitor dims lightly at once. On Windows and macOS this happens over the live screen as soon
as you press the shortcut: when you have chosen (let go of a drag, click a window, Screen or a
pixel, or press Enter), the overlay turns invisible for a moment while the screen is captured,
then freezes on that picture with your selection kept, and the actions below work on it.

On Linux the screen is captured first and the overlay opens frozen on it: GNOME (and Sway) paint
a black layer behind every full-screen window that is not opaque, so an overlay cannot show the
live screen through it there. The delayed capture (3/5/10 s) always captures first, so an open
menu stays in the picture. The command pill sits at the top of the monitor the pointer is on and follows it from
monitor to monitor; select on any of them (a new selection on one clears the others). Keys work
wherever the keyboard focus is: they act on the monitor with the selection, else the one under
the pointer. The command pill picks how you select:

| Tool | Does |
|---|---|
| **Selection** (1) | drag an area; a magnifier shows the pixel's position and color |
| **Screen** (2, Ctrl+A) | the whole monitor |
| **Window** (3) | hover a window (it lights up with its name), click to take exactly it. On GNOME this needs the Aujar Shell extension (`aujar gnome-extension install`, then log out and back in); Sway, Hyprland, Windows and macOS need nothing |
| **Color** (4) | click a pixel: its color is copied in your default format (Color Picker settings, HEX/RGB/HSL/CMYK/...) and added to the color history |
| **OCR Extract** (O) | capturing copies the text instead of the picture |
| ⏱ **3s / 5s / 10s** | close, wait, and capture again: time to open a menu or hover a tooltip (also `aujar snip --delay 5`) |
| round button, Enter, double-click | capture: copy the picture (or its text) |

Under a selection, a bar offers:

| Button | Key | Does |
|---|---|---|
| Copy | Ctrl+C | the picture to the clipboard |
| Extract Text | T | the text in it (see [TEXT_EXTRACTOR](TEXT_EXTRACTOR.md)) |
| Auto-Redact | R | covers emails, phone numbers, SSNs, internal IP addresses (10.x, 172.16-31.x, 192.168.x, loopback), AWS/Stripe/GitHub/Slack/GitLab/Google keys, JWTs, long random tokens, card numbers, and whatever follows `PASSWORD:` / `SECRET=` / `token:` / `phone:` / `ssn:` on the same line; solid boxes or pixelation (`[snip] redact_style`), shown in place, so check it before copying. Again (Undo Redact) removes it |
| Pin | P | float the picture above other windows: drag to move, scroll to zoom, Ctrl+0 for 100 %, Ctrl+C to copy, double-click or Esc to close. GNOME on Wayland cannot keep a window on top, so there it is an ordinary window |
| Save | Ctrl+S | a PNG in `~/Pictures/Screenshots/Snip <date time>.png` |

When the selection contains **QR codes**, a chip per code appears with what it holds: a link
(Copy, Open), Wi-Fi credentials (Copy password), or text (Copy). Decoded on this computer.

Drag a handle or inside the selection to resize or move it; arrows nudge (Shift: 10 px),
Ctrl+arrows resize. Right-click clears the selection, then closes; Esc closes. Results come as a
notification.

### Marking up

The window that opens after GNOME's screenshot tool has mark-up tools down its left side. Pick
one (click it, or its number key; again, or Esc, to put it down) and drag on the picture:

| Tool | Key | Does |
|---|---|---|
| Arrow | 1 | from where you press to where you let go |
| Box | 2 | rectangle outline |
| Pen | 3 | free-hand line in the chosen colour |
| Highlighter | 4 | wide yellow marker; dark text under it stays readable |
| Step | 5 | click: a numbered circle (1, 2, 3, ... in the order placed) for steps to follow |
| Text | 6 | click, type (Shift+Enter: new line), Enter or a click elsewhere to finish, Esc to drop it |
| Hide | 7 | cover an area by hand, the same way as Auto-Redact (`[snip] redact_style`: solid or pixelated) |
| Crop | 8 | keep only the area you drag; again to crop further, undo to get the rest back |

Six colours (red, amber, green, blue, purple, light grey) are under the tools. Ctrl+Z undoes,
Ctrl+Shift+Z or Ctrl+Y redoes (also the arrows at the top). Every change is copied at once, and
Copy, Extract Text, Pin and Save use the picture as shown: marked up, cropped and redacted. Line
widths and text size are measured in window pixels, so a mark looks the same whatever the zoom.

**Zoom** with − and + at the top (or Ctrl+= and Ctrl+-, or Ctrl+scroll around the pointer);
click the percentage, or Ctrl+0, to fit the picture to the window again. Zoomed in, scroll or drag
the picture (with no tool in hand) to move around.

The **side panel** (the button at the top right) has three tabs:

- **OCR Text** (T, or Extract Text): the text laid out as it looks: lines in reading order,
  indented as in the picture (code and SQL keep their shape) and blank lines where the picture has
  a gap. Show Overlay outlines each recognised line on the picture, so you can see what was read.
  Copy All Text copies it; Clean Indentation removes the shared indent and evens the rest out to
  steps of two or four spaces (again: back to the original). Extract Text again reads the picture
  again, after more edits. Recognition runs on this computer.
- **Backdrop** (B, or the Backdrop button): puts the picture on one of four gradients (None: no
  backdrop; F turns it on and off), with sliders for the outer padding, the picture's corner
  roundness and the shadow under it. Copy, Save and Pin then hand over the picture on its
  backdrop (corners outside it transparent). The last backdrop chosen is used for the next snip.
- **Layers** (L, or the Layers count at the bottom): every mark, newest first. Point at one to
  outline it on the picture; the eye turns it off (and on again), × deletes it. The crop is listed
  too, to remove it. Clear All removes every mark and the crop; all of these can be undone.

The bottom bar shows the colour of the pixel under the pointer (click it to copy its hex code),
the number of marks and the picture's size; what happened last is at the top right. The red,
yellow and green dots at the top left close, minimise and maximise the window. Saving uses the
name shown at the top.

Auto-Redact uses text recognition, which can miss things (small or stylised text, unusual
secrets): always look at the result before sharing.

`aujar text` (Text Extractor) opens the same overlay with OCR Extract on: the text of the area is
copied as soon as you let go. With options (`--lang`, `--single-line`, `--no-copy`), or without
the UI, it uses the desktop's area selection instead.

## How the screen is captured

The daemon takes one picture of every monitor without asking you to select anything
(`CaptureScreen`, capability `screen_capture`), lists the visible windows at the same moment, and
(on Windows and macOS) says where each monitor is in the picture. The overlay crops to its own
monitor exactly, also when monitors have different scale factors. The `aujar-screen` crate holds
the backends:

| Platform | Picture | Windows (window mode) | Permission |
|---|---|---|---|
| Linux, GNOME / KDE | Screenshot portal, non-interactive | Aujar Shell extension (GNOME) | GNOME: once, `aujar snip allow` |
| Linux, Sway / Hyprland / wlroots | `grim` | `swaymsg` / `hyprctl` | none |
| Linux, other X11 | `maim` or `scrot` | — | none |
| Windows | GDI copy of the virtual screen, per-monitor DPI aware | `EnumWindows` + DWM frame bounds | none |
| macOS | ScreenCaptureKit (14+; CoreGraphics before), one image per display at full resolution | window server list | Screen Recording, once (macOS asks) |

**Windows and macOS status:** the capture backends, the Windows daemon (named pipe, event
stream, `CaptureScreen`) and the CLI build and pass their unit tests for those targets, but have
not been run on real machines yet; the UI is built by CI there for the first time. Text
recognition uses Windows OCR and Apple Vision there (Tesseract for other languages; see
[TEXT_EXTRACTOR](TEXT_EXTRACTOR.md)).

The picture goes to an owner-only file in `$XDG_RUNTIME_DIR`, which the UI reads and deletes at
once; the overlay keeps it in memory only. The portal itself first saves it in your Pictures
folder; Aujar moves it out immediately (your desktop's file indexer may notice it briefly).

**GNOME needs your permission once.** The daemon identifies itself to the portal as
`dev.aujar.Aujar`, and GNOME only lets a known app take a screenshot without asking when that app
is allowed. GNOME asks with a dialog, but only the focused app may show one, and the daemon has no
window, so the request is refused ("the desktop has not allowed Aujar to take screenshots").
Run `aujar snip allow` once (or press *Allow* under Settings > Text Extractor): it stores the
same entry GNOME's *Allow* button would, in the portal permission store (`screenshot` table).
`aujar snip allow --revoke` removes it; `aujar doctor` shows the state. Until then `aujar text`
uses the desktop's own selection instead of the overlay.

## Settings

```toml
[snip]
shortcut = "SUPER+SHIFT+S"     # Win+Shift+X on Windows, Ctrl+Shift+S on macOS
overlay = "auto"               # "aujar", "desktop" (Linux); auto: desktop on GNOME, else aujar
folder = ""                    # where Ctrl+S saves; empty: ~/Pictures/Screenshots
text_extractor = true          # `aujar text` uses Aujar's overlay when the UI runs (and overlay picks it)
redact_style = "solid"         # or "pixelate"
audit_metadata = false         # add user and computer name to PNGs (for tracing leaks)
watermark = ""                 # visible footer text; empty: none (see below)
clear_clipboard_minutes = 0    # remove a copied snip/text after N minutes; 0 keeps it
```

Every PNG Aujar writes (Save, and the copied picture) carries `Software` (Aujar's version) and
`Creation Time` (UTC) text fields; with `audit_metadata` also `Author` (user) and `Aujar Machine`.

`watermark` adds a visible footer under every saved and copied picture (Save, Copy, Pin's copy,
and the result window): a dark strip the width of the picture with one line of text, cut short
with "…" when the picture is too narrow. `{user}`, `{machine}`, `{time}` (`2026-12-11 07:40 UTC`)
and `{date}` are filled in, for example `CONFIDENTIAL · {user}@{machine} · {time}`. It is one
line of up to 120 characters. Unlike the metadata, anyone looking at the picture sees it, and
cropping it off is easy: it discourages sharing rather than preventing it.

The same settings are under Settings > Text Extractor > Aujar Snip.

The capture backend is `[text_extractor] backend` (`auto` picks from the session).

## Limits

- One overlay per monitor. On Wayland this relies on a small patch to GPUI (fullscreen on a
  chosen output; `third_party/README.md`). On Linux the picture is cropped per monitor from the
  desktop's layout, so mixed scale factors across monitors may crop slightly off there (Windows
  and macOS report exact monitor rectangles). A selection stays on one monitor.
- The desktop's selection copies with `wl-copy` (or `xclip`): install wl-clipboard.
- Linux: about half a second passes between the shortcut and the frozen screen (the portal
  writes a PNG). Windows and macOS: the dim goes away for a moment after you choose, so it is not
  in the picture, and the magnifier appears only then (there are no pixels to show before). Free-form shapes, annotation (Edit), scrolling capture and barcodes other than QR are
  not there yet.
- Clearing the clipboard later is best effort: on Wayland the desktop may not let a program
  without a focused window change it.
- Window mode on GNOME needs the updated extension (window positions were added for it).
- Tested with stand-in tools and unit tests; check it on your desktops.
