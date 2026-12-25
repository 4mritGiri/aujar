//! A vault entry in the preview pane (user name, password, one-time code, notes, each to show or
//! copy), and the question for the master password that comes before anything secret.
//!
//! The question is asked when the vault is locked and, with `[vault] ask_in_launcher`, once each
//! time the launcher is opened even when it is not. It is checked by opening the vault with what
//! was typed, away from the UI thread (that is slow on purpose).

use super::launcher_view::LauncherView;
use crate::{
    bridge::UiMessage,
    color_picker::send_to_ui,
    notebook::Target,
    secret_parts::{self, Ink},
    support::{time::now_secs, vault_session},
    text_area::{TextArea, TextAreaEvent},
    theme::{MONO, rounded_px, ui_font},
};
use aujar_ipc::SearchHit;
use aujar_vault::{Address, Card, Item, Kind, Secret, generate, totp::Totp};
use gpui::{
    AnyElement, AppContext, ClipboardItem, Context, Entity, Focusable, FontWeight, Subscription,
    Window, div, prelude::*, px, rgb, rgba,
};
use std::time::Duration;

/// The least height of the card while it asks.
pub const QUESTION_H: f32 = 270.;

/// A password of any length is drawn as this many dots.
const DOTS: usize = 14;

/// A secret of an entry that can be copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Password,
    Code,
    Notes,
    /// Of a payment card.
    Number,
    CardCode,
    /// A line of an address, by its place in [`Address::LABELS`].
    Line(usize),
    /// An earlier password.
    Old(usize),
}

/// What waits for the master password.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Then {
    /// List the vault's entries.
    List,
    /// Show the entry's one-time code (the password stays hidden).
    Codes,
    /// Show the entry's password and notes.
    Show(String),
    Copy {
        id: String,
        part: Part,
        /// Close the launcher afterwards (Enter), or stay (a button in the pane).
        close: bool,
    },
}

struct Question {
    then: Then,
    field: Entity<TextArea>,
    /// The typed password is being checked.
    busy: bool,
    error: Option<String>,
    /// Tells a late answer to an earlier question from one to this.
    number: usize,
    _subscription: Subscription,
}

#[derive(Default)]
pub(super) struct Secrets {
    question: Option<Question>,
    asked: usize,
    /// The master password was typed since the launcher opened.
    passed: bool,
    /// The entry whose password is shown.
    shown: Option<String>,
    /// The window is the one in use. Otherwise secrets are hidden.
    active: bool,
    /// The question went away: the search field gets the keyboard back.
    refocus: bool,
    ticking: bool,
    was_unlocked: bool,
}

/// The vault entry a result is about.
fn entry_id(hit: &SearchHit) -> Option<&str> {
    let mut parts = hit.id.splitn(3, ':');

    (parts.next() == Some("vault")).then_some(())?;
    parts.nth(1).filter(|id| !id.is_empty())
}

fn part_of(item: &Item, part: Part) -> Option<Secret> {
    match part {
        Part::Password => Some(item.password.clone()),
        Part::Code => Totp::parse(item.totp.reveal())
            .and_then(|totp| totp.code(now_secs()))
            .map(|(code, _)| Secret::new(code)),
        Part::Notes => Some(item.notes.clone()),
        Part::Number => item.card.as_ref().map(Card::digits),
        Part::CardCode => item.card.as_ref().map(|card| card.code.clone()),
        Part::Line(index) => item
            .address
            .as_ref()
            .and_then(|address| address.fields().get(index).map(|line| Secret::new(*line))),
        Part::Old(index) => item
            .old_passwords
            .get(index)
            .map(|old| old.password.clone()),
    }
}

impl LauncherView {
    // ---- The master password ---------------------------------------------------------------

    fn may_see(&self) -> bool {
        vault_session::is_unlocked()
            && (self.secrets.passed || !self.settings.vault.ask_in_launcher)
    }

    /// Do `then`, after the master password when it is needed.
    pub(super) fn with_secret(&mut self, then: Then, window: &mut Window, cx: &mut Context<Self>) {
        if self.may_see() {
            self.do_secret(then, window, cx);
        } else {
            self.ask_master(then, window, cx);
        }
    }

    fn ask_master(&mut self, then: Then, window: &mut Window, cx: &mut Context<Self>) {
        let family = ui_font(cx);
        let style = self.text_area_style(
            family.as_deref().unwrap_or("Cantarell"),
            14.,
            FontWeight::NORMAL,
        );
        let field = cx.new(|cx| {
            TextArea::new("", style, cx)
                .editable(true)
                .password()
                .placeholder(vault_session::password_name())
        });
        let subscription = cx.subscribe_in(&field, window, Self::on_question_event);

        window.focus(&field.focus_handle(cx), cx);
        self.secrets.asked += 1;
        self.secrets.question = Some(Question {
            then,
            field,
            busy: false,
            error: None,
            number: self.secrets.asked,
            _subscription: subscription,
        });
        cx.notify();
    }

    pub(super) fn is_asking_master(&self) -> bool {
        self.secrets.question.is_some()
    }

    /// Forget the question, if one is asked.
    pub(super) fn drop_question(&mut self) {
        if self.secrets.question.take().is_some() {
            self.secrets.refocus = true;
        }
    }

    /// Keys that reach the launcher while it asks: Esc cancels, and any other goes back to the
    /// password field. Returns whether it is asking.
    pub(super) fn on_question_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(question) = &self.secrets.question else {
            return false;
        };

        // The settings panel is shown over it.
        if self.settings_panel.is_some() {
            return false;
        }

        if key == "escape" {
            self.drop_question();
        } else {
            window.focus(&question.field.focus_handle(cx), cx);
        }

        cx.notify();
        true
    }

    fn on_question_event(
        &mut self,
        _field: &Entity<TextArea>,
        event: &TextAreaEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TextAreaEvent::Submit => self.check_master(window, cx),
            TextAreaEvent::Escape => {
                self.drop_question();
                cx.notify();
            }
            TextAreaEvent::Changed => {
                if let Some(question) = &mut self.secrets.question
                    && question.error.take().is_some()
                {
                    cx.notify();
                }
            }
            _ => {}
        }
    }

    fn check_master(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(question) = self.secrets.question.as_mut().filter(|asked| !asked.busy) else {
            return;
        };
        let typed = Secret::new(question.field.read(cx).text());

        if typed.is_empty() {
            return;
        }

        question.busy = true;
        question.error = None;
        cx.notify();

        let number = question.number;
        let check = cx
            .background_executor()
            .spawn(async move { vault_session::open(&typed) });

        cx.spawn_in(window, async move |this, cx| {
            let opened = check.await;

            let _ = this.update_in(cx, |this, window, cx| {
                let Some(question) = this
                    .secrets
                    .question
                    .as_mut()
                    .filter(|question| question.number == number)
                else {
                    // Cancelled meanwhile.
                    return;
                };

                match opened {
                    Ok(vault) => {
                        let then = question.then.clone();

                        // One that is open already may have an edit going on in the window.
                        if vault_session::is_unlocked() {
                            vault_session::touch();
                        } else {
                            vault_session::unlocked(vault);
                        }

                        this.secrets.passed = true;
                        this.secrets.was_unlocked = true;
                        this.drop_question();
                        this.do_secret(then, window, cx);
                    }
                    Err(error) => {
                        question.busy = false;
                        question.error = Some(error);
                        question.field.update(cx, |field, cx| field.select_all(cx));
                    }
                }

                cx.notify();
            });
        })
        .detach();
    }

    fn do_secret(&mut self, then: Then, window: &mut Window, cx: &mut Context<Self>) {
        vault_session::touch();

        match then {
            Then::List => self.request_search(),
            Then::Codes => {}
            Then::Show(id) => {
                self.secrets.shown = (self.secrets.shown.as_ref() != Some(&id)).then_some(id);
            }
            Then::Copy { id, part, close } => {
                let copied = vault_session::read(|vault| {
                    vault.get(&id).and_then(|item| part_of(item, part))
                })
                .flatten()
                .ok_or_else(|| "There is nothing to copy".to_owned())
                .and_then(|secret| vault_session::copy(&secret, cx));

                match copied {
                    Ok(()) if close => self.close(window, cx),
                    Ok(()) => self.say_copied(match part {
                        Part::Password | Part::Old(_) => "Password",
                        Part::Code => "One-time code",
                        Part::Notes => "Notes",
                        Part::Number => "Card number",
                        Part::CardCode => "Security code",
                        Part::Line(index) => {
                            Address::LABELS.get(index).copied().unwrap_or_default()
                        }
                    }),
                    Err(error) => self.status = Some(error),
                }
            }
        }

        cx.notify();
    }

    pub(super) fn say_copied(&mut self, what: &str) {
        self.status = None;
        self.notice = Some(format!(
            "{what} copied. Cleared from the clipboard after {} seconds",
            self.settings.vault.clear_seconds
        ));
    }

    // ---- Keeping up ------------------------------------------------------------------------

    /// Before each frame: who has the keyboard, and the seconds of a one-time code.
    pub(super) fn follow_secrets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.secrets.active = window.is_window_active();

        if std::mem::take(&mut self.secrets.refocus) {
            window.focus(&self.focus_handle, cx);
        }

        if self.secrets.ticking || !self.secret_selected() {
            return;
        }

        self.secrets.ticking = true;
        self.secrets.was_unlocked = vault_session::is_unlocked();

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;

                if !this.update(cx, Self::secrets_tick).unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    fn secret_selected(&self) -> bool {
        self.results
            .get(self.selected)
            .is_some_and(|hit| hit.kind == "secret")
    }

    /// Once a second while a vault result is selected. `false` ends it.
    fn secrets_tick(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.secret_selected() {
            self.secrets.ticking = false;
            return false;
        }

        let unlocked = vault_session::is_unlocked();

        if !unlocked {
            self.secrets.passed = false;
            self.secrets.shown = None;
        }

        // Locked (it was unused) or unlocked in the window: other results.
        if unlocked != self.secrets.was_unlocked && self.secrets.question.is_none() {
            self.secrets.was_unlocked = unlocked;
            self.request_search();
        }

        cx.notify();
        true
    }

    // ---- Drawing ---------------------------------------------------------------------------

    /// The question, in the middle of the card.
    pub(super) fn render_question(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let question = self.secrets.question.as_ref()?;
        let pal = self.palette;
        let why = match &question.then {
            Then::List => "to see your logins",
            Then::Codes | Then::Show(_) => "to show it",
            Then::Copy { .. } => "to copy it",
        };
        let word = if vault_session::takes_pin() {
            "PIN or master password"
        } else {
            "master password"
        };
        let why = format!("Type your {word} {why}.");
        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .min_w(px(96.))
                .px_4()
                .py(px(7.))
                .flex()
                .justify_center()
                .rounded_lg()
                .cursor_pointer()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .child(label)
        };
        let (line, line_ink) = match &question.error {
            Some(error) => (error.clone(), pal.negative),
            None if question.busy => ("Checking\u{2026}".to_owned(), pal.text_faint),
            None => (String::new(), pal.text_faint),
        };

        Some(
            div()
                .w(px(340.))
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .size(px(48.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(14.))
                        .bg(rgba(pal.accent_soft))
                        .child(self.glyph("icons/lock.svg", 22., pal.accent_fg)),
                )
                .child(
                    div()
                        .text_sm()
                        .text_center()
                        .text_color(rgb(pal.text_dim))
                        .child(why),
                )
                .child(
                    rounded_px(div(), 9.)
                        .mt_1()
                        .w_full()
                        .px_3()
                        .py(px(8.))
                        .border_1()
                        .border_color(rgba(pal.row_selected_edge))
                        .bg(rgba(pal.subtle))
                        .child(question.field.clone()),
                )
                .child(
                    div()
                        .min_h(px(18.))
                        .text_xs()
                        .text_center()
                        .text_color(rgb(line_ink))
                        .child(line),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            button("master-cancel", "Cancel")
                                .bg(rgba(pal.subtle))
                                .text_color(rgb(pal.text))
                                .border_1()
                                .border_color(rgba(pal.keycap_border))
                                .hover(|style| style.bg(rgba(pal.hover)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.drop_question();
                                    cx.notify();
                                })),
                        )
                        .child(
                            button("master-ok", "Continue")
                                .bg(rgb(pal.accent))
                                .text_color(rgb(pal.on_accent))
                                .hover(|style| style.opacity(0.88))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.check_master(window, cx);
                                })),
                        ),
                )
                .into_any_element(),
        )
    }

    pub(super) fn secret_ink(&self) -> Ink {
        let pal = self.palette;

        Ink {
            text: pal.text,
            dim: pal.text_dim,
            accent: pal.accent,
            digit: pal.accent_fg,
            good: pal.positive,
            // Orange that reads on both a light and a dark card.
            warn: 0xd98200,
            bad: pal.negative,
            track: rgba(pal.hover),
        }
    }

    fn secret_button(
        &self,
        id: impl Into<gpui::SharedString>,
        icon: &'static str,
        tip: &'static str,
    ) -> gpui::Stateful<gpui::Div> {
        let pal = self.palette;

        rounded_px(div(), 7.)
            .id(id.into())
            .flex()
            .items_center()
            .justify_center()
            .size(px(28.))
            .flex_shrink_0()
            .cursor_pointer()
            .hover(|style| style.bg(rgba(pal.hover)))
            .tooltip(self.hover_tip(tip))
            .child(self.glyph(icon, 15., pal.text_dim))
    }

    fn copy_button(
        &self,
        name: impl Into<gpui::SharedString>,
        id: &str,
        part: Part,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let then = Then::Copy {
            id: id.to_owned(),
            part,
            close: false,
        };

        self.secret_button(name, "icons/copy.svg", "Copy")
            .on_click(cx.listener(move |this, _, window, cx| {
                this.with_secret(then.clone(), window, cx);
            }))
            .into_any_element()
    }

    /// Show or hide the entry's password and notes.
    fn eye_button(
        &self,
        name: &'static str,
        id: &str,
        shown: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (icon, tip) = if shown {
            ("icons/eye-off.svg", "Hide")
        } else {
            ("icons/eye.svg", "Show")
        };
        let then = Then::Show(id.to_owned());

        self.secret_button(name, icon, tip)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.with_secret(then.clone(), window, cx);
            }))
            .into_any_element()
    }

    /// One field: a small label over its value, its buttons at the right.
    fn secret_row(
        &self,
        label: &'static str,
        value: impl IntoElement,
        buttons: Vec<AnyElement>,
        first: bool,
    ) -> AnyElement {
        let pal = self.palette;

        div()
            .flex()
            .items_center()
            .gap_1()
            .pl(px(12.))
            .pr(px(8.))
            .py(px(9.))
            .when(!first, |this| {
                this.border_t_1().border_color(rgba(pal.divider))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(pal.text_faint))
                            .child(label.to_uppercase()),
                    )
                    .child(
                        div()
                            .text_size(px(14.))
                            .text_color(rgb(pal.text))
                            .child(value),
                    ),
            )
            .children(buttons)
            .into_any_element()
    }

    fn secret_rows(&self, item: &Item, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let pal = self.palette;
        let ink = self.secret_ink();
        let id = item.id.as_str();
        let seen = self.may_see() && self.secrets.active;
        let shown = seen && self.secrets.shown.as_deref() == Some(id);
        let dots = |count: usize| div().font_family(MONO).child("\u{2022}".repeat(count));
        let mut rows = Vec::new();

        if !item.username.is_empty() {
            let username = item.username.clone();
            let copy = self
                .secret_button("secret-user", "icons/copy.svg", "Copy")
                .on_click(cx.listener(move |this, _, _, cx| {
                    vault_session::touch();
                    cx.write_to_clipboard(ClipboardItem::new_string(username.clone()));
                    this.status = None;
                    this.notice = Some("Username copied".to_owned());
                    cx.notify();
                }))
                .into_any_element();

            rows.push(self.secret_row(
                "USERNAME",
                div().truncate().child(item.username.clone()),
                vec![copy],
                true,
            ));
        }

        if !item.password.is_empty() {
            let text = if shown {
                secret_parts::colored(item.password.reveal(), ink)
            } else {
                dots(DOTS)
            };
            let value = div().child(text).child(secret_parts::strength_meter(
                generate::strength(item.password.reveal()),
                ink,
            ));

            rows.push(self.secret_row(
                "PASSWORD",
                value,
                vec![
                    self.eye_button("secret-eye", id, shown, cx),
                    self.copy_button("secret-password", id, Part::Password, cx),
                ],
                rows.is_empty(),
            ));
        }

        if let Some((code, left)) =
            Totp::parse(item.totp.reveal()).and_then(|totp| totp.code(now_secs()))
        {
            let half = code.len() / 2;
            let value = if seen {
                div()
                    .font_family(MONO)
                    .child(format!("{} {}", &code[..half], &code[half..]))
            } else {
                dots(code.len())
            };
            let before = if seen {
                secret_parts::ring(left, ink)
            } else {
                self.secret_button("secret-code-eye", "icons/eye.svg", "Show")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.with_secret(Then::Codes, window, cx);
                    }))
                    .into_any_element()
            };

            rows.push(self.secret_row(
                "ONE-TIME CODE",
                value.text_size(px(20.)).font_weight(FontWeight::MEDIUM),
                vec![before, self.copy_button("secret-code", id, Part::Code, cx)],
                rows.is_empty(),
            ));
        }

        if shown {
            for (index, old) in item.old_passwords.iter().enumerate() {
                let name = format!("secret-old-{index}");

                rows.push(self.secret_row(
                    "EARLIER PASSWORD",
                    secret_parts::colored(old.password.reveal(), ink),
                    vec![self.copy_button(name, id, Part::Old(index), cx)],
                    rows.is_empty(),
                ));
            }
        }

        if let Some(card) = &item.card {
            rows.extend(self.card_rows(card, id, shown, cx));
        }

        for (index, (label, line)) in item
            .address
            .iter()
            .flat_map(|address| Address::LABELS.into_iter().zip(address.fields()))
            .enumerate()
            .filter(|(_, (_, line))| !line.is_empty())
        {
            rows.push(self.secret_row(
                label,
                line.to_owned(),
                vec![self.copy_button(format!("secret-line-{index}"), id, Part::Line(index), cx)],
                rows.is_empty(),
            ));
        }

        if !item.notes.is_empty() {
            let text = if shown {
                div().children(item.notes.reveal().lines().map(|line| {
                    // An empty line keeps its height.
                    div().min_h(px(18.)).child(line.to_owned())
                }))
            } else {
                dots(DOTS)
            };

            rows.push(self.secret_row(
                "ENCRYPTED NOTES",
                text.text_size(px(13.)),
                vec![
                    self.eye_button("secret-notes-eye", id, shown, cx),
                    self.copy_button("secret-notes", id, Part::Notes, cx),
                ],
                rows.is_empty(),
            ));
        }

        if !item.labels.is_empty() {
            rows.push(
                div()
                    .px(px(12.))
                    .py(px(9.))
                    .when(!rows.is_empty(), |this| {
                        this.border_t_1().border_color(rgba(pal.divider))
                    })
                    .text_xs()
                    .text_color(rgb(pal.text_dim))
                    .child(
                        item.labels
                            .iter()
                            .map(|label| format!("#{label}"))
                            .collect::<Vec<_>>()
                            .join("  "),
                    )
                    .into_any_element(),
            );
        }

        rows
    }

    fn card_rows(
        &self,
        card: &Card,
        id: &str,
        shown: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut rows = Vec::new();
        let secret = |text: String, dots: usize| {
            div()
                .font_family(MONO)
                .child(if shown { text } else { "\u{2022}".repeat(dots) })
        };

        if !card.number.is_empty() {
            rows.push(self.secret_row(
                "Card number",
                secret(card.grouped(), 16),
                vec![
                    self.eye_button("secret-card-eye", id, shown, cx),
                    self.copy_button("secret-number", id, Part::Number, cx),
                ],
                true,
            ));
        }

        for (label, text) in [
            ("Valid until", &card.until),
            ("Name on the card", &card.holder),
        ] {
            if !text.is_empty() {
                rows.push(self.secret_row(label, text.clone(), Vec::new(), rows.is_empty()));
            }
        }

        if !card.code.is_empty() {
            rows.push(self.secret_row(
                "Security code",
                secret(card.code.reveal().to_owned(), 3),
                vec![self.copy_button("secret-card-code", id, Part::CardCode, cx)],
                rows.is_empty(),
            ));
        }

        rows
    }

    /// The preview pane of a vault entry; `None` for the other vault results.
    pub(super) fn render_secret_pane(
        &self,
        hit: &SearchHit,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let id = entry_id(hit)?;
        let item = vault_session::read(|vault| vault.get(id).cloned()).flatten()?;
        let pal = self.palette;
        let (icon, name) = secret_parts::kind_look(item.kind);
        let tile = if item.kind != Kind::Login {
            rounded_px(div(), 13.)
                .size(px(48.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(pal.pill))
                .child(self.glyph(icon, 23., pal.text_dim))
        } else {
            secret_parts::letter_tile(&item.title, 48.)
        };
        let under = match item.web_address() {
            Some(address) => div()
                .id("secret-link")
                .flex()
                .items_center()
                .gap(px(4.))
                .cursor_pointer()
                .text_xs()
                .text_color(rgb(pal.accent_fg))
                .hover(|style| style.underline())
                .child(div().min_w_0().truncate().child(item.url.clone()))
                .child(self.glyph("icons/arrow-up-right.svg", 12., pal.accent_fg))
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.open_url(&address);
                    this.close(window, cx);
                }))
                .into_any_element(),
            None => div()
                .text_xs()
                .text_color(rgb(pal.text_dim))
                .child(name)
                .into_any_element(),
        };
        let rows = self.secret_rows(&item, cx);
        let target = item.id.clone();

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
                        .child(
                            div().flex().items_center().gap_3().child(tile).child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_lg()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(pal.text))
                                            .line_clamp(2)
                                            .child(item.title.clone()),
                                    )
                                    .child(under),
                            ),
                        )
                        .when(!rows.is_empty(), |this| {
                            this.child(
                                rounded_px(div(), 12.)
                                    .border_1()
                                    .border_color(rgba(pal.border))
                                    .bg(rgba(pal.subtle))
                                    .children(rows),
                            )
                        })
                        .child(
                            div().flex().child(
                                rounded_px(div(), 8.)
                                    .id("secret-open")
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .h(px(30.))
                                    .px_3()
                                    .cursor_pointer()
                                    .text_sm()
                                    .text_color(rgb(pal.text))
                                    .bg(rgba(pal.subtle))
                                    .border_1()
                                    .border_color(rgba(pal.border))
                                    .hover(|style| style.bg(rgba(pal.hover)))
                                    .child(self.glyph("icons/pen.svg", 13., pal.text))
                                    .child("Open in Vault")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        send_to_ui(UiMessage::Notebook(Target::VaultItem(
                                            target.clone(),
                                        )));
                                        this.close(window, cx);
                                    })),
                            ),
                        ),
                )
                .into_any_element(),
        )
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(id: &str) -> SearchHit {
        SearchHit {
            id: id.to_owned(),
            title: String::new(),
            subtitle: None,
            kind: "secret".to_owned(),
            score: 0,
            icon: None,
            detail: None,
            weather: None,
            quote: None,
        }
    }

    #[test]
    fn only_entries_have_a_card() {
        assert_eq!(entry_id(&hit("vault:password:a1")), Some("a1"));
        assert_eq!(entry_id(&hit("vault:reveal:a1")), Some("a1"));
        assert_eq!(entry_id(&hit("vault:unlock")), None);
        assert_eq!(entry_id(&hit("vault:generate")), None);
        assert_eq!(entry_id(&hit("keep:note:a1")), None);
    }

    #[test]
    fn each_part_copies_what_it_says() {
        let item = Item {
            password: Secret::new("tiger"),
            notes: Secret::new("the PIN"),
            totp: Secret::new("GEZDGNBVGY3TQOJQ"),
            ..Item::default()
        };
        let part = |part| part_of(&item, part).map(|secret| secret.reveal().to_owned());

        assert_eq!(part(Part::Password).as_deref(), Some("tiger"));
        assert_eq!(part(Part::Notes).as_deref(), Some("the PIN"));
        assert_eq!(part(Part::Code).map(|code| code.len()), Some(6));
        assert_eq!(part(Part::Old(0)), None);
    }
}

// endregion: --- Tests
