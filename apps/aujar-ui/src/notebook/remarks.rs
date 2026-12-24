//! Comments: beside the open note, or all those of the notes in a folder.

use super::{Notebook, Page, when};
use crate::{support::time::now_secs, text_area::TextArea, theme::rounded_px};
use aujar_vault::notes::{Comment, Place};
use gpui::{
    AnyElement, Context, Entity, Focusable, FontWeight, Window, div, prelude::*, px, rgb, rgba,
};

const WIDE: f32 = 292.;

/// The panel with the comments.
pub(super) struct Remarks {
    pub(super) field: Entity<TextArea>,
    /// The words the next one is about.
    about: String,
    /// Those that are done too.
    all: bool,
}

/// A comment to be shown: its note's id and title, where it is among those of the note, and it.
type Row = (String, String, usize, Comment);

impl Notebook {
    /// Show the comments, with those that are done when `all`.
    pub(super) fn open_remarks(&mut self, all: bool, window: &mut Window, cx: &mut Context<Self>) {
        let field = self.field("", "Comment, Enter adds it", false, window, cx);

        if self.form.is_some() {
            window.focus(&field.focus_handle(cx), cx);
        }

        self.remarks = Some(Remarks {
            field,
            about: String::new(),
            all,
        });
        cx.notify();
    }

    /// Comment on the selected words.
    pub(super) fn remark_on_words(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let words = self
            .form
            .as_ref()
            .map(|form| form.area().read(cx).selected_text().trim().to_owned())
            .unwrap_or_default();

        self.open_remarks(false, window, cx);

        if let Some(remarks) = &mut self.remarks {
            remarks.about = crate::support::text::first_chars(&words, 160);
        }
    }

    /// Comment on the picked blocks.
    pub(super) fn remark_on_blocks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let words = self
            .doc()
            .and_then(|doc| {
                let (first, last) = doc.range()?;
                let blocks = doc.blocks(cx);
                let words = blocks[first..=last].iter().map(|block| {
                    let cells = block.rows.iter().flatten();

                    std::iter::once(&block.text)
                        .chain(cells)
                        .map(|text| crate::text_area::without_marks(text))
                        .filter(|text| !text.trim().is_empty())
                        .collect::<Vec<_>>()
                        .join(" ")
                });

                Some(words.collect::<Vec<_>>().join(" "))
            })
            .unwrap_or_default();

        self.open_remarks(false, window, cx);

        if let Some(remarks) = &mut self.remarks {
            remarks.about = crate::support::text::first_chars(words.trim(), 160);
        }
    }

    pub(super) fn is_remark(&self, area: &Entity<TextArea>) -> bool {
        self.remarks
            .as_ref()
            .is_some_and(|remarks| remarks.field == *area)
    }

    /// Enter in the field.
    pub(super) fn add_remark(&mut self, cx: &mut Context<Self>) {
        self.save_note(cx);

        let id = self
            .form
            .as_ref()
            .and_then(|form| form.id())
            .map(str::to_owned);
        let (Some(remarks), Some(id)) = (&mut self.remarks, id) else {
            self.fail("Write something in the note first");
            return;
        };
        let text = remarks.field.read(cx).text().trim().to_owned();

        if text.is_empty() {
            return;
        }

        let comment = Comment {
            text,
            about: std::mem::take(&mut remarks.about),
            at: now_secs(),
            done: false,
        };

        remarks.field.update(cx, |field, cx| field.set_text("", cx));
        self.set_note(&id, |note| note.comments.push(comment.clone()), cx);
    }

    pub(super) fn drop_remark(&mut self, id: &str, at: usize, cx: &mut Context<Self>) {
        self.set_note(
            id,
            |note| {
                if at < note.comments.len() {
                    note.comments.remove(at);
                }
            },
            cx,
        );
    }

    fn remark_rows(&self, all: bool) -> Vec<Row> {
        let open = self.form.as_ref().and_then(|form| form.id());
        let folder = match &self.page {
            Page::Folder(folder) => folder.as_str(),
            _ => "",
        };
        let mut rows: Vec<Row> = self
            .notes
            .all()
            .iter()
            .filter(|note| match open {
                Some(id) => note.id == id,
                None => note.place != Place::Trash && (folder.is_empty() || note.is_in(folder)),
            })
            .flat_map(|note| {
                note.comments.iter().enumerate().map(|(at, comment)| {
                    (
                        note.id.clone(),
                        note.heading().to_owned(),
                        at,
                        comment.clone(),
                    )
                })
            })
            .filter(|(_, _, _, comment)| all || !comment.done)
            .collect();

        rows.sort_by_key(|(_, _, _, comment)| std::cmp::Reverse(comment.at));
        rows
    }

    pub(super) fn remarks_panel(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let remarks = self.remarks.as_ref()?;
        let look = self.look;
        let now = now_secs();
        let on_note = self.form.is_some();
        let rows = self.remark_rows(remarks.all);
        let none = rows.is_empty();
        let rows = rows
            .into_iter()
            .enumerate()
            .map(|(index, (id, title, at, comment))| {
                let (tick, open, drop) = (id.clone(), id.clone(), id);
                let done = comment.done;

                rounded_px(div(), 9.)
                    .flex_shrink_0()
                    .p(px(10.))
                    .border_1()
                    .border_color(rgba(look.line2))
                    .bg(rgba(look.fill))
                    .when(done, |this| this.opacity(0.6))
                    .when(!on_note, |this| {
                        this.child(
                            div()
                                .id(("remark-note", index))
                                .pb(px(4.))
                                .truncate()
                                .cursor_pointer()
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(look.accent_ink))
                                .child(title)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_note(&open, window, cx);
                                })),
                        )
                    })
                    .when(!comment.about.is_empty(), |this| {
                        this.child(
                            div()
                                .mb(px(5.))
                                .pl(px(7.))
                                .border_l_2()
                                .border_color(rgb(look.warn))
                                .text_size(px(11.5))
                                .text_color(rgb(look.ink2))
                                .line_clamp(3)
                                .child(comment.about.clone()),
                        )
                    })
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(19.))
                            .child(comment.text.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .pt(px(4.))
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(11.))
                                    .text_color(rgb(look.ink3))
                                    .child(when::text(comment.at, now)),
                            )
                            .child(
                                self.icon_button(
                                    format!("remark-done-{index}"),
                                    "icons/check.svg",
                                    if done { "Open again" } else { "Resolve" },
                                    done,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.set_note(
                                            &tick,
                                            |note| {
                                                if let Some(comment) = note.comments.get_mut(at) {
                                                    comment.done = !done;
                                                }
                                            },
                                            cx,
                                        );
                                    },
                                )),
                            )
                            .child(
                                self.icon_button(
                                    format!("remark-drop-{index}"),
                                    "icons/trash.svg",
                                    "Delete",
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.ask(
                                            super::Confirm::DropRemark(drop.clone(), at),
                                            window,
                                            cx,
                                        );
                                    },
                                )),
                            ),
                    )
            });

        Some(
            div()
                .w(px(WIDE))
                .h_full()
                .flex_shrink_0()
                .flex()
                .flex_col()
                .bg(rgba(look.side))
                .border_l_1()
                .border_color(rgba(look.line))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .flex_shrink_0()
                        .h(px(48.))
                        .pl_4()
                        .pr_2()
                        .border_b_1()
                        .border_color(rgba(look.line))
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Comments"),
                        )
                        .child(self.chip("remarks-all", remarks.all, "Resolved").on_click(
                            cx.listener(|this, _, _, cx| {
                                if let Some(remarks) = &mut this.remarks {
                                    remarks.all = !remarks.all;
                                }

                                cx.notify();
                            }),
                        ))
                        .child(
                            self.icon_button("remarks-close", "icons/x.svg", "Close", false)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.remarks = None;
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    div()
                        .id("remarks")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p_3()
                        .when(none, |this| {
                            this.child(self.dim(if on_note {
                                "No comments yet. Select words in a page to comment on them"
                            } else {
                                "No comments in here"
                            }))
                        })
                        .children(rows),
                )
                .when(on_note, |this| {
                    this.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .flex_shrink_0()
                            .p_3()
                            .border_t_1()
                            .border_color(rgba(look.line))
                            .when(!remarks.about.is_empty(), |this| {
                                this.child(
                                    self.dim(format!("\u{201c}{}\u{201d}", remarks.about))
                                        .line_clamp(2),
                                )
                            })
                            // `boxed` grows, which in a column would be its height.
                            .child(div().flex().child(self.boxed(remarks.field.clone()))),
                    )
                })
                .into_any_element(),
        )
    }
}
