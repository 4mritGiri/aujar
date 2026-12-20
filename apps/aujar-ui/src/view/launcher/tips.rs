//! The empty state: recent files, the tips panel and the "Try" chips.

use super::launcher_view::LauncherView;
use crate::bridge::UiRequest;
use crate::model::Section;
use aujar_ipc::SearchHit;
use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px, rgb, rgba};

/// Something the launcher understands, shown as a click-to-try example.
pub struct Tip {
    pub title: &'static str,
    /// What it looks like when typed.
    pub example: &'static str,
    /// What a click puts in the search field.
    pub fill: &'static str,
    /// The plugin that must be on for the tip to make sense.
    plugin: Option<&'static str>,
}

pub const TIPS: [Tip; 13] = [
    Tip {
        title: "Open an app",
        example: "fire",
        fill: "fire",
        plugin: None,
    },
    Tip {
        title: "Find a file",
        example: "report",
        fill: "report",
        plugin: Some("files"),
    },
    Tip {
        title: "Only one kind of file",
        example: "kind:pdf invoice",
        fill: "kind:pdf ",
        plugin: Some("files"),
    },
    Tip {
        title: "Do math",
        example: "2*(3+4)",
        fill: "2*(3+4)",
        plugin: Some("calculator"),
    },
    Tip {
        title: "Convert units",
        example: "10 km to mi",
        fill: "10 km to mi",
        plugin: Some("units"),
    },
    Tip {
        title: "Lock, sleep, restart",
        example: "lock",
        fill: "lock",
        plugin: Some("system"),
    },
    Tip {
        title: "Switch to an open window",
        example: "< firefox",
        fill: "< ",
        plugin: Some("windows"),
    },
    Tip {
        title: "Open a settings page",
        example: "wifi",
        fill: "wifi",
        plugin: Some("settings_panels"),
    },
    Tip {
        title: "Look up a word",
        example: "define serendipity",
        fill: "define ",
        plugin: Some("dictionary"),
    },
    Tip {
        title: "Check the weather",
        example: "weather kathmandu",
        fill: "weather ",
        plugin: Some("weather"),
    },
    Tip {
        title: "Search the web",
        example: "g rust lifetimes",
        fill: "g ",
        plugin: None,
    },
    Tip {
        title: "Remote desktop",
        example: "rdp office",
        fill: "rdp ",
        plugin: Some("nexdesk"),
    },
    Tip {
        title: "Clipboard history",
        example: "clip",
        fill: "clip",
        plugin: Some("clipboard"),
    },
];

/// The keys worth knowing, for the tips panel.
const SHORTCUTS: [(&str, &str); 9] = [
    ("Enter", "Open"),
    ("Ctrl+K", "More actions"),
    ("Ctrl+C", "Copy"),
    ("Ctrl+L", "Look up a word"),
    ("\u{2191} \u{2193}  Tab", "Move"),
    ("Alt+1 \u{2026} 9", "Open that row"),
    ("Ctrl+B", "Search the web"),
    ("Ctrl+,", "Settings"),
    ("Esc", "Clear, then close"),
];

impl LauncherView {
    /// Empty search box: ask for the file history, and show what we already know.
    pub fn show_empty_state(&mut self) {
        let _ = self.requests.try_send(UiRequest::Recents);
        self.build_empty_state();
    }

    pub fn build_empty_state(&mut self) {
        if !self.settings.appearance.show_recents {
            self.install(Vec::new(), Vec::new());
            return;
        }

        let as_hit = |entry: &aujar_config::HistoryEntry| SearchHit {
            id: entry.id.clone(),
            title: entry.title.clone(),
            subtitle: entry.subtitle.clone(),
            kind: entry.kind.clone(),
            score: 0,
            icon: entry.icon.clone(),
            detail: None,
            weather: None,
            quote: None,
        };

        let recent = self.history.recent(5);
        let recent_ids: Vec<String> = recent.iter().map(|entry| entry.id.clone()).collect();
        let skip: Vec<&str> = recent_ids.iter().map(String::as_str).collect();
        let frequent = self.history.frequent(4, &skip);

        let mut hits = Vec::new();
        let mut sections = Vec::new();

        for entry in recent {
            hits.push(as_hit(entry));
            sections.push(Section::Recent);
        }

        // File history from the desktop (includes PDFs opened in any app).
        for hit in self
            .recent_files
            .iter()
            .filter(|hit| !recent_ids.contains(&hit.id))
            .take(5)
        {
            hits.push(hit.clone());
            sections.push(Section::RecentFiles);
        }

        for entry in frequent {
            hits.push(as_hit(entry));
            sections.push(Section::Frequent);
        }

        self.install(hits, sections);
    }

    /// Whether a tip makes sense with the plugins that are switched on.
    fn tip_enabled(&self, tip: &Tip) -> bool {
        let plugins = &self.settings.plugins;

        match tip.plugin {
            None => true,
            Some("files") => plugins.files,
            Some("calculator") => plugins.calculator,
            Some("units") => plugins.units,
            Some("system") => plugins.system,
            Some("windows") => plugins.windows,
            Some("dictionary") => plugins.dictionary,
            Some("weather") => plugins.weather,
            Some("nexdesk") => plugins.nexdesk,
            Some("settings_panels") => plugins.settings_panels,
            Some("clipboard") => plugins.clipboard,
            Some(_) => true,
        }
    }

    /// A tip was clicked: leave any scope and put its example in the search field.
    fn use_tip(&mut self, fill: &str, cx: &mut Context<Self>) {
        self.scope = None;
        self.chip = None;
        self.group = None;
        self.file_kind = None;
        self.folder = None;
        self.set_query(fill, cx);
    }

    /// Everything you can type and every key worth knowing, with examples that run on a click.
    pub fn render_tips(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = self.palette;

        let tips: Vec<AnyElement> = TIPS
            .iter()
            .filter(|tip| self.tip_enabled(tip))
            .enumerate()
            .map(|(index, tip)| {
                let fill = tip.fill;

                div()
                    .id(SharedString::from(format!("tip-{index}")))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .mx_2()
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .cursor_pointer()
                    .hover(|style| style.bg(rgba(pal.hover)))
                    .child(div().text_sm().text_color(rgb(pal.text)).child(tip.title))
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(pal.text_faint))
                            .child(tip.example),
                    )
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.use_tip(fill, cx);
                    }))
                    .into_any_element()
            })
            .collect();

        let keys: Vec<AnyElement> = SHORTCUTS
            .iter()
            .map(|(keys, what)| {
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(self.keycap(keys))
                    .child(div().text_xs().text_color(rgb(pal.text_dim)).child(*what))
                    .into_any_element()
            })
            .collect();

        let section = |title: &'static str| {
            div()
                .px_5()
                .pt_3()
                .pb_1()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(pal.text_faint))
                .child(title)
        };

        div()
            .id("tips")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .pb_3()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .px_5()
                    .pt_4()
                    .pb_1()
                    .child(
                        div()
                            .flex_1()
                            .text_base()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(pal.text))
                            .child("Tips & shortcuts"),
                    )
                    .child(
                        div()
                            .id("tips-close")
                            .px_3()
                            .py_1()
                            .rounded_full()
                            .text_sm()
                            .cursor_pointer()
                            .bg(rgba(pal.pill))
                            .text_color(rgb(pal.text_dim))
                            .hover(|style| style.bg(rgba(pal.hover)))
                            .child("Close")
                            .on_click(cx.listener(|this, _event, _window, cx| {
                                this.tips = false;
                                cx.notify();
                            })),
                    ),
            )
            .child(section("Click one to try it"))
            .children(tips)
            .child(section("Keyboard"))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_x_5()
                    .gap_y_2()
                    .px_5()
                    .pt_1()
                    .children(keys),
            )
            .into_any_element()
    }

    /// Clickable examples for an empty launcher with nothing recent to show: no commands to
    /// remember.
    pub fn render_try(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = self.palette;

        let chips: Vec<AnyElement> = TIPS
            .iter()
            .filter(|tip| self.tip_enabled(tip))
            .take(8)
            .enumerate()
            .map(|(index, tip)| {
                let fill = tip.fill;

                div()
                    .id(SharedString::from(format!("try-{index}")))
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .text_sm()
                    .cursor_pointer()
                    .bg(rgba(pal.pill))
                    .text_color(rgb(pal.text_dim))
                    .hover(|style| style.bg(rgba(pal.hover)))
                    .child(tip.title)
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.use_tip(fill, cx);
                    }))
                    .into_any_element()
            })
            .collect();

        div()
            .flex()
            .flex_col()
            .gap_2()
            .px_5()
            .py_4()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(pal.text_faint))
                    .child("Try one of these, or just start typing"),
            )
            .child(div().flex().flex_row().flex_wrap().gap_2().children(chips))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(pal.text_faint))
                    .child("Press F1 or use the \u{22ef} menu for all tips and shortcuts."),
            )
            .into_any_element()
    }
}
