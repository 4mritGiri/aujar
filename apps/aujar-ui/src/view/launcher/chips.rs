//! The chips under the search field: result sections, app groups and file kinds.

use super::launcher_view::LauncherView;
use super::scope::Quick;
use crate::model::{Section, section_of};
use aujar_ipc::SearchHit;
use gpui::{AnyElement, Context, SharedString, div, prelude::*, rgb, rgba};

/// Step through `count` chip positions (0 is "All") from `current`, wrapping at both ends.
pub fn cycle_index(count: usize, current: usize, delta: isize) -> usize {
    if count == 0 {
        return 0;
    }

    (current as isize + delta).rem_euclid(count as isize) as usize
}

/// The file-type chips of the Files view: label, the `kind:` word the daemon understands, and
/// the icon on the chip and on the token in the search bar.
pub const FILE_KINDS: [(&str, &str, &str); 9] = [
    ("Documents", "document", "icons/file-text.svg"),
    ("PDFs", "pdf", "icons/pdf.svg"),
    ("Images", "image", "icons/image.svg"),
    ("Videos", "video", "icons/video.svg"),
    ("Audio", "audio", "icons/music.svg"),
    ("Archives", "archive", "icons/archive.svg"),
    ("Code", "code", "icons/code.svg"),
    ("Folders", "folder", "icons/folder.svg"),
    // Not a file type: the file servers to connect to (see `network_page`).
    ("Network", "network", "icons/server.svg"),
];

/// The icon of an Applications group chip.
pub fn group_icon(group: &str) -> &'static str {
    match group {
        "Internet" => "icons/globe.svg",
        "Productivity" => "icons/briefcase.svg",
        "Media" => "icons/video.svg",
        "Graphics" => "icons/image.svg",
        "Development" => "icons/code.svg",
        "Games" => "icons/gamepad.svg",
        "Utilities" => "icons/wrench.svg",
        "System" => "icons/sliders.svg",
        "Education & Science" => "icons/book.svg",
        _ => "icons/app.svg",
    }
}

/// The groups of the Applications grid, in the order their chips appear.
pub const APP_GROUPS: [&str; 10] = [
    "Internet",
    "Productivity",
    "Media",
    "Graphics",
    "Development",
    "Games",
    "Utilities",
    "System",
    "Education & Science",
    "Other",
];

/// The grid group the daemon put on an application (`kind:app` results only).
pub fn app_group(hit: &SearchHit) -> Option<&str> {
    hit.detail.as_deref()?.strip_prefix("group:")
}

/// Queries that list everything of one kind. They get a longer list and no web search row.
pub fn is_listing_query(lower: &str) -> bool {
    matches!(lower, "kind:app" | "kind:action" | "kind:recent")
        || lower.starts_with("kind:app ")
        || lower.starts_with("kind:action ")
}

/// The query for the typed `text` inside a quick button's `scope`: `kind:app fire` for
/// "fire" in Applications, the scope's own listing query while the text is empty, and the text
/// unchanged when no scope is on.
pub fn scoped_query(scope: Option<Quick>, file_kind: Option<&str>, text: &str) -> String {
    let Some(scope) = scope else {
        return text.to_owned();
    };

    let text = text.trim();

    // A file-type chip ("PDFs") turns the Files view into `kind:pdf` plus whatever is typed.
    if let (Quick::Files, Some(kind)) = (scope, file_kind) {
        return if text.is_empty() {
            format!("kind:{kind}")
        } else {
            format!("kind:{kind} {text}")
        };
    }

    if text.is_empty() {
        return scope.query().to_owned();
    }

    match scope {
        Quick::Applications | Quick::Actions | Quick::Clipboard => {
            format!("{} {text}", scope.query())
        }
        // `kind:file` lets the daemon list up to 40 matches (a plain search stops at 8).
        Quick::Files => format!("kind:file {text}"),
    }
}

/// Which results belong to a quick button's scope. Other providers also answer the same query;
/// only these kinds are shown while the scope is on.
pub fn scope_keeps(scope: Quick, kind: &str) -> bool {
    match scope {
        Quick::Applications => kind == "application",
        Quick::Files => matches!(kind, "file" | "folder"),
        Quick::Actions => matches!(kind, "system" | "action"),
        Quick::Clipboard => true,
    }
}

/// The chip under the search field for a section, when that section can be filtered to.
pub fn chip_label(section: Section) -> Option<&'static str> {
    match section {
        Section::Applications => Some("Applications"),
        Section::Windows => Some("Windows"),
        Section::Commands => Some("Actions"),
        Section::Files => Some("Files"),
        Section::Clipboard => Some("Clipboard"),
        Section::Web => Some("Web"),
        _ => None,
    }
}

impl LauncherView {
    /// The sections present in the last search that can be filtered to, in display order.
    fn chip_sections(&self) -> Vec<Section> {
        let mut found: Vec<Section> = Vec::new();

        for hit in &self.all_hits {
            let section = section_of(&hit.kind);

            if chip_label(section).is_some() && !found.contains(&section) {
                found.push(section);
            }
        }

        found.sort_by_key(|section| *section as usize);
        found
    }

    /// Narrow the results to one kind (`None` is "All").
    fn select_chip(&mut self, chip: Option<Section>, cx: &mut Context<Self>) {
        self.chip = chip;

        let hits = self.all_hits.clone();
        let sections = self.all_sections.clone();

        self.install(hits, sections);
        cx.notify();
    }

    /// The group chips of the Applications grid that apply to the current results.
    fn present_groups(&self) -> Vec<&'static str> {
        APP_GROUPS
            .into_iter()
            .filter(|group| {
                self.all_hits
                    .iter()
                    .any(|hit| app_group(hit) == Some(*group))
            })
            .collect()
    }

    /// Whether chips are showing under the search bar (so Alt+Left/Right has something to do).
    pub fn has_chips(&self) -> bool {
        if self.scope == Some(Quick::Files) {
            return true;
        }

        if self.is_grid_list(&self.all_hits) {
            return self.present_groups().len() >= 2;
        }

        self.chip_sections().len() >= 2
    }

    /// Alt+Left/Right: the next or previous chip, wrapping around. `false` when no chips show.
    pub fn cycle_chip(&mut self, delta: isize, cx: &mut Context<Self>) -> bool {
        if self.scope == Some(Quick::Files) {
            let current = FILE_KINDS
                .iter()
                .position(|(_, kind, _)| Some(*kind) == self.file_kind)
                .map_or(0, |index| index + 1);
            let next = cycle_index(FILE_KINDS.len() + 1, current, delta);

            self.select_file_kind(next.checked_sub(1).map(|index| FILE_KINDS[index].1), cx);
            return true;
        }

        if self.is_grid_list(&self.all_hits) {
            let groups = self.present_groups();

            if groups.len() < 2 {
                return false;
            }

            let current = groups
                .iter()
                .position(|group| Some(*group) == self.group.as_deref())
                .map_or(0, |index| index + 1);
            let next = cycle_index(groups.len() + 1, current, delta);

            self.select_group(
                next.checked_sub(1).map(|index| groups[index].to_owned()),
                cx,
            );
            return true;
        }

        let sections = self.chip_sections();

        if sections.len() < 2 {
            return false;
        }

        let current = sections
            .iter()
            .position(|section| Some(*section) == self.chip)
            .map_or(0, |index| index + 1);
        let next = cycle_index(sections.len() + 1, current, delta);

        self.select_chip(next.checked_sub(1).map(|index| sections[index]), cx);
        true
    }

    /// Narrow the Applications grid to one group (`None` is "All").
    pub fn select_group(&mut self, group: Option<String>, cx: &mut Context<Self>) {
        self.group = group;

        let hits = self.all_hits.clone();
        let sections = self.all_sections.clone();

        self.install(hits, sections);
        cx.notify();
    }

    /// "All  Internet  Productivity ...": the group chips of the Applications grid.
    fn render_group_chips(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let present: Vec<&'static str> = APP_GROUPS
            .into_iter()
            .filter(|group| {
                self.all_hits
                    .iter()
                    .any(|hit| app_group(hit) == Some(*group))
            })
            .collect();

        if present.len() < 2 {
            return None;
        }

        let pal = self.palette;
        let mut entries: Vec<(Option<&'static str>, &'static str)> = vec![(None, "All")];

        entries.extend(present.into_iter().map(|group| (Some(group), group)));

        let chips: Vec<AnyElement> = entries
            .into_iter()
            .map(|(group, label)| {
                let on = self.group.as_deref() == group;
                let tint = if on { pal.accent_fg } else { pal.text_dim };

                div()
                    .id(SharedString::from(format!("group-{label}")))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .text_sm()
                    .cursor_pointer()
                    .when(on, |this| {
                        this.bg(rgba(pal.accent_soft))
                            .text_color(rgb(pal.accent_fg))
                    })
                    .when(!on, |this| {
                        this.bg(rgba(pal.pill))
                            .text_color(rgb(pal.text_dim))
                            .hover(|style| style.bg(rgba(pal.hover)))
                    })
                    .when_some(group, |this, group| {
                        this.child(self.glyph(group_icon(group), 14., tint))
                    })
                    .child(label)
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.select_group(group.map(str::to_owned), cx);
                    }))
                    .into_any_element()
            })
            .collect();

        Some(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .px_4()
                .pt_3()
                .pb_2()
                .border_b_1()
                .border_color(rgba(pal.divider))
                .children(chips)
                .into_any_element(),
        )
    }

    /// Narrow the Files view to one kind of file (`None` is "All").
    pub fn select_file_kind(&mut self, kind: Option<&'static str>, cx: &mut Context<Self>) {
        self.file_kind = kind;
        self.edited(cx);
    }

    /// "All  Documents  PDFs  Images ...": the file-type chips of the Files view. They search
    /// again (`kind:pdf`) rather than filtering what is already on screen.
    fn render_file_chips(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = self.palette;
        let mut entries: Vec<(Option<&'static str>, &'static str, Option<&'static str>)> =
            vec![(None, "All", None)];

        entries.extend(
            FILE_KINDS
                .iter()
                .map(|(label, kind, icon)| (Some(*kind), *label, Some(*icon))),
        );

        let chips: Vec<AnyElement> = entries
            .into_iter()
            .map(|(kind, label, icon)| {
                let on = self.file_kind == kind;
                let tint = if on { pal.accent_fg } else { pal.text_dim };

                div()
                    .id(SharedString::from(format!("filekind-{label}")))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .text_sm()
                    .cursor_pointer()
                    .when(on, |this| {
                        this.bg(rgba(pal.accent_soft))
                            .text_color(rgb(pal.accent_fg))
                    })
                    .when(!on, |this| {
                        this.bg(rgba(pal.pill))
                            .text_color(rgb(pal.text_dim))
                            .hover(|style| style.bg(rgba(pal.hover)))
                    })
                    .when_some(icon, |this, icon| this.child(self.glyph(icon, 14., tint)))
                    .child(label)
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.select_file_kind(kind, cx);
                    }))
                    .into_any_element()
            })
            .collect();

        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap_2()
            .px_4()
            .pt_3()
            .pb_2()
            .border_b_1()
            .border_color(rgba(pal.divider))
            .children(chips)
            .into_any_element()
    }

    /// "All  Applications  Files ...": only when the results hold more than one kind.
    pub fn render_chips(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.scope == Some(Quick::Files) {
            return Some(self.render_file_chips(cx));
        }

        if self.is_grid_list(&self.all_hits) {
            return self.render_group_chips(cx);
        }

        let sections = self.chip_sections();

        if sections.len() < 2 {
            return None;
        }

        let pal = self.palette;
        let mut entries: Vec<(Option<Section>, &'static str)> = vec![(None, "All")];

        entries.extend(
            sections
                .into_iter()
                .filter_map(|section| chip_label(section).map(|label| (Some(section), label))),
        );

        let chips: Vec<AnyElement> = entries
            .into_iter()
            .map(|(section, label)| {
                let on = self.chip == section;

                div()
                    .id(SharedString::from(format!("chip-{label}")))
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .text_sm()
                    .cursor_pointer()
                    .when(on, |this| {
                        this.bg(rgba(pal.accent_soft))
                            .text_color(rgb(pal.accent_fg))
                    })
                    .when(!on, |this| {
                        this.bg(rgba(pal.pill))
                            .text_color(rgb(pal.text_dim))
                            .hover(|style| style.bg(rgba(pal.hover)))
                    })
                    .child(label)
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.select_chip(section, cx);
                    }))
                    .into_any_element()
            })
            .collect();

        Some(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .px_4()
                .pt_3()
                .pb_2()
                .border_b_1()
                .border_color(rgba(pal.divider))
                .children(chips)
                .into_any_element(),
        )
    }
}
