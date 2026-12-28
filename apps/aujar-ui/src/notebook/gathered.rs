//! The shelf beside a note: words, links, pictures and files gathered for it, to be put into the
//! text or only to be looked at. Each says where it is from, when that is known.

use super::{
    Confirm, Notebook, database::Ghost, document, look::corners, notes::NoteForm, remarks::ago,
    viewer::Shot,
};
use crate::{clips::clip_files, support::time::now_secs, theme::rounded_px};
use aujar_vault::notes::{
    Clip, ClipKind, Note, Place,
    blocks::{self, Block, Kind},
    files, pictures, shape,
};
use gpui::{
    AnyElement, ClipboardEntry, ClipboardItem, Context, ExternalPaths, FocusHandle, FontWeight,
    KeyDownEvent, MouseButton, ObjectFit, SharedString, Window, div, img, prelude::*, px, rgb,
    rgba,
};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

const WIDE: f32 = 300.;
/// As high as the bar over the note beside it.
const HEAD: f32 = 48.;
/// The longest address kept as where something is from.
const ADDRESS: usize = 2048;

/// The shelf, when it is shown.
pub(super) struct Shown {
    focus: FocusHandle,
    /// Those whose words are shown to the end.
    open: HashSet<String>,
}

/// One of the shelf, carried to the text.
pub(super) struct Dragged(pub(super) Clip);

/// The note something is for: it may be left before that is there.
enum For {
    Saved(String),
    /// The form of one that has no id yet.
    New(gpui::EntityId),
}

fn icon(kind: ClipKind) -> &'static str {
    match kind {
        ClipKind::Text => "icons/quote.svg",
        ClipKind::Link => "icons/link.svg",
        ClipKind::Picture => "icons/image.svg",
        ClipKind::File => "icons/file.svg",
    }
}

/// `clip` as it stands in a page.
fn blocks_of(clip: &Clip) -> Vec<Block> {
    match clip.kind() {
        ClipKind::Text => pictures::spread(blocks::parse(&clip.text)),
        ClipKind::Link => vec![Block::new(Kind::Text, clip.text.clone())],
        kind => {
            let picture = kind == ClipKind::Picture;
            let text = if picture { "" } else { &clip.name };

            vec![Block::new(
                Kind::File {
                    picture,
                    path: clip.file.clone(),
                },
                text,
            )]
        }
    }
}

/// The words to show of a text: not the lines that say how a block looks.
fn words(text: &str) -> String {
    let lines: Vec<&str> = text.lines().filter(|line| !shape::is_note(line)).collect();

    lines.join("\n")
}

/// Where something is from, in a few letters: the site of a page.
fn short(from: &str) -> String {
    let site = from
        .strip_prefix("https://")
        .or_else(|| from.strip_prefix("http://"))
        .and_then(|rest| rest.split(['/', '?', '#']).next());

    match site {
        // Without a name and password before it.
        Some(site) => site
            .rsplit('@')
            .next()
            .unwrap_or(site)
            .trim_start_matches("www.")
            .to_owned(),
        None => from.to_owned(),
    }
}

/// The folder of a file, with `~` for the one of the user.
fn folder_of(path: &Path) -> String {
    let Some(folder) = path.parent() else {
        return String::new();
    };
    let home = ["HOME", "USERPROFILE"]
        .iter()
        .find_map(std::env::var_os)
        .map(PathBuf::from);

    match home
        .as_ref()
        .and_then(|home| folder.strip_prefix(home).ok())
    {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~/{}", rest.display()),
        None => folder.display().to_string(),
    }
}

/// The address a browser wrote beside what was copied. Firefox writes UTF-16.
fn address(bytes: &[u8]) -> Option<String> {
    let text = if bytes.contains(&0) {
        let units = bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]));

        char::decode_utf16(units)
            .collect::<Result<String, _>>()
            .ok()?
    } else {
        String::from_utf8(bytes.to_vec()).ok()?
    };
    let address = text.trim_matches(['\0', '\u{feff}']).lines().next()?.trim();

    ((address.starts_with("https://") || address.starts_with("http://"))
        && address.len() <= ADDRESS
        && !address.contains(char::is_whitespace))
    .then(|| address.to_owned())
}

/// What is on the clipboard as the first of these types that is there: on Linux only, where GPUI
/// does not hand all of them over. An application that hangs does not answer.
fn copied_as(kinds: &[&str]) -> Option<Vec<u8>> {
    if !cfg!(target_os = "linux") {
        return None;
    }

    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty());
    let ask = |kind: Option<&str>| {
        let mut command = std::process::Command::new("timeout");

        command.arg("2");

        if wayland {
            command.args(["wl-paste", "--no-newline"]);

            match kind {
                Some(kind) => command.args(["--type", kind]),
                None => command.arg("--list-types"),
            };
        } else {
            command.args(["xclip", "-selection", "clipboard", "-o", "-t"]);
            command.arg(kind.unwrap_or("TARGETS"));
        }

        let output = command
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
            .ok()?;

        output.status.success().then_some(output.stdout)
    };
    let there = ask(None)?;
    let there = String::from_utf8_lossy(&there);
    let kind = kinds
        .iter()
        .find(|kind| there.lines().any(|line| line.trim() == **kind))?;

    ask(Some(kind))
}

/// The page that what is on the clipboard was copied from, when the browser says it.
fn copied_from() -> Option<String> {
    address(&copied_as(&[
        "text/x-moz-url-priv",
        "chromium/x-source-url",
    ])?)
}

/// The files copied in a file manager.
fn copied_files() -> Vec<PathBuf> {
    copied_as(&["text/uri-list"])
        .and_then(|list| String::from_utf8(list).ok())
        .map_or_else(Vec::new, |list| clip_files(&list))
}

impl Notebook {
    /// Whether things may be put on the shelf of the open note, or taken off.
    fn can_gather(&self) -> bool {
        !self.is_open_locked()
            && self
                .form
                .as_ref()
                .is_some_and(|form| form.note.place != Place::Trash)
    }

    pub(super) fn toggle_gathered(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.remarks.take().is_none() && self.gathered.take().is_some() {
            self.focus_text(window, cx);
        } else {
            self.show_gathered(cx);

            // Ctrl+V goes there.
            if let Some(shown) = &self.gathered {
                window.focus(&shown.focus, cx);
            }
        }

        cx.notify();
    }

    fn show_gathered(&mut self, cx: &mut Context<Self>) {
        self.remarks = None;

        if self.gathered.is_none() {
            self.gathered = Some(Shown {
                focus: cx.focus_handle(),
                open: HashSet::new(),
            });
        }
    }

    fn open_target(&self) -> Option<For> {
        let form = self.form.as_ref()?;

        Some(match form.id() {
            Some(id) => For::Saved(id.to_owned()),
            None => For::New(form.title.entity_id()),
        })
    }

    /// Change the shelf of a note, open or not. `false` when that was not possible.
    fn change_shelf(
        &mut self,
        target: &For,
        change: impl Fn(&mut Vec<Clip>),
        cx: &mut Context<Self>,
    ) -> bool {
        let change = |note: &mut Note| change(&mut note.gathered);

        match target {
            For::Saved(id) => self.set_note(id, change, cx),
            // It may have been saved in the meantime.
            For::New(form)
                if self
                    .form
                    .as_ref()
                    .is_some_and(|open| open.title.entity_id() == *form) =>
            {
                self.set_open(change, cx);
                true
            }
            For::New(_) => false,
        }
    }

    fn gather(&mut self, target: &For, clip: &Clip, cx: &mut Context<Self>) -> bool {
        self.change_shelf(target, |shelf| shelf.push(clip.clone()), cx)
    }

    /// Put what is on the clipboard on the shelf.
    fn gather_copied(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.open_target().filter(|_| self.can_gather()) else {
            return;
        };
        let Some(item) = cx.read_from_clipboard() else {
            self.gather_copied_files(target, cx);
            return;
        };
        let copied = item.entries().iter().find_map(|entry| match entry {
            ClipboardEntry::ExternalPaths(paths) => Some(paths.paths().to_vec()),
            _ => None,
        });

        let text = item.text().filter(|text| !text.trim().is_empty());
        let copied = copied.or_else(|| text.as_deref().map(clip_files));

        if let Some(paths) = copied.filter(|paths| !paths.is_empty()) {
            self.gather_files(target, paths, cx);
            return;
        }

        let now = now_secs();
        let clip = match text {
            // Notes are not encrypted.
            Some(text) if aujar_mouse_borders::secret_copy::is_secret(&text) => {
                Err("That is a password from the vault. It is not put in a note".to_owned())
            }
            Some(text) => Clip::text(&text, "", now).map_err(|error| error.to_string()),
            None => match document::picture(&item) {
                Some((bytes, ending)) => {
                    files::keep(self.notes.path(), &format!("picture.{ending}"), &bytes)
                        .and_then(|file| Clip::file(&file, "", "", now))
                        .map(Some)
                        .map_err(|error| error.to_string())
                }
                None => Ok(None),
            },
        };

        match clip {
            Ok(Some(clip)) => {
                if self.gather(&target, &clip, cx) {
                    self.find_source(target, clip, cx);
                }
            }
            Ok(None) => self.gather_copied_files(target, cx),
            Err(why) => self.fail(why),
        }

        cx.notify();
    }

    /// Ask in the background where `clip` was copied from, and note it.
    fn find_source(&self, target: For, clip: Clip, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let from = cx
                .background_executor()
                .spawn(async { copied_from() })
                .await;

            // An address copied from its own page says so already.
            if let Some(from) = from.filter(|from| *from != clip.text) {
                let _ = this.update(cx, |this, cx| {
                    this.change_shelf(
                        &target,
                        |shelf| {
                            for one in shelf.iter_mut().filter(|one| one.id == clip.id) {
                                one.from.clone_from(&from);
                            }
                        },
                        cx,
                    );
                });
            }
        })
        .detach();
    }

    /// Nothing GPUI can read is copied: it may be files.
    fn gather_copied_files(&self, target: For, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let paths = cx
                .background_executor()
                .spawn(async { copied_files() })
                .await;
            let _ = this.update(cx, |this, cx| {
                if paths.is_empty() {
                    this.say("Nothing is copied that can be kept here");
                    cx.notify();
                } else {
                    this.gather_files(target, paths, cx);
                }
            });
        })
        .detach();
    }

    /// Copy these files beside the notes and put them on the shelf.
    fn gather_files(&self, target: For, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let notes_file = self.notes.path().to_owned();

        cx.spawn(async move |this, cx| {
            let kept = cx
                .background_executor()
                .spawn(async move {
                    paths
                        .into_iter()
                        .map(|path| {
                            let name = document::name_of(&path);
                            let clip = files::keep_file(&notes_file, &path).and_then(|file| {
                                Clip::file(&file, &name, &folder_of(&path), now_secs())
                            });

                            (name, clip)
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                for (name, clip) in kept {
                    match clip {
                        Ok(clip) => {
                            if !this.gather(&target, &clip, cx) {
                                this.fail(format!("{name} was not added: its note is closed"));
                            }
                        }
                        Err(error) => this.fail(format!("{name} was not added: {error}")),
                    }
                }

                cx.notify();
            });
        })
        .detach();
    }

    fn choose_for_shelf(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.open_target().filter(|_| self.can_gather()) else {
            return;
        };
        let chosen = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Add".into()),
        });

        cx.spawn(async move |this, cx| {
            let paths = match chosen.await {
                Ok(Ok(Some(paths))) => paths,
                Ok(Ok(None)) => return,
                _ => Vec::new(),
            };
            let _ = this.update(cx, |this, cx| {
                if paths.is_empty() {
                    this.fail("No file dialog on this desktop. Drop the file here instead");
                }

                this.gather_files(target, paths, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Move the picked words or blocks of the page to the shelf.
    pub(super) fn gather_picked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.open_target().filter(|_| self.can_gather()) else {
            return;
        };
        let Some(doc) = self.doc() else {
            return;
        };
        let now = now_secs();
        let from = "This note";
        let range = doc.range();
        let clip = match range {
            Some((first, last)) => {
                let picked = &doc.blocks(cx)[first..=last];

                match picked {
                    [
                        Block {
                            kind: Kind::File { path, .. },
                            text,
                            ..
                        },
                    ] if path.starts_with("files/") => Clip::file(path, text, from, now).map(Some),
                    _ => Clip::text(&blocks::write(picked), from, now),
                }
            }
            None => {
                let words = doc
                    .field()
                    .map(|area| area.read(cx).selected_text().to_owned());

                Clip::text(&words.unwrap_or_default(), from, now)
            }
        };

        match clip {
            // Out of the text only once it is on the shelf.
            Ok(Some(clip)) => {
                if self.gather(&target, &clip, cx) {
                    if range.is_some() {
                        self.drop_blocks(window, cx);
                    } else {
                        self.format(window, cx, |area, cx| area.insert("", cx));
                    }

                    self.show_gathered(cx);
                }
            }
            Ok(None) => {}
            Err(error) => self.fail(format!("Not gathered: {error}")),
        }

        cx.notify();
    }

    pub(super) fn drop_clip(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(target) = self.open_target().filter(|_| self.can_gather()) {
            self.change_shelf(&target, |shelf| shelf.retain(|clip| clip.id != id), cx);
        }
    }

    /// Put `clip` into the text: after the block `after`, or where the caret is. It stays on the
    /// shelf.
    pub(super) fn put_clip(
        &mut self,
        clip: &Clip,
        after: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_fixed() || !self.form.as_ref().is_some_and(NoteForm::writes) {
            return;
        }

        // The note is under the shelf.
        if self.is_small() {
            self.gathered = None;
        }

        let mut blocks = blocks_of(clip);
        let Some(doc) = self.doc() else {
            let text = format!("\n{}\n", blocks::write(&blocks));

            self.format(window, cx, |area, cx| area.insert(&text, cx));
            return;
        };
        let at = after
            .unwrap_or_else(|| doc.range().map_or_else(|| doc.at(), |(_, last)| last))
            .min(self.last_block());
        let piece = &doc.pieces[at];
        let empty = piece.kind == Kind::Text && piece.area.read(cx).text().is_empty();
        let start = if empty { at } else { at + 1 };

        // Somewhere to go on under it.
        if at == self.last_block() && blocks.last().is_none_or(|last| !last.kind.has_text()) {
            blocks.push(Block::default());
        }

        let end = self.put_blocks(start..at + 1, &blocks, window, cx);

        self.enter(end.saturating_sub(1), true, None, window, cx);
        self.doc_changed(None, cx);
        cx.notify();
    }

    fn open_clip(&mut self, clip: &Clip, window: &mut Window, cx: &mut Context<Self>) {
        match clip.kind() {
            ClipKind::Link => self.open_address(&clip.text, cx),
            ClipKind::File => self.open_attachment(&clip.file, (&clip.name, None), window, cx),
            ClipKind::Picture => {
                let Some(form) = &self.form else {
                    return;
                };
                let note = form.id().unwrap_or_default();
                let shots = form
                    .note
                    .gathered
                    .iter()
                    .filter(|clip| clip.kind() == ClipKind::Picture)
                    .map(|clip| Shot {
                        path: clip.file.clone(),
                        caption: clip.name.clone(),
                        note: note.to_owned(),
                    })
                    .collect();

                self.view_picture(shots, &clip.file, window, cx);
            }
            ClipKind::Text => {
                if let Some(shown) = &mut self.gathered
                    && !shown.open.remove(&clip.id)
                {
                    shown.open.insert(clip.id.clone());
                }
            }
        }

        cx.notify();
    }

    fn copy_clip(&mut self, clip: &Clip, cx: &mut Context<Self>) {
        match clip.kind() {
            ClipKind::Picture => self.copy_in_note(&clip.file, cx),
            _ => {
                cx.write_to_clipboard(ClipboardItem::new_string(clip.text.clone()));
                self.say("Copied");
            }
        }

        cx.notify();
    }

    // ---- Drawing ---------------------------------------------------------------------------

    fn clip_card(
        &self,
        shown: &Shown,
        clip: &Clip,
        now: u64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let kind = clip.kind();
        let id = &clip.id;
        let group = SharedString::from(format!("clip-{id}"));
        let whole = shown.open.contains(id);
        let writes = !self.is_fixed() && self.form.as_ref().is_some_and(NoteForm::writes);
        let title = match kind {
            ClipKind::Text => words(&clip.text),
            ClipKind::Link => clip.text.clone(),
            ClipKind::Picture => clip.name.clone(),
            ClipKind::File if clip.name.is_empty() => "File".to_owned(),
            ClipKind::File => clip.name.clone(),
        };
        let picture = (kind == ClipKind::Picture).then(|| {
            let frame = rounded_px(div(), 6.)
                .w_full()
                .h(px(130.))
                .overflow_hidden()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(look.fill2));

            match self.small_of(&clip.file, cx) {
                Some(small) => frame.child(img(small).size_full().object_fit(ObjectFit::Contain)),
                // Being made, or on its way from another computer.
                None => frame.child(self.icon("icons/image.svg", 20., look.ink3)),
            }
        });
        let ghost = SharedString::from(match (title.lines().next(), kind) {
            (Some(line), _) if !line.is_empty() => line.chars().take(60).collect::<String>(),
            _ => "Picture".to_owned(),
        });
        let from_web = clip.is_from_web();
        let origin = (!clip.from.is_empty()).then(|| {
            let from = clip.from.clone();

            div()
                .id(SharedString::from(format!("clip-from-{id}")))
                .min_w_0()
                .truncate()
                .child(short(&clip.from))
                .when(self.pop.is_none(), |this| {
                    this.tooltip(look.tip(clip.from.clone()))
                })
                .when(from_web, |this| {
                    this.cursor_pointer()
                        .text_color(rgb(look.accent_ink))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.open_address(&from, cx);
                        }))
                })
        });
        let (put, copy, gone, open, carried) = (
            clip.clone(),
            clip.clone(),
            clip.id.clone(),
            clip.clone(),
            clip.clone(),
        );
        // Over the time: the source keeps its room.
        let buttons = div()
            .absolute()
            .right(px(6.))
            .bottom(px(8.))
            .flex()
            .bg(rgb(look.raise))
            .invisible()
            .group_hover(group.clone(), |style| style.visible())
            .when(writes, |this| {
                this.child(
                    self.icon_button(
                        format!("clip-put-{id}"),
                        "icons/enter.svg",
                        "Put it into the note",
                        false,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.put_clip(&put, None, window, cx);
                    })),
                )
            })
            .when(kind != ClipKind::File, |this| {
                this.child(
                    self.icon_button(format!("clip-copy-{id}"), "icons/copy.svg", "Copy", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.copy_clip(&copy, cx);
                        })),
                )
            })
            .when(self.can_gather(), |this| {
                this.child(
                    self.icon_button(
                        format!("clip-drop-{id}"),
                        "icons/x.svg",
                        "Take it off the shelf",
                        false,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.ask(Confirm::DropClip(gone.clone()), window, cx);
                    })),
                )
            });

        rounded_px(div(), 10.)
            .id(SharedString::from(format!("clip-card-{id}")))
            .group(group)
            .relative()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(6.))
            .p(px(10.))
            .border_1()
            .border_color(rgba(look.line2))
            .bg(rgb(look.raise))
            .cursor_pointer()
            .hover(move |style| style.border_color(rgba(look.ink3 << 8 | 0x90)))
            .on_click(cx.listener(move |this, _, window, cx| this.open_clip(&open, window, cx)))
            .when(writes, |this| {
                this.on_drag(Dragged(carried), move |_, offset, _, cx| {
                    let ghost = Ghost(ghost.clone(), look.raise, look.ink, offset);

                    cx.new(|_| ghost)
                })
            })
            .children(picture)
            .when(!title.is_empty(), |this| {
                this.child(
                    div()
                        .flex()
                        .gap(px(7.))
                        .child(div().pt(px(3.)).flex_shrink_0().child(self.icon(
                            icon(kind),
                            13.,
                            look.ink3,
                        )))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(13.))
                                .line_height(px(19.))
                                .when(!whole, |this| this.line_clamp(5).text_ellipsis())
                                .child(title),
                        ),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .h(px(24.))
                    .text_size(px(11.5))
                    .text_color(rgb(look.ink3))
                    .children(origin)
                    .child(div().flex_shrink_0().child(ago(clip.at, now))),
            )
            .child(buttons)
            .into_any_element()
    }

    /// Not when a file or the settings are shown in the note's place.
    pub(super) fn shows_gathered(&self) -> bool {
        self.gathered.is_some()
            && self.form.is_some()
            && self.sticky.is_none()
            && self.reader.is_none()
            && self.prefs.is_none()
    }

    pub(super) fn gathered_panel(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let shown = self.gathered.as_ref().filter(|_| self.shows_gathered())?;
        let form = self.form.as_ref()?;

        let look = self.look;
        let now = now_secs();
        let can = self.can_gather();
        // The newest on top.
        let cards: Vec<AnyElement> = form
            .note
            .gathered
            .iter()
            .rev()
            .map(|clip| self.clip_card(shown, clip, now, cx))
            .collect();
        let count = cards.len();
        let focus = shown.focus.clone();

        Some(
            corners(div(), self.panel_corners())
                .id("gathered")
                .track_focus(&shown.focus)
                .map(|this| match self.is_small() {
                    true => this.flex_1().min_w_0(),
                    false => this.w(px(WIDE)).flex_shrink_0(),
                })
                .h_full()
                .flex()
                .flex_col()
                .bg(rgb(look.canvas))
                .border_l_1()
                .border_color(rgba(look.line))
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    window.focus(&focus, cx);
                })
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    if event.keystroke.modifiers.secondary(cx) && event.keystroke.key == "v" {
                        cx.stop_propagation();
                        this.gather_copied(cx);
                    }
                }))
                .when(can, |this| {
                    this.drag_over::<ExternalPaths>(move |style, _, _, _| {
                        style.bg(rgba(look.selected))
                    })
                    .on_drop(cx.listener(
                        |this, dropped: &ExternalPaths, _, cx| {
                            if let Some(target) = this.open_target() {
                                this.gather_files(target, dropped.paths().to_vec(), cx);
                            }
                        },
                    ))
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .flex_shrink_0()
                        .h(px(HEAD))
                        .pl_4()
                        .pr_2()
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(match count {
                                    0 => "Gathered".to_owned(),
                                    count => format!("Gathered ({count})"),
                                }),
                        )
                        .when(can, |this| {
                            this.child(
                                self.icon_button(
                                    "gathered-paste",
                                    "icons/clipboard.svg",
                                    "Paste here   Ctrl+V",
                                    false,
                                )
                                .on_click(cx.listener(|this, _, _, cx| this.gather_copied(cx))),
                            )
                            .child(
                                self.icon_button(
                                    "gathered-add",
                                    "icons/plus.svg",
                                    "Add files\u{2026}",
                                    false,
                                )
                                .on_click(cx.listener(|this, _, _, cx| this.choose_for_shelf(cx))),
                            )
                        })
                        .child(
                            self.icon_button(
                                "gathered-close",
                                "icons/chevrons-right.svg",
                                "Hide   Alt+G",
                                false,
                            )
                            .on_click(
                                cx.listener(|this, _, window, cx| this.toggle_gathered(window, cx)),
                            ),
                        ),
                )
                .child(
                    div()
                        .id("clips")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .px_3()
                        .pb_3()
                        .children(cards)
                        .when(count == 0, |this| {
                            this.child(
                                self.dim(if can {
                                    "What you gather for this note stays here, with where it is \
                                     from. Copy something and paste it here, drop files, or \
                                     right-click words in the note and choose Move to Gathered"
                                } else {
                                    "Nothing is gathered for this note"
                                })
                                .px_1()
                                .line_height(px(18.)),
                            )
                        }),
                )
                .into_any_element(),
        )
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_beside_a_copy_is_read() {
        let page = "https://example.com/a?b=c";
        let wide: Vec<u8> = page.encode_utf16().flat_map(u16::to_le_bytes).collect();

        assert_eq!(address(&wide).as_deref(), Some(page));
        assert_eq!(address(page.as_bytes()).as_deref(), Some(page));
        assert_eq!(
            address(format!("{page}\nA title").as_bytes()).as_deref(),
            Some(page)
        );

        for odd in ["", "about:blank", "file:///etc/passwd", "https://a b", "\0"] {
            assert_eq!(address(odd.as_bytes()), None, "{odd}");
        }

        assert_eq!(address(&[0xff, 0xfe, 0xfd]), None);
        assert_eq!(
            address(format!("https://{}", "a".repeat(ADDRESS)).as_bytes()),
            None
        );
    }

    #[test]
    fn a_source_is_named_shortly() {
        assert_eq!(short("https://www.example.com/a/b?c"), "example.com");
        assert_eq!(short("http://me:secret@example.com:80/"), "example.com:80");
        assert_eq!(short("~/Downloads"), "~/Downloads");
        assert_eq!(folder_of(Path::new("/srv/files/a.pdf")), "/srv/files");
    }

    #[test]
    fn what_a_clip_becomes_in_a_page() {
        let text = |text: &str| blocks_of(&Clip::text(text, "", 1).unwrap().unwrap());

        assert_eq!(text("# Title\n\nWords").len(), 2);
        assert_eq!(text("https://example.com")[0].text, "https://example.com");

        let picture = blocks_of(&Clip::file("files/a.png", "Lake.png", "", 1).unwrap());

        assert_eq!(blocks::write(&picture), "![](files/a.png)");

        let file = blocks_of(&Clip::file("files/a.pdf", "Bill.pdf", "", 1).unwrap());

        assert_eq!(blocks::write(&file), "[Bill.pdf](files/a.pdf)");
        assert_eq!(words("<!-- aujar align=center -->\nHello"), "Hello");
    }
}

// endregion: --- Tests
