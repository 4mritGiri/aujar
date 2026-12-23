//! Drawing the launcher: the whole window, its footer and hover tips.

use super::drag::begin_window_move;
use super::launcher_view::{
    CARD_SHORT_H, CLOSE_MS, LauncherView, OPEN_MS, OPEN_RISE, ROW_GAP, ROW_H, ease_out_cubic,
};
use super::preview::action_label_for;
use super::scope::Quick;
use crate::model::{Section, is_inert, section_title};
use crate::theme::{rounded_px, ui_font};
use aujar_config::PreviewSide;
use gpui::{
    Animation, AnimationExt as _, AnyElement, AnyView, App, Context, FontWeight, MouseButton,
    Window, div, prelude::*, px, rgb, rgba, size,
};
use std::time::Duration;

impl Render for LauncherView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.track_weather();
        self.sync_preview_text(window, cx);
        self.load_more_if_near_end();
        self.follow_secrets(window, cx);
        self.follow_new_password(window, cx);
        let pal = self.palette;

        let mut rows: Vec<AnyElement> = Vec::new();
        let mut last_section: Option<Section> = None;
        let grid = self.grid_active();

        // Resizing the card changes how many tiles fit in a row, and so the grid's rows.
        if grid {
            self.sync_grid_rows();
        }

        // The clipboard view has its own "Clipboard" header: no section heading repeating it.
        let clip_view = self.clip_filter().is_some();

        for index in 0..(if grid { 0 } else { self.results.len() }) {
            let section = self.sections.get(index).copied().unwrap_or(Section::Web);

            if last_section != Some(section) && clip_view && section == Section::Clipboard {
                rows.push(div().h(px(6.)).into_any_element());
                last_section = Some(section);
            } else if last_section != Some(section) {
                rows.push(
                    div()
                        .px_5()
                        .pt_3()
                        .pb_1()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(pal.text_faint))
                        .child(section_title(section))
                        .into_any_element(),
                );
                last_section = Some(section);
            }

            // Borrowed, not cloned: this runs every frame for every visible row.
            let hit = &self.results[index];

            rows.push(self.render_row(index, hit, cx));
        }

        if grid {
            rows = self.render_grid(cx);
        }

        // A long listing loads its next rows as it is scrolled near the end.
        if self.paging.more() && !rows.is_empty() {
            rows.push(
                div()
                    .px_5()
                    .py_2()
                    .text_xs()
                    .text_color(rgb(pal.text_faint))
                    .child(format!(
                        "{} shown \u{b7} loading more as you scroll\u{2026}",
                        self.results.len()
                    ))
                    .into_any_element(),
            );
        }

        let show_footer = self.settings.appearance.show_footer;
        let preview = if grid { None } else { self.render_preview(cx) };
        let has_preview = preview.is_some();
        // A full-width pane hides the list (and so the divider).
        let full_preview = self.preview_full && preview.is_some();
        // The pane goes left or right of the list, with the draggable divider between them.
        let divider = preview
            .as_ref()
            .filter(|_| !full_preview)
            .map(|_| self.render_split_divider(cx));
        let (preview_before, divider_before, preview_after, divider_after) =
            match self.preview_side() {
                PreviewSide::Left => (preview, divider, None, None),
                PreviewSide::Right => (None, None, preview, divider),
            };
        let menu = self.render_menu(cx);
        let settings_card_h = self.settings_card_height(cx);
        let settings_mode = settings_card_h.is_some();
        let tips_on = self.tips && !settings_mode;
        let chips = if tips_on { None } else { self.render_chips(cx) };
        // Asking before a delete takes the clipboard header's place (or sits over the list).
        let clip_header = if tips_on {
            None
        } else {
            self.render_delete_bar(cx)
                .or_else(|| self.render_clip_header(cx))
        };
        let tips_panel = tips_on.then(|| self.render_tips(cx));
        let clip_consent = if tips_on || settings_mode {
            None
        } else {
            self.render_clip_consent(cx)
        };
        let asking_clips = clip_consent.is_some();
        // The master password: asked in place of the results.
        let question = if settings_mode {
            None
        } else {
            self.render_question(cx)
        };
        let movable = self.settings.appearance.launcher_movable;

        // Like Spotlight: with nothing to show, only the search field and its buttons remain.
        // The exceptions help someone who does not know what to type: the file-type chips of
        // the Files view, the tips panel, and a few clickable examples on an empty launcher.
        let rows_empty = rows.is_empty();
        let files_view = self.scope == Some(Quick::Files);
        let show_try = rows_empty
            && !asking_clips
            && self.query.is_empty()
            && self.scope.is_none()
            && !tips_on
            && self.notice.is_none()
            && self.status.is_none();
        let has_card = settings_mode
            || question.is_some()
            || !rows_empty
            || self.notice.is_some()
            || self.status.is_some()
            || tips_on
            || files_view
            || asking_clips
            || show_try;
        // Only the full card resizes at its bottom edge; the short one fits its few lines.
        let full_card = settings_mode || !rows_empty || tips_on;
        // With a few results and no preview pane, the card is only as tall as they need; the
        // height setting is the most it grows (and what dragging its bottom edge changes).
        let fits =
            !settings_mode && !tips_on && !rows_empty && !has_preview && self.resize.is_none();
        // What the card shows; the fitted height settles once for it (selection and hover are
        // left out on purpose, so they never resize the card).
        let fit_key = {
            use std::hash::{Hash, Hasher};

            let mut hasher = std::collections::hash_map::DefaultHasher::new();

            for hit in &self.results {
                hit.id.hash(&mut hasher);
                hit.subtitle.hash(&mut hasher);
            }

            (
                grid,
                &self.folder,
                self.file_kind,
                self.chip.map(|chip| chip as u8),
                &self.group,
                &self.notice,
                &self.status,
                chips.is_some(),
                clip_header.is_some(),
                show_footer,
            )
                .hash(&mut hasher);
            hasher.finish()
        };
        let card_h = match settings_card_h {
            Some(height) => height,
            None if !rows_empty || tips_on => {
                self.fit
                    .height(self.settings.appearance.height as f32, fits, fit_key)
            }
            None => {
                self.fit.card_h = None;

                if asking_clips {
                    super::clip_consent::CONSENT_H
                } else {
                    CARD_SHORT_H
                }
            }
        };

        let card_h = if question.is_some() {
            card_h.max(super::secrets::QUESTION_H)
        } else {
            card_h
        };

        // Fit the window to what is drawn: the search row alone, or the row and the card. The
        // "..." menu hangs below the row and needs some room even when nothing else shows.
        let want_h = if has_card {
            ROW_H + ROW_GAP + card_h
        } else {
            ROW_H
        };

        // The "..." menu opens upward from the footer, at the card's bottom.
        let more_menu = self.render_more(want_h, cx);

        // Settings mode may need a wider window than the configured launcher width, and the
        // Width slider changes it live. One place sizes the window, so the two never race.
        let want_w = self.content_width(cx);

        if (self.window_h - want_h).abs() > 0.5 || (self.window_w - want_w).abs() > 0.5 {
            self.window_h = want_h;
            self.window_w = want_w;

            window.on_next_frame(move |window, _cx| window.resize(size(px(want_w), px(want_h))));
        }

        // The search field. With results it is the top of one panel (a hairline under it), like
        // Spotlight; alone it is a pill of its own.
        let typing = !self.query.is_empty();
        let search_bar = rounded_px(div(), 26.)
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .flex_1()
            .min_w(px(0.))
            .h(px(ROW_H))
            .px_5()
            .when(!has_card, |this| {
                this.bg(rgba(pal.card))
                    .border_1()
                    .border_color(rgba(pal.border))
            })
            .text_color(rgb(pal.text))
            // Drag the bar (outside the text) to move the launcher.
            .when(movable, |this| {
                this.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|_this, _event, window, _cx| begin_window_move(window)),
                )
            })
            .child(match (settings_mode, self.scoped_quick()) {
                // Settings, or the active button's icon, take the place of the magnifier.
                (true, _) => self.glyph("icons/settings.svg", 20., pal.accent_fg),
                (false, Some(quick)) => self.glyph(quick.icon(), 20., pal.accent_fg),
                // A keyword token: its icon (for weather, the sky of the result shown).
                (false, None) => match &self.keyword {
                    Some(keyword) => self.glyph(self.keyword_icon(keyword), 20., pal.accent_fg),
                    None => self.glyph("icons/search.svg", 20., pal.text_faint),
                },
            })
            .child(self.render_query(cx))
            // The icon of the result Enter would open, like Spotlight's at the right of the bar.
            .when_some(self.bar_hit().filter(|_| !settings_mode), |this, hit| {
                this.child(self.leading(hit, 30.))
            })
            // Clear what was typed (the scope, if any, stays).
            .when(!self.query.is_empty(), |this| {
                this.child(
                    div()
                        .id("clear")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(26.))
                        .flex_shrink_0()
                        .rounded_full()
                        .cursor_pointer()
                        .hover(|style| style.bg(rgba(pal.hover)))
                        .tooltip(self.hover_tip("Clear"))
                        .child(self.glyph("icons/x.svg", 14., pal.text_dim))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _event, _window, cx| {
                                cx.stop_propagation();
                                this.set_query("", cx);
                            }),
                        ),
                )
            })
            // The scope buttons and the gear sit inside the bar, after a hairline; they step
            // aside while you type, so the bar is about what you search. ("..." is in the footer,
            // next to Actions.)
            .when(!typing, |this| this.child(self.render_quick_buttons(cx)));

        let search_row = div()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .child(search_bar);

        // The results, under the search bar in the same panel. The panel paints the background and
        // the border; the gap the two used to have becomes the hairline and a little air, so the
        // window keeps its height (and the resize handles their place).
        let inner_h = card_h + ROW_GAP - 1.0;
        let weather_effects = self.render_weather_effects();
        let results_card = div()
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .h(px(inner_h))
            .overflow_hidden()
            .text_color(rgb(pal.text))
            .when_some(clip_header, |this, header| this.child(header))
            .when_some(chips, |this, chips| this.child(chips))
            .when(!rows_empty && !tips_on, |this| {
                this.child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_1()
                        .min_h(px(0.))
                        .when_some(preview_before, |this, preview| {
                            this.child(preview)
                                .when_some(divider_before, |this, divider| this.child(divider))
                        })
                        .when(!full_preview, |this| {
                            this.child(
                                self.fit
                                    .measure(div(), &self.scroll, inner_h, fit_key)
                                    .id("results")
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .min_h(px(0.))
                                    .overflow_y_scroll()
                                    .track_scroll(&self.scroll)
                                    .pt_1()
                                    .pb_2()
                                    .children(rows),
                            )
                        })
                        .when_some(preview_after, |this, preview| {
                            this.when_some(divider_after, |this, divider| this.child(divider))
                                .child(preview)
                        }),
                )
            })
            .when_some(self.notice.clone(), |this, notice| {
                this.child(self.render_message(notice, false))
            })
            .when_some(self.status.clone(), |this, status| {
                this.child(self.render_message(status, true))
            })
            .when_some(clip_consent, |this, consent| this.child(consent))
            .when_some(tips_panel, |this, panel| this.child(panel))
            .when(show_try, |this| this.child(self.render_try(cx)))
            .when(show_footer && !rows_empty && !tips_on, |this| {
                this.child(self.render_footer(cx))
            })
            // Rain and snow over the whole card while a rainy or snowy result is selected.
            .children(weather_effects);

        // Settings mode shows the settings panel in the same card slot instead.
        let card = match self.render_settings_card(inner_h, cx) {
            Some(card) => card,
            None => match question {
                Some(question) => div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w_full()
                    .h(px(inner_h))
                    .child(question)
                    .into_any_element(),
                None => results_card.into_any_element(),
            },
        };

        // The window is transparent: only the search row and the card are painted. The menu
        // floats above them.
        let root = div()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _event, _window, _cx| this.drag_anchor = None),
            )
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .when_some(self.resize_cursor(), |this, cursor| this.cursor(cursor))
            .when_some(ui_font(cx), |this, font| this.font_family(font))
            .child(if !has_card {
                search_row.into_any_element()
            } else {
                rounded_px(div(), pal.radius)
                    .flex()
                    .flex_col()
                    .w_full()
                    .bg(rgba(pal.card))
                    .border_1()
                    .border_color(rgba(pal.border))
                    .overflow_hidden()
                    .child(search_row)
                    .child(div().h(px(1.)).mx_4().bg(rgba(pal.divider)))
                    .child(card)
                    .into_any_element()
            })
            // Drag the right edge, the card's bottom edge or its corner to resize.
            .children(self.render_resize_handles(has_card && full_card, cx))
            .when(has_card, |this| this.children(self.render_resize_label(cx)))
            .when_some(menu, |this, menu| this.child(menu))
            .when_some(more_menu, |this, menu| this.child(menu));

        if !self.settings.appearance.animations {
            return root.into_any_element();
        }

        // Fade in with a slight rise when the window opens; fade out when it is closing.
        let closing = self.closing;

        root.with_animation(
            if closing {
                "launcher-out"
            } else {
                "launcher-in"
            },
            Animation::new(Duration::from_millis(if closing {
                CLOSE_MS
            } else {
                OPEN_MS
            }))
            .with_easing(ease_out_cubic),
            move |element, progress| {
                if closing {
                    element.opacity(1.0 - progress)
                } else {
                    element
                        .opacity(progress)
                        .top(px(OPEN_RISE * (1.0 - progress)))
                }
            },
        )
        .into_any_element()
    }
}

impl LauncherView {
    /// A tooltip builder in the current palette.
    pub fn hover_tip(
        &self,
        text: impl Into<gpui::SharedString>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let pal = self.palette;

        crate::theme::tooltip(text, pal.menu, pal.text, pal.border)
    }

    fn render_footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = self.palette;
        // Right: what Enter does and the actions menu, the two things worth a glance. Left: at most
        // two faint secondary hints. Every shortcut is listed in Settings > General.
        let mut primary: Vec<(&'static str, &'static str)> = Vec::new();
        let mut secondary: Vec<(&'static str, &'static str)> = Vec::new();
        let mut examples: Vec<&'static str> = Vec::new();

        // Inside a folder Backspace goes up a level instead (hinted below).
        if (self.scope.is_some() || self.keyword.is_some())
            && self.query.is_empty()
            && self.folder.is_none()
        {
            secondary.push(("Backspace", "Back"));
        }

        if self.has_chips() {
            secondary.push(("Alt+\u{2190}\u{2192}", "Filter"));
        }

        if self.grid_active() {
            secondary.push(("\u{2190}\u{2191}\u{2193}\u{2192}", "Move"));
        }

        match self
            .results
            .get(self.selected)
            .filter(|hit| !is_inert(&hit.kind))
        {
            Some(hit) => {
                let action = action_label_for(hit);
                primary.push((action, "Enter"));

                // Suggestions, Aujar's tools, windows and commands have nothing to copy;
                // looking a word up makes no sense while a token (`awake `) is active.
                let copyable = !matches!(
                    hit.kind.as_str(),
                    "suggestion" | "tool" | "window" | "system" | "command" | "action" | "secret"
                );

                match hit.kind.as_str() {
                    // Enter goes into a folder here; the file manager is Shift+Enter.
                    "folder" => secondary.insert(0, ("Shift+Enter", "File manager")),
                    "file" => {
                        secondary.push(("Ctrl+Enter", "Show in folder"));
                        secondary.push(("Drag", "Share"));
                    }
                    _ if copyable && action != "Copy" => secondary.push(("Ctrl+C", "Copy")),
                    _ => {}
                }

                if self.settings.plugins.dictionary
                    && copyable
                    && hit.kind != "note"
                    && self.keyword.is_none()
                {
                    secondary.push(("Ctrl+L", "Look up"));
                }

                if hit.kind != "suggestion" {
                    primary.push(("Actions", "Ctrl+K"));
                }

                // PgUp/PgDn is hinted over the preview pane itself (`render_scroll_hint`).
            }
            None => {
                examples.extend(["define word", "weather city", "stock aapl"]);
                if self.settings.plugins.nepse {
                    examples.push("nepse nabil");
                }
                examples.extend(["nba", "< name"]);
                primary.push(("Close", "Esc"));
            }
        }

        // Inside a folder, the way back up matters most.
        if self.folder.is_some() {
            secondary.insert(0, ("Backspace", "Up"));
        }

        secondary.truncate(2);

        let faint =
            |text: &'static str| div().text_xs().text_color(rgb(pal.text_faint)).child(text);
        let left = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_x_4()
            .min_w_0()
            .overflow_hidden()
            .when(!examples.is_empty(), |this| {
                this.child(faint("Try"))
                    .children(examples.into_iter().map(|example| {
                        div()
                            .px_1p5()
                            .rounded_md()
                            .bg(rgba(pal.subtle))
                            .text_xs()
                            .text_color(rgb(pal.text_dim))
                            .child(example)
                    }))
                    .gap_x_1p5()
            })
            .children(secondary.into_iter().map(|(keys, label)| {
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .child(self.keycap(keys))
                    .child(faint(label))
            }));

        let count = primary.len();
        let right = div()
            .flex()
            .flex_row()
            .items_center()
            .flex_shrink_0()
            .gap_3()
            .children(
                primary
                    .into_iter()
                    .enumerate()
                    .map(|(index, (label, keys))| {
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(if index == 0 {
                                                pal.text
                                            } else {
                                                pal.text_dim
                                            }))
                                            .child(label),
                                    )
                                    .child(self.keycap(keys)),
                            )
                            .when(index + 1 < count, |this| {
                                this.child(div().w(px(1.)).h(px(12.)).bg(rgba(pal.divider)))
                            })
                    }),
            );

        // "...": view options, tips and settings, at the end of the footer next to Actions.
        let right = right
            .child(div().w(px(1.)).h(px(12.)).bg(rgba(pal.divider)))
            .child(
                div()
                    .id("more")
                    .tooltip(self.hover_tip("More"))
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(24.))
                    .flex_shrink_0()
                    .rounded_md()
                    .cursor_pointer()
                    .when(self.more, |this| this.bg(rgba(pal.accent_soft)))
                    .when(!self.more, |this| {
                        this.hover(|style| style.bg(rgba(pal.hover)))
                    })
                    .child(self.glyph(
                        "icons/more.svg",
                        15.,
                        if self.more {
                            pal.accent_fg
                        } else {
                            pal.text_dim
                        },
                    ))
                    // The footer moves the window on mouse-down; this button must not.
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _event, _window, cx| {
                            cx.stop_propagation();
                            this.more = !this.more;
                            cx.notify();
                        }),
                    ),
            );

        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_4()
            .h(px(36.))
            .px_4()
            .border_t_1()
            .border_color(rgba(pal.divider))
            .bg(rgba(pal.sidebar))
            .when(self.settings.appearance.launcher_movable, |this| {
                this.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|_this, _event, window, _cx| begin_window_move(window)),
                )
            })
            .child(left)
            .child(right)
    }
}

impl LauncherView {
    /// A notice ("Nothing here yet ...") or a problem ("Could not connect ..."): a soft
    /// rounded panel with an icon, tinted red for a problem.
    fn render_message(&self, text: String, problem: bool) -> AnyElement {
        let pal = self.palette;
        let (icon, tint, wash, text_color) = if problem {
            (
                "icons/alert.svg",
                pal.danger,
                (pal.danger << 8) | 0x1a,
                pal.text,
            )
        } else {
            ("icons/info.svg", pal.text_faint, pal.subtle, pal.text_dim)
        };

        div()
            .mx_3()
            .mt_2()
            .mb_1()
            .px_3()
            .py(px(9.))
            .flex()
            .flex_row()
            .items_start()
            .gap(px(10.))
            .rounded_lg()
            .bg(rgba(wash))
            .when(problem, |this| {
                this.border_1().border_color(rgba((pal.danger << 8) | 0x40))
            })
            .child(div().pt(px(2.)).child(self.glyph(icon, 14., tint)))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .text_sm()
                    .line_height(px(19.))
                    .text_color(rgb(text_color))
                    .child(text),
            )
            .into_any_element()
    }
}
