//! "New Random Password" in the preview pane: the password in a field you can edit, made again
//! with another length or without symbols, and copied. Enter copies the one that is shown.

use super::launcher_view::LauncherView;
use crate::{
    secret_parts,
    support::vault_session,
    text_area::{TextArea, TextAreaEvent},
    theme::{MONO, rounded_px},
};
use aujar_ipc::SearchHit;
use aujar_vault::{
    Secret,
    generate::{self, LENGTHS},
};
use gpui::{
    AnyElement, AppContext, Context, Entity, Focusable, FontWeight, SharedString, Subscription,
    Window, div, prelude::*, px, rgb, rgba,
};

/// The result that shows it.
pub(super) const ID: &str = "vault:generate";

/// How much longer or shorter the - and + buttons make it.
const STEP: usize = 2;

pub(super) struct NewPassword {
    field: Entity<TextArea>,
    length: usize,
    symbols: bool,
    _subscription: Subscription,
}

fn stepped(length: usize, longer: bool) -> usize {
    let length = if longer {
        length + STEP
    } else {
        length.saturating_sub(STEP)
    };

    length.clamp(*LENGTHS.start(), *LENGTHS.end())
}

impl LauncherView {
    pub(super) fn new_password_selected(&self) -> bool {
        self.results
            .get(self.selected)
            .is_some_and(|hit| hit.id == ID)
    }

    /// Before each frame: make the first password once its result is selected. It stays the same
    /// until the launcher closes or another is asked for.
    pub(super) fn follow_new_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.new_password.is_some() || !self.new_password_selected() {
            return;
        }

        let style = self.text_area_style(MONO, 15., FontWeight::NORMAL);
        let field = cx.new(|cx| {
            TextArea::new("", style, cx)
                .editable(true)
                .single_line()
                .private()
        });
        let subscription = cx.subscribe_in(&field, window, Self::on_new_password_event);

        self.new_password = Some(NewPassword {
            field,
            length: 20,
            symbols: true,
            _subscription: subscription,
        });
        self.make_new_password(cx);
    }

    /// Replace the password by a new one.
    pub(super) fn make_new_password(&mut self, cx: &mut Context<Self>) {
        let Some(new) = &self.new_password else {
            return;
        };

        match generate::password(new.length, new.symbols) {
            Ok(made) => {
                new.field
                    .update(cx, |field, cx| field.set_text(made.reveal(), cx));
                self.notice = None;
            }
            Err(error) => self.status = Some(format!("No password: {error}")),
        }

        cx.notify();
    }

    /// Copy what the field holds; `close` the launcher afterwards.
    pub(super) fn copy_new_password(
        &mut self,
        close: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(new) = &self.new_password else {
            return;
        };
        let password = Secret::new(new.field.read(cx).text());
        let copied = if password.is_empty() {
            Err("There is nothing to copy".to_owned())
        } else {
            vault_session::copy(&password, cx)
        };

        match copied {
            Ok(()) if close => self.close(window, cx),
            Ok(()) => self.say_copied("Password"),
            Err(error) => self.status = Some(error),
        }

        cx.notify();
    }

    fn on_new_password_event(
        &mut self,
        _field: &Entity<TextArea>,
        event: &TextAreaEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            // The strength follows.
            TextAreaEvent::Changed => cx.notify(),
            TextAreaEvent::Submit => self.copy_new_password(true, window, cx),
            TextAreaEvent::Escape | TextAreaEvent::Unhandled | TextAreaEvent::Step { .. } => {
                window.focus(&self.focus_handle, cx);
            }
            TextAreaEvent::Link(_) => {}
        }
    }

    pub(super) fn render_new_password(
        &self,
        hit: &SearchHit,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let new = self.new_password.as_ref().filter(|_| hit.id == ID)?;
        let pal = self.palette;
        let strength = generate::strength(new.field.read(cx).text());
        let edited = new.field.clone();
        let button = |id: &'static str, icon: &'static str, label: &'static str, main: bool| {
            let ink = if main { pal.on_accent } else { pal.text };

            rounded_px(div(), 8.)
                .id(id)
                .flex()
                .items_center()
                .gap_1p5()
                .h(px(30.))
                .px_2()
                .cursor_pointer()
                .text_sm()
                .text_color(rgb(ink))
                .when(main, |this| {
                    this.bg(rgb(pal.accent)).hover(|style| style.opacity(0.88))
                })
                .when(!main, |this| {
                    this.bg(rgba(pal.subtle))
                        .border_1()
                        .border_color(rgba(pal.border))
                        .hover(|style| style.bg(rgba(pal.hover)))
                })
                .child(self.glyph(icon, 13., ink))
                .child(label)
        };
        let step = |id: &'static str, sign: &'static str, longer: bool, cx: &mut Context<Self>| {
            rounded_px(div(), 7.)
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .size(px(26.))
                .cursor_pointer()
                .text_sm()
                .text_color(rgb(pal.text))
                .bg(rgba(pal.pill))
                .hover(|style| style.bg(rgba(pal.hover)))
                .child(sign)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(new) = &mut this.new_password {
                        let length = stepped(new.length, longer);

                        if length != new.length {
                            new.length = length;
                            this.make_new_password(cx);
                        }
                    }
                }))
        };
        let option = |label: &'static str| div().flex_1().text_sm().child(label);
        let switch = if new.symbols { "On" } else { "Off" };

        Some(
            div()
                .id("preview")
                .flex()
                .flex_col()
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.preview_scroll)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_shrink_0()
                        .gap_4()
                        .w_full()
                        .p_4()
                        .text_color(rgb(pal.text))
                        .child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(hit.title.clone()),
                        )
                        // Above the password: it grows, and the buttons must stay under the pointer.
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(option("Length"))
                                        .child(step("new-shorter", "\u{2212}", false, cx))
                                        .child(
                                            div()
                                                .w(px(24.))
                                                .text_center()
                                                .text_sm()
                                                .child(new.length.to_string()),
                                        )
                                        .child(step("new-longer", "+", true, cx)),
                                )
                                .child(
                                    div().flex().items_center().child(option("Symbols")).child(
                                        rounded_px(div(), 7.)
                                            .id("new-symbols")
                                            .px_3()
                                            .py(px(3.))
                                            .cursor_pointer()
                                            .text_sm()
                                            .when(new.symbols, |this| {
                                                this.bg(rgba(pal.accent_soft))
                                                    .text_color(rgb(pal.accent_fg))
                                            })
                                            .when(!new.symbols, |this| {
                                                this.bg(rgba(pal.pill))
                                                    .text_color(rgb(pal.text_dim))
                                            })
                                            .child(SharedString::from(switch))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if let Some(new) = &mut this.new_password {
                                                    new.symbols = !new.symbols;
                                                    this.make_new_password(cx);
                                                }
                                            })),
                                    ),
                                ),
                        )
                        .child(
                            rounded_px(div(), 12.)
                                .flex()
                                .flex_col()
                                .gap_2()
                                .p_3()
                                .border_1()
                                .border_color(rgba(pal.border))
                                .bg(rgba(pal.subtle))
                                .hover(|style| style.border_color(rgba(pal.row_selected_edge)))
                                .child(div().min_h(px(44.)).child(new.field.clone()))
                                .child(secret_parts::strength_meter(strength, self.secret_ink())),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_2()
                                .child(
                                    button("new-copy", "icons/copy.svg", "Copy", true)
                                        .tooltip(self.hover_tip("Copy (Enter copies and closes)"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.copy_new_password(false, window, cx);
                                        })),
                                )
                                .child(
                                    button("new-again", "icons/refresh.svg", "Regenerate", false)
                                        .tooltip(self.hover_tip("Make another (Ctrl+R)"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.make_new_password(cx);
                                        })),
                                )
                                .child(
                                    button("new-edit", "icons/pen.svg", "Edit", false)
                                        .tooltip(self.hover_tip("Change it by hand (Ctrl+E)"))
                                        .on_click(cx.listener(move |_, _, window, cx| {
                                            window.focus(&edited.focus_handle(cx), cx);
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    /// Ctrl+R makes another password and Ctrl+E edits it, while its result is selected.
    pub(super) fn on_new_password_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(new) = self
            .new_password
            .as_ref()
            .filter(|_| self.new_password_selected())
        else {
            return false;
        };

        match key {
            "r" => self.make_new_password(cx),
            // Without the pane there is no field to edit it in.
            "e" if self.settings.appearance.show_preview => {
                window.focus(&new.field.focus_handle(cx), cx);
                cx.notify();
            }
            _ => return false,
        }

        true
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_length_stays_in_range() {
        assert_eq!(stepped(20, true), 22);
        assert_eq!(stepped(20, false), 18);
        assert_eq!(stepped(8, false), 8);
        assert_eq!(stepped(64, true), 64);
    }
}

// endregion: --- Tests
