//! Asking before something is deleted: a red bar over the results naming what goes, with
//! Cancel and a red button. Enter confirms; Esc, or any other key, cancels.

use super::launcher_view::LauncherView;
use crate::support::text::first_chars;
use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px, rgb, rgba};

/// A delete waiting for its confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingDelete {
    /// "Clear history" in the clipboard view (pinned entries stay).
    ClearClips,
    /// "Remove from History" on one clipboard entry, known by its text.
    RemoveClip(String),
    /// Several marked clipboard entries, known by their texts.
    RemoveClips(Vec<String>),
    /// The ✕ of a Patro event or note: its id and title.
    RemoveNote { id: String, title: String },
    /// "Move to Trash" (Delete) on a file or folder: it can be restored from the Trash.
    Trash {
        path: std::path::PathBuf,
        name: String,
        folder: bool,
    },
    /// "Delete Permanently" (Shift+Delete): gone for good, no Trash.
    Delete {
        path: std::path::PathBuf,
        name: String,
        folder: bool,
    },
}

impl PendingDelete {
    /// The question on the bar, naming what would be deleted.
    pub fn question(&self) -> String {
        match self {
            Self::ClearClips => "Clear clipboard history? Pinned entries stay.".to_owned(),
            Self::RemoveClip(text) => match quoted(text) {
                Some(name) => format!("Remove {name} from history?"),
                None => "Remove this entry from history?".to_owned(),
            },
            Self::RemoveClips(texts) => match texts.as_slice() {
                [one] => Self::RemoveClip(one.clone()).question(),
                many => format!("Remove {} entries from history?", many.len()),
            },
            Self::RemoveNote { title, .. } => match quoted(title) {
                Some(name) => format!("Delete {name}?"),
                None => "Delete this note?".to_owned(),
            },
            Self::Trash { name, folder, .. } => {
                let name = quoted(name).unwrap_or_else(|| "this item".to_owned());

                if *folder {
                    format!("Move the folder {name} and everything in it to the Trash?")
                } else {
                    format!("Move {name} to the Trash?")
                }
            }
            Self::Delete { name, folder, .. } => {
                let name = quoted(name).unwrap_or_else(|| "this item".to_owned());

                if *folder {
                    format!("Delete the folder {name} and everything in it permanently?")
                } else {
                    format!("Delete {name} permanently? It won't go to the Trash.")
                }
            }
        }
    }

    /// The label of the red button.
    pub fn verb(&self) -> &'static str {
        match self {
            Self::ClearClips => "Clear",
            Self::RemoveClip(_) | Self::RemoveClips(_) => "Remove",
            Self::RemoveNote { .. } => "Delete",
            Self::Trash { .. } => "Move to Trash",
            Self::Delete { .. } => "Delete",
        }
    }
}

/// The first line of `text`, short and in quotes; `None` when there is nothing to show.
fn quoted(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty())?;
    let short = first_chars(line, 40);

    Some(format!("\u{201c}{short}\u{201d}"))
}

impl LauncherView {
    /// Show the bar for `pending`; nothing is deleted yet.
    pub fn ask_delete(&mut self, pending: PendingDelete, cx: &mut Context<Self>) {
        self.pending_delete = Some(pending);
        cx.notify();
    }

    /// The red button, or Enter: delete what the bar names.
    pub fn confirm_delete(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = self.pending_delete.take() else {
            return;
        };

        match pending {
            PendingDelete::ClearClips => self.clear_clips(cx),
            PendingDelete::RemoveClip(text) => self.remove_clip_text(&text, cx),
            PendingDelete::RemoveClips(texts) => self.remove_clip_texts(&texts, cx),
            PendingDelete::RemoveNote { id, .. } => self.remove_note(&id, cx),
            PendingDelete::Trash { path, name, .. } => self.trash(path, name, cx),
            PendingDelete::Delete { path, name, .. } => self.delete_permanently(path, name, cx),
        }

        cx.notify();
    }

    /// Cancel, Esc or any other key: keep everything.
    pub fn cancel_delete(&mut self, cx: &mut Context<Self>) {
        if self.pending_delete.take().is_some() {
            cx.notify();
        }
    }

    /// Keys while the bar is up. Returns whether the key was used (Enter, Esc); any other key
    /// cancels and is then handled as usual.
    pub fn on_delete_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        if self.pending_delete.is_none() {
            return false;
        }

        match key {
            "enter" => {
                self.confirm_delete(cx);
                true
            }
            "escape" => {
                self.cancel_delete(cx);
                true
            }
            _ => {
                self.cancel_delete(cx);
                false
            }
        }
    }

    /// The red bar: a warning, the question, Cancel (Esc) and the red button (Enter).
    pub fn render_delete_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let pending = self.pending_delete.as_ref()?;
        let pal = self.palette;
        let wash = (pal.danger << 8) | 0x1f;

        let cancel = div()
            .id("delete-cancel")
            .px_3()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .text_sm()
            .text_color(rgb(pal.text))
            .border_1()
            .border_color(rgba(pal.keycap_border))
            .hover(|style| style.bg(rgba(pal.hover)))
            .tooltip(self.hover_tip("Keep it (Esc)"))
            .child("Cancel")
            .on_click(cx.listener(|this, _event, _window, cx| this.cancel_delete(cx)));

        let confirm = div()
            .id(SharedString::from("delete-confirm"))
            .px_3()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .bg(rgb(pal.danger))
            .text_color(rgb(0xffffff))
            .hover(|style| style.opacity(0.85))
            .tooltip(self.hover_tip("Cannot be undone (Enter)"))
            .child(pending.verb())
            .on_click(cx.listener(|this, _event, _window, cx| this.confirm_delete(cx)));

        Some(
            div()
                .mx_4()
                .mt_3()
                .mb_1()
                .px_3()
                .py_2()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .rounded_lg()
                .bg(rgba(wash))
                .border_1()
                .border_color(rgba((pal.danger << 8) | 0x66))
                .child(self.glyph("icons/trash.svg", 15., pal.danger))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .text_sm()
                        .text_color(rgb(pal.text))
                        .child(pending.question()),
                )
                .child(cancel)
                .child(confirm)
                .into_any_element(),
        )
    }
}

// region:    --- Tests

#[cfg(test)]
#[path = "confirm_tests.rs"]
mod tests;

// endregion: --- Tests
