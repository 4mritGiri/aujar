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
| `pw card`, `pw address` | Your cards and addresses; Enter copies the number of a card |

The details show the username, password, strength, one-time code and notes, each with a copy button.
**New Random Password** (in `pw`) shows a password to copy (Enter), make again (Ctrl+R), edit by hand
(Ctrl+E), lengthen, shorten or keep free of symbols.

Before the launcher shows or copies a secret it asks for the master password (or [PIN](#a-pin)), once each time you
open it, even while the vault is unlocked. Usernames and websites are not asked for. To be asked
only when the vault is locked, turn off Settings › Search plugins › Ask before showing passwords.

`note today ...` and `note 2083-08-27 ...` still add to the Nepali calendar.

## From a terminal

```sh
aujar notes add "Buy milk #home"
aujar notes list milk          # or '#home' for a tag
aujar notes import ~/Takeout   # an unpacked Google Takeout with Keep in it
aujar notes import ~/Obsidian  # or a folder of Markdown files
aujar notes export ~/Documents # every note as a Markdown file, in a new folder there
aujar notes new                # a small window for a new note, on the desktop
aujar notes sync               # with your other computers, now: see below
```

Scripts and AI agents can work with notes too. A note is named by its id (or the start of it) or
its title. An open window shows the change within a second.

| Command | What it does |
| --- | --- |
| `list [words] [--folder Work] [--json]`, `folders` | Find notes |
| `show NOTE [--json]`, `backlinks NOTE` | Read one; see what links to it |
| `add --title T --folder F --tag t` | New note; the text can come from standard input |
| `edit NOTE --find OLD --replace NEW` | Change one place; refused when the text is there twice, unless `--all` |
| `append NOTE`, `write NOTE --rev REV` | Add at the end; replace everything |
| `rename NOTE TITLE`, `move NOTE FOLDER` | Links follow a new title |
| `history NOTE [n]`, `restore NOTE n` | Earlier versions, what changed, and back |
| `trash NOTE` | Restorable for 7 days |

`--json` prints a revision, `rev`. Pass it to `write` or `edit`: when the note has changed since,
nothing is overwritten. The commands cannot reach the vault.

## The window

It opens on **Home**: your folders, each with its newest note looking out, and the notes that are
in none. Click one to open it in the same place; the path over it leads back. Drag a note onto a
folder to put it in.

The **…** on a card, or a right click on it, has *Open in New Tab*, *Open to the Side*, *Comments*,
*Rename*, *Duplicate*, *Save as Template*, *Move to*, *Sort*, *Pin*, *Lock* and *Delete*. The rows in
the sidebar have the same menu. **+** on a folder starts a document in it. Deleting a folder puts
its notes in the Trash for 7 days.

- **Move to** asks for the place: search for a folder, or choose it from the tree, then OK (or
  double-click it). A folder cannot go into itself, nor anything into the place it is already in
- **Sort** gives one folder an order of its own; *As in other folders* takes it away again

Over the cards are **+** for something new, the view (folders, list or cards) and its order, the filter, and **…**:

- **Select** picks many things at once, to duplicate, move, pin or delete them. It is also in the menu of each card,
  and Shift+click on a card begins with that one. Cards and the folders in the sidebar have a circle then; the circle at the
  top or Ctrl+A picks everything here, Delete asks and moves it to the Trash, and Esc ends it
- **Comments** lists those of all the notes in the folder
- **Pictures & Files** shows every one in it; click a picture to look at it
- **Lock** keeps the folder and what is in it from being changed or deleted by mistake
- **Remove from Sidebar** hides the folder there only; the same menu shows it again
- **Copy to a Cloud Folder** keeps a readable copy elsewhere: [see below](#a-copy-in-a-cloud-folder)
- **Add the Demo Folders** (on Home) puts in a folder **Demo** with sixteen small collections, to
  look around in. Delete that one folder to be rid of them

The window opens where it was, and as large. On Wayland only GNOME, with Aujar's extension, lets it
choose the place; elsewhere it has its size.

**Tabs** are along the top: Ctrl+T or Ctrl+click on a card opens one, Ctrl+Tab goes to the next,
Ctrl+W or a middle click closes one. They are not kept when the window closes. Drag a tab to put it
elsewhere; its right-click menu pins it, closes others, or opens it in a window of its own.

**Several at once**: the window can be split into parts, and each part again, in any arrangement.
Drag a tab to a side of a part (what is blue is where it will go), or use *Split Right*, *Down*,
*Left* and *Up* in the tab's menu, or *Open to the Side* on a card. Each part has its own tabs; drop a
tab in the middle of another part, or choose *Move to the Next Part*, to bring it there. Drag the
line between two parts to resize them. A part goes away with its last tab or its **×**. When a part
would get smaller than 250 × 170, it is not split further.

Left: the views, your folders and tags. A folder there shows an arrow under the mouse, which opens
it to the folders and notes in it, **…** with its menu, and **+** to make something in it. The other views, such as All Items, have the list in the
middle (drag its edge to resize it) and what is open on the right.

**In a narrow window** (less than 640 wide) it shows one thing at a time, like on a phone: the sidebar lies over the page
and closes when you choose something, **←** leads back, and **+** is at the bottom right. Nothing is lost when you make
the window narrow or wide while you write.

| Key | What it does |
| --- | --- |
| Ctrl+K | Command palette: jump to an item or run a command |
| Ctrl+N, Ctrl+Shift+N | New note, new login |
| Ctrl+F | Find and replace in the open note, also with regular expressions (`.*`); without one, filter the list |
| Ctrl+Alt+V | Reading mode: nothing is changed by typing |
| Alt+Shift+T | Typewriter mode: the line you write stays in the middle |
| Ctrl+Shift+F | Paragraph focus: only the block you write in is bright |
| Ctrl+Shift+Enter | Focus mode: only the open note |
| Ctrl+S | Save now (notes also save themselves as you type) |
| Ctrl+Alt+B or Ctrl+\ | Show or hide the sidebar |
| Ctrl+, | Settings |
| Ctrl+L | Lock or unlock the vault |
| Alt+S | The stash: scraps of text, each can become a note |
| Alt+G | What was gathered for the open note |
| Shift+Esc | Hide everything and lock the vault. Any key brings the window back |
| Ctrl+/ | All shortcuts |
| Ctrl+T, Ctrl+Tab, Ctrl+W | New tab, next tab, close the tab (the last one: the window) |
| Esc | Close what is open, or go up a folder |

### Settings

**Settings** is at the bottom of the sidebar, over the vault's lock. Esc or the arrow goes back to
what was open. What you choose is kept in Aujar's settings file, under `[notes]` and `[vault]`:

- **General**: what the window opens on, how folders are shown and sorted, import and export
- **Appearance**: the theme of this window, whether it opens with the sidebar, and animations (one
  switch for all of Aujar)
- **Editing**: what Ctrl+N makes, the page width of new documents, typewriter mode, paragraph
  focus, and [how sums are answered](#sums)
- **Agent**: instructions to paste for an AI agent that should work with your notes
- **Vault & Privacy**: when the vault locks itself and copied passwords are cleared, the master
  password, importing and exporting passwords
- **Shortcuts**, **Sync**, **Trash**, **Changelog** and **About**

### Five things to make

New ▾ makes one in the folder shown:

- A **document** is a page of blocks. Type `/` for headings, lists, to-dos, quotes, callouts, code
  in colors, equations, tables, dividers, pictures and files; or write Markdown (`# `, `- `, `[] `,
  `> `, three backticks) and it turns into one. The sign left of a block moves it (drag)
  or opens its menu: what it turns into, indent, copy, comment, delete, and what to add below.
  Select words for a toolbar with bold, links, highlights and comments. Ctrl+Shift+Up and Down move a block; Ctrl+A twice picks all of them. The outline button lists the headings.
  Equations are TeX and drawn as formulas, also inside a sentence between `$` signs:
  `$E = mc^2$`. Letters the formula fonts do not have, such as Nepali, are shown as plain text.
  **Align** puts a paragraph, a heading, a quote or a callout at the left, in the middle or at the right: Ctrl+Shift+L,
  E and R, or in the toolbar over selected words, the block's menu and a right click. On the phone it is the button
  beside *Turn into*.
  A right click has *Cut*, *Copy*, *Paste*, *Paste as plain text*, *Comment*, *Insert*, *Turn into*
  and *Move block*; in a table also rows and columns to insert or delete, *Wrap lines* and
  *Clear contents*. Ctrl+Z takes all of it back.
- A **Markdown** note shows the marks. The page button over it switches to a document and back.
- A **database** is a table with fields: text, number, choice, date, checkbox, link and more. Show
  the same rows as a table, as columns to drag cards between, or as a gallery; each view has its
  own filters, sorting, grouping and hidden fields. It can be exported as CSV.
- A **board** is a surface without edges to draw on: [see below](#boards).
- A **folder** holds all of these, and other folders.

**What will you use it for?** An empty Home asks this: student, teacher, business, story writer, script writer, anime and
manga, everyday notes. Choose any, and fitting templates are offered there and under New ▾ › From Template, such as a
lesson plan, an invoice that adds itself up, a script or a storyboard. *Settings › General* changes the choice; it hides
nothing else.

Notes and folders in a folder named **Templates** are offered under New ▾ › From Template too; `{{date}}` in
one becomes today.

**Settings › About › Add Guide** puts a folder *Getting Started* into your notes: five short pages to
read and try things in.

### Notes

- **Formatting** is Markdown, shown as you type: `**bold**`, `*italic*`, `~~struck~~`, `` `code` ``,
  `## heading`. The toolbar and Ctrl+B, Ctrl+I, Ctrl+Shift+X (strike through) write it for you. Headings are bold, not larger.
- **`/`** opens a menu: heading, list, checklist, sketch pad, today's date and more.
- **`[[Title]]`** links to another item. Click it to go there; the other item lists what links to
  it. The map (top bar) shows all links. `[[Title|other words]]` and `[[Title#Heading]]` work too.
  Links follow when a note gets another title.
- **Folders**: under a note, choose or type one; `Work/Trips` is a folder in a folder. Open a
  folder and click the pen to rename, move or remove it. Removing one keeps its notes.
- **Version history** (the clock with an arrow over a note): the last 20 versions, kept when you
  edit after a break, every 10 minutes of writing and before big cuts. It shows what changed.
  Restoring keeps the current text as a version. If a command changed a note while you were
  typing in it, that text is there too.
- **The … menu** over a note has everything else. *Page setup* makes a document's page wider and
  indents its paragraphs. *View* has the modes from the table above, and marks a place to go back
  to. *Copy* and *Export* give it as text, Markdown or a link. *Document information* counts words,
  reading time and links.
- **Comments**: select words and click the bubble, or right-click › *Comment*; *Comment on page* is
  about the whole note. They stand beside the words, which are underlined: click those to find the
  comment. Reply, react with an emoji, edit, delete, or resolve it with the check mark; *Resolved*
  over them shows those again. The name is that of your account on this computer. They sync with the
  note, and are not part of what is exported.
- **Gathered** (the tray over a note, or Alt+G): a shelf beside the text for what you collect for it.
  Paste there with Ctrl+V, drop files, or select words in a document and right-click › *Move to
  Gathered*. Each thing says when and where it is from: the web page (Firefox and Chrome on Linux tell it; click
  it to go there), or the folder of a file. Drag one into the text, or use the arrow on it: it stays
  on the shelf. Click a picture, file or link to open it, and a long text to see all of it. The
  shelf is kept and synced with the note, and searched, but is not part of the exported text.
  Words cannot be dragged in from another application: copy and paste them.
- **Lock** a note or its folder and it cannot be typed in, moved or deleted until it is unlocked.
  That is against mistakes. It is not encryption: put private text in the vault.
- **Pictures**: in a document, click one to pick it: drag its corners, or use the tools over it
  (crop, caption, where it stands, 25% to 100% of the page's width, copy, link). Click it again to
  see it large; a click beside it, or Esc, closes that. Go through those of the note with the arrow keys, zoom
  with the wheel or `+` and `-`, turn it with `R`, copy or save it. `E` opens the editor of the
  snipping tool to crop, draw, write or hide parts; Save puts the result into the note, and an
  earlier version of the note has the picture as it was.
- **Sketch pad**: pen, highlighter, eraser, shapes, arrows and text. Drag its lower edge to resize
  it; export it as a PNG.
- **Reminders** (the clock under a note): `2h`, `18:30`, `tomorrow 9am`, `2026-12-24 18:00`. They
  can repeat: type `every day 9am`, `every mon, wed 18:00`, `weekdays 8am`, `every 2 weeks` or
  `2026-12-31 9am every month`, or choose Daily, Weekdays, Weekly, Monthly or Yearly once a time is
  set. A month without a 31st uses its last day. They come while Aujar runs; those missed come
  once when it starts.
- **When a reminder comes**, the notification has *Done*, *In 10 minutes* and *In 1 hour* on Linux.
  On Windows and macOS, and on desktops without such buttons, the note comes up on the desktop
  with them. Until you answer, the note has the buttons too, with *Tomorrow*, and stands first
  under Reminders. Putting one off does not move the next ones.
- Deleted items stay in the Trash for 7 days.

### On the desktop

A note can stand on the desktop in a small window of its own, like a sticky note.

- **Super+Shift+N** (Ctrl+Option+N on macOS) opens a new one, whatever program is in front. Change
  the key in Settings › General › Global shortcuts. On Linux, text you have selected in another
  program is offered under the note: click it to add it.
- **Put on Desktop**, in the … menu of a card or of the open note, shows a note you have. A
  database or a board needs the large window.
- Drag it by its bar. **+** (Ctrl+N) makes another, the pin keeps it above other windows, **…** has
  the colors, a reminder, the large window and Delete, and **×** (Ctrl+W) takes it off the desktop.
  The note is kept: find it in Notes & Vault, where it can be edited too.
- Those that are open come back where they were when Aujar starts.

On GNOME with Wayland only the desktop can place a window or keep it on top, so Aujar's GNOME
extension does it (`aujar setup` installs it; log out and in once after an update). On other
Wayland desktops the notes open where the desktop puts them, and the pin does nothing; use the
desktop's own "always on top".

### Sums

Write a sum with `=` behind it, in a document or a Markdown note, and the answer stands after it in
a soft color:

| You write | It says |
| --- | --- |
| `240 * 1.13 =` | 271.2 |
| `rent = 25000`, and below `rent * 12 =` | 300,000 |
| `13% of 500 =`, `13% on 500 =`, `20% off 500 =` | 65, 565, 400 |
| `5 km in mi =`, `120 km / 2 hr =` | 3.11 mi, 60 km/h |
| `sqrt(2) * pi =`, `2^10 =`, `sin(30°) =` | 4.44, 1,024, 0.5 |
| `sum =` or `total =` | the lines above, up to an empty line or a heading |

- **The calculator button** over the note says what happens to an answer. *Suggest Results*: Tab or
  Enter writes it, Esc hides it. *Insert Results*: Enter or Space writes it as you type on. *Off*:
  none are shown. The decimals and grouping as 12,50,000 are there too. *Math Results…* in the
  command palette opens the same.
- **Names** go from top to bottom. Given again, a name has the new value from there on. When a name
  changes, answers already written below change with it. An answer that was written as something
  else gets an arrow with the right one, and Tab puts it in.
- With the mouse on a name or an answer, the lines that belong to it are marked.
- A sum that is not finished says nothing. One that cannot be, such as a division by zero or
  `5 km + 3 kg`, shows a `?` that tells why under the mouse.
- **In tables** a cell that begins with `=` shows its value: `=Qty * Price` uses the columns of its
  row by their names, `=B2 * C3` single cells (row 1 is the header), `=sum(B2:B5)` a range, `=sum(Price)` a
  column, and `=sum`, `=average`, `=min`, `=max` or `=count` alone the cells above it. Pick cells
  and choose from **Σ** to have it written. Click into the cell to see and change the formula.
  Names like `B2` stay as they are when rows are added or moved; `=sum` and column names go along.
- In an exported file or on the clipboard, formulas and sums are as you wrote them.

### Graphs

In a document, `/graph` (or **+** › Graph) makes a graph of what you write in it, one thing per line:

| You write | It draws |
| --- | --- |
| `y = x^2 - 3`, or only `sin(x)` | a curve |
| `x = 2` | an upright line |
| `x^2 + y^2 = 9` | a circle, and other curves of x and y |
| `(1, 2), (3, 5)` | points |
| `k = 2`, then `y = k * x` | a curve with a value of its own; names from the sums above work too |
| `x: -5 .. 5`, `y: 0 .. 10` | nothing: they say which part to show |

- Under a line such as `y = x^2` and under an equation block stands an offer to draw it
- Drag it to look elsewhere, zoom with Ctrl+wheel or **+** and **−**, and go back with the button beside
  them. With the mouse on it you read the values of each curve
- In an exported file it is a code block named `graph`, with your lines in it

### Pictures and columns

Right-click a picture or a paragraph and choose **Arrange**, or use the button in the toolbar over a picture:

- **Two, three or four in a row** puts pictures that follow each other in a grid. They are cut to one size there; the
  files stay whole. Drag the grip of one to give it another place. The caption is shown when the mouse is on it
- **Left or right of the text** lets the paragraphs after the picture stand beside it. A paragraph is not split: one that
  begins beside the picture ends in the same width
- **In front of** or **behind the text** puts it anywhere: drag it. The sign at the right edge picks it, when words cover it
- **Two or three columns** sets text and pictures as in a newspaper: the blocks you picked, or all under the same
  heading. The columns are kept about equally high

A corner of a picture makes it larger or smaller. In a small window and on a sticky note everything but grids is one under
the other. On the phone, pictures in front of or behind the text are on lines of their own, and there are no columns.
Pictures pasted together from ChatGPT come as a grid. In the Markdown file all of this is a comment over the block, which
other programs do not show.

### Boards

Shapes, arrows, lines, drawings, text, sticky notes, pictures and frames, as if drawn by hand. Each
tool has a letter (V H R D O A L P T N E F), shown on its button; **?** lists all keys, and
Ctrl+Shift+P finds any command by name.

- **Move about**: hold Space and drag, or scroll. Ctrl+scroll zooms, Shift+1 shows everything
- **Write**: double-click a shape or an empty place. Double-click a frame's name to change it
- **Arrows** hold on to the shapes they touch and follow them. Click from point to point for a line
  with corners. Ctrl+arrow key on a shape adds the next one of a flowchart
- **The panel on the left** has the colors, width, style, corners, font and layers of what is picked
- **… more tools**: draw to shape (a rough circle becomes a real one), laser pointer, bucket, lasso
- **Mermaid to Excalidraw** draws a flowchart from Mermaid text. Other Mermaid diagrams are not read
- **Web embed** (in **… more tools**) shows the page itself on the board. Double-click it to use it: scroll, click
  and type; Esc or a click beside it ends that. Over it are *Back*, *Reload* and *Open in your browser*

**Logos and drawings** are made on the same board:

- **Figure** (Y) draws polygons, stars and gears, with 3 to 24 corners or teeth
- **Line** (L): click from point to point, and on the first point again, for a shape of your own that can be filled
- **Gradient**, in the panel on the left, lets the background run from one color to another
- **Combine**: pick two or more shapes (Shift+click) to join them (Ctrl+Alt+U), cut the upper ones out of the lowest
  (Ctrl+Alt+S), keep where they meet (Ctrl+Alt+I) or all but that (Ctrl+Alt+X)
- **Brushes** for Draw (P): pen, ink, pencil, marker, paint and shade, which is soft, for the shadows of a portrait
- **Pencil drawing** makes one of a picked photo. Lower its opacity and lock it to draw over it
- **Remove background** (Ctrl+Alt+B) leaves only what a picked picture is of. It runs on this computer and sends the
  picture nowhere; Ctrl+Z brings the background back. Fine hair, glass, and things that look like what is behind them
  may not come out clean. If you have a stronger ONNX model of the same kind (U²-Net or IS-Net), put it at
  `~/.local/state/aujar/models/cutout.onnx`

The pages are drawn by a Chromium browser you have (Chrome, Chromium, Brave or Edge), which Aujar starts unseen; without
one, and on Windows, the address is shown instead. It has a profile of its own, so you are not signed in there as in your
own browser, and it downloads nothing. The first four pages in sight are live. **A page is loaded when its board is
opened**, so the website sees that, also for a board someone gave you.
- **Library** (top right): keep what you draw often and put it on any board. It reads and writes
  Excalidraw's `.excalidrawlib` files. Pictures are not kept in it
- **☰** has export (PNG, SVG or `.excalidraw`), the background, snapping, the grid, and zen and view
  mode. *Open* adds what is in a file to the board; it does not replace it. *Reset the canvas* asks
  first

**Sums on a board** work as in notes ([Sums](#sums)): write `240 * 1.13 =` in a text, a shape or a
sticky note and the answer stands behind it. The calculator button over the board has the same
choices.

- All texts on a board belong together. `rent = 25000` in one is known in all others, wherever they
  stand. When a name is given more than once, the one before it in reading order counts
- `sum` and `total` add up the lines above them in the same text
- Tab or Enter writes an answer, and Esc ends the typing as always. Written answers follow when a
  name changes. In a locked text, or when a new text gives the name again, you may get an arrow
  with the right answer instead
- To see why there is a `?`, open the text and hold the mouse on it
- An answer that is only shown is not in the text: it is not in an exported picture, a copy, or the
  small picture of the board. Write it with Tab to have it there

Boards are kept in Excalidraw's format, so copy and paste works between the two.

### Google Keep

Export Keep at [takeout.google.com](https://takeout.google.com), unpack the file, then New ▾ ›
Import › Import from Another App and choose the folder under Google Keep. Text, checklists, colors, labels, pins and archive
state come over, and so do pictures, drawings and recordings: a note with some becomes a document
with them on top. A large export comes in several files: unpack them into one folder and choose
that.

Importing again adds nothing twice, unless you have edited the text of a note that has no
pictures: then the one from Keep comes beside it. Notes imported before Aujar took pictures along
get theirs. When some are not in the folder, the import says how many. Keep does not export
reminders and who a note is shared with.

### Obsidian, Logseq and other Markdown folders

New ▾ › Import › Import from Another App. Obsidian's libraries on this computer are listed; any other folder
can be chosen. Folders, tags and links come over, and a list of to-dos at the end of a file becomes
the note's checklist. Pictures in the folder are copied too; your files are not changed.
**Export All Notes** (Ctrl+K) writes a new folder of Markdown files, and never replaces one. Drawings,
colors and reminders are not in them.

### PDFs, e-books and office files

*New ▾ › Open a File*, a click on a file in a note, a file dropped on the window, or *Read in Notes* in the launcher's menu
of a file shows it in the window. Esc goes back to the note you were in.

- **PDF**: also with a password. Ctrl and the wheel, or Ctrl+Plus and Ctrl+Minus, make it larger and smaller. The pencil has
  a pen, a highlighter, words (also Nepali), moving, an eraser and pictures. The dots on a page turn it, move it, copy it,
  delete it, and add an empty page, a picture or the pages of another PDF after it. Ctrl+Z undoes. The text that is in a
  PDF already cannot be changed. *New ▾ › PDF* starts an empty one
- **E-books** (EPUB without copy protection): chapters, links, pictures, larger letters, and the place where you stopped
- **Word, Excel, PowerPoint, OpenDocument, Markdown, CSV and text**: their words and tables, not their layout, to read and
  copy. *Make a note of it* makes them yours to change; the file itself stays as it is

Ctrl+S saves a changed PDF. For a file on your computer it asks before it replaces it, and does not when another program
changed it meanwhile; *Save a copy* (Ctrl+Shift+S) keeps both. A PDF with a password is saved without one.

A note, or several chosen ones, can also be saved as an e-book: *Export › E-book*.

### Word, CSV and single files

New ▾ › Import also has:

- **Import Markdown Files** and **Import Folder**: copies, your files are not changed
- **Import Word Document**: a `.docx` becomes a document with its headings, bold and italic, links,
  lists and tables. Pictures, comments and footnotes in it are left out
- **New Database from CSV**: the first row gives the names of the fields
- **Import Passwords**: a CSV from a browser or another password manager, into the vault

### On several computers

Aujar can keep the same notes on all your computers, with their pictures, folders and reminders.
There is no server and no account. Two ways, and a computer uses one of them:

- [Directly](#directly-over-your-wi-fi), when they are on the same Wi-Fi now and then
- [Through a folder](#through-a-folder), when they are never on the same network

#### Directly, over your Wi-Fi

1. On the computer that has your notes: Settings › Sync › **Add a Computer…**
2. On the other one: Settings › Sync › **Join Another Computer…**, and choose the first one in the list
3. Both show the same six digits. Compare them, and say *Yes, the Same* on both. If they differ, stop:
   somebody may be between the two

The notes of both are put together; those that are the same do not come twice. From then on a change is on
the others about three seconds after you pause, while Aujar runs on both. Any two that meet pass on what
the third one wrote. Each computer keeps a second, encrypted copy of the notes for this.

- **It is encrypted**, and each computer has a key of its own. Nobody else on the Wi-Fi can read or change
  anything, or find out which computers are yours
- **Remove a computer** that is lost or sold: Settings › Sync › Your devices › *Remove…*, on any of the others. It
  gets nothing new, and what is written from then on has a new key. The notes that were on it stay readable for
  whoever gets past its lock. If your vault went along, change the passwords in it. On the removed computer Aujar
  asks whether to keep or delete the notes there
- **Two computers removed each other**: the others ask you which list is right
- **It does not find the other one**: both have to be in the same network; guest Wi-Fi often keeps devices apart. On Linux
  a firewall may need ports 15120 to 15123 opened, for TCP and UDP. Settings shows the command for `ufw` and `firewalld`
- **From a sync folder**: use *Add…* beside *Connect computers directly* on one computer, then *Join…* on the others.
  Nothing comes twice, and the folder stays until you delete it. A computer that still uses the folder does not get
  what the others write directly
- **Phones** with Aujar's Android app belong to it too: *Add a phone…*, see [below](#a-phone-over-wi-fi). One with an older
  app goes along through the computer it was connected to, until a device is removed: then it needs the new app
- **A computer put back from a backup** notices it, and puts its notes together with those of the others

Changes made on two computers, deleted notes and the Trash are handled as described below.

#### Through a folder

You choose a folder that something else carries between the computers, such as Syncthing, Dropbox, Google Drive,
Nextcloud or a USB stick.

1. On the first computer: Settings › Sync › **Use a folder…**, pick that folder and make up a password.
2. Wait until the folder has arrived on the next computer, choose it there and type the same
   password, or connect it with a [QR code](#connect-with-a-qr-code). Notes that are on it already are put together with the others.

While Aujar runs it looks every ten seconds; what you write goes out once you pause, and at least
once a minute. How long it takes to arrive depends on what carries the folder.

- **It is encrypted.** Whoever has the folder, the cloud included, cannot read notes, titles,
  pictures or names of folders and computers. They can see how many files there are, how large, and
  when they change. Choose a long password: someone with the folder can try to guess it
- **The password cannot be looked up later.** If you forget it, your notes are still on your
  computers: stop syncing on each and start again with a new folder
- **Changed on two computers at once**: different lines, rows of a database, things on a board and
  ticks of a checklist are put together, also when neither had seen the other's change yet. Where both changed the same line, the newer version stays
  and the other one becomes a note beside it, *Trip (from Laptop)*
- **Deleted here, changed there**: the note stays. The Trash is the same on all of them
- **Many notes gone at once** from one computer, as when its file was lost: nothing is deleted on
  the others until you say so in Settings › Sync
- Not synced: earlier versions of notes, the stash, and which notes are on the desktop
- **The switch** at the top of Settings › Sync ends it on one computer; its notes stay. Delete the folder `Aujar Sync` yourself when no
  computer uses it any more
- Once a note has something on its shelf (*Gathered*), computers and phones with an Aujar from before
  it stop syncing until they are updated: they would take the shelf off
- All computers need the same version of Aujar, or one that is close: an older one says when it
  has to be updated

#### Connect with a QR code

On a computer that syncs: Settings › Sync › Connect another computer › **Show Code…**. Take a photo of
it. On the other one, choose the folder, then **Read QR Code…** and open the photo. Or use *Copy as
Text*, and paste the code in place of the password. The code also works when the picture is on the
screen: Aujar Snip reads it.

The code has the key of the sync folder, not a password. Whoever has it **and** the folder can read
your notes, so delete the photo afterwards; it closes by itself after two minutes. It only works for
this folder.

#### Notes on your phone

The notes come to a phone in two ways. Both are the same app inside, and neither has a server:

- **The Android app** (Android 8 or later). `just android` makes `target/android/aujar-notes-<version>.apk`,
  which is opened on the phone to install it. Android has one permission for every kind of network, called
  *internet*: the app has it to reach your computer over Wi-Fi, and refuses every address that is not on the
  same network
- **The web page** <https://4mritgiri.github.io/aujar/phone/>, with nothing to install; *Add to Home screen*
  makes it look like an app, and it then also opens without a connection. On Android, Chrome or another
  browser that lets a page open a folder is needed. An **iPhone or iPad** can only read the sync folder this
  way, as Safari does not let a page write into one

Begin in one of three ways:

- **Over the same Wi-Fi**, with the Android app: see [below](#a-phone-over-wi-fi)
- **Through a sync folder**: bring the folder `Aujar Sync` to the phone, for example with Syncthing, choose it, and
  type the **sync password** or scan the code from *Settings › Sync › Show Code*. The app of a cloud can only
  be used when it lets other apps open its folders
- **On this phone only**: no computer is needed. *Settings › Connect your computers* later puts these notes together with
  those in a sync folder. Until then nothing else has them: use *Save all notes* now and then

Choose how it looks in *Settings › Design*. Each one is there in light and dark, as the phone is, and has the same
notes and features:

- **Aujar**: like on your computer. Home has today's reminders, the notes you worked on last and your folders, and **+**
  has a field for something quick
- **Colorful**: cards in color, with your folders and labels in a line over them
- **Paper**: only your words, with everything else behind the button at the top left
- **Glass**: grouped by day, with the search field at the bottom, near your thumb

What you can do there:

- **Documents**: write in blocks. `# `, `- `, `[] ` and the like work while typing, `/` offers everything, and the bar over
  the keyboard has bold, lists, links, order and undo. Tables with sums, equations, graphs, code, callouts, pictures
  from the camera, drawings, comments, headings, find and replace, and the whole text as Markdown
- **Sums**: as on the computer; a line that ends with `=` offers its answer
- **Databases**: tables, boards (hold a card to drag it) and galleries, with fields, choices, filters, order and groups
- **Boards**: shapes, arrows that stay with their shapes, pen, eraser, sticky notes, frames, pictures, Mermaid; two
  fingers move and zoom
- **Everything else**: folders, templates, labels, colors, pins, locks, search, archive, Trash, earlier versions, import
  (Markdown, Word, CSV) and export
- **Reminders**, also repeated ones. The Android app shows them while it is closed, with *Done* and *In 1 hour*. The
  web page shows them only while it is open
- In the Android app you can also share text to it, and hold its icon for a new note

##### In the browser of a computer

The web page works on a computer too, in a wide window: the notes without installing Aujar. *Look around first, with demo
notes* puts one folder there to try everything. It has

- a **sidebar** with your folders and the notes in them; Ctrl+\ hides it
- **Ctrl+K** to go to a note or a folder, or to do something. Ctrl+/ shows all shortcuts, and Alt+N makes a note
- **menus** with the right mouse button on a note or a folder
- **dragging**: notes onto a folder, and files from the computer onto the page

The notes are kept in that browser, or in the sync folder you choose; Chrome and Edge can write into one, Firefox and Safari
only read it. Clearing the data of the page in the browser deletes notes that are nowhere else: use *Save all notes*. Only one
tab has the notes at a time, so that two do not write over each other; *Use Them Here* takes them over.

##### A phone over Wi-Fi

The Android app and your computer sync directly when both are on the same Wi-Fi. No account, no cloud and no other
program is needed.

1. On the computer: Settings › Sync › **Add a phone…**. It shows a QR code for two minutes
2. On the phone: **Scan the Code**, or for a phone that has notes already, *Settings › Connect your computers › Over
   the same Wi-Fi*; its notes are put together with those of the computer. Without a camera, *Copy as Text* on the
   computer and *Type it* on the phone do the same
3. The computer asks *Is this your phone?* and shows its name. Say yes only if it is

From then on the phone belongs to all your computers, also to those that are added later. What you write is on the other
side within seconds. Away from home everything works as before, with all pictures, and is synced the next time.

- **It goes on while the app is closed**, so new notes are there before you open it. Android shows a small notification for
  that, which you can hide. *Settings › Sync in the background* on the phone turns it off. While the screen is off, the phone
  looks only every few minutes, to spare the battery; some makers stop such apps all the same, and their phones have a
  setting for it (often *Battery › Unrestricted*)
- **It carries notes between computers** that never meet each other
- **The code works once**, for one phone. A photo of it is of no use afterwards. The vault does not go to the phone
- **Remove…** beside the phone, on any of your computers, takes it off the list. When it next meets one of them **it deletes its
  notes** and says so. This helps with a phone you gave away; a thief can keep it off the network
- **A phone cannot add or remove devices**, so a stolen one cannot throw out the others
- **It takes room**: the phone keeps the notes and pictures, and an encrypted copy that goes to the others
- **A phone with an older app**, or with a 32-bit processor: choose *The App Is Older…* below the code. Such a phone syncs
  with this one computer, over port 15110, and only while the app is open; *Disconnect…* leaves its notes on it. Once you removed
  a device it needs the newer app. The same way is used while your computers sync through a folder
- **The phone cannot reach the computer?** Both have to be on the same Wi-Fi; a guest network often keeps its devices
  apart. A firewall has to let the port through: with `ufw`, `sudo ufw allow 15120:15123/tcp` and the same for `udp`; Aujar shows the command when a
  firewall is on. If the Wi-Fi has no internet, turn off mobile data on the phone

An iPhone, and the web page on any phone, cannot do this: browsers let no page talk to a computer in this way.

##### Calendar, templates and the lock

- **Calendar** (on Home, or in the places): a dot for notes made or changed on a day, an orange one for reminders. Each day can
  have a journal, kept in the folder *Journal*. *Settings › Calendar shows* adds Nepali dates (BS, 1975 to 2100)
  to the usual ones, or puts them first. *Automatic* shows both in Nepal, by the time zone of the phone, and only the usual ones
  elsewhere. It needs no internet, and so has no festivals
- **+ › From a template**: a meeting, study notes, the daily journal, what fits *Settings › What you use Aujar for*, and
  what is in your folder *Templates*
- **Settings › Find duplicates** lists notes that say nearly the same; nothing is deleted by itself
- **Settings › Lock the app** (Android): the fingerprint or PIN of the phone opens Aujar, and again after 30 seconds away. It is
  the lock of your phone, so there is no other PIN to forget. It hides the notes from someone who holds your open phone; it
  does not encrypt them once more. Reminders still show their titles
- **Settings › Quick note on the home screen** (Android) puts an icon there that begins a note
- **… › Translate** (Android) hands the text to a translation app, such as Google Translate, after asking you

##### Files and scans on the phone

*+ › Open a file* shows a file without keeping it, and files in a note open with a tap:

- **PDF**: also with a password. *Edit* has a pen, a highlighter, words (also Nepali), pictures and
  signatures, an eraser and undo. The dots on a page turn it, move it, copy it, delete it, and add an empty page, a
  scan or the pages of another PDF after it. What you delete is really gone from the saved file. A PDF with a
  password is saved without one. The text that is in a PDF already cannot be changed.
- **E-books** (EPUB without copy protection): chapters, larger letters, and the place where you stopped.
- **Word, Excel, PowerPoint, OpenDocument, Markdown, CSV and text**: their words and tables, not their layout. *Make a note
  of it* makes them yours to change; the file itself stays as it is.

*+ › Scan paper or a QR code* opens Aujar's own camera, which shows the edges and corners of the paper while you hold the
phone over it:

- **Zoom**: two fingers, the buttons *1*, *2* and *5*, or a finger that slides over them like on a wheel.
- **Shape**: *4:3* beside *Auto* changes the picture to 16:9, 1:1 and the whole screen (*Full*). The photo is cut to what is seen, and it is kept
  for the next time.
- **Paper**: when the paper is held still, the photo is taken by itself, a little later when the page does not fit the picture;
  *Auto* turns that off, and the round button takes one
  at any time. It waits until the writing is sharp, and says so when a photo is not. The same page is not taken twice by itself. Take page after page, then *Done*. Pictures you have already can be chosen too
- **Card**: the front and the back of an ID card come on one page, in their real size
- **QR code**: a link, a Wi-Fi network, a contact and other codes are read and shown first; nothing is opened by itself
- **Shadows**: that of your hand or the phone is taken off the paper while you look, and the photo is saved without it. Writing that
  strong light made pale becomes dark again, also thin lines such as a minus. A hard shadow across the page is not taken for its edge
- **Sloping lines**: the page of an open book is bent; its lines are made level in the scan, so that the words are read in
  their order. Sums on the paper stay as they were printed: they get no answers
- Pinch or use the buttons to zoom, tap to focus; there are buttons for the light and the other camera, when the phone has them

After *Done* the pages lie side by side, straight and clean; swipe from one to the next:

- **Scan** shows the pages. *Filter* changes the look (clean, original, gray, ink) of one page or all, *Crop* moves the
  corners under a magnifying glass, and there are *Add*, *Rotate* and *Delete*. *Erase* makes paper of what you draw over: a
  finger, a stain, a word. *More* has the rest
- With more than one page, a tap on *1 of 3* shows them all; tap one to go there, or hold it to move it
- **Text** is the digital copy: the words of the paper with its headings, lists and tables, in English and Nepali, to copy or
  share. Lines in the middle or at the right of the paper stay there. It is read from print; formulas and handwriting are not read well, and a blurred photo gives wrong words, so look over
  numbers and names, above all on a dark or blurred photo. Numbers in Nepali digits stay as they are printed
- **Totals are checked**: below a table with sums it says whether they fit. A row that is called a total (in many
  languages), or has a number but no name, is compared with the rows above it; and a column that is the sum, the
  difference or the product of others with those. A tick is beside each total that fits. One that does not is marked,
  and when one number would make it fit, tap it to change it. No number is changed without that: compare it with the
  paper.
- **Save** suggests the heading of the paper as the name. *PDF and text* puts both in a note, and the text can be changed like
  any note; or take only one of them. *Share or Save a File* makes a file instead. The words in the PDF can be searched
  and selected, also in other programs

When you save, Aujar says what it is by its words: *#Receipt*, *#Invoice*, *#Bill*, *#Certificate*, *#ID*, *#Assignment* or
*#Contract* becomes a label. For a receipt, invoice or bill, *Add … to Expenses* puts the shop, the day and the sum in a database
called **Expenses**; look over the sum, as reading can be wrong. A tap takes either back. If a note says about the same,
it is named there. A Nepali date such as २०८३/०९/११ is put in as 2026-12-26.

The words are read on the phone itself and the pictures are sent nowhere; the camera is off as soon as you leave it. The web
page loads what it needs for reading (about 16 MB) from its own address the first time, and then works without internet; the
Android app has it inside. Numbers and Latin letters are read by small neural networks made from
[PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR) ([how well](../modules/ocr/models/README.md)), Nepali by
[Tesseract](https://github.com/tesseract-ocr/tesseract). A full page takes about 15 seconds on a slow
tablet, less on a newer phone.

In the menu of a note, *Print or save as PDF* and *Save as an e-book* make files of it; choose several notes for a book with
a chapter each. In the Android app, files also come from other apps with *Open with* and *Share*. All of this happens on
the phone.

Not on the phone: the vault, what was gathered for a note (it stays with the note), the map of links, the stash, the picture editor and import from Google Keep. *Stay
signed in on this phone* keeps the key there; without it the password is asked each time.

Android takes an update of the app only when it is signed with the same key as before. Without a key of your own,
`just android` uses the debug key of your computer. To make and use your own, and keep a copy of it safe:

```sh
keytool -genkeypair -keystore ~/aujar.keystore -alias aujar -keyalg RSA -keysize 4096 -validity 10000
AUJAR_KEYSTORE=~/aujar.keystore AUJAR_KEY_ALIAS=aujar AUJAR_KEYSTORE_PASS=... just android
```

#### The vault too

Settings › Sync › **Sync the vault too**, on each computer that should have it. It is off at first. The
vault's file goes along as it is, encrypted with your master password, and once more with the sync
key.

- A computer without a vault gets it, and opens it with the same master password and recovery key
- A newer vault arrives also while it is locked. A changed master password comes along
- **Changed on two computers at once**: the next time it is unlocked on one of them, both are put
  together, entry by entry. Of two new passwords for one login the later one counts, and the other is
  under its earlier passwords. When something else in an entry was changed on both, the second
  version stays beside it, *Mail (other version)*
- **Each computer had a vault of its own**: Settings › Sync says so. **Join…** adds the entries of the
  one to the other; you need both master passwords. From then on the one you type there counts
- A vault that is gone from one computer is not deleted on the others: it comes back
- **Turn Off** leaves the vault on this computer as it is

In a terminal: `aujar notes sync start FOLDER`, `sync` (now), `sync status`, `sync code`,
`sync vault on` and `sync stop`. The password is asked for, or read from standard input.

### A copy in a cloud folder

**… › Copy to a Cloud Folder** asks for a folder that Dropbox, Google Drive, Nextcloud, Syncthing or
the like carries elsewhere, and keeps a copy of the notes there, in `Aujar Notes`: Markdown files,
boards as `.excalidraw`, and the pictures.

- It goes **one way**. What you change there does not come back
- It is **not encrypted**, and so Aujar asks first. The vault is never copied
- It is brought up to date about ten seconds after a change while Notes & Vault is open, or with
  **Copy to the Cloud Folder Now**
- A file that was changed or put there by someone else is not written over or deleted
- **Stop Copying** leaves the files where they are

### The vault

- The first time, choose a **master password**. You are then shown a **recovery key**, once. Write
  it down: without the password and the key, nobody can open the vault.
- It keeps logins (user name, password, website, one-time code), secure notes, payment cards and
  addresses. The last two are under **Wallet**
- **One-time codes**: paste the key a website shows, or press **From Picture…** for a picture of its QR
  code. In a browser, the extension [reads the code on the page](#passwords-in-browsers)
- **Security Audit** lists passwords that are weak, fair or used twice. It is a rough guess made on
  this computer; nothing is sent anywhere for it.
- **Leaked passwords** are marked there too when Settings › Vault & Privacy › **Check for leaked
  passwords** is on. It is off at first. Aujar then asks [Have I Been
  Pwned](https://haveibeenpwned.com/Passwords) while the window is open, about each password once a
  week. The service gets the first 5 of the 40 digits of the password's hash, which hundreds of
  other passwords share, and your internet address; Aujar compares the rest itself
- While the vault is locked the list cannot show its entries: their names are encrypted too.
- Secrets are hidden while another window has the focus.
- **In browsers** it suggests, fills in and saves passwords: see [below](#passwords-in-browsers).
- **Import**: a CSV exported from a browser or another password manager. Aujar offers to delete that
  file afterwards, because it is not encrypted. **Export** writes such a file, after asking, without
  cards and addresses.
- With a synced vault, update Aujar on every computer before you add a card or an address: an older
  version cannot open a vault that has one.

Lock time and clipboard time are settings: see `[vault]` in [SETTINGS](SETTINGS.md).

#### A PIN

Settings › Vault & Privacy › PIN › **Set…** lets 4 to 7 digits open the vault on this computer.

- It works once the master password was typed since Aujar started. After a restart, of the
  computer or of Aujar, the master password is needed again
- After 5 wrong tries too
- It opens the vault in the window, in the launcher and in browsers. Each computer has its own

### Passwords in browsers

Aujar works as the password manager of Firefox, Chrome, Chromium, Brave, Edge and Vivaldi:

- Click into the field for a user name or password: the logins of that website stand under it. A click,
  or the arrow keys and Enter, fills one in. A field for a one-time code is filled the same way,
  also when it is a row of boxes with one digit each
- Where a new password is asked for it suggests a strong one
- After you sign in with something the vault does not have, it asks whether to save or change it
- **Cards and addresses** stand under the fields of a checkout page; a click fills in the whole form.
  Fields that cannot be seen are left empty. Cards are only filled in over `https`
- Many shops have the card fields in a frame of a payment service. There nothing is offered under the
  field: press the extension's button, choose the card, and look at the name of the website that gets it
- **One-time codes from a QR code**: when a website shows one to scan, press the extension's button and
  **Scan a QR code**. Choose the login, and the first code is filled in. Aujar reads the picture on
  this computer
- The extension's button lists what fits the open page

Nothing is filled in by itself. While the vault is locked the field offers **Unlock Aujar**: type
the master password or the PIN in the extension's own small window, or choose *Unlock in Aujar instead*. Never type
it into a web page. Aujar has to be running.

**To set it up:**

1. Settings › Vault & Privacy › Browsers › **Set Up**, or `aujar browser install`
2. Add the extension to the browser.
   - *Chrome, Chromium, Brave, Edge, Vivaldi*: open `chrome://extensions`, turn on Developer mode,
     choose **Load unpacked** and the folder `~/.local/share/aujar/browser-extension`
   - *Firefox*: open `about:debugging`, **This Firefox**, **Load Temporary Add-on**, and choose
     `~/.local/share/aujar/aujar-passwords.xpi`. It is gone when Firefox closes, see below.
     Opened as a file, Firefox refuses it: "could not be installed because it has not been verified"
3. Click its button in the browser, then **Connect**. Aujar and the browser show a code; allow it if
   they are the same

Turn off the browser's own password manager, or both will offer something.

**To keep it in Firefox**, the file has to be signed by Mozilla, and Aujar's is not yet ([how it is
handed in](../integrations/browser/store/README.md)). Until then, load it again after a restart, or use Firefox Developer Edition or ESR, which can be told to take unsigned
add-ons (`xpinstall.signatures.required` in `about:config`).

A browser from Flatpak cannot start Aujar and so cannot be connected. Firefox from Snap may ask
whether the extension may start a program.

After an update of Aujar, press **Repair** in the settings, reload the extension in the browser
(`chrome://extensions`, the round arrow) and then the open pages.

**Remove…** beside a browser in the settings shuts it out; `aujar browser remove` undoes the set-up.

A login is offered on its own website and its subdomains, never on another one, and not in a frame of
another website. How a browser is let in, and what this cannot protect from, is in the
[threat model](THREAT_MODEL.md).

## Where it is kept

| What | File | Encrypted |
| --- | --- | --- |
| Notes | `~/.local/share/aujar/notes/notes.json` | No |
| Earlier versions of notes | `~/.local/share/aujar/notes/history/` | No |
| Pictures and files in notes | `~/.local/share/aujar/notes/files/` | No |
| Stash | `~/.local/share/aujar/notes/stash.json` | No |
| Which notes are on the desktop, and where | `~/.local/share/aujar/notes/stickies.json` | No |
| Where the window was, and its size | `~/.local/share/aujar/notes/window.json` | No |
| How sync is set up, with its key | `~/.local/share/aujar/notes/sync.json` | No |
| Phones that sync over Wi-Fi, with their keys | `~/.local/share/aujar/notes/wifi.json` | No |
| This computer's keys for syncing directly, and the list of your devices | `~/.local/share/aujar/notes/link.json` | No |
| The copy that goes to your other computers directly | `~/.local/share/aujar/link/` | Yes |
| The sync folder for phones with an older app | `~/.local/share/aujar/phone-sync/` | Yes |
| Vault | `~/.local/share/aujar/vault/vault` | Yes |
| PIN of this computer | `~/.local/share/aujar/vault/pin` | Yes |
| Browsers that were let in (hashes, no keys) | `~/.local/share/aujar/vault/browsers.json` | No |

`%APPDATA%\aujar` on Windows. All are readable only by you. Put private text in the vault: a note
can be moved there with the shield button. Nothing leaves this computer unless you connect a
computer or a phone, or choose a folder, under Settings › Sync, or turn on the check for leaked passwords.

Pictures and files put into a document are copied, up to 100 MB each. A copy that no note and no
earlier version names any more goes when you next delete a note for good, once it is a day old.
Pictures on the web that a pasted text names are fetched once, as you paste, and kept with the note: its
website learns of that, but not when you read the note. In imported notes, and in those you were given, they are
not loaded until you click them.

The entries are encrypted with XChaCha20-Poly1305 under a random key. That key is stored wrapped
twice: by the master password (through Argon2id) and by the recovery key. See the
[threat model](THREAT_MODEL.md) for what this does and does not protect against.
