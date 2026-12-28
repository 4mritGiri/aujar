# Changelog

Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Versioning: [SemVer](https://semver.org/).

## [Unreleased]

### Added
- **Notes: your computers sync directly.** On the same Wi-Fi they need no folder, cloud or account any more: *Add a
  computer* on one, *Join* on the other, and compare six digits. A change is on the others within seconds. A lost
  computer can be removed. Who used a sync folder can move over and keeps everything.
- **Notes: your phone belongs to them too, also while its app is closed.** Scan the code of *Add a phone* once, and it syncs
  with all your computers, in the background as well. It carries notes between computers that never meet. A phone that
  is removed deletes its notes.
- **The phone app has a new icon**: अ in a gear, with a wrench. It fits every launcher's shape, and Android's themed icons.
- **Notes: gather things beside a note.** A shelf next to the text (Alt+G) keeps words, links, pictures and files for it,
  with the web page or folder they are from. Drag them into the text when you need them. It syncs with the note;
  computers and phones that sync have to be updated first.
- **Notes: templates for what you do.** An empty Home asks what you will use it for: student, teacher, business, story
  writer, script writer, anime and manga, or everyday notes. Its 32 templates are there on the computer and the phone.
- **Notes: text at the left, in the middle or at the right.** Paragraphs and headings have *Align*, on the computer
  (also Ctrl+Shift+L, E and R) and on the phone, and a scan puts titles and sums where they are on the paper.
- **Notes & Vault.** A place for quick notes and passwords, in one window with a sidebar, a list
  (rows or cards) and the open item, in light and dark ([guide](docs/NOTES_AND_VAULT.md)).
  Notes have formatting, checklists, tags, colors, reminders, ruled or dotted paper, a sketch
  pad (pen, shapes, arrows, text, PNG export) and `[[links]]` to other items, with a map of them.
  They can be imported from Google Keep. The vault keeps logins, one-time codes and secure notes
  encrypted with a master password; it locks itself when unused, copied passwords leave the
  clipboard after 30 seconds, and weak or reused passwords are listed. Passwords can be imported
  from and exported to CSV. Also: a command palette (Ctrl+K), a password generator, a stash for
  scraps of text, and Shift+Esc to hide everything and lock. In the launcher: `note buy milk`,
  `notes milk`, `pw mail` (the login with its password, strength and one-time code; showing or
  copying them asks for the master password first). In a terminal: `aujar notes`, `aujar vault`.
- **Notes: folders, version history, find and replace, Markdown libraries.** Notes can be put in
  folders, also inside each other, and sorted by last edit, date created or title. Aujar keeps the
  last 20 versions of each note, shows what changed and restores one. Ctrl+H finds and replaces in
  a note, also with regular expressions. Links follow when a note is renamed. A folder of Markdown
  files (Obsidian, Logseq, Typora, iA Writer) can be imported, and all notes exported as one.
  Typewriter mode keeps the written line in the middle. `aujar notes` can now read, search, edit,
  move and restore notes, for scripts and AI agents: it does not overwrite a note that changed
  since it was read, given its revision.
- **Notes: read PDFs, e-books and office files, and edit PDFs, on the computer too.** Open them from a note, the **New**
  menu, by dropping them on the window, or with *Read in Notes* in the launcher. PDFs can be drawn and written on, marked,
  and their pages turned, moved, deleted and put together; e-books keep the place where you stopped. Notes can be saved as
  an e-book.
- **Notes on the phone: a digital copy of the paper.** A scan is now also text: its words, headings, lists and tables are read
  on the phone, in English and Nepali, to copy, change and search; the words in the PDF can be searched too. The scanner has a
  new, calmer design: pages side by side, filters with a preview, a magnifying glass for the corners, and a name
  taken from the paper. The shadow of the phone on the page is not taken for its edge: it goes
  away while you look through the camera, and in the scan. Writing that strong light made pale becomes dark again.
  The bent lines of an open book become level, sums on the paper get no answers, and a page is read in two halves
  at the same time.
- **Notes on the phone: tables of a scan are whole, and their totals are checked.** The lines of a table are taken away
  before its words are read, so no number is lost beside them; a head of several lines, groups of rows and columns of
  numbers stay in one table, and what was passed over is read once more. Below each table it says whether its sums fit,
  down the columns and from one column to the next. One that does not is marked, with the number that would fit: a tap
  changes it. The dark line at the fold of a book goes from the page.
- **Notes on the phone: words of a scan are read by small neural networks.** They read numbers and Latin letters much better
  than Tesseract did, above all on dark or blurred photos: 119 of 145 numbers on the worst ones instead of 6. They are 9 MB, run
  on the phone itself, also on a slow one, and in the browser ([more](modules/ocr/models/README.md)). Nepali words are still
  read by Tesseract, its numbers by a small network of our own (0.2 MB), which had all 33 numbers of a printed page right where
  Tesseract had 14; words that only one of the two has seen stay. A comma that was not read is put back into its number, and a
  picture of a page without a table around it is no longer cut to its text. A column whose commas were
  read as dots is written like the rest of its table. Numbers in Devanagari digits are no longer taken for Latin ones, and one
  that is not read surely is left out. The total check knows results such as a profit, leaves out columns of
  note numbers, and says nothing where several numbers were not read. A photo of a book with a pale fold ends at the fold.
- **Scanned tables are straight.** The lines of a table show how a page is bent near the fold of a book: the page is
  moved until they are level, and lines of writing that are bent are followed when they are read. Percentages keep their
  dot and have one sign. A picture of a page that was scanned before is taken whole.
- **Notes on the phone: cards are sheets of paper.** An index card for a document, a notebook page for Markdown, squared
  paper for a database and dotted paper for a board, in the color of the note, with a pin when it is pinned. They lie close
  together, and the title is beside the buttons, so more notes are in sight.
- **Notes on the phone: a camera of its own for scans.** It shows the edges and corners of the paper live, takes the photo by
  itself when the paper is held still and the writing is sharp, puts both sides of an ID card on one page, and reads QR codes: links, Wi-Fi, contacts.
  A hand that shakes a little or a slow phone no longer keeps it from taking the photo. It has zoom buttons, makes the paper
  sharp by itself when it is not, tells the edge of a hard shadow and the fold of a book from the edge of the page, keeps to the page it has found, shows the paper white and without shadows in the moving picture itself, cleans the fold and the edges of a page in the photo, finds a page also when the chosen shape shows only a part of it, zooms with two fingers, a button or a wheel on every phone, has a picture of 4:3, 16:9, 1:1 or the whole screen, from side to side, says when a page does not fit the picture, uses the largest photo the phone can bear and does not wait for a slow camera, keeps thin lines such as a minus, and shows the page becoming straight.
- **Notes on the phone: an eraser and all pages of a scan.** Draw over a finger or a stain and it becomes paper. A tap on
  "1 of 3" shows all pages; hold one to move it.
  Swiping between pages and scrolling their text no longer stops or jumps back while other pages are still being read.
  The outline follows the next page at once while the last photo is still being made, and one page is not taken twice.
- **Notes on the phone: scans that are sorted.** A receipt, invoice, bill, certificate, ID, assignment or contract gets a
  label. The shop, day and sum of a receipt go into a database *Expenses*. Before it is saved, a scan that you
  have already is named, and a bill with a Nepali date gets the right day. Also *Settings › Find duplicates* shows notes that say the same.
- **Notes on the phone: new lists.** Notes are together by day, each in a row of the same height with its picture or a colored
  icon, the time at the side, and its folder and labels small. Reminders are in the order they come. The settings look the same.
- **Notes on the phone: a calendar and templates.** The calendar shows what was made, changed or is to be remembered on a day,
  with a journal for each day. The dimmed days of the months beside it lead there. It shows the Nepali calendar (Bikram Sambat) as well, from `npdatetime`, with
  both dates on each day: by itself in Nepal, and anywhere with *Settings › Calendar shows*. *From a template* has a meeting, study notes and the daily journal, beside your own.
- **Notes for Android: a lock.** *Settings › Lock the app* asks for the fingerprint or the PIN of the phone when Aujar opens or was
  away for half a minute. A quick note can lie on the home screen, and a note or scan can be handed to a translation app.
- **Notes on the web, on a computer.** In a wide window the page has a sidebar with the folders, a command palette (Ctrl+K),
  shortcuts, menus at the mouse, and notes and files to drag. The demo folders can be added there and on the phone.
  Two tabs no longer write over each other's notes.
- **Notes: a window as small as a phone.** In a narrow window there is one thing at a time, and the sidebar lies over it.
- **Notes on the phone: folders like on the computer**, with their newest notes looking out.
- **Notes: select many at once, on the cards and in the sidebar.** *Select* (or Shift+click on a card) puts a circle on
  every folder and note, with the count at the top and Duplicate, Move to, Pin and Delete for all of them. A button for a
  new folder is beside the one for the sidebar, while that is shown.
- **Notes: sync a phone over the same Wi-Fi.** *Settings › Sync › Connect a phone* shows a QR code; the Android app scans it,
  and from then on both have the same notes, without an account, a cloud or another program. The code works once, all of
  it is encrypted, and each phone can be disconnected. Aujar listens on the network only while there is such a phone.
  What is written away from the computer goes along later. The Android app has the internet permission for this, and
  uses it for addresses on the same network only.
- **Notes on the phone: PDFs, e-books, office files and a scanner.** The phone app and page open PDF, EPUB, Word, Excel,
  PowerPoint, OpenDocument, Markdown, CSV and pictures. PDFs can be drawn and written on, marked, and their pages turned,
  moved, deleted and put together from several files. *Scan paper* finds the paper in photos, makes it straight and clean,
  and makes one PDF of the pages. Notes can be printed and saved as PDF or e-book. The Android app opens files that other
  apps share.
- **Notes: documents, databases, boards and a Home.** Beside Markdown notes there are now
  documents (pages of blocks with a `/` menu, tables, callouts, colored code, pictures, an outline
  and drag to reorder), databases (table, columns and gallery views with filters, sorting,
  grouping and CSV export) and boards (shapes, arrows that follow, drawing and sticky notes, in
  Excalidraw's format, with PNG export). The window opens on Home, where
  folders show the newest note in them, with a menu to rename, duplicate, move, pin, delete or
  save one as a template, and notes are cards to drag between folders. Several views and notes can
  be open in tabs.
- **Notes: formulas, comments, locks, a picture viewer and demo folders.** Equations are drawn as
  formulas, on their own and inside a sentence. A note's … menu has page width and indents, reading
  mode, typewriter mode, paragraph focus, a marked place, copy and export, document information and
  comments. Notes and folders can be locked against mistakes. A click on a picture shows it over
  the whole window, to zoom, turn, copy, save, and edit with the snipping tool's editor. A folder's …
  menu picks many things at once, shows all its pictures and files, takes it out of the sidebar,
  and keeps a one-way Markdown copy in a cloud folder. Sixteen demo folders can be added to look
  around in.
- **Notes: settings, a folder tree and folders that open.** Settings, over the vault's lock in the
  sidebar (Ctrl+,), has what the window opens on, its theme, the kind and width of new notes, the
  writing modes, instructions for AI agents, the shortcuts, the cloud copy, the vault's times, the
  Trash, this changelog and where files are kept. A folder in the sidebar opens to the folders and
  notes in it, with **…** and **+** under the mouse. The pages of a folder on Home come out of it
  under the mouse. Ctrl+Alt+B slides the sidebar in and out (Ctrl+\ still does).
- **Notes: split windows, tabs to drag, and more tools in documents.** A tab can be dragged, pinned,
  dropped at any side of the window or of a part of it to split that, as often as there is room,
  or opened in its own window. The menu of a card (**…** or a right click) also has Open to the
  Side, Comments and an order for that folder alone, and Move to asks for the place in a window
  with a search and the folder tree. A folder opens under the mouse. Documents have a
  menu on each block, a panel for find and replace, an outline, tools over a picture, and tools for
  the picked columns, rows and cells of a table.
- **Notes: boards like Excalidraw's.** Things look drawn by hand and can be turned, grouped, flipped,
  lined up, locked and linked. New: frames, pictures, draw to shape, bucket, lasso, laser pointer, a
  library, find on the board, flowcharts from Mermaid text and with Ctrl+arrow keys, snapping and a
  grid, zen and view mode, a command palette, and export as PNG, SVG or `.excalidraw`.
- **Notes: sums with answers, in the text and in tables.** Type `240 * 1.13 =` in a note and the
  answer stands behind it; Tab or Enter writes it in. Lines give names (`rent = 25000`) that lines
  below use, and answers follow when a name changes. It knows percentages (`13% on 500`), units
  (`5 km in mi`), roots, trigonometry and `sum` or `total` of the lines above. A table cell takes
  `=Qty * Price`, `=B2 * C3` or `=sum`, also from the new Σ menu over picked cells. The calculator
  button over a note has Insert Results, Suggest Results and Off, the decimals, and 12,50,000 grouping.
- **Notes: sums on boards.** The same in the texts, shapes and sticky notes of a board, which share
  their names wherever they stand. Written answers follow there too.
- **Notes: logos, sketches and portraits on boards.** Polygons, stars and gears, shapes closed point by point, gradients,
  and shapes that are joined or cut out of each other; six brushes from ink to soft shade; a pencil drawing from a photo.
  *Remove background* leaves only what a picture is of, on this computer, without internet.
- **Notes: pictures in grids, beside the text, in front of it or behind it, and columns as in a newspaper.** *Arrange*, in
  the menu of a block and over a picture, does it; pictures pasted together from ChatGPT come as a grid.
- **Notes: a web embed on a board shows the page itself**, to scroll, click and type in after a double-click. It
  needs Chrome, Chromium, Brave or Edge, and has a browser profile of its own.
- **Sticky notes on the desktop.** Super+Shift+N (Ctrl+Option+N on macOS) opens a small note from
  anywhere, and offers the text you have selected (Linux). Any document or Markdown note can be put
  on the desktop from its … menu. They have colors, reminders, checklists and sums, stay above
  other windows if you want, and come back in place when Aujar starts. Also `aujar notes new`.
- **Notes: the same on all your computers.** Settings › Sync keeps notes, pictures, folders and
  reminders the same on several computers, through any folder that Syncthing, Dropbox, Google Drive,
  Nextcloud or a USB stick carries between them. No server or account; what is in the folder is
  encrypted with a password of its own. Changes made apart are put together, and where that cannot be
  done both versions are kept. Also `aujar notes sync`.
  A QR code connects the next computer without typing the password. The vault can go along too, if
  you turn that on: it stays encrypted with the master password, and changes made on two computers
  are put together once it is unlocked.
- **Passwords in browsers.** Firefox, Chrome, Chromium, Brave, Edge and Vivaldi can use the vault as
  their password manager: logins are suggested under the fields of their website, one-time codes too, a
  strong password where a new one is asked for, and new or changed ones can be saved. Set it up in
  Settings › Vault & Privacy, or with `aujar browser install`; each browser is let in once, by
  comparing a code. The vault can be unlocked from there, in the extension's own window. Codes also go
  into rows of boxes with one digit each. Firefox keeps the extension only until it is closed, unless it is signed by Mozilla.
- **Notes on your phone.** An Android app (`just android`) and a web page with the notes in full: documents
  with tables, sums, equations, graphs and comments, databases, boards, drawings, pictures from the
  camera, folders, templates, earlier versions and reminders. They sync through the folder of your
  computers, or stay on the phone alone. No server.
  An iPhone can only read. The vault is not on it. Four designs to choose from (Aujar,
  Colorful, Paper, Glass), each in light and dark.
- **Vault: cards and addresses.** They are kept beside the logins, under Wallet, and filled in on
  checkout pages, also in the frames of payment services after naming whose they are. `pw card` finds
  them. Update every computer that syncs the vault before adding one: older versions cannot open it.
- **Vault: a PIN.** After the master password was typed once, 4 to 7 digits open the vault, in Aujar and in
  browsers, until Aujar or the computer is started again or 5 tries were wrong.
- **Vault: one-time codes from a QR code.** The browser extension reads the code a website shows, keeps
  it in the login you choose and fills in the first one. A picture of a code works in Aujar too.
- **Vault: leaked passwords.** If you turn it on, the Security Audit also marks passwords that are in known
  leaks. Have I Been Pwned gets the first 5 of the 40 digits of each password's hash, nothing more.
- **Notes: graphs of equations.** `/graph` in a document draws `y = x^2`, `x^2 + y^2 = 9`, points and
  more, with names from the sums above. Drag to move, Ctrl+wheel to zoom, and read the values under
  the mouse. Equations and lines like `y = x^2` offer to be drawn.
- **Notes & Vault opens where it was.** The window keeps its size and place (on Wayland the place only
  on GNOME, with Aujar's extension).
- **Google Keep: pictures, drawings and recordings come along.** They stand over the text of their
  note. Import the same Takeout folder again to give them to notes imported before. An export in
  several parts can be imported at once.
- **Notes: pictures on cards.** A note with a picture shows it on its card, and small in lists.
- **Reminders that repeat and can be put off.** `every day 9am`, `every mon, wed 18:00`,
  `every 2 weeks`, or Daily to Yearly for a time that is set. The notification has Done, In 10
  minutes and In 1 hour on Linux; on Windows and macOS the note comes up on the desktop with them.
  A reminder stays with its note until it is answered, so one you missed is not lost.
- **Notes: comments beside the text.** A comment stands next to its words, which are underlined, in
  documents and Markdown notes. It can be answered, edited, resolved and shown again, and take an
  emoji. Replies made on two computers are put together.
- **Notes: right-click menus.** On text: cut, copy, paste, paste as plain text, comment, insert, turn
  into and move. In tables: insert and delete rows and columns, wrap lines, clear.
- **Notes: Word documents and CSV.** New › Import opens Markdown files, folders, other apps' notes,
  `.docx` files (text, lists, links and tables, without pictures) and CSV files as databases.
- **Notes: clearer menus, tooltips and questions.** The New menu is in groups, with templates and
  imports at its side. Tooltips show the shortcut or the Markdown for a button. Questions have
  a title and say what happens, and only a loss is red. Settings has new Sync and About pages;
  About can add a short guide to your notes. Ctrl+Shift+X strikes through.
- **Notes: pictures and the block menu.** One click on a picture in a document picks it, the next
  one shows it large. The menu left of a block begins with signs for what it can turn into, and has
  Comment. Fixed: 25% to 100% did nothing for a picture whose file has another format than its name says.
- **Change the global shortcuts in Settings.** Settings › General › Global shortcuts lists the
  launcher, Snip, Text Extractor, Screen Ruler, clipboard history and Color Picker keys: click
  Change and press the new keys. Keys another Aujar shortcut already uses, or that would fire
  while typing, are refused. On Windows and macOS the daemon lets go of the old keys and binds
  the new ones within a few seconds, without a restart, and the row says whether it worked;
  on GNOME the keys become its custom shortcut. The same row (Change, plus Check or Assign)
  is on the Text Extractor, Snip, Color Picker and Clipboard pages. The launcher's keys are a
  setting now (`appearance.launcher_shortcut`).
- **Nepali words misread as English letters are read again.** When Text Extractor reads
  English and Nepali together, Tesseract sometimes turns a Nepali word into Latin letters
  (`बैंक:` as `adm:`, `जम्मा` as `OFT`), often a label alone on its line. Now every Latin word
  it was unsure of, in a picture with Nepali in it, is read again on its own in English and in
  Nepali, and the Nepali reading is kept when it is clearly the better one. Pictures with no
  Nepali in them are not touched, and take no longer.
- **Settings › Storage.** Shows what Aujar keeps on this computer and how much room it takes,
  with the total in the sidebar. Caches (file previews, document pages, NEPSE documents,
  calendar months, exchange rates, app icons) can be deleted one by one or all at once with
  Clean caches; Aujar makes them again when needed. The clipboard history (pinned entries
  stay), launch history, picked colors and logs (Aujar's, backups', the Mouse Borders audit
  log) can be cleared too. Every Delete, Clear and Clean asks first. Settings, keys and
  Aujar's own records are shown, with Open, but never deleted there. Only Aujar's own folders
  are touched, and links are removed without following them.
- **Long lists load as you scroll.** A folder, the Files view and the Applications list show
  their first 100 rows at once and load the next 100 whenever you scroll (or move the
  selection) near the end, keeping your place; a line at the bottom says more is coming.
  Folders and file listings used to stop at 40 rows, and every search at 200; a listing now
  grows to 2,000. Only the rows asked for are read from the disk, so a big folder opens as
  fast as a small one.
- **SVG previews.** SVG (and `.svgz`) files now show the drawing in the launcher's preview, with
  its size, and as their own icon in file lists and the grid. They are drawn sharp at the
  preview's size, small icons included, on a transparent background, and cached like other
  previews. Uses the SVG renderer the UI already had, so nothing new is installed.
- **Screen Ruler shortcut.** Ctrl+Shift+Super+M (Ctrl+Shift+M on macOS) opens the ruler;
  `snip.ruler_shortcut` changes it and `aujar ruler shortcut-install` sets it up on GNOME.
- **Text Extractor reads Nepali and English together.** The new default language, Auto, reads
  both at once (Tesseract `eng+nep`), so mixed screens come out whole, including in Snip's OCR
  Text tab and Auto-Redact. Without Nepali data it reads English as before, and Settings ›
  Text Extractor, `aujar setup` and `aujar doctor` say how to add Nepali. Settings files still
  on the old English-only default move to Auto once; choosing English alone afterwards stays.
  The `.deb` and `.rpm` now install Tesseract with English and Nepali by default (recommended
  packages), and Windows and macOS find Tesseract in Program Files or Homebrew without `PATH`.
- **Emoji and symbol picker.** Type `:fire`, `emoji heart` or `symbol arrow` in the launcher;
  Enter copies the character. All of Unicode 16's emoji plus arrows, math, currency, keyboard
  keys and Greek letters are built in, with everyday words (`lol`, `ok`, `tick`, `nepal`), so
  nothing is downloaded. Settings › Search plugins › Emoji & symbols turns it off.
- **Snippets.** Save text under a keyword in Settings › Search plugins › Snippets, then type
  `;keyword` in the launcher to copy it. `{date}`, `{time}`, `{datetime}`, `{year}`, `{bs}`
  (today's Nepali date) and `{clipboard}` are filled in when it is copied; `\n` in the editor
  is a new line.
- **Timers.** `timer 5m tea`, `timer 1h30m`, `pomodoro` in the launcher, or `aujar timer start
  5m tea`. A notification (with a sound) when the time is up, on Linux, Windows and macOS.
  Typing `timer` lists the running ones with the time left; Enter cancels one. `aujar timer
  list` and `aujar timer cancel <id|all>` do the same from a terminal.
- **Screen Ruler.** `ruler` in the launcher, or `aujar ruler`, freezes the screen and measures
  it in pixels: the distance between the edges around the pointer (across, up-down or both),
  or a box you drag. Click or Ctrl+C copies the measurement (`120 × 32`). `+`/`-` change how
  different a color must be to count as an edge, and the arrow keys move one pixel.
- **Aujar Snip: line, ellipse and magnify tools, and mark sizes.** Magnify enlarges what is in
  the middle of a box you drag, in place. Thin, Medium and Thick (the dots in the left rail,
  or `[` and `]`) set the width of new marks and the size of new text and steps. The tool keys
  are now 1 to 9 in the order shown, 0 for Hide and C for Crop.
- **Install and open: nothing to type, on every platform.** Aujar checks and finishes its own
  setup: start at login, the daemon and launcher running, the GNOME extension and shortcuts,
  and the screenshot permission. It also diagnoses what it cannot fix (a system permission, an
  app run from its disk image), and the launcher shows that. The packages and the app run it
  as `aujar setup --auto`; `aujar setup` prints the same checks.
  - **Linux** (`.deb`, `.rpm`, Arch): installing starts Aujar for everyone logged in, and
    `/etc/xdg/autostart/aujar-setup.desktop` does it at every login, on any desktop, with or
    without systemd. Upgrades restart it, and removing it stops it. Before, you had to run
    `systemctl --user enable --now …` and `aujar gnome-extension install`, and an upgrade
    disabled the services. The applications menu entry opens the launcher, starting Aujar if
    needed.
  - **Windows:** `aujar-<version>-windows-x86_64-setup.exe`, a normal installer (Inno Setup):
    per user, no administrator rights, Start Menu, `PATH`, opening at login (a box you can
    untick), uninstall from Settings > Apps. CI installs it, runs `aujar setup` and uninstalls
    it on every push.
  - **macOS:** `aujar-<version>-macos-<arch>.dmg`. Drag Aujar to Applications and open it.
    It opens at login from then on, and the Accessibility prompt comes up by itself. The
    release is not notarised, so the first open needs one click on **Open Anyway**.
- **The launcher starts the daemon on Windows and macOS.** There is no systemd there, so the
  UI starts the `aujar daemon` beside it when none answers. Opening Aujar from the Start Menu
  or Applications is all it takes.
- **`aujar autostart enable|disable`:** opens Aujar at login. Windows uses a Run key value,
  macOS a LaunchAgent, and Linux the packaged systemd user units. `disable` is remembered, so
  the automatic setup never turns it back on.
- **Windows and macOS: applications in the launcher.** Windows lists the Start Menu's shortcuts
  (yours and everyone's; uninstallers, help links and Startup items left out) and opens them as
  the Start Menu does; macOS lists the `.app` bundles in the Applications folders and opens
  them with `open -a`, filed under the App Store category. Icons are made once in the
  background (PowerShell on Windows, `sips` on macOS) and kept in Aujar's state folder.
- **Windows and macOS: every global shortcut.** The daemon now also binds the clipboard history
  and color picker keys there (GNOME gets them as custom shortcuts). macOS defaults avoid the
  system's own keys: the launcher is Option+Space (Ctrl+Option+Space is "next input source"),
  the clipboard Ctrl+Shift+V and the color picker Ctrl+Shift+C.
- **Windows and macOS: Awake.** Windows keeps the computer (and the screen, if chosen) awake with
  `SetThreadExecutionState`, macOS with `caffeinate`; both end with the daemon, so a crash never
  leaves the computer unable to sleep. "While these apps are open" sees your programs there too.
- **Windows and macOS: clipboard history follows every copy.** A watcher polls the system's
  change counter and reads only new copies; copies a password manager marks as secret
  (`ExcludeClipboardContentFromMonitorProcessing` on Windows, `org.nspasteboard.ConcealedType`
  on macOS) are never recorded. The capture when the launcher opens, which could not tell those
  apart, is now Linux-only.
- **Windows and macOS: the color picker.** It opens Aujar Snip's frozen screen with the Color
  tool (and its magnifier); the picked color is copied, remembered and shown in the editor as on
  Linux.
- **Windows and macOS: window switching** (`< name`). All application windows, minimized ones
  and other Spaces included, from the system's window list; Enter brings one to the front.
- **Windows and macOS: network locations.** Windows opens `smb://` (and WebDAV) addresses as
  `\\server\share` paths and lists `net use` connections; macOS has Finder mount the address and
  browses it under `/Volumes`. Protocols the system cannot open by itself are not offered.
- **Windows and macOS: system actions.** Lock, Sleep, Restart, Shut Down, Log Out, Dark and
  Light Mode and Settings use each system's own tools (on macOS also Mute).
- **Network locations:** type a server address (`smb://`, `sftp://` or `ssh://`, `ftp://`,
  `ftps://`, `nfs://`, `afp://`, `dav://`, `davs://`) and Enter connects to it through the
  desktop's gvfs and browses it right in the launcher. `network` or `server` lists those
  addresses and the locations connected now. A server that wants a password opens in the file
  manager, which asks for it; Shift+Enter always opens it there. Needs `gio` and gvfs (on GNOME,
  `libglib2.0-bin` and `gvfs-backends`); nothing new is linked into Aujar.
- **Network in the Files view:** a Network chip next to Folders opens a page of file servers:
  the address you are typing, the locations connected now, your recent servers, and one tile per
  protocol (Samba, SSH, FTP, NFS, AppleTalk, WebDAV) that starts the address for you. Backspace
  inside a server comes back to the page.
- **Clipboard history asks first:** the first time the clipboard view opens, "Allow Clipboard
  History?" explains what is kept and offers Not Now (Esc) or Allow (Enter). Nothing is
  recorded until you allow it; if you already have a saved history, it counts as allowed and
  you are not asked. The answer is `clipboard.allowed` in the settings, and Settings › History ›
  "Record what you copy" changes it later.
- **Folders say how many items they hold:** "8 items" under each folder's tile and in its row,
  as in the file manager (not on network locations, where counting would be slow).
- **A file manager's actions on files and folders** (right-click or Ctrl+K):
  - **Open in Terminal** (Ctrl+.): the folder, or a file's folder, in your terminal. Linux uses
    `$TERMINAL`, then your desktop's own (GNOME Console, Ptyxis, GNOME Terminal, Konsole,
    Xfce Terminal, …). Windows uses Windows Terminal, else PowerShell; macOS uses Terminal.
    On an ssh:// server it opens an `ssh` session.
  - **Cut** (Ctrl+X), **Copy** (Ctrl+C) and **Paste** (Ctrl+V in a folder, or **Paste Into
    Folder**). Copied files also go on the system clipboard, so Files, Explorer and Finder can
    paste them, and files copied there paste into Aujar. **Copy Path** moved to Ctrl+Shift+C.
  - **Rename…** (F2; type the name in the search field, Enter renames), **Duplicate**
    (Ctrl+D), **New Folder** (Ctrl+Shift+N), **Compress to ZIP**, **Extract Here**,
    **Properties** (Alt+Enter, the file manager's own window) and **Delete Permanently**
    (Shift+Delete, after asking).
  - Nothing is overwritten: a name that is taken becomes "name (copy)", "name (copy 2)", ….
- **ssh:// on the Network page,** as its own tile next to SFTP. On Linux it connects through
  gvfs like the file manager does; on Windows and macOS it opens an `ssh` session in the
  terminal.
- **Icon style: System or Aujar** (Settings › Appearance). With System (the default), the
  desktop's icon theme draws folders, file types, servers, the terminal, the calculator and
  more. Aujar's own icon is used wherever the theme has none (and on Windows and macOS, which
  have no icon theme). With Aujar, Aujar's own icons are used everywhere. `appearance.icons`
  in the settings.

### Fixed
- **Notes: pictures in pasted Markdown show.** Only their names did. Those on the web are fetched once, as you paste, and
  kept with the note; also those in a sentence, a badge, an HTML `<img>` tag or written out as `data:`, and links to a picture that stand alone,
  as ChatGPT copies them. In notes you
  have already, click the picture to load it.
- **Copied pictures came out empty in other programs on Linux.** A snip, a picture from the clipboard
  history or one from a note was only on the clipboard for Aujar itself. Other programs now get it.
- **Words in SVG previews.** On a system without Arial (most Linux ones) the text in an SVG picture
  was left out of its preview. It is drawn with a font that is there.
- **Windows: clicking in the Applications grid crashed the launcher** ("attempt to subtract
  with overflow" in `launcher_view.rs`) when the first tile was selected.
- **Windows: no console window,** test builds included, and none flashing up when Aujar runs
  a helper (opening a file, the Recycle Bin). The log is in `%LOCALAPPDATA%\Aujar\logs`.
- **Windows and macOS: "Assign shortcut" ran GNOME's `gsettings`** and failed. There, the
  daemon binds the Color Picker and Text Extractor keys itself, so the button is now **Check
  shortcut**: it says whether the key is active, or why not (another program owns it, macOS
  Accessibility not allowed yet).
- **Windows: "Aujar command not found beside the UI"**: Settings looked for `aujar` instead of
  `aujar.exe`.
- **Windows and macOS: thumbnails were cached under `C:\tmp`** (there is no `HOME` on
  Windows); they now go in Aujar's own folder.

### Changed
- **Dependencies updated:** every crate to its latest compatible release (156 in
  `Cargo.lock`); tiny-skia 0.12, png 0.18 and if-addrs 0.16; windows-sys 0.61, the version
  GPUI already uses, instead of 0.59; the GitHub release and CodeQL actions. ashpd, zbus and
  x11rb stay on the versions GPUI 0.3.0 (the latest) uses, so they are built once.
- **Opening Aujar shows the launcher.** It used to start with no window
  and no Dock icon, so opening it seemed to do nothing until the shortcut worked. Opening it
  again while it runs also shows the launcher. At login (`aujar autostart`) it starts with
  `--background` and stays out of sight.
- **macOS asks for Accessibility itself** and binds the shortcuts as soon as you allow it: no
  restart needed. Before, Aujar was not even listed under Accessibility.
- **Hints fit the platform:** "daemon not running", "UI not running" and restart advice no
  longer tell Windows and macOS users to use `systemctl`. `aujar doctor` on macOS names the
  Screen Recording permission.
- **Windows: the launcher opens no console window,** and a second copy exits instead of
  answering every shortcut too (as on Linux and macOS).
- **Windows and macOS: the daemon and the UI write a log file,** since nothing shows their
  output there: `logs/` in Aujar's state folder (`%LOCALAPPDATA%\Aujar`,
  `~/Library/Application Support/Aujar`). `AUJAR_LOG_FILE=0` turns it off. `aujar platform`
  now reports the launcher, clipboard history, the colour picker, the text extractor, Awake and
  window switching as partial there instead of planned, and Awake on Linux too.
- **One daemon on every platform.** Windows used a cut-down daemon that answered only a few
  requests (no search, no launching); it now runs the same daemon as Linux and macOS, over a
  named pipe instead of a Unix socket. Launched apps get no console window and outlive the
  daemon. This also fixes the macOS daemon failing at start: it looked for `/proc/self`, which
  macOS does not have.
- **Every user has their own daemon address:** `\\.\pipe\aujar-<user>` on Windows and the private
  `$TMPDIR` on macOS (both used to be shared by everyone on the computer). The `aujar` command
  and the UI now find it the same way.
- **Links open on every platform:** weather, dictionary, stocks, sports, NEPSE and file results
  use `open` on macOS and `explorer.exe` on Windows instead of `xdg-open`.
- **A calmer look throughout:** the selected result is a soft tint with no outline, like the
  grid's tiles; the chips under the search bar (All, Applications, Files, file types,
  categories) are quiet text until chosen; notices sit in a soft panel with an icon, and
  problems in a red-tinted one.
- **The Applications grid looks like Spotlight's:** the apps you open most form the top row,
  with a hairline under them and then all your apps (no headers). Rows hold as many tiles as the
  card's width fits (4 to 8, 7 at the default width) instead of always 5. Icons are bigger, the
  selected tile gets a soft tint with no outline, and the category chips are plain text. The
  Files and Network grids share the new tiles. Up and Down keep their column when they cross
  from one section into the next.
- **The results card fits its contents:** a folder with one row of tiles, or a few results, gets
  a short card instead of the full height with empty space below. The height setting (drag the
  card's bottom edge) is the most it grows; a card with a preview keeps the full height. It
  settles once per set of results, so moving the mouse over the rows never resizes it.
- **"..." moved to the footer,** at the right next to Actions; the search bar keeps only the
  search and the view buttons. (Tips: F1; Settings: the gear.)
- **Folders look like they do in the file manager:** their icons come from your icon theme
  (WhiteSur's blue folders, Yaru's orange ones), with the theme's own icons for Documents,
  Downloads, Music, Pictures, Videos, the home folder and network locations.

## [0.2.1] - 2026-12-20

### Added
- **Select and edit text in the preview:** a clipboard entry's text and its name can be edited
  in place (saved as you type); a text file's lines can be selected and copied. Mouse drag,
  double-click (word), triple-click (line), Shift+arrows, Ctrl+A/C. A copy button sits in the
  corner of every text box.
- **Find in the preview (Ctrl+F):** highlights every match with "3 of 12", Enter or Down for the
  next, Up for the previous.
- **PDFs and pictures as text:** "Pages | Text" (or "Picture | Text") shows the text layer, or
  OCR for a scan or picture, to select and search.
- **Edit in Snip:** a picture file or a copied picture opens in the Snip editor (preview button
  and Ctrl+K).
- **Browse folders in the launcher:** Enter or a double-click on a folder shows its contents
  (folders first, A to Z), with the folder as a token in the search bar; type to narrow it.
  Backspace in the empty field, Alt+Up or a click on the token goes up a level.
- **Open With** (right-click a file or folder, Linux): the applications that open it, the
  default first. **Open in File Manager** (Shift+Enter) for folders.
- **Move to Trash** (Delete or the red menu item) for files and folders, after asking.
- **Every settings page from the search field:** `android`, `adb`, `appearance`, `patro`... open
  that page in the launcher.
- **Remove several clipboard entries at once:** Ctrl+click or Shift+click rows (or the Select
  button, or Shift+Up/Down), then Delete or the red button; it asks first.
- **Release tasks:** `just publish-dry` shows what a release would be and whether it can run
  (CI on master, the tag, the changelog); `just publish` checks the same before starting;
  `just publish-clean vX.Y.Z` deletes a tag that has no release; `just publish-status`.

### Changed
- **One click selects, a double-click opens** (rows and tiles), like Finder and Spotlight; the
  preview follows the click.
- **Results no longer show files that have been deleted or moved** since the last index.
- **Clipboard rows have Pin, Copy and Remove buttons** on hover and on the selected row; a
  pinned entry keeps its lit pin in view, and Remove (red) asks first.
- **A calmer, macOS-style launcher:** the search field, results and footer are now one graphite
  panel with hairline dividers; the selected row is a soft accent tint instead of a solid block;
  the toolbar buttons step aside while you type; the footer shows just what Enter does and
  *Actions Ctrl+K*, with at most two other hints; text uses Inter when it is installed.
- **New app icon:** the hexagon logo (`assets/logo.png`), with a transparent background, in
  every package and at the top of the README.

### Fixed
- **Clipboard history missed copies on GNOME:** the Aujar Shell extension answers only Aujar's
  UI, but the UI asked it through `busctl`, so it was always refused and copies (Ctrl+C,
  Ctrl+Shift+C in a terminal, a menu's Copy) never arrived. The UI now asks it directly. Opening
  the launcher no longer reads a stale clipboard (GNOME only lets a focused window read it) and
  moves an old entry back to the top. An open clipboard view shows new copies at once, and copies
  made just after the screen lock are no longer lost. Run `aujar gnome-extension install` once
  after updating.
- **Empty band above pictures and PDF pages in the preview:** a picture at the pane's width was
  laid out at its full pixel height. It now takes exactly the height its proportions need.
- **Aujar's dock icon was a generic gear:** the local install wrote `TryExec=aujar`, and GNOME
  Shell's PATH has no `~/.local/bin`, so it ignored the whole desktop file. Exec and TryExec now
  name the full path; run `scripts/install-local.sh` again.
- **Releases never published:** the Mac builds asked for build machines GitHub has retired
  (`macos-13`, `macos-14`), so the run waited a day and was cancelled before uploading anything.
  Both Macs now build on `macos-latest` (Intel cross-compiled), every job has a time limit, and
  a tag whose run failed can be published again with `just publish-tag vX.Y.Z`.
- **The release step failed after every build passed:** Mouse Borders left its staging folders
  among the files to publish, and the checksums stopped at them. Only the archives are published
  now, and `SHA256SUMS` no longer lists itself, so `sha256sum -c SHA256SUMS` checks clean.
- **Windows: `~` in folder roots, and the home folder in the Trash:** Windows has `USERPROFILE`,
  not `HOME`, so `~` roots were dropped, folders were not shown as `~/...`, and the home folder was
  not protected from Move to Trash. Both the launcher and the UI now use the platform's home.

## [0.2.0] - 2026-12-15

First pre-release for testers. Linux (tested on GNOME 50, Wayland); on Windows and macOS only
Mouse Borders.

### Added
- **An app icon** (`aujar`, 256, 128 and 48 px) in the `.deb`, `.rpm`, Arch package and
  `scripts/install-local.sh`, so Aujar no longer shows a generic icon in the app grid.
- **Asking before deleting.** Every delete asks first, naming what goes: a red bar in the
  launcher (Enter deletes, Esc keeps), Cancel / Delete in Settings, a second click in the color
  editor and the top-bar calendar. Delete buttons are red. Deleting marks in the snip editor
  does not ask, since Ctrl+Z brings them back.
- **Releases bump their own version.** `just publish minor` (or Actions > Release > Run
  workflow, with patch, minor or major) works out the next version, writes it everywhere
  (`scripts/set-version.sh`), dates this file's section, commits, tags, builds the packages and
  publishes the pre-release, once master's CI has passed. Releases before v1.0 are marked as
  pre-releases and their notes come from this file.

### Changed
- **The UI now runs on Zed's official GPUI 0.3.0** (`gpui` / `gpui_platform` from crates.io, <https://gpui.rs>) instead of the third-party `gpui-pre 0.3.3` snapshot, so no unofficial crates remain in the UI's dependency tree. The vendored Linux crate is now `third_party/gpui_platform_linux` 0.3.0 with the same `AUJAR PATCH` (fullscreen on a chosen monitor, for snip on several screens); the stale `apps/aujar-ui/Cargo.lock` is gone (the root lock covers the UI). GPUI 0.3 opens windows asynchronously: the new `window_open::open_window_then` waits for the window and hands back its handle; the launcher remembers that it is opening, so a second toggle, "show settings" or "hide" arriving meanwhile is queued for the new window instead of opening another one or being lost. Snip overlays, the color editor, snip results and pins open the same way. Scroll handlers use the renamed `ScrollEvent` / `on_scroll`.
- **Settings now open inside the launcher; the separate settings window is gone.** Ctrl+, (again to go back), the new gear button, "..." → Settings, `aujar settings` and `aujar launcher settings` swap the results for a settings panel: chips for All / Workspace / Utilities / Network / Data, a sidebar grouped into Workspace, Utilities & Network and Data & Resilience with each page's current value (`720px`, `14/17`, `HEX`, `Subnet`, `3 jobs`), and the page on the right under its heading. The search field filters the pages and opens the best match as you type; Up/Down change page, Alt+Left/Right change group; Esc undoes one layer (a backup job's detail view, the filter, the group) and then returns to search; Backspace in an empty field closes a detail view, then returns. Appearance changes restyle the launcher live; Opacity, Corner Radius and Launcher Width are sliders that preview while dragged and save on release. The panel is drawn at least 720 px wide. The color editor's "Color picker settings" opens the Color Picker page.
- **The scope buttons moved inside the search bar**, after a hairline, with the settings gear last; the search text and placeholder now shrink (with an ellipsis) instead of pushing the buttons out.

### Fixed
- **The `.rpm` had no Aujar entry in the app grid:** it shipped only the hidden
  `dev.aujar.Aujar.desktop`. It now ships `aujar.desktop` too, like the `.deb`.
- **The install instructions did not start the launcher UI** (`systemctl --user enable --now
  aujar` starts only the daemon). The README and docs/PACKAGING.md now enable both services and
  install the GNOME extension.
- **Aujar Snip did nothing when the desktop had no screenshot service** (xdg-desktop-portal
  started before GNOME's portal was ready): the failure was taken for a cancel. It now says so
  in a notification, with how to restart the service.
- The clipboard icon (and `aujar launcher clipboard`) opened the launcher's recent items instead of the clipboard history when the launcher was closed: the recent files arriving late replaced the history. They only refill an empty search now.
- **"1 days ago".** A day-old age now reads "1 day ago".
- **Mouse Borders: sent files were never forgotten.** A file sent with `aujar mwb send` stayed in the engine's list of outgoing transfers until the peer disconnected, so after 32 sends in one connection every further send failed with "too many transfers waiting". The entry is now dropped when the file has been sent.
- **Mouse Borders: a dismissed screen-edge question could never be asked again.** On Wayland the desktop asks once whether Aujar may watch the screen edges; if that question was dismissed or cancelled (it can be at login, before the desktop is ready), edge switching stayed off until the daemon restarted. Reconnecting (`Ctrl+Alt+R` or `aujar mwb reconnect`) now asks again, and the status says so.
- **The NEPSE Index showed yesterday's close after the market closed.** Between the close and NEPSE's end-of-day run, its index record keeps yesterday's close in `close` and the day's value in `previousClose`, so Aujar showed 2,601.35 ▲ 9.84 when the index had closed at 2,591.50 ▼ 9.84. The last point of today's graph now says which field is today's, and the other indices are read the same way. Tests use that day's values.
- **Windows: copied files were never recognised in the clipboard history.** A line counted as a path only if it started with `/`, so `C:\...` was treated as plain text. Any absolute path for the platform now counts, and `file:///C:/...` addresses name `C:/...`. Tests cover both.
- **Release packages could not be built.** The `.deb` and `.rpm` ship `aujar-ui`, but the release and CI jobs built only `aujar`, so `cargo deb` stopped at the missing binary. Both now build the UI first.
- **The launcher's footer sometimes wrapped onto a second row with a "PgUp/PgDn Scroll preview" hint the preview did not need.** The hint was added to the footer when the preview pane could scroll; at the default width it wrapped the footer, the second row took height from the pane, and the smaller pane then overflowed, which kept the hint on. Both layouts were stable, and which one appeared depended on timing when the launcher opened. The hint now floats over the bottom of the preview pane (on the side away from the swap button) only while there is more below, so it never changes the layout; it is re-checked once the pane is laid out. Tests cover when it shows.
- **NEPSE prices were stale while the market was open.** Prices came from the day's price/volume table (`securityDailyTradeStat`), which lags during trading; the live market feed was only used when that table was empty. The live feed is now laid over the table field by field (scrips not traded today still come from the table), and prices are fetched again every 30 seconds instead of every minute.
- **GNOME asked "Aujar wants to capture input events" every time a setting changed.** The Mouse Borders supervisor restarted its engine whenever `settings.toml` was saved at all, and each new engine opens a new input-capture portal session, which GNOME confirms with that dialog. Theme, width, plugin and slider changes now leave a running engine alone: the file is re-read when it changes, and the engine restarts only if the `[mouse_borders]` section or the key changed. Tests cover both cases.
- **The snip window opened too narrow on Wayland, its right side cut off.** Wayland does not say which display a window is on, so the window's own size was taken as the screen's and the window shrank to 85 % of itself. It now falls back to the primary display.
- **`cargo deb` warned about `../../target/release/aujar-ui` and skipped its library dependencies.** The asset path now starts with `target/release/` like the `aujar` binary, so cargo-deb finds the binary in the workspace target directory and includes the shared libraries `aujar-ui` needs in the package's `Depends` (`$auto`).
- **Mouse Borders: stuck keys and clicks that did not register after using `Ctrl+Alt+<number>` (or crossing with a key or button held).** Taking over the keyboard and mouse while a key was still down hid its release from the desktop, which then thought `Ctrl`, `Alt` and the number were held for good: clicks behaved like `Ctrl+Alt+click` and a key repeated on its own in editors. (The old workaround, a release from a virtual keyboard, is ignored because the desktop tracks keys per device.) Now the takeover waits until the held keys and buttons are let go, so the desktop sees the real release. While it waits, the pointer and the scroll wheel already move the other machine (so crossing with `Ctrl` held, in the "require Ctrl" mode, still feels right). If a key stays down for more than two seconds the takeover goes ahead anyway, as before.
- **Whole-screen flicker, "Unknown app" in the dash, lost keystrokes and right-click menus closing at once while `aujar-ui` ran (GNOME on Wayland).** The clipboard history watcher ran `wl-paste` every 1.5 seconds. GNOME's compositor has no data-control protocol, so `wl-paste` falls back to mapping a tiny window to take focus, then closes it: a flash, a dash entry that appears and disappears, and focus taken from whatever you were typing in. It never reported an error, so the watcher never gave up. The watcher now does not run on GNOME Wayland (the history still gains what is on the clipboard each time the launcher opens), and keeps running on X11 and on wlroots/KDE Wayland. A test covers the check.
- **Mouse Borders: clipboard sharing flashed the screen on GNOME Wayland.** While a paired machine was connected, the engine ran `wl-paste` twice every 0.7 seconds, with the same effect as the launcher bug above (flash, "Unknown app" in the dash, lost keystrokes, right-click menus closing). On GNOME Wayland nothing watches the clipboard in the background any more. It is read once when control moves: when your pointer crosses to another machine, and on the other machine when control comes back, so the clipboard still follows you from machine to machine. Copying on the controlled machine now reaches the other one when you come back, not instantly. X11, KDE and wlroots keep the instant behaviour. New `Clipboard::polls_in_background`, tests for both behaviours.
- **Mouse Borders: `.deb` installation could fail in the package scripts.** `postinst` and `prerm` ended with `.exit 0` (a typo), which is a missing command and, with `set -e`, a non-zero exit. A test now checks the last line of both scripts.
- **Arch package did not install the Mouse Borders system files** (service, udev rule, `aujar-mwb` user, `uinput` module entry); it does now.
- **Mouse Borders: "Scan local network" froze the settings window ("aujar-settings is not responding") on every machine.** The scan used a blocking UDP socket with no read timeout and ran on the UI thread, so it waited forever when nobody answered. Nobody could answer anyway: no machine ever listened for the query. The scan now runs on a background thread, ends after its timeout whatever the network does, and finds machines that have a pairing window open.

### Added
- **Android wireless debugging: pair a phone with a QR code and connect adb over Wi-Fi.** New module `modules/adb` (`aujar-adb`), `aujar adb pair` / `connect` / `disconnect` / `status`, and a Settings → *Android* page. `aujar adb pair` (or **Show QR code**) shows a code to scan from the phone's Wireless debugging → Pair device with QR code; Aujar finds the phone over mDNS (`adb mdns services`), runs `adb pair` and then `adb connect`, as Android Studio does. `aujar adb pair --code 482913` pairs with a pairing code, finding the phone on the network (or at the address given). The page lists phones showing a pairing code, the connected devices (Disconnect for Wi-Fi ones) and a Connect box; the sidebar badge counts ready devices. Aujar runs the user's own adb (`AUJAR_ADB_BIN`, `PATH`, then the Android SDK's `platform-tools`, so a systemd daemon finds `~/Android/Sdk`), with every argument checked first; adb keeps the pairing in `~/.android`. New IPC request `Adb` (additive; the protocol stays v1). Tests: output parsers, input checks, a QR code read back by a decoder, and the full QR and code flows against a stand-in adb script. See docs/ANDROID.md.
- **Clipboard history for real use, replacing the Clipboard Indicator extension.** On GNOME Wayland, Aujar's GNOME Shell extension now records every copy from inside the shell (no more "only what is on the clipboard when the launcher opens", and no window tricks) and hands it to Aujar's UI over `dev.aujar.Clipboard`: a `Wait(serial)` call that answers at the next copy, refused to any program but `aujar-ui` (the caller's executable is checked). Copies a password manager marks as secret (`x-kde-passwordManagerHint`) never leave the shell; copies from `[clipboard] excluded_apps` (password managers by default) are not recorded; **Pause** in the clipboard view stops recording. Entries can be **pinned** (kept on top, never trimmed or expired, kept by "Clear history"). The history is **remembered after logout** by default (`[clipboard] remember`, in `~/.local/state/aujar/clipboard/`, files 0600 and folders 0700), with 200 entries, 30 pictures and 30 days by default; switching `remember` off deletes it. A clipboard icon in the top bar and `aujar clipboard shortcut-install` (Super+Shift+V, as Clipboard Indicator) open it; also `aujar launcher clipboard` / `aujar clipboard show` (new `LauncherCommand::Clipboard`, additive). The `aujar-clipboard` crate, until now an unused stub, is the history store (`History`, `Limits`, `Store`); the UI's `ClipHistory` uses it. Settings > History has Remember, Entries kept and Forget after.
- **Awake in GNOME's Quick Settings, replacing Caffeine.** A tile beside Wi-Fi and Bluetooth (click: until turned off; menu: 30 min, 1, 2, 4 h; "45 min left" under it) and an eye in the top bar while on. It runs `aujar awake ... --json` (new `--json` on `aujar awake`), so it agrees with the launcher and the command line.
- **Awake while chosen apps are open, and its time in the top bar.** Settings → Awake → "While these apps are open" (`[awake] apps`, by program name or app id such as `org.videolan.VLC`): the daemon looks at your own running programs every five seconds and keeps the computer awake while one runs (status and tile: "While vlc is open"), separate from your own timer or "until I turn it off"; "Let it sleep" while the app is open is respected until it closes. A running timer's time left counts down next to the eye in the top bar (`4:05`).
- **Patro: your events and notes, going to any date, and its own settings.** Click a day of the Nepali calendar (launcher preview or the GNOME top bar) for its festivals, tithi and your events and notes; add one (+ Event / + Note in the launcher fills `event 2083-08-27 ` in the search field, the top bar has a box), make it repeat every year on its BS day (↻, for birthdays and anniversaries) or remove it (✕). `notes` in the launcher lists the coming ones, `notes rent` finds them. Kept in `~/.local/share/aujar/patro/notes.json` (owner-only, written whole then renamed; a damaged file is never overwritten); `aujar nepali-date note add|list|edit|remove` and `aujar nepali-date lengths <year>`. The month's name opens "go to a date" in BS or AD (year, month and day steppers). New Settings → Patro page (`[patro]`): Hamro Patro festivals on or off (off: nothing is asked online), tithi and festival names in the cells, your notes, and the top bar's date (`२७ मंसिर`, with the tithi, or the full date; `aujar nepali-date today --json` gives it as `label`). The top-bar calendar's grid lines now show on every row.
- **Nepali (Bikram Sambat) dates, replacing the Nepal Calendar extension.** New `aujar-nepali-date` module on Amrit Giri's npdatetime (0.2.11): the launcher answers `nepali date` / `miti` / `bs` with today (`२७ मंसिर २०८३, आइतबार`, English spelling, AD date, fiscal year) and converts `bs 2082-08-27` / `ad 2026-12-13` either way (Enter copies the date; `plugins.nepali_date`); `aujar nepali-date [today|month|convert] [--json]` (alias `aujar bs`); and the GNOME extension shows the date next to the clock with a month calendar (Saturdays in red, AD days, previous/next month, copy today's date), renewed after local midnight. It uses the computer's local day: npdatetime's `today()` uses UTC's, a day behind between midnight and 5:45 in Nepal. npdatetime's `from_gregorian` rolls impossible days over (30 February became 2 March); Aujar checks AD dates itself. Checked against Baisakh 1 of 2080 to 2083. The calendars (launcher preview and top bar) are laid out like a printed patro: full weekday names, lined cells with the AD day in the corner, the neighbouring months' days, today in green, `आज` and the arrows. Festivals, public holidays and tithis come from Hamro Patro (`hamropatro.com/_hp/calendar-month/<year>/<month>`, only the BS year and month sent, through `curl`), matched to the days by AD date and kept for a week in `~/.cache/aujar/patro/` (the old copy is used while offline); `aujar nepali-date month` lists them, `--offline` reads only the kept copy.
- **Aujar's GNOME Shell extension is now in parts** (`windows.js`, `clipboard.js`, `awake.js`, `nepaliDate.js`, started independently so one failing leaves the others) and is named "Aujar"; same uuid, so `aujar gnome-extension install` updates it in place (log out and back in). The installer ships every file of the folder (a test checks none is forgotten).
- **File previews you can read without opening the file, and thumbnails in the results.** File rows (and the Files grid) show the file's own picture: a reduced copy of a photo or screenshot (256 px, made once with the `image` crate, so a list of screenshots no longer decodes each at full size), a PDF's first page, a video frame. The preview of a file, folder, application or clipboard entry is redesigned: a compact header (picture, name, kind · size) with Open, Show in Folder and Copy text buttons, then the contents at the pane's width, and its details ("yesterday 1:06 PM" instead of "1 days ago", a picture's dimensions) last. Pictures show whole at the pane's width; PDFs show their pages, sharp (1400 px, three at first, "Show more pages" ten at a time, the first-page thumbnail meanwhile); text files show their first 400 lines in a monospace box; all of it scrolls. **Copy text** copies a PDF's text (`pdftotext`), or reads a scanned PDF (first ten pages) or a picture with the Text Extractor's OCR. A made thumbnail no longer scrolls the preview back to the top. New `pdf_pages` (shared with NEPSE documents), `file_view` and `item_pane` modules; `thumbs` makes reduced pictures. Checked on real files: a one-page PDF drew in 0.6 s and its text copied in 9 ms; OCR of a screenshot took 0.7 s; a 24-page scanned notice read ten pages in 16 s.
- **NEPSE news opens inside the launcher.** A click on a headline under a company card (`nepse nabil`) opens a detail screen in the preview instead of the browser: the headline, date and kind; a book close notice's dividend figures ("10% cash · 5% bonus · right 1:0.4 · book close 2024-11-25", also shown under the headline on the card); the item's text when it adds at least a few words to the headline (most only repeat it); and the official document's pages, drawn right there with poppler's `pdftoppm`, ten at a time with "Show more pages". The document is fetched from nepalstock.com.np only when opened (HTTPS, that site only, 20 MB at most, no API key) and cached in `~/.cache/aujar/nepse-docs`. ← Back, Esc, or Backspace in an empty search returns to the card as it was, scrolled where it was; price refreshes underneath do not close it. Without `pdftoppm` the document opens in the default program. `NewsItem` gained `body`, `document` and `dividend` (`#[serde(default)]`); new `nepse::news` (launcher), `news_detail` and `news_doc` (UI) modules. Checked against the real NABIL answer (41 items, every one with a document; a 24-page AGM notice drew in about a second).
- **Mouse Borders: copy files and folders on one machine, paste them on another.** Copy in the file manager, move to the other machine and press `Ctrl+V` there. When control moves, the copied items (read from `text/uri-list` or GNOME's `x-special/gnome-copied-files`) travel as one batch over the encrypted file transfer into `~/Downloads/Aujar/Clipboard from <machine> <date> <time>/`, folders and empty folders included, and once all have arrived the receiving machine's clipboard holds them as a `text/uri-list`. The sender never follows symbolic links and stays within 2,000 files, 1 GB and the per-file limit; the receiver checks every path again (no `..`, absolute paths or control characters, bounded depth) and receives through the same no-overwrite, checksummed receiver as `aujar mwb send`. Files are offered four at a time. New `paste` and `uri_list` modules, `ClipboardContent::Files`, `Receiver::offer_into`, and `paste_sent` / `paste_received` audit entries. Linux only for now (the Windows and macOS clipboards do not carry files yet).
- **Mouse Borders: `Ctrl+Alt+O` opens the copied web link on the other machine.** Working on this machine, the link opens in the browser of the machine you last controlled and control follows it; while controlling another machine, the link copied there opens here and control comes home. Only `http`/`https` links, checked on both machines, from paired machines; `open_links = false` (Settings: "Open links from other machines") refuses them and the audit log records the host only (`link_opened`). The shortcut is `hotkeys.open_link` (empty removes it; a letter already used by an existing configuration keeps its old meaning). New `links` module and `Desktop::open_link`.
- **Mouse Borders: progress and Cancel for copied files on their way.** `aujar mwb status` and the Mouse Borders page in Settings show each paste in both directions ("Receiving 340 of 1,200 files from laptop (2.1 of 4.0 GB)", with a bar and the destination folder in Settings, refreshed every half second while one is running). The Cancel button and the new `aujar mwb cancel` stop them on both machines: streaming stops at the next chunk, half-received files are removed, whole ones stay, nothing goes on the clipboard, and chunks already on the wire are dropped quietly. New `FileMessage::BatchCancel`, `MouseBordersRequest::CancelPastes`, `Status::pastes` / `MouseBordersStatus::pastes` (`#[serde(default)]`) and `transfer::Progress` (`Outgoing::stream_with`).
- Both need the new build on every machine: the Mouse Borders protocol is now version 3, and machines on different versions refuse each other.
- **Backups you can trust to be running.** Every backup run (cron, CLI, Settings, launcher) is now recorded in a run journal (`backup-runs.log` in the state folder, mode 600). New `aujar backup status` gives each job a verdict (OK, STALE, FAILING, NEVER, MANUAL) with its newest backup and last run, says when cron is out of date, and exits non-zero unless everything is protected; the Settings → Backup page shows the same verdict on each job and warns when any job is unprotected. `schedule install` now adds an hourly catch-up (`aujar backup run --due`) that runs scheduled jobs that missed their time (the computer was off or asleep), retrying failed jobs after a pause rather than every hour. A per-job lock stops the same job running twice at once (the second is skipped, not failed). The schedule's period is computed from the cron expression itself (`aujar_backup::period_secs`); no new dependencies. Tests cover the journal, the lock, the periods, the verdicts and the catch-up line.
- **Every NEPSE index on `nepse`.** Under the NEPSE Index come the Sensitive, Float and Sensitive Float indices and every sector sub-index (Banking, Hydropower, ...), each a result with its own card; Enter opens the NEPSE site.
- **Trading-style charts.** The pointer draws a crosshair over a quote chart, with the price at its height on the scale and the time (or the candle's date) on the axis. The wheel zooms around the pointer, dragging or scrolling sideways pans, a double-click resets. NEPSE company candles now cover a year and open on the last six months, with 1M / 3M / 6M / 1Y buttons; a few weeks are labelled by day. New `Candles::window`, `Candles::price_at`, `Chart::window`, `Chart::value_at`. No new dependencies.
- **Company news on the NEPSE card.** `nepse nabil` shows the company's five latest headlines under its figures, newest first, with their date and kind (AGM, Dividend, ...); a click opens the company's NEPSE page. `nepse news nabil` still lists them all. New `aujar_market::NewsItem` and `QuoteCard::news` (older daemons send none).
- **Taller charts.** Drag the bar under a stock or NEPSE chart to make the plot taller (100–460 px; double-click for the default 132). Saved as `appearance.chart_height`.
- **Full-width preview.** A ⤢ button in the preview pane's corner lets the pane fill the card (the list is hidden; the arrow keys still move through it); the same button brings the list back.
- **Backup retention in plain choices.** Each backup job's Settings has a *Retention* row with one-click choices: Continuous (never delete), 7, 14, 30, 90, 180 days and 1 year, with what the choice costs on disk at the job's current backup size (`about 23.4 GiB (30 copies)`, or `grows about 23.4 GiB a month` for continuous). Setup has the same choices for new jobs. New `aujar backup keep [NAME|--all] --for RULE` (`continuous`, `7d`, `4w`, `1y`, `newest 14`), `aujar backup add --keep-forever`, the `keep_forever` key in `backup.toml` (also under `[defaults]`, with `keep_days`), and `aujar backup list` shows each job's retention and disk estimate. Existing configs keep working unchanged. Tests cover parsing, applying and the estimates.
- **Interactive quote charts.** Moving the pointer over a stock's or the NEPSE index's chart marks the nearest point with a guide line and a dot, and shows its time and price (`13:45 · 2,621.29`) in the corner away from it. Charts keep each point's time for this (`Chart::nearest`, `Chart::hover_text`); cards from an older daemon still draw, and show only the price.
- **Daily candles for NEPSE companies.** `nepse nabil` (an exact symbol) now draws about six months of daily candles (open, high, low, close) from the warehouse's OHLC history, green when a day closed at or above its open and red below, with months under them. Pointing at a candle shows its date and four prices. The candles are drawn with plain paths; no charting crate was added. New `aujar_market::{Candle, Candles}`. Tests cover the model, the parsing of the answer and the pointer lookups.
- **Aujar Snip: a visible watermark footer.** Set `[snip] watermark` (Settings > Text Extractor > Aujar Snip > Watermark) to put a footer under every saved or copied snip, such as `CONFIDENTIAL · {user}@{machine} · {time}`; `{user}`, `{machine}`, `{time}` and `{date}` are filled in. One line of up to 120 characters, cut short with "…" on a narrow picture; the picture above it is untouched. Off by default. Tests cover the text, the layout and the limits.
- **Weather with real physics.** Rain, snow and storms over the launcher are now a simulation stepped every frame (`weather::physics`, pure and unit-tested, run by `weather::live`) instead of a looping animation:
  - rain and snow fall under gravity against air drag (each at its own terminal speed) in a gusting wind; flakes ride swirling air; splash droplets fly and fall back;
  - water gathers with no time limit while the launcher is open (until the card is 90 % full) and flows as shallow water: drops dent it, waves spread, viscosity smooths ripples, and nothing is created or lost by the flow;
  - snow piles up as a granular heap with Coulomb friction: it holds its angle of repose, slumps where too steep, and throws powder off the top on a hard jolt;
  - beads on the glass stick until surface tension loses to their weight, then run down, merge with the beads in their way, leave a wet trail and join the water.
  - **Moving the window moves the weather:** the window's acceleration reaches everything as an inertial push, so the water sloshes, climbs the wall and sprays, the snow is shoved into a bank, beads run sideways. This needs the window's position, which X11 gives and GNOME on Wayland does not; there (and everywhere) holding the mouse button over the results and shaking the pointer does the same.
  - Clouds in the weather card come in two depths (parallax), billow and bob, and race in storms.
- **Every utility through the launcher, with its own token.** Aujar's tools are now launcher results: `snip` (now, in 5 s, `snip 10`), `ocr` (area or one line), `pick` (screen or color editor), `awake` (until off, 30 min, 1 h, 2 h, `awake 45m`, `awake off`), `backup` (every job or `backup <job>`) and `mwb`, each with its settings page; Enter runs the matching `aujar` command (the daemon passes its own executable; ids are re-checked, so only these fixed command lines can run). Tokens are now a data-driven catalog covering these, the lookups (weather, stock, NEPSE, define), `rdp`, `clip`, `<` windows, `>` shell and every web shortcut from the settings, each with its icon and hint. The footer only offers Copy and Look up where they apply.
- **NEPSE cards say how fresh they are.** "As of 2026-12-07 14:32" (live feed) or "Business date 2026-12-07" (the day's table) under the price, and a Source figure (Live market / Day's price table); stock cards show Yahoo's market time. A failing live feed is now logged as a warning.
- **Keyword tokens in the search field.** `weather `, `forecast `, `stock `, `quote `, `nepse ` and `define ` (when their plugin is on) turn into a token: the word leaves the field, the magnifier becomes the keyword's icon (for weather, the sky of the place shown), the placeholder asks for what comes next ("City or place…") and the footer drops hints that do not apply to suggestions. Backspace in the empty field puts the word back; undo and redo restore the typed text.
- **Realistic weather that matches how hard it rains or snows.** The weather card carries the intensity (light, moderate, heavy, violent, from the WMO code); rain and snow are as dense as the real weather. Rain slants in the wind, falls in two depths, splashes where it lands, beads on the glass (some slide down) and gathers as water along the bottom; snow falls in two depths with soft flakes, settles on the rows and builds a drift; clouds are puffy shapes of overlapping circles; storms strike with a branching bolt. Water and snow gather from when the weather is shown. The scene is drawn by one canvas instead of an element per drop (`weather::paint`), from pure, tested marks (`weather::scene`).
- **Place suggestions for weather.** `weather` alone lists recent places, then `[weather] places` (new setting); typing a name (`weather par`) shows the best match's weather and lists the other places with that name. Enter on a suggestion fills `weather <place, region, country>`, and the lookup now picks the place whose full label matches, so the right Paris is used. Suggestions are a new reusable result kind (`suggestion`, section "Suggestions") that fills the search field. Selecting a suggestion previews what its query finds (that place's weather card, with its region and country under the name), looked up in the background where the selection stops; a failed lookup shows why and is retried when selected again.
- **Weather effects across the launcher** (Appearance → Weather effects, on by default with animations): for rain, drizzle and storms, drops fall over the whole card, land on the rows and splash (a spreading ripple and droplets bouncing out in arcs); snow sways down, settles and melts; storms flash. Rain over the results list is fainter so it stays readable; the layer takes no clicks.
- **Spotlight-style quote cards for stocks and NEPSE.** `stock aapl`, `nepse nabil` and `nepse` show the symbol, name and today's high and low beside a large price, the change in green or red and whether the market is open; today's chart (an area under a line that draws itself in, a dashed previous-close line, the day's range and the hours), a two-column grid of figures (open, volume, 52-week range, previous close, and for NEPSE companies turnover, EPS, P/E, market cap, sector), and "See more on Yahoo Finance / NEPSE". Stocks now fetch today's five-minute prices; the NEPSE index card charts `/index/graph/`. The new `aujar-market` crate holds the typed `QuoteCard`, the chart geometry and number formatting (pure, unit-tested); results carry it as an additive `quote` field. Changes below 1 now read `0.98`, not `0.9800`. The preview's swap button moved to the pane's bottom corner.
- **Spotlight-style weather card on a live sky.** `weather <place>` now shows the place, the condition, the chance of rain and today's high and low beside a large temperature; the next 24 hours as a strip (icon, chance of rain, temperature); the next days with icon, chance of rain, high and low; then feels like, humidity and wind. Behind it the sky follows the weather and time of day: blue with a breathing sun glow, a starry night that twinkles, drifting clouds, rain, snow, fog bands, or a storm with lightning. The header icon turns (sun) or floats. Everything is still with Appearance → Animations off. The new `aujar-weather` crate holds the typed `WeatherCard`, Open-Meteo parsing (hourly data and precipitation chances are now fetched) and the lookup behind a `JsonSource` port, unit-tested with a mock source; results carry the card as an additive `weather` field (older clients still get the plain `detail` lines).
- **Quick settings in the preview pane.** A weather result shows **Units: °C | °F**; the choice is saved at once and the forecast refreshes in the new units, without opening settings (**All settings ›** opens the page with the rest). Which results offer which settings is the new `QuickSetting` catalog in `aujar-settings-model`, unit-tested.
- **Resize the preview pane and move it to either side of the results.** Drag the line between the list and the pane (double-click for the default 304 px; the list keeps at least 280 px), or click the ⇄ button that appears on the pane to move it left or right. Both are remembered (`appearance.preview_width`, 220–560, and `appearance.preview_side`) and have controls on the Appearance page. The divider rules (`SplitDrag`, `SplitLimits`) are in `aujar-settings-model` and unit-tested.
- **Resize the launcher by dragging its edges, and it remembers the size.** The right edge sets the width, the results card's bottom edge its height, and the bottom-right corner (a grip fades in on hover) both; a `820 × 580` label shows the size while dragging, and double-click puts back the default 720 × 500. The size is saved on release as `appearance.width` and the new `appearance.height` (300–900, also a Results Height slider on the Appearance page), and the settings panel follows it (never below 720 × 440). The drag rules (`ResizeDrag`, `SizeLimits`) are in `aujar-settings-model` and unit-tested.
- **`aujar-settings-model` crate**: the settings page catalog, groups and sections, sidebar badges, word-based filtering with best-match ranking, the navigator (page, chip, filter, Esc/Backspace behaviour), the panel layout and the slider scale, as pure, unit-tested code with a `thiserror` error type. `Plugins::flags` / `Plugins::enabled_count` and `Appearance::*_RANGE` constants in `aujar-config` (the ranges are also what `sanitized` clamps to).
- **The snip window's new look: tool rail, side panel with OCR Text, Backdrop and Layers, and zoom.** The top bar has the window buttons, the file name the snip is saved under, undo/redo, zoom (− 100% +; Ctrl+=, Ctrl+-, Ctrl+0, Ctrl+scroll; scroll or drag to move a zoomed picture) and the status. The tools (arrow, box, pen, highlighter, a new numbered **Step**, text, hide, crop: keys 1 to 8) and six colours (purple and light grey replace black and white) run down the left; the picture sits on a dotted stage. The side panel's tabs: **OCR Text** (T; Extract Text no longer closes the window): the text laid out as it looks (new `aujar_text_extractor::read_layout`: words joined into lines, indented by where they start, so code and SQL keep their shape), Show Overlay (each recognised line outlined on the picture), Copy All Text and Clean Indentation; **Backdrop** (B; F on/off): four gradients with outer padding, corner roundness and shadow sliders, used by Copy, Save and Pin (drawn with tiny-skia; the shadow is a three-pass box blur) and remembered for the next snip; **Layers** (L): each mark, newest first, outlined on the picture when pointed at, to turn off or delete, plus the crop and Clear All, all undoable. The bottom bar: Copy, Extract Text, Auto-Redact, Backdrop, Pin and Save, the colour under the pointer (click to copy its hex), the layer count and the size. The window module is split into layout, drawing, panel, text panel and view.
- **Mark-up in the snip window (GNOME's screenshot tool, `[snip] overlay = "auto"`).** Pen, highlighter, arrow, box, text, Hide (cover an area by hand, solid or pixelated like Auto-Redact) and Crop, in six colours, with undo and redo (Ctrl+Z, Ctrl+Shift+Z / Ctrl+Y) and number keys 1 to 7. Every change is copied, and Copy, Extract Text, Pin and Save use the marked-up, cropped picture. Marks are kept in picture pixels and drawn anti-aliased with tiny-skia; text uses the bundled Inter font (SIL OFL, `assets/fonts/LICENSE-Inter.txt`) through ab_glyph.
- Text Extractor reads in rows, left to right, so a form's labels and values stay on one line and coloured values on dark boxes are no longer dropped; spaces OCR puts into addresses (`https: //`, `example. io`) are removed.
- `[snip] overlay` (`auto`, `aujar`, `desktop`): on GNOME, Snip and Text Extractor use GNOME's own screenshot tool by default, whose tools appear at once; the picture is copied and opens with Copy, Extract Text, Auto-Redact, Pin and Save, and Super+Shift+T copies its text. Aujar's overlay stays one setting away.
- Aujar Snip on Windows and macOS opens its toolbar at once over the live screen and captures once an area is chosen. Linux still captures first: GNOME and Sway paint black behind see-through full-screen windows.
- **Aujar Snip dims every monitor at once, like Windows.** One overlay opens per monitor, full screen on that monitor and showing its own part of the screen (previously one overlay showed the whole multi-monitor picture squeezed onto one screen, and the other monitors stayed live). The command pill and hints follow the pointer from monitor to monitor; a selection lives on one monitor (starting one elsewhere clears it); keys act on the monitor with the selection, else the one under the pointer, wherever the keyboard focus is; closing closes all. The dim is lighter (40 %). On Wayland this uses a one-line patch to GPUI's Linux crate, vendored in `third_party/gpui-pre-linux` (`xdg_toplevel.set_fullscreen(output)` for a window opened with a `display_id`).
- **Aujar Snip, P1 of the screen suite.** The command pill moves to the top and gains a **Color** tool (click a pixel: copied in your default color format, HEX to CMYK, and added to the color history) and **retake after 3/5/10 s** (also `aujar snip --delay N`). **QR codes** in a selection are decoded on this computer (`rqrr`) and offered as chips: links (Copy, Open), Wi-Fi (Copy password), text. **Pin** floats a snip above other windows (drag, scroll to zoom, Ctrl+C, double-click to close). Auto-Redact also covers **phone numbers, SSNs and internal IP addresses**, and can **pixelate** instead of using solid boxes (`[snip] redact_style`). Every PNG carries `Software` and `Creation Time`; **`[snip] audit_metadata`** adds user and machine for leak tracing (off by default). **`[snip] clear_clipboard_minutes`** removes a copied snip or text later if it is still on the clipboard. New Settings section under Text Extractor > Aujar Snip.
- **ScreenCaptureKit on macOS 14+.** Aujar Snip's capture lists the displays with `SCShareableContent` and takes each one at full resolution, without the pointer, with `SCScreenshotManager` (Apple's supported API); the deprecated `CGDisplayCreateImage` remains only for macOS 13 and older. Type-checked; not yet run on a Mac.
- **Global shortcuts on Windows and macOS, and for Snip and Text Extractor everywhere.** The daemon binds the launcher (Ctrl+Alt+Space), Aujar Snip (`[snip] shortcut`) and Text Extractor (`[text_extractor] shortcut`) shortcuts; each press reaches the UI as a launcher event. Windows uses `RegisterHotKey` on its own message-loop thread (no permission; a key another program owns is reported per shortcut); macOS uses a keyboard event tap that swallows the matching press (needs Accessibility). Linux asks the GlobalShortcuts portal for all three. Platform defaults avoid system keys: Snip is Win+Shift+X on Windows (Win+Shift+S is the Snipping Tool) and Ctrl+Shift+S on macOS (Cmd+Shift+S is Save As); Text Extractor Ctrl+Shift+T on macOS. New trigger parser with Windows virtual-key and macOS key codes; `aujar doctor` lists bound and failed shortcuts. Type-checked for Windows and macOS; not yet run there.
- **Built-in OCR on Windows and macOS.** Text Extractor and Aujar Snip's Extract Text and Auto-Redact read text with Windows OCR (`Windows.Media.Ocr`, with word boxes; small pictures enlarged within its limit) and Apple Vision (accurate mode with language correction; each word's box from `boundingBoxForRange`), so Tesseract is no longer needed there for most languages. `[text_extractor] engine` = `auto` (default: the built-in engine when it reads every requested language, else Tesseract), `native` or `tesseract`; an Engine row in Settings > Text Extractor on those platforms; `aujar doctor` names the engine. Tesseract language codes map to the engines' tags; Nepali and other languages they lack go to Tesseract. Type-checked for Windows and macOS; not yet run there.
- **Screen capture on Windows and macOS (P0 of the screen suite).** New `aujar-screen` crate with the capture, monitor and window backends for every platform: Linux as before; Windows by a GDI copy of the virtual screen (per-monitor DPI aware), monitors with their DPI, windows from `EnumWindows` and DWM frame bounds (cloaked and tool windows skipped); macOS by CoreGraphics per display, the window server's window list, and the Screen Recording permission (checked first, requested once; `aujar snip allow` asks on macOS). `CaptureScreen` now also returns where each monitor is in the picture, so the overlay crops exactly to its monitor with mixed scale factors. The Windows daemon gains the event stream and launcher broadcast (so `aujar snip` reaches the UI), `CaptureScreen`, a real subscriber count, single-instance detection, and no longer spins creating pipe instances. The UI uses the named pipe on Windows and portable local time, file opening and key-file permissions. CI tests the screen stack and checks the daemon and CLI on macOS and Windows, and tries the UI build there (allowed to fail until green). Type-checked for Windows and macOS; not yet run on real machines.
- **Aujar Snip: toolbar, window mode and Auto-Redact.** A floating toolbar at the bottom picks Selection, Screen or Window and turns on OCR Extract; the round button captures. Window mode lights up the window under the pointer with its name and takes exactly it on click (the daemon lists window positions with the capture: the Aujar Shell extension's `List()` now includes geometry, visibility and stacking; Sway and Hyprland through `swaymsg` / `hyprctl`). Under a selection: Copy, Extract Text, Save and **Auto-Redact**, which recognises the words (Tesseract TSV) and covers emails, known key and token shapes (AWS, Stripe, GitHub, Slack, GitLab, Google, JWT), long random tokens, Luhn-valid card numbers and values after labels such as `PASSWORD:`, with solid boxes shown in place before copying (R again undoes). The overlay re-requests full screen if the desktop ignored it, so it never sits in a window of its own. Corner dots, a white border and a `W × H px` label as in the design.
- **Aujar Snip (`aujar snip`), Aujar's own snipping tool** ([docs/SNIP.md](docs/SNIP.md)). The daemon takes one picture of the whole screen without asking (new IPC `CaptureScreen`, capability `screen_capture`: the screenshot portal non-interactively on GNOME/KDE, `grim` on wlroots, `maim`/`scrot` on X11) into an owner-only file the UI reads and deletes at once. The UI shows it frozen and full screen: drag to select (live size in pixels, a pixel magnifier with position and color, crosshair guides), handles to resize, drag to move, arrows to nudge (Shift: 10 px), Ctrl+arrows to resize, Ctrl+A for the whole screen. Then Enter / Ctrl+C / double-click copies the picture, T copies its text (Tesseract), Ctrl+S saves a PNG to `~/Pictures/Screenshots`, from the keys or a bar under the selection; results come as a notification. `aujar text` uses the overlay in text mode when the UI runs (`[snip] text_extractor`). `aujar snip shortcut-install` binds Super+Shift+S on GNOME. On GNOME the silent screenshot needs the user's permission once, `aujar snip allow` (or *Allow* in Settings > Text Extractor; `--revoke` undoes it, `aujar doctor` shows it): the daemon is registered with the portal as `dev.aujar.Aujar`, and GNOME's permission dialog cannot open for a program without a focused window. Until then `aujar text` falls back to the desktop's selection. `[snip]` settings (shortcut, save folder). Tested with stand-in tools and unit tests.
- **Text Extractor (`aujar text`)**, like PowerToys' Text Extractor (new `aujar-text-extractor` module, [docs/TEXT_EXTRACTOR.md](docs/TEXT_EXTRACTOR.md)). Drag over part of the screen and its text is printed and copied to the clipboard; from a keyboard shortcut the result comes as a notification. The area is selected with the desktop's own tools: the screenshot portal (GNOME, KDE), `slurp` + `grim` (Sway, Hyprland), `maim` or `scrot` (X11). Text is recognised locally by Tesseract (`--lang nep`, `eng+nep`), on an enlarged gray copy, with a 60-second limit and a second pass for sparse areas; output is tidied, optionally joined into one line (`--single-line`). Every capture is deleted as soon as it is read. `--file PICTURE` reads a picture instead, `aujar text languages` lists the installed languages, `aujar text shortcut-install` binds Super+Shift+T on GNOME, `aujar doctor` reports Tesseract, and a Settings page (Tesseract status, language pills, area selection, one-line mode, shortcut, *Extract text now*). New IPC `ExtractText` (capability `screen_capture`), `[text_extractor]` settings. Tested with stand-in tools, not yet on real desktops.
- **IPC protocol versioning.** `MIN_PROTOCOL_VERSION..=PROTOCOL_VERSION` is the range the daemon answers, each client in its own version. A client outside the range, or a daemon outside the client's, now gets a readable "protocol mismatch: install the same Aujar release for both and restart the daemon" instead of a JSON error; `Error` has the same shape in every version so any client can read it. New `Version` request (`Version{protocol, min_protocol, daemon}`), shown by `aujar doctor`. The policy (what is additive, what bumps the version) is in docs/IPC.md.
- **Terminal programs in the launcher.** Type a program on `PATH` (`python3`, `btop`) and Enter runs it in a terminal that stays open until you press Enter. Only indexed programs run, without arguments, so a result id cannot become an arbitrary command (that stays the opt-in `>`). Programs with a desktop entry are left to Applications. On by default; Settings > Search plugins > Terminal programs, or `[plugins] commands = false`.
- **Input methods in the launcher's search field.** The field implements GPUI's input handler, so IBus/Fcitx input methods, dead keys and compose sequences work; text being composed is underlined, kept as one undo step, and searched once committed. The candidate window opens at the caret.
- **`aujar backup`: automatic backups of any server to this computer, with cron scheduling** (new `aujar-backup` module, [docs/BACKUP.md](docs/BACKUP.md)). Jobs for PostgreSQL (`pg_dump` custom format, or `pg_dumpall`), MySQL/MariaDB, SQLite and folders run locally or on a server over SSH (key login, the dump streams back so the database port stays closed). Backups are private (mode 600), written under a temporary name and renamed only when complete, checksummed (`.sha256`), optionally encrypted with GnuPG (passphrase file or public key), and pruned by `--keep-last` / `--keep-days` only after a new backup succeeded. `aujar backup schedule install` writes the jobs into the user crontab between marker comments without touching other lines and saves the previous crontab. Passwords come from mode-600 files and reach tools through the environment, never `argv`; names, hosts and schedules are validated. Works without the daemon, so cron runs it with no desktop session. `add`, `remove`, `list`, `run [--all] [--dry-run]`, `backups`, `verify`, `schedule set|install|remove|show|status`.
- **Git hooks** (`.githooks/`, turned on with `scripts/install-hooks.sh`, `just hooks` or `setup-dev.sh`): `commit-msg` enforces the two documented rules, Conventional Commits and the DCO sign-off, with an error that says how to fix the commit; `pre-commit` refuses build output (a staged `target/` directory) and files over 5 MiB and checks `cargo fmt` when Rust files are staged; `pre-push` runs the CI clippy gate. All can be skipped with `--no-verify` or `AUJAR_SKIP_HOOKS=1`. Plain bash, no dependencies. A new `Commits` workflow (`scripts/check-pr-commits.sh`) applies the message rules to every commit of a pull request, skipping merges and bots and refusing unsquashed `fixup!` commits. `just hooks-test` (part of `just ci`) tests the rules, the hooks, the installer and the pull-request check in a throw-away repository.
- **Offline mode for the online lookups.** With `AUJAR_FIXTURES=<dir>` the dictionary, weather, stock, sports and NEPSE lookups answer from recorded files instead of the network, and with `AUJAR_FIXTURES_RECORD=1` they record the real answers there (status and body only, never request headers). `scripts/record-fixtures.sh` (`just record-fixtures`) records a default set into `dev/fixtures/`, `just dev-offline` runs the dev loop from them, and a daemon integration test (`crates/aujar-daemon/tests/offline_lookups.rs`) asks a real daemon `define fire` and checks the answer. Development only: nothing else reads these variables.
- **The UI can run next to an installed one when it talks to another daemon.** Its one-instance lock is named after `AUJAR_SOCKET` when that is set (it was one fixed `aujar-ui.lock`), so `just dev` no longer fails with "already running" while the installed `aujar-ui.service` is up. Without `AUJAR_SOCKET` nothing changes.
- **Clippy 1.100 lints in `aujar-ui`** (`then` with a closure, `[x.clone()]` as a slice, assertions on constants in two tests) fixed, so `just check-ui` passes on current stable.
- **Shared logging for every binary** (new `aujar-log` crate). The daemon, the UI, the CLI, the Mouse Borders agent and its system service now set up logging the same way, controlled by `RUST_LOG`, `-v`/`-vv` on the CLI (`aujar -v search fire`), `AUJAR_DEBUG=1`, `AUJAR_IPC_TRACE=1` and `AUJAR_LOG_FILE=1`. The UI, which had no logging (only a few `eprintln!` calls), now logs through `tracing`, forwards GPUI's own messages, repeats a daemon-connection failure once instead of every second, and can write `<state dir>/logs/aujar-ui.log` (mode 0600, rotated at 5 MiB). Panics are logged. The CLI stays silent unless logging is asked for, so command output is unchanged.
- **IPC trace.** With `AUJAR_IPC_TRACE=1` (or `RUST_LOG=aujar::ipc=debug`) the daemon and every client log each request: its kind, the outcome and the time, and event subscriptions. Request and response contents are never logged (`Request::kind()` and `Response::kind()` return only the variant name).
- **`aujar doctor --dev`** also prints which socket the command uses and why, whether it exists, the settings, state and log locations, the `AUJAR_*`/`RUST_LOG`/`XDG_*` variables that are set, the state of the installed systemd units, and a note when another daemon listens on the default socket. `scripts/dev.sh --ipc-trace`.
- **Daily development loop.** `just dev` runs the daemon and the UI on a private socket (`/tmp/aujar-dev.sock`) without the global shortcut, rebuilding and restarting them on every save (`cargo-watch`); `just dev-daemon` and `just dev-isolated` (own settings and state) are variants, and `scripts/dev.sh` takes more switches. `just ci` runs everything CI runs locally (fmt, clippy, tests, the MSRV build when Rust 1.85 is installed, `cargo deny` when installed, the Mouse Borders crates). `just watch`, `watch-test <crate>`, `test-crate <crate>`, `nextest` and `doctor`.
- **Mouse Borders lab.** `scripts/mwb-lab.sh` (`just lab-up`, `lab-smoke`, `lab-down`, `just lab a|b <aujar command>`) starts two paired daemons on one machine over loopback, each with its own settings, state, socket and ports, for testing pairing, the key, connections, file transfer, status and the audit log without a second computer; `lab-smoke` is an end-to-end check that exits non-zero on failure. It refuses to start when the account can capture input (`/dev/uinput`, `/dev/input/event*`) so it cannot grab a real keyboard.
- **`AUJAR_NO_HOTKEYS=1`** makes the daemon skip registering the global shortcut, so a development daemon does not fight an installed one for it.
- **Faster development builds.** The dev profile now keeps line tables instead of full debug info and uses unpacked debuginfo (smaller objects, faster linking; backtraces and line breakpoints still work), build scripts and proc macros are optimized, and the image codecs and the cryptography used by Mouse Borders are optimized even in debug builds, so resizing images and running the pairing tests no longer crawl. A separate `debugging` profile (full debug info, its own `target/debugging/` directory) is what the Zed debugger configurations build with. Cargo aliases in `.cargo/config.toml`: `cargo aujar <args>`, `cargo aujar-ui`, `cargo mwb <args>`, `cargo lint`, `cargo lint-ui`, `cargo test-all`. `scripts/setup-dev.sh --fast-linker` installs `mold` and prints the per-user setting to use it. `just clean-ra`, `just target-size` and `just timings` (a `cargo build --timings` report). See `docs/DEVELOPMENT.md`, "Faster builds". The first build after this change recompiles everything once.
- **Developer setup.** `scripts/setup-dev.sh` installs everything a contributor needs in one step: the build headers for the UI (apt, dnf and pacman), Rust with `rustfmt`, `clippy` and `rust-src`, `just`, `cargo-deny`, `cargo-nextest` and `cargo-watch`, and the NexDesk submodule. It asks before each step and only installs what is missing; `--check` reports what is missing, `--dry-run` prints the commands, `--yes` is for containers and CI. `just setup` and `just setup-check` wrap it.
- **Zed project configuration** (`.zed/`): rust-analyzer runs clippy on save with its own target directory, skips the GPUI UI crate like CI does, and ignores the NexDesk tree; format on save follows `.editorconfig`; tasks for the checks, running the daemon and UI (including an isolated dev instance on its own `AUJAR_SOCKET`), inspecting a running daemon and controlling the installed services; debugger configurations for the daemon, CLI, UI and Mouse Borders agent.
- **`docs/DEVELOPMENT.md`**: quick start, the Zed workflow, a repository map (including the `aujar-launcher` versus `aujar-launcher-app` naming trap and the unused leftover directories), running a development copy beside an installed one, logs and diagnostics, common problems.
- **Dev container** (`.devcontainer/`) for building and testing in a reproducible Ubuntu 24.04 environment, and a **`.gitignore`** (the repository had none).
- **Color editor.** A compact window like a native color picker: a big swatch of the color with an `sRGB` badge, its hex value (click to copy), a color model menu (OKLCH, RGB, HSL, HSB) with one gradient slider per channel and an alpha slider, a "Save" and a "Copy" button, and the recent colors (20) below as a grid you can fold away. The toolbar has the eyedropper and three tabs: Edit, Formats (every enabled format, click to copy) and Shades (lighter and darker versions of the color). The menu behind the arrow opens the color picker settings, exports the history (by color or by format) and clears it. Right-click a recent color to remove it; Ctrl+V loads a color from the clipboard. Opens with `aujar color editor`, from Settings, or from the shortcut when the activation behavior is "Open editor". Picking still uses the desktop's own color picker (no screenshot is taken); the picked color is copied in the default format, added to the history and shown in the editor.
- **Settings pages no longer squash their top section when they are taller than the window.** Sections and cards in the scrolling page column could shrink instead of the page scrolling (the Awake page lost its Status section that way). They keep their height now.
- **Awake page redesign.** A status card at the top says what is happening ("Keeping your computer awake", "1h 25m left") with one button that matters ("Turn off" / "Keep awake"); the duration choices (Off, 30 minutes to 8 hours, Until I turn it off, and a Custom time such as `45m`) have the full width instead of being squeezed beside their description, and the active one is highlighted; they are dimmed when the daemon is not running, with the reason shown. The empty "About" card became a footnote.
- **Awake: keep the computer from sleeping.** `aujar awake on`, `off`, `for 2h` and `status`, and an Awake page in Settings. It keeps the computer awake until you turn it off or for a set time (1 minute to 7 days), optionally with the screen on too (`[awake] keep_screen_on`, followed at once without a restart). It uses the desktop's inhibit portal, so the lock disappears with the daemon and a crash cannot leave the computer unable to sleep. New capability `inhibit_sleep` in the policy. See `docs/AWAKE.md`.
- **The daemon remembers things across restarts.** A crash-safe `state.toml` (written to a temporary file and renamed, readable only by you, a damaged file moved aside instead of stopping the start) keeps the Awake mode; a timed mode that ran out meanwhile is off after the restart.
- **`aujar mwb report`: one command that gathers what is needed to find a Mouse Borders problem.** The desktop session and GNOME version, whether the input-capture portal is there, whether the pointer-hiding extension answers, the `doctor` checks, the layout and status, and the latest log lines, with what to do about each problem found. Paste it when asking for help.
- **Mouse Borders on Wayland: fixes after trying the first version.** (1) The right and bottom screen-edge barriers were placed one pixel inside the screen, which GNOME refuses ("overlaps with monitor region"), so only the left and top edges could switch machines; barriers now sit exactly where GNOME's own checks want them. (2) Hitting a barrier makes GNOME hold *all* input until the capture is given back, and it was given back only after the engine had looked at the hit and a 250 ms pause: the pointer froze at the edge and sometimes stayed dead. The capture is now released immediately, before the engine hears about the hit, with no pause. (3) Barriers stop 24 pixels short of the corners, so a pointer in a corner is never captured over and over (the freeze at corners). (4) The "disabled" notification caused by changing the barriers no longer starts another change. (5) With "Hide the pointer while away" on, GNOME now hides the pointer through the Aujar Windows Shell extension (GNOME keeps it showing during capture); run `aujar gnome-extension install` again and log out and back in.
- **Mouse Borders: switching machines by moving the mouse past the screen edge now works on Wayland (GNOME 45+, KDE Plasma 6).** Wayland does not let Aujar read the pointer position, so until now only the `Ctrl+Alt+<number>` shortcuts switched machines. Aujar now asks the desktop's input-capture portal for an invisible barrier along every screen edge that leads to a connected machine, and the desktop reports when the pointer runs into one; the pointer is handed straight back and Aujar's own device capture does the rest. Edges that lead nowhere stay plain screen edges. The desktop asks once per session whether Aujar may capture input. If it is unavailable or refused, `aujar mwb status` says why and the shortcuts keep working; `edge_portal = false` in `[mouse_borders]` turns it off. This is new and could only be tested against a simulated desktop, so please report how it behaves on your laptops.
- **Mouse Borders: the machine you control can take control back with its own mouse.** While another machine controls this one, pushing this machine's own mouse against the screen edge that leads to it (or to a third machine) asks the controller to let go and takes control there, so both laptops' mouse and keyboard can control each other. It needs edge switching to work on the controlled machine (X11, or Wayland with the input-capture portal); otherwise use `Ctrl+Alt+<number>`.
- **Mouse Borders: `aujar mwb status` and the Settings page show the screen layout and the way home.** Which machine each edge leads to, and, while another machine has the keyboard, which edge to push past (or which `Ctrl+Alt` number to press) to come back.
- **PowerToys color format syntax.** Formats now accept `%Re %Gr %Bl %Al` (with `b h H x X f F` styles, so `%ReX` is two uppercase hex digits), `%Hu %Sl %Sb %Si %Ll %Va %Br %In %Hn %Wh %Bn %Cy %Ma %Ye %Bk %Lc %Ca %Cb %Xv %Yv %Zv %Dv %Na`. The old `{hex}`, `{r}`, ... tokens keep working, so existing settings files are untouched. New installs get PowerToys' default list (HEX without `#`, RGB, HSL, HSV, CMYK, HSB, HSI, HWB, NCol, CIEXYZ, CIELAB, OKLCH, VEC4, Decimal, HEX Int). New tokens `%Lo %Co %Ho` give OKLCH lightness (percent), chroma and hue, and `%Al` carries the alpha set in the editor.
- **Pictures and files in the clipboard history.** A picture on the clipboard (a screenshot, "Copy image") now joins the history as a thumbnail row ("PNG image · 87.1 KB · Copied 11:56"), with the picture in the preview; Enter puts the picture itself back on the clipboard. Files copied in the file manager show as files: the name (and "and 2 more"), "EPUB publication · 1.2 MB · Copied 11:58", a thumbnail for pictures, PDFs, videos and documents, and the same preview as the Files view. The right-click menu offers **Open** (and **Show in Folder** for files) beside **Remove from History**. Pictures are saved under `~/.cache/aujar/clips` for the thumbnails only for this session (the history is never written to disk): they go when an entry goes, on "Clear history", and when the UI starts; at most 8 pictures of up to 12 MB are kept. The history is captured when the launcher opens, so a picture copied and then replaced before you open it is not seen.
- **NexDesk packaging and CI.** Each release now also builds and attaches the pinned NexDesk (`nexdesk_<version>_<arch>.deb` and a `.tar.gz`, `x86_64` and `aarch64`) using NexDesk's own `make-deb.sh`. The Aujar `.deb` and the Arch `PKGBUILD` suggest it, with the tools for video, PDF and document previews and the GNOME Settings pages. A new workflow (`.github/workflows/nexdesk.yml`) checks the submodule pin (registered, at the recorded commit, pushed), builds NexDesk, smoke-tests `--connect` and Aujar finding it, and lints the scripts; Dependabot proposes weekly pin updates. `scripts/build-nexdesk.sh` gained `--deb`.
- **Clipboard row menu like Spotlight's.** Right-click (or Ctrl+K) on a clipboard entry now offers **Copy** (Enter), **Open Link** (for a web link) and **Remove from History** (forget just that entry, here and in the app), instead of two copies of "Copy". Paste and Share are not offered: Linux gives a launcher no reliable way to type into the previous window.
- **Previews for videos and documents.** The preview pane now shows a frame of a video (about 10% in, or 3 seconds in) and the first page or slide of a document, next to the first page of a PDF it already showed. The Files grid tiles show them too, as they are made (one at a time, cached in `~/.cache/aujar/thumbs`). Videos use `ffmpegthumbnailer` or else `ffmpeg`; PDFs use `pdftoppm`; documents, books and anything else use the programs named in the standard `*.thumbnailer` files that your desktop already ships (`/usr/share/thumbnailers`). Without the tools nothing changes: the icon stays. A file that failed is not retried until the UI restarts.
- **Open a settings page by name.** Type `wifi`, `bluetooth`, `display`, `sound`, `mouse`, `printer`, `wallpaper`, `battery`, `timezone` and so on (also with "settings" after, as in `wifi settings`) and Enter opens that page of GNOME Settings (about 25 pages: network, devices, power, users, date and time, privacy, notifications, apps, sharing, accessibility...). It sits beside the quick toggles (Wi-Fi on/off, mute, dark mode) and the single "System Settings" action. It needs `gnome-control-center`; without it nothing is offered. Switch it off with Settings -> Search plugins -> *Settings pages* or `settings_panels = false` under `[plugins]`; a tip for it is in the tips panel.
- **Smooth open and close.** The launcher fades in (about 150 ms, rising a few pixels) and fades out (about 110 ms) instead of appearing and vanishing, whether it closes by Esc, launching something, the shortcut or a click elsewhere; keys pressed while it fades out are ignored. Switch it off with Settings -> Appearance -> *Animations* or `animations = false` under `[appearance]`.
- **Mouse Borders: device access sets itself up.** Reading the keyboard and mouse needs the `input` group and injecting input needs `/dev/uinput`; this used to be four manual commands and a log-out. Now `aujar mwb setup` (also `aujar-mwb setup`) does all of it after one password prompt (`sudo` in a terminal, the desktop's own dialog from the settings window) and, where `setfacl` exists, works immediately without logging out. It runs by itself when you turn on *Share keyboard and mouse* in Settings or pair a machine (in a terminal it asks first), and `scripts/install-local.sh` offers it. The `.deb`, `.rpm` and Arch packages prepare the system side on install (user, `uinput` module, udev rule); adding *your* account to `input` is only done when you ask for it. `doctor`, `status` and the error messages now say `aujar mwb setup` instead of listing manual steps. New module `permissions`, script `modules/mouse-borders/data/linux-setup.sh`.
- **Mouse Borders: pair over the network.** *Start pairing* on one machine and *Find devices* → *Pair* on the other; both screens show the same 8-digit code (Noise `NN` handshake, numeric comparison) and only after both people confirm does the key travel, encrypted. No more copying a code between machines. The pairing code stays as the fallback. New module `lan_pair`, new discovery packets with name and port.
- **Mouse Borders: drag-and-drop layout.** The layout is a 4 × 3 board you arrange by dragging machines (drop on another machine to swap), like the display arrangement in an operating system, so machines can sit left, right, above or below. New `matrix = "free"` (slot = row * 4 + column); `row` and `grid` layouts keep working and convert in place on the first drag. Pairing codes carry `free` layouts (older Aujar versions reject them).
- **Files grid and filter tokens.** The Files button now opens a grid of your recent files, in two sections like Spotlight's: **Suggestions** (the recent files you open most from Aujar, up to 5) and **Recents**. Pictures show their own thumbnail; other files show their icon and a two-line name; arrows move across and down, Enter opens, right-click for the actions menu. Typing or choosing a file type chip switches to the detailed list (kind, size, date, folder, with the preview pane). The chip you pick also shows inside the search bar as a blue token ("PDFs", or a group such as "Internet" in Applications); Backspace on an empty field removes the token first, then the scope. "View as Grid / List" in the "..." menu now covers Files too.
- **Easier to discover and use.** The round buttons, "..." and the new clear button show a tooltip on hover ("Applications", "Back to all results" when on, "Clipboard history", "More", "Clear"). A clear (x) button appears in the search bar once you have typed; it clears the text and keeps the scope. **Alt+Left / Alt+Right** switch the chips under the bar (All, Applications, Files, ...; the group chips in the Applications grid; the file types in Files), wrapping around. The footer now says what applies right now: arrows to move in the grid, Alt+arrows to filter when chips show, Backspace to go back out of a scope.
- **File rows with details.** Files and folders now read "PDF document · 57.0 KB · yesterday 9:05 PM · ~/Downloads" (kind, size, when it changed, where it is) wherever they are listed. The daemon sends each result's size and modification time (`meta:<size>:<modified>` in its detail) and the UI words them. `kind:file` (also `kind:files`, `kind:any`) matches every file and folder, and any `kind:` search may list up to 40 results (a plain name search still shows 8); the Files view uses it for typed text.
- **Nothing to remember.** A "..." button at the right end of the search bar opens a menu: **View as Grid / List** (in Applications), **Tips & shortcuts**, **Settings**. The tips panel (also F1 or Ctrl+/) lists what you can type, each with an example that fills the search field when clicked (open an app, find a file, only PDFs, math, unit conversion, lock/sleep, switch window, define, weather, web search, remote desktop, clipboard), and the keys worth knowing. An empty launcher with nothing recent shows a few of those examples as chips ("Try one of these, or just start typing"). Esc closes the menu, then the tips, then clears and closes as before.
- **File-type chips in Files.** The Files view shows All, Documents, PDFs, Images, Videos, Audio, Archives, Code and Folders; a chip searches `kind:pdf` etc. (with whatever you typed) instead of making you type it.
- **Spotlight's completion hint and top-hit icon.** While you type, the search bar shows the title of the result Enter would open in grey after your text ("fire — Firefox"), and that result's icon at the right end of the bar. It follows the selection, so arrowing down changes it; the web-search row and clipboard entries are left out.
- **Applications grid.** The Applications button now shows every installed application as an icon grid (5 per row, arrow keys move across and down, Enter opens, right-click for the actions menu) with group chips (Internet, Productivity, Media, Graphics, Development, Games, Utilities, System, ...) taken from each `.desktop` file's `Categories=`. While a round button is on, the bar shows its icon and, in the empty field, its title ("Applications", "Recent Files", "Actions", "Clipboard") like a placeholder. The scope stays on while you type, so the text searches inside it (typing `fire` in Applications filters the grid; `lock` in Actions, `url` in Clipboard, `invoice` in Files); Backspace on an empty field takes the scope off, and so does pressing the button again. `kind:app text` and `kind:action text` are searchable queries too. `kind:app` now returns up to 150 applications, in A to Z order, with the group in the result's detail; the daemon accepts search limits up to 200.
- **Clipboard view like Spotlight's.** Clipboard history now remembers when each entry was copied. The Clipboard button (or `clip`) shows a header with **Clear history**, and each row reads "Text · Copied 4:19 PM" or "URL · en.wikipedia.org · Copied 4:17 PM" (today's time, "yesterday 9:05 PM", "Mon 8:00 AM", then "N days ago") with a copy button on the right. Copying the same text again moves it to the top with the new time. Uses the system clock through `libc::localtime_r` (new direct dependency `libc`).
- **Spotlight-style launcher layout.** The search field is now a pill of its own, with four round buttons beside it (Applications, Files, Actions, Clipboard); the results sit in a separate card below, and with nothing to show only the pill and buttons remain. The buttons type `kind:app`, `kind:recent`, `kind:action` and `clip`; pressing the active one clears the query. When results hold more than one kind, chips ("All", "Applications", "Files", ...) narrow the list. New listing queries `kind:app` (all applications A to Z) and `kind:action` (all actions) return up to 48 results, with no web-search row.
- **NexDesk settings page**: install status, an Open NexDesk button and the launcher switch, in the settings window (Settings -> NexDesk).
- **`rdp <name>` in the launcher**: lists your saved NexDesk connections (`rdp`, `rdp office`, `nexdesk office`) and starts one with `nexdesk --connect "<name>"`, so NexDesk itself asks for the password. Reads only the names (and address and user) of NexDesk's `.rdp` files, never its vault. New plugin toggle `[plugins] nexdesk` (default on) and a switch under Settings -> Search plugins. Needs the NexDesk `--connect` option added alongside it.
- **NexDesk integration** (`modules/nexdesk`, `aujar nexdesk open|status`): starts the separate [NexDesk](https://github.com/4mritGiri/nexdesk) remote-access manager as a detached process and reports whether it is installed. NexDesk sources are a git submodule at `integrations/nexdesk`, excluded from the Cargo workspace (`scripts/add-nexdesk-submodule.sh`, `scripts/build-nexdesk.sh`). IPC `NexDesk` request/response (additive); `open` needs `execute_command`. See [NEXDESK](docs/NEXDESK.md).
- **Mouse Borders on macOS and Windows** (in addition to Linux): a platform-neutral input model (USB HID key codes, one master key table cross-checked against Linux, Windows and macOS codes, protocol v2), Windows backend (low-level hooks, `SendInput`, `LockWorkStation`), macOS backend (Quartz event tap, posted events, permission checks), cross-platform clipboard (`arboard`, with password-manager content never read) and paths. The Windows and macOS backends are type-checked and their logic unit-tested but **not yet run on real machines**.
- **`aujar-mwb`**, a standalone cross-platform agent and command line (Unix socket / Windows named pipe control channel, `run`, `autostart`, `doctor`, `audit`, plus every `mwb` command), and the shared `aujar-mwb-cli` crate used by it and `aujar mwb`.
- **Enterprise hardening**: a JSON-lines audit log (never contains clipboard contents or keys; rotated; private), a `doctor` preflight with per-OS fixes, start-at-login for systemd / launchd / Windows, pure-Rust crypto (no C toolchain needed on Windows/macOS), and a CI job building and testing on Linux, macOS and Windows.
- **Settings window restyled** like a macOS window: its own rounded, translucent frame with traffic-light buttons, sidebar toggle, back/forward, a breadcrumb pill, settings search (Ctrl+F) and a `...` menu; drag the title bar to move, double-click to zoom, drag the edges to resize. New Files and History pages in a collapsible "Data" group.
- **Appearance**: opacity, corner radius, blur behind windows, window buttons on/off; launcher "Move by dragging" and "Opens at" (top / center / last place; placement works on X11, dragging works everywhere).
- **Launcher**: drag the search bar or footer to move it; Spotlight-style preview pane with a large preview, kind, information table, folder contents and Open / Show in Folder buttons.
- **Redesigned settings window**: a sidebar with pages (Appearance, Search plugins, Web search, Mouse Borders, General), page titles and descriptions, plugins grouped by what they touch with an `Online` badge on those that use the network, one file per page.
- **Mouse Borders page** in the settings window: live status, pairing, a visual layout editor, switching and sharing options. Pairing codes (`aujar mwb pair`, `aujar mwb join`, or Copy / Join in the window) carry the security key and layout so nothing has to be typed.
- **Mouse Borders** (`modules/mouse-borders`, `aujar mwb ...`): share one keyboard and mouse between up to four Linux machines, with edge switching (X11), `Ctrl+Alt+1..4` jumping (X11 and Wayland), a shared clipboard (text and images), file transfer (100 MB), multi-machine input, wrap, Easy Mouse modes, corner blocking, relative movement, keep-awake and remote lock. Encrypted with a Noise `XXpsk3` channel keyed by a generated security key; off by default. Optional least-privilege system service for the login screen. See [MOUSE_BORDERS](docs/MOUSE_BORDERS.md).
- `Capability::ControlInput` and `Capability::Network`; IPC `MouseBorders` request/response (additive); `[mouse_borders]` settings.
- `Rect::new/right/bottom/contains/clamp` in `aujar-core`.
- Dictionary lookup (`define word`, `meaning of word`, `what does word mean`, and Ctrl+L on any word, like Spotlight's Cmd+L). Powered by dictionaryapi.dev; only the word you typed is sent.
- Weather (`weather paris`, `kathmandu weather`), via Open-Meteo: current conditions plus a five-day forecast; Fahrenheit/mph option.
- Stock quotes (`stock aapl`, `$tsla`, `msft share price`), via Yahoo Finance's public endpoint (unofficial, delayed).
- Sports scores (`nba`, `premier league`, `nfl scores`, `nba lakers`), via ESPN's public scoreboard (unofficial). Live games first.
- Right-click menu on results, also Ctrl+K / Shift+F10: Open, Show in Folder, Copy, Look Up, Search the Web.
- Drag a file or folder result out of the launcher into other apps (Wayland; GPUI's outbound file drag). The window stays open for 30 s after a drag leaves it, then closes.
- Window switching (`< firefox`, `win term`, `switch to mail`): GNOME via the new Aujar Windows Shell extension (`aujar gnome-extension install|remove|status`), plus Sway (`swaymsg`), Hyprland (`hyprctl`) and X11 (`wmctrl`) backends.
- Settings toggles for each new lookup; `[weather] imperial`.
- `SearchResult::detail` / IPC `SearchHit::detail` (additive) carry preview text; new result kinds `definition`, `weather`, `stock`, `sports`, `window`, `loading`, `notice`.
- Terminal applications (`Terminal=true`, e.g. htop) now launch inside a terminal emulator (`$TERMINAL`, else the first of a known list).

### Changed
- Launcher UI redesigned in the style of Spotlight: vector icon set, a search bar with a vector magnifier, rounded rows, answer cards for calculations, weather, quotes, scores and definitions, a context-aware preview pane, a quieter footer. Default width 720.

### Fixed
- **Every file type showed the same icon** on the blue token in the search bar (the Files button's folder). PDFs, pictures, videos, audio, archives, code, documents and folders now each have their own icon, on the token and on the chips; the Applications group chips and token have icons too (globe, briefcase, video, picture, code, gamepad, wrench, sliders, book). Nine new built-in icons.
- **Applications started from Aujar could not use setuid helpers.** `aujar.service` set `NoNewPrivileges=true` (and `LockPersonality=true`), and every program the launcher starts inherits them, so VirtualBox failed with "Effective UID is not root (rc=-10)" while the same app opened from the app menu worked (ping, Wireshark's capture helper and other setuid programs were affected too; `LockPersonality` also hurts some 32-bit and Wine programs). Both directives are gone, with a comment explaining why, and a test keeps sandboxing directives out of the unit. Re-run `scripts/install-local.sh` (or reinstall the package) to pick it up.
- **The launcher window fits what it shows.** It used to stay 640 px tall, leaving an empty strip of window under the results card, and the compositor drew its shadow and background around that whole rectangle (a shadow below the card and mismatched corners). The window now resizes to the search row alone, or the row plus the card (a fixed height; tall for results and tips, short for a notice or the "Try" examples), so nothing is left outside what is drawn.
- **The preview's Location row** showed the file row's new subtitle ("PDF document · 22.5 KB ...") instead of the folder. It shows the folder again, with `~` for your home.
- **Restart loops that can flicker the desktop.** A second `aujar-ui` exited with status 0 while `aujar-ui.service` had `Restart=always`, so systemd respawned it every two seconds for as long as another UI (for example a `cargo run` build) was alive. Duplicates now exit 75, which both units treat as "do not restart"; both units also stop after 5 starts in 60 s instead of looping forever.
- A second daemon deleted the socket of a running one, leaving the first running but unreachable (and both bound to the global shortcut). It now refuses with exit status 75 and a clear message; only a stale socket file left by a crash is replaced.
- `scripts/install-local.sh` rewrote the desktop file on every run, which makes GNOME Shell rescan applications and redraw the dash; it now leaves an unchanged file alone, restarts the daemon and UI in order, and warns about an `aujar-ui` started by hand. The no-window desktop entry no longer asks for a startup notification.
- Search ran on an async worker thread while holding a global mutex; searches now run on the blocking pool, concurrently, outside the lock.
- Changing any setting (even the theme) rebuilt every provider and emptied the file index until the next scan; providers now rebuild only when a provider-affecting option changed, and the settings file is checked at most once per second.
- Icons were resolved on disk for every matching application, not just the ones shown. A one-letter query probed hundreds of icon paths; only the top results are resolved now.
- Application ranking allocated two strings per candidate per keystroke; names are lower-cased once at scan time.
- File search fully sorted every hit; it now selects the top results first. Tie-breaking is deterministic.
- Newly installed applications did not appear until the daemon restarted; the application directories are re-checked every 10 s (a handful of `stat` calls unless something changed).
- The UI sent one request per keystroke and handled them one at a time, so a slow search delayed later keystrokes. Searches are now debounced (30 ms), concurrent, and only the newest reports back.
- `~` display of a path under a different user whose name starts with yours (`/home/ann2` shown as `~2`).
- Currency: the rates cache is written atomically, and after an offline start rates are retried after two minutes instead of an hour.
- Unit conversion accepts thousands separators (`1,000 m to km`).
- Preview of a huge folder counted every entry on the UI thread; it is now capped at 5,000.
- Every frame cloned every result; rows are now borrowed.
- Clipboard watcher re-parsed the settings file every 6 s and accepted clipboard text of any size; it now checks the file's modification time and ignores copies over 64 KiB.

### Added (earlier)
- `aujar shortcut install|remove`: adds/removes a GNOME custom shortcut (Ctrl+Alt+Space) running `aujar launcher toggle` via `gsettings`; works where the portal route fails (GNOME 50: "app id required"). Docs record the portal findings.
- Color picker gives up after 120 s instead of waiting forever; `aujar doctor` explains the "app id required" portal failure; troubleshooting steps for it.
- Clearer version-skew handling: the daemon answers unparseable requests with an error, and the client explains an empty reply; `install-local.sh` now restarts the daemon.
- `aujar doctor` and IPC `Status`: reports daemon reachability, session, subscribed UIs and global-shortcut state (bound trigger or the reason it is unavailable); daemon logs each shortcut press; troubleshooting guide.
- UI: Enter on a calculation result copies the answer to the clipboard.
- Color picker: `aujar color pick` (desktop portal `PickColor`, via the daemon, gated by `screen_capture`) and `aujar color convert <hex>`; hex/RGB/HSL conversion in `aujar-color` with tests.
- Packaging: `.deb` (cargo-deb), `.rpm` (cargo-generate-rpm), tarball for x86_64 and aarch64, Arch PKGBUILD, per-user `install-local.sh`; CI builds and installs the deb on every PR; tag-triggered release workflow.
- Native global hotkey (`aujar-hotkeys`): registers Ctrl+Alt+Space through the `GlobalShortcuts` portal and toggles the launcher; falls back with a log message when the portal is missing. `Options::hotkeys` (tests disable it); policy `global_hotkeys` disables it.
- GPUI spike: keyboard-driven launcher (type, Up/Down, Enter to launch, Esc to close).
- GPUI spike (`apps/aujar-ui`, pinned `gpui-pre =0.3.3` snapshot, non-default workspace member: `cargo run -p aujar-ui --release`): toggles a window from daemon events and shows search results. See docs/UI_SPIKE.md.
- IPC event stream: `Subscribe` connections, `Launcher` show/hide/toggle broadcast, `Shutdown` event; `aujar launcher` and `aujar events`.
- `aujar_ipc::{encode_line, decode_line, Envelope, subscribe, EventStream}`; daemon and client share one framing implementation.
- Daemon integration tests for the event stream. Docs: IPC protocol and keyboard-shortcut recipes.
- `Execute` IPC request and `aujar run <id>`: launches indexed applications (no shell, field codes dropped, own process group).
- Capability enforcement: each request maps to a capability; `/etc/aujar/policy.toml` can deny capabilities (fail-closed).
- `Capability::ALL` / `Capability::parse`; `tokio` `process` feature.
- Launcher engine: provider trait, application (`.desktop`) and calculator providers, tiered ranking.
- IPC `Search` request/response (protocol v1, additive) and CLI `aujar search` / `aujar modules`.
- ADR 0002 (GPUI UI proposal) and UI/UX design doc.
- Feature matrix, threat model, packaging notes, ADR process.
- Governance, security policy, code of conduct, contributing guide, issue/PR templates.
- CI matrix (Ubuntu/Fedora/Arch), MSRV, `cargo-deny`, Dependabot, release workflow.
- Daemon handles `Request::Modules`.

### Changed
- systemd unit now targets `/usr/bin/aujar` and `graphical-session.target`; removed mount-namespace hardening that fails in unprivileged user units.
- `Capability` now has a single definition in `aujar-core` (re-exported by `aujar-runtime`).
- Daemon rejects IPC clients whose uid is neither the daemon's owner nor root; 5 s request read timeout.
- Default socket path uses `XDG_RUNTIME_DIR` instead of a hard-coded uid.
- License metadata set to Apache-2.0 to match `LICENSE`.
- IPC socket is `0600`; requests capped at 64 KB; daemon handles SIGTERM.
- systemd unit and desktop entry now call `aujar daemon`.

### Fixed
- Non-exhaustive match on `Request` in the daemon.
- Rename rejects targets containing path separators, NUL, `.` or `..`.

### Removed
- Unreferenced legacy crates and apps that were never workspace members: the `powertoys-*` stubs (`crates/{config,core,daemon,ipc,platform}`, `apps/{always_on_top,color_picker,launcher,power_rename,screen_ruler}`) and the early `crates/aujar-ui`, `apps/aujar`, `apps/aujar-daemon` and `apps/aujar-settings` placeholders. `modules/workspace` stays: it is the documented placeholder for the planned workspace manager.

## [0.1.1]
- Rename engine with plan/preview, collision detection and two-phase execution.
