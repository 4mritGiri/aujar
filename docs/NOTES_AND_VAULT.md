# Notes & Vault

Quick notes and passwords, a few keys away. Open the window with `aujar notes` or `aujar vault`,
or from the launcher.

This vault is Aujar's own. NexDesk has one too, for its connections; the two are separate files
with separate passwords, and neither reads the other.

## From the launcher

| You type | You get |
| --- | --- |
| `note buy milk #home` | Enter saves the note, with the tag `home` |
| `notes milk` | Notes with these words; Enter opens one |
| `pw mail` | Logins that match, with their details beside the list; Enter copies the password |

The details show the username, password, strength, one-time code and notes, each with a copy button.
**New Random Password** (in `pw`) shows a password to copy (Enter), make again (Ctrl+R), edit by hand
(Ctrl+E), lengthen, shorten or keep free of symbols.

Before the launcher shows or copies a secret it asks for the master password, once each time you
open it, even while the vault is unlocked. Usernames and websites are not asked for. To be asked
only when the vault is locked, turn off Settings › Search plugins › Ask before showing passwords.

`note today ...` and `note 2083-08-27 ...` still add to the Nepali calendar.

## From a terminal

```sh
aujar notes add "Buy milk #home"
aujar notes list milk          # or '#home' for a tag
aujar notes import ~/Takeout   # an unpacked Google Takeout with Keep in it
```

## The window

Left: the views and your tags. Middle: the list, as rows or cards; drag its edge to resize it.
Right: what is open. Pinned items come first.

| Key | What it does |
| --- | --- |
| Ctrl+K | Command palette: jump to an item or run a command |
| Ctrl+N, Ctrl+Shift+N | New note, new login |
| Ctrl+F | Filter the list |
| Ctrl+S | Save now (notes also save themselves as you type) |
| Ctrl+\ | Show or hide the sidebar |
| Ctrl+L | Lock or unlock the vault |
| Alt+S | The stash: scraps of text, each can become a note |
| Shift+Esc | Hide everything and lock the vault. Any key brings the window back |
| Ctrl+/ | All shortcuts |
| Esc | Close what is open |

### Notes

- **Formatting** is Markdown, shown as you type: `**bold**`, `*italic*`, `~~struck~~`, `` `code` ``,
  `## heading`. The toolbar and Ctrl+B, Ctrl+I write it for you. Headings are bold, not larger.
- **`/`** opens a menu: heading, list, checklist, sketch pad, today's date and more.
- **`[[Title]]`** links to another item. Click it to go there; the other item lists what links to
  it. The map (top bar) shows all links.
- **Sketch pad**: pen, highlighter, eraser, shapes, arrows and text. Drag its lower edge to resize
  it; export it as a PNG.
- **Reminders** (the clock under a note): `2h`, `18:30`, `tomorrow 9am`, `2026-12-24 18:00`. They
  come as a notification while Aujar's daemon runs.
- Deleted items stay in the Trash for 7 days.

### Google Keep

Export Keep at [takeout.google.com](https://takeout.google.com), unpack the file, then New ▾ ›
Import from Google Keep and choose the folder. Text, checklists, colors, labels, pins and archive
state come over. Pictures, drawings and recordings do not: the import says how many notes had some.
Importing the same folder again adds nothing twice.

### The vault

- The first time, choose a **master password**. You are then shown a **recovery key**, once. Write
  it down: without the password and the key, nobody can open the vault.
- It keeps logins (user name, password, website, one-time code) and secure notes.
- **Security Audit** lists passwords that are weak, fair or used twice. It is a rough guess made on
  this computer; nothing is sent anywhere, and it does not know which passwords have leaked.
- While the vault is locked the list cannot show its entries: their names are encrypted too.
- Secrets are hidden while another window has the focus.
- **Import**: a CSV exported from a browser or another password manager. Aujar offers to delete that
  file afterwards, because it is not encrypted. **Export** writes such a file, after asking.

Lock time and clipboard time are settings: see `[vault]` in [SETTINGS](SETTINGS.md).

## Where it is kept

| What | File | Encrypted |
| --- | --- | --- |
| Notes | `~/.local/share/aujar/notes/notes.json` | No |
| Stash | `~/.local/share/aujar/notes/stash.json` | No |
| Vault | `~/.local/share/aujar/vault/vault` | Yes |

`%APPDATA%\aujar` on Windows. All are readable only by you. Put private text in the vault: a note
can be moved there with the shield button. Nothing is synced; to move to another computer, copy the
files while Aujar is closed.

The entries are encrypted with XChaCha20-Poly1305 under a random key. That key is stored wrapped
twice: by the master password (through Argon2id) and by the recovery key. See the
[threat model](THREAT_MODEL.md) for what this does and does not protect against.
