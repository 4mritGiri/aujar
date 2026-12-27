//! The settings of the Notes & Vault window, in the window itself: its sidebar lists the parts,
//! and the one chosen has the rest of the room.

use super::{
    Confirm, Notebook, Page,
    feed::{Sort, plain},
    overlays::KEYS,
};
use crate::{
    support::{
        leaks,
        notes_sync::{self, Last},
        vault_session,
    },
    theme::rounded_px,
};
use aujar_config::{
    MathResults, Notes as Choices, NotesOrder, NotesStart, NotesView, NotesWidth, Settings, Theme,
    Vault,
};
use aujar_vault::{
    notes::{NoteKind, Place, Width},
    pin,
};
use gpui::{
    AnyElement, Context, Div, FontWeight, SharedString, Window, div, prelude::*, px, rgb, rgba,
};
use std::{ops::RangeInclusive, path::PathBuf, sync::LazyLock};

const CHANGELOG: &str = include_str!("../../../../CHANGELOG.md");
/// The versions shown of it, the newest ones.
const VERSIONS: usize = 3;
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
const WEBSITE: &str = "https://4mritgiri.github.io/aujar/";
/// The notes on a phone: `apps/aujar-phone`, published beside the website.
pub(super) const PHONE: &str = "https://4mritgiri.github.io/aujar/phone/";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    General,
    Appearance,
    Editing,
    Agent,
    Shortcuts,
    Sync,
    Privacy,
    Trash,
    Changes,
    About,
}

impl Section {
    const ALL: [Self; 10] = [
        Self::General,
        Self::Appearance,
        Self::Editing,
        Self::Agent,
        Self::Shortcuts,
        Self::Sync,
        Self::Privacy,
        Self::Trash,
        Self::Changes,
        Self::About,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Editing => "Editing",
            Self::Agent => "Agent",
            Self::Shortcuts => "Shortcuts",
            Self::Sync => "Sync",
            Self::Privacy => "Vault & Privacy",
            Self::Trash => "Trash",
            Self::Changes => "Changelog",
            Self::About => "About",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::General => "icons/sliders.svg",
            Self::Appearance => "icons/palette.svg",
            Self::Editing => "icons/pen.svg",
            Self::Agent => "icons/code.svg",
            Self::Shortcuts => "icons/keyboard.svg",
            Self::Sync => "icons/cloud.svg",
            Self::Privacy => "icons/lock.svg",
            Self::Trash => "icons/trash.svg",
            Self::Changes => "icons/checklist.svg",
            Self::About => "icons/info.svg",
        }
    }
}

/// Whether folders have all the room, and whether lists are cards.
pub(super) fn shown_as(view: NotesView) -> (bool, bool) {
    match view {
        NotesView::Folders => (true, false),
        NotesView::List => (false, false),
        NotesView::Cards => (false, true),
    }
}

pub(super) fn page_width(width: NotesWidth) -> Width {
    match width {
        NotesWidth::Standard => Width::Standard,
        NotesWidth::Wide => Width::Wide,
        NotesWidth::Full => Width::Full,
    }
}

/// Folders listed under Sync.
const FOLDERS: usize = 8;

type Change = fn(&mut Settings);
type Act = fn(&mut Notebook, &mut Window, &mut Context<Notebook>);

struct Version {
    name: String,
    /// What is new, in a few words, and the rest about it.
    changes: Vec<(String, String)>,
}

static CHANGES: LazyLock<Vec<Version>> = LazyLock::new(|| changes(CHANGELOG));

/// The newest versions of a changelog that keeps to keepachangelog.com.
fn changes(text: &str) -> Vec<Version> {
    let mut versions: Vec<Version> = Vec::new();
    let mut raw: Vec<Vec<String>> = Vec::new();

    for line in text.lines() {
        if let Some(name) = line.strip_prefix("## ") {
            if versions.len() == VERSIONS {
                break;
            }

            versions.push(Version {
                name: name.replace(['[', ']'], ""),
                changes: Vec::new(),
            });
            raw.push(Vec::new());
        } else if let Some(items) = raw.last_mut() {
            if let Some(item) = line.strip_prefix("- ") {
                items.push(item.to_owned());
            } else if line.starts_with("  ")
                && let Some(item) = items.last_mut()
            {
                item.push(' ');
                item.push_str(line.trim());
            }
        }
    }

    for (version, items) in versions.iter_mut().zip(raw) {
        version.changes = items
            .iter()
            .map(|item| {
                let (title, about) = item
                    .strip_prefix("**")
                    .and_then(|item| item.split_once("**"))
                    .unwrap_or(("", item));

                (
                    plain(title).trim_end_matches(['.', ':']).to_owned(),
                    plain(about.trim()),
                )
            })
            .collect();
    }

    versions.retain(|version| !version.changes.is_empty());
    versions
}

/// The value a step away, on a multiple of `step`, inside `range`.
fn stepped(value: u32, step: u32, up: bool, range: &RangeInclusive<u32>) -> u32 {
    let next = if up {
        (value / step + 1) * step
    } else {
        (value.saturating_sub(1) / step) * step
    };

    next.clamp(*range.start(), *range.end())
}

/// What to tell an AI agent so that it can work with the notes.
const FOR_AGENTS: &str = "\
My notes are in Aujar. Work with them through its command, not its files:
- Find: aujar notes list [words] [--folder F] [--json] ('#tag' finds a tag)
- Read: aujar notes show NOTE --json (it has a revision, rev)
- New: aujar notes add --title T --folder F \"text\"
- Change one place: aujar notes edit NOTE --find OLD --replace NEW --rev REV
- Replace all: aujar notes write NOTE --rev REV (the text from standard input)
- Also: append NOTE, rename NOTE TITLE, move NOTE FOLDER
- Earlier versions: aujar notes history NOTE, aujar notes restore NOTE N
NOTE is an id or a title. Pass the revision, so that nothing newer is overwritten. Ask me \
before you move anything to the trash.";

impl Notebook {
    // ---- Opening, closing, changing --------------------------------------------------------

    pub(super) fn open_prefs(
        &mut self,
        section: Section,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.prefs.is_none() {
            // What is open comes back when they close.
            self.keep_tab(cx);

            if !self.may_leave(window, cx) {
                return;
            }

            self.put_away();
        }

        self.close_popups();
        self.menu = false;
        self.manage = None;
        self.focus = false;
        self.over.close();
        self.drawer = false;
        self.prefs = Some(section);
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(super) fn close_prefs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.prefs.is_some() {
            self.show_tab(self.tab, window, cx);
            cx.notify();
        }
    }

    /// Change the settings in their file, which other windows write too.
    pub(super) fn set(&mut self, change: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        let mut settings = match Settings::load_from(&Settings::path()) {
            Ok(settings) => settings,
            // Writing over it would lose what is in it.
            Err(error) => {
                self.fail(format!("The settings file could not be read: {error:#}"));
                cx.notify();
                return;
            }
        };

        change(&mut settings);

        let settings = settings.sanitized();

        if let Err(error) = settings.save() {
            self.fail(format!("Not saved: {error:#}"));
            cx.notify();
            return;
        }

        let before = std::mem::replace(&mut self.settings, settings);

        self.take_choices(&before.notes, cx);

        for part in self.guests() {
            let settings = self.settings.clone();

            part.update(cx, |part, cx| {
                let before = std::mem::replace(&mut part.settings, settings);

                part.take_sums(&before.notes, cx);
            });
        }

        cx.notify();
    }

    /// Show the window as chosen now, but only what was changed: the rest may be set otherwise
    /// for this time.
    fn take_choices(&mut self, before: &Choices, cx: &mut Context<Self>) {
        let now = self.settings.notes.clone();

        if now.view != before.view {
            (self.gallery, self.grid) = shown_as(now.view);
        }

        if now.order != before.order {
            self.sort = Sort::from(now.order);
        }

        if now.typewriter != before.typewriter {
            self.typewriter = now.typewriter;
        }

        if now.paragraph != before.paragraph {
            self.view.paragraph = now.paragraph;
        }

        if now.references != before.references {
            self.view.references = now.references;
        }

        if now.theme != before.theme {
            self.set_theme(now.theme.unwrap_or(self.settings.appearance.theme), cx);
        }

        self.take_sums(before, cx);
    }

    /// Answer the sums as the settings say now.
    fn take_sums(&mut self, before: &Choices, cx: &mut Context<Self>) {
        let of = |notes: &Choices| (notes.math, notes.math_places, notes.math_lakh);

        if of(before) != of(&self.settings.notes) {
            self.work_out(false, cx);
        }
    }

    // ---- The sidebar -----------------------------------------------------------------------

    /// The way in, over the vault's state.
    pub(super) fn prefs_row(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex_shrink_0()
            .px(px(10.))
            .py(px(6.))
            .border_t_1()
            .border_color(rgba(self.look.line))
            .child(
                self.nav_row("prefs-open", "icons/settings.svg", "Settings", false)
                    .child(self.key("Ctrl+,"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_prefs(Section::General, window, cx);
                    })),
            )
            .into_any_element()
    }

    fn nav_row(
        &self,
        id: &'static str,
        icon: &'static str,
        title: &'static str,
        on: bool,
    ) -> gpui::Stateful<Div> {
        let look = self.look;

        rounded_px(div(), 7.)
            .id(id)
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap(px(10.))
            .h(px(30.))
            .px_2()
            .cursor_pointer()
            .text_size(px(13.))
            .when(on, |this| {
                this.bg(rgba(look.fill2)).font_weight(FontWeight::MEDIUM)
            })
            .when(!on, |this| {
                this.hover(move |style| style.bg(rgba(look.fill)))
            })
            .child(self.icon(icon, 16., if on { look.ink } else { look.ink2 }))
            .child(div().flex_1().min_w_0().truncate().child(title))
    }

    pub(super) fn prefs_nav(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let rows = Section::ALL.map(|section| {
            self.nav_row(
                section.title(),
                section.icon(),
                section.title(),
                self.prefs == Some(section),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_prefs(section, window, cx);
            }))
        });

        super::corners(div(), self.round([0., 0., 0., self.corner]))
            .w(px(super::SIDEBAR))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .px(px(10.))
            .bg(rgba(look.side))
            .border_r_1()
            .border_color(rgba(look.line))
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .h(px(48.))
                    .pl_2()
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Settings"),
                    )
                    .child(self.prefs_back(cx)),
            )
            .child(
                div()
                    .id("prefs-nav")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .children(rows),
            )
            .into_any_element()
    }

    fn prefs_back(&self, cx: &mut Context<Self>) -> AnyElement {
        self.icon_button("prefs-back", "icons/arrow-left.svg", "Back   Esc", false)
            .on_click(cx.listener(|this, _, window, cx| this.close_prefs(window, cx)))
            .into_any_element()
    }

    // ---- The parts of a page ---------------------------------------------------------------

    /// What a row is about, and what changes it at its end.
    pub(super) fn pref(
        &self,
        title: impl Into<SharedString>,
        about: impl Into<SharedString>,
        control: impl IntoElement,
    ) -> AnyElement {
        let about = about.into();

        div()
            .flex()
            // The control goes under its name.
            .when(self.is_small(), |this| this.flex_wrap().gap_y_2())
            .items_center()
            .gap_x_4()
            .px(px(14.))
            .py(px(10.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(title.into()),
                    )
                    .when(!about.is_empty(), |this| {
                        this.child(self.dim(about).pt(px(2.)).line_height(px(16.)))
                    }),
            )
            .child(div().flex_shrink_0().child(control))
            .into_any_element()
    }

    fn pref_switch(
        &self,
        (title, about): (&'static str, &'static str),
        on: bool,
        change: Change,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let knob = div()
            .id(title)
            .p(px(5.))
            .cursor_pointer()
            .child(self.knob(on))
            .on_click(cx.listener(move |this, _, _, cx| this.set(change, cx)));

        self.pref(title, about, knob)
    }

    /// One of a few: each with its name, and whether it is the one.
    fn pref_choice<const N: usize>(
        &self,
        (title, about): (&'static str, &'static str),
        choices: [(&'static str, bool, Change); N],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let choices = choices.map(|(name, on, change)| {
            rounded_px(div(), 5.)
                .id(SharedString::from(format!("{title}-{name}")))
                .h(px(24.))
                .px(px(10.))
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(if on { look.ink } else { look.ink2 }))
                .when(on, |this| this.bg(rgb(look.raise)))
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| this.set(change, cx)))
        });

        self.pref(
            title,
            about,
            rounded_px(div(), 7.)
                .flex()
                .p(px(2.))
                .bg(rgba(look.fill2))
                .children(choices),
        )
    }

    fn pref_number(
        &self,
        (title, about): (&'static str, &'static str),
        (value, unit, step): (u32, &'static str, u32),
        range: RangeInclusive<u32>,
        put: fn(&mut Settings, u32),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let button = |icon: &'static str, up: bool| {
            let next = stepped(value, step, up, &range);

            self.icon_button(
                format!("{title}-{up}"),
                icon,
                if up { "More" } else { "Less" },
                false,
            )
            .when(next == value, |this| this.opacity(0.35))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set(|settings| put(settings, next), cx);
            }))
        };

        self.pref(
            title,
            about,
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(button("icons/minus.svg", false))
                .child(
                    div()
                        .w(px(56.))
                        .text_center()
                        .text_size(px(13.))
                        .child(format!("{value}{unit}")),
                )
                .child(button("icons/plus.svg", true)),
        )
    }

    pub(super) fn pref_button(
        &self,
        (title, about): (&'static str, impl Into<SharedString>),
        label: &'static str,
        act: Act,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let button =
            self.button(title, label, false)
                .on_click(cx.listener(move |this, _, window, cx| {
                    act(this, window, cx);
                    cx.notify();
                }));

        self.pref(title, about, button)
    }

    /// Rows that belong together, with lines between them.
    pub(super) fn pref_group(&self, title: &'static str, rows: Vec<AnyElement>) -> AnyElement {
        let look = self.look;

        div()
            .flex()
            .flex_col()
            .gap_2()
            .when(!title.is_empty(), |this| {
                this.child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(look.ink2))
                        .child(title),
                )
            })
            .child(
                rounded_px(div(), 10.)
                    .bg(rgba(look.fill))
                    .border_1()
                    .border_color(rgba(look.line))
                    .children(rows.into_iter().enumerate().map(|(index, row)| {
                        div()
                            .when(index > 0, |this| {
                                this.border_t_1().border_color(rgba(look.line))
                            })
                            .child(row)
                    })),
            )
            .into_any_element()
    }

    // ---- The pages -------------------------------------------------------------------------

    pub(super) fn prefs_page(&self, section: Section, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let groups = match section {
            Section::General => self.general_prefs(cx),
            Section::Appearance => self.appearance_prefs(cx),
            Section::Editing => self.editing_prefs(cx),
            Section::Agent => self.agent_prefs(cx),
            Section::Shortcuts => self.shortcut_prefs(),
            Section::Sync => self.sync_prefs(cx),
            Section::Privacy => self.privacy_prefs(cx),
            Section::Trash => self.trash_prefs(cx),
            Section::Changes => self.change_prefs(),
            Section::About => self.about_prefs(cx),
        };
        // Without the sidebar the parts are listed here.
        let parts = (!self.shows_sidebar()).then(|| {
            div()
                .id("parts")
                .flex()
                .map(|this| match self.is_small() {
                    true => this.overflow_x_scroll(),
                    false => this.flex_wrap(),
                })
                .items_center()
                .gap_1()
                .flex_shrink_0()
                .px(px(20.))
                .py_2()
                .border_b_1()
                .border_color(rgba(look.line))
                .when(!self.is_small(), |this| this.child(self.prefs_back(cx)))
                .children(Section::ALL.map(|part| {
                    self.chip(
                        format!("part-{}", part.title()),
                        part == section,
                        part.title(),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_prefs(part, window, cx);
                    }))
                }))
        });

        div()
            .size_full()
            .flex()
            .flex_col()
            .children(parts)
            .child(
                div()
                    // Each part starts at its top.
                    .id(section.title())
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .w_full()
                            .max_w(px(700.))
                            .mx_auto()
                            .px(px(if self.is_small() { 16. } else { 28. }))
                            .py(px(if self.is_small() { 18. } else { 28. }))
                            .flex()
                            .flex_col()
                            .gap(px(20.))
                            .child(
                                div()
                                    .text_size(px(22.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(section.title()),
                            )
                            .children(groups),
                    ),
            )
            .into_any_element()
    }

    fn general_prefs(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let notes = &self.settings.notes;
        let opening = vec![
            self.pref_choice(
                ("Open on", "What the window shows first"),
                [
                    ("Home", notes.start == NotesStart::Home, |settings| {
                        settings.notes.start = NotesStart::Home;
                    }),
                    (
                        "All Items",
                        notes.start == NotesStart::AllItems,
                        |settings| {
                            settings.notes.start = NotesStart::AllItems;
                        },
                    ),
                ],
                cx,
            ),
            self.pref_choice(
                ("Show folders as", ""),
                [
                    ("Folders", notes.view == NotesView::Folders, |settings| {
                        settings.notes.view = NotesView::Folders;
                    }),
                    ("List", notes.view == NotesView::List, |settings| {
                        settings.notes.view = NotesView::List;
                    }),
                    ("Cards", notes.view == NotesView::Cards, |settings| {
                        settings.notes.view = NotesView::Cards;
                    }),
                ],
                cx,
            ),
            self.pref_choice(
                ("Sort notes by", "Pinned ones come first"),
                [
                    ("Last edit", notes.order == NotesOrder::Edited, |settings| {
                        settings.notes.order = NotesOrder::Edited;
                    }),
                    ("Created", notes.order == NotesOrder::Created, |settings| {
                        settings.notes.order = NotesOrder::Created;
                    }),
                    ("Title", notes.order == NotesOrder::Title, |settings| {
                        settings.notes.order = NotesOrder::Title;
                    }),
                ],
                cx,
            ),
        ];
        let bring = vec![
            self.pref_button(
                (
                    "Markdown folders",
                    "Obsidian, Logseq, Typora or any folder of Markdown files",
                ),
                "Import\u{2026}",
                |this, _, cx| this.open_import(cx),
                cx,
            ),
            self.pref_button(
                ("Google Keep", "An unpacked Google Takeout"),
                "Import\u{2026}",
                |this, _, cx| this.import_keep(cx),
                cx,
            ),
            self.pref_button(
                (
                    "Export all notes",
                    "Every note as a Markdown file, in a new folder",
                ),
                "Export\u{2026}",
                |this, _, cx| this.export_library(cx),
                cx,
            ),
            self.pref_button(
                (
                    "Demo folders",
                    "Sixteen small collections to look around in",
                ),
                "Add",
                |this, window, cx| this.add_demo(window, cx),
                cx,
            ),
        ];

        let uses = vec![
            div()
                .p(px(12.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(self.dim(
                    "Fitting templates are offered under New \u{203a} From Template. Nothing else changes.",
                ))
                .child(self.kit_chips(cx))
                .into_any_element(),
        ];

        vec![
            self.pref_group("", opening),
            self.pref_group("What you use it for", uses),
            self.pref_group("Import and export", bring),
        ]
    }

    fn appearance_prefs(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.settings.notes.theme;

        vec![self.pref_group(
            "",
            vec![
                self.pref_choice(
                    ("Theme", "Of this window"),
                    [
                        ("As Aujar", theme.is_none(), |settings| {
                            settings.notes.theme = None;
                        }),
                        ("Light", theme == Some(Theme::Light), |settings| {
                            settings.notes.theme = Some(Theme::Light);
                        }),
                        ("Dark", theme == Some(Theme::Dark), |settings| {
                            settings.notes.theme = Some(Theme::Dark);
                        }),
                    ],
                    cx,
                ),
                self.pref_switch(
                    ("Open with the sidebar", "Ctrl+Alt+B shows and hides it"),
                    self.settings.notes.sidebar,
                    |settings| settings.notes.sidebar = !settings.notes.sidebar,
                    cx,
                ),
                self.pref_switch(
                    (
                        "Animations",
                        "Folders open under the mouse and the sidebar slides. Also for the launcher",
                    ),
                    self.settings.appearance.animations,
                    |settings| {
                        settings.appearance.animations = !settings.appearance.animations;
                    },
                    cx,
                ),
            ],
        )]
    }

    fn editing_prefs(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let notes = &self.settings.notes;

        vec![
            self.pref_group(
                "New notes",
                vec![
                    self.pref_choice(
                        ("Ctrl+N starts", ""),
                        [
                            (
                                NoteKind::Markdown.label(),
                                !notes.new_document,
                                |settings| settings.notes.new_document = false,
                            ),
                            (NoteKind::Document.label(), notes.new_document, |settings| {
                                settings.notes.new_document = true
                            }),
                        ],
                        cx,
                    ),
                    self.pref_choice(
                        (
                            "Page width",
                            "Of new documents. Each can be changed in its \u{2026} menu",
                        ),
                        [
                            (
                                Width::Standard.label(),
                                notes.width == NotesWidth::Standard,
                                |settings| settings.notes.width = NotesWidth::Standard,
                            ),
                            (
                                Width::Wide.label(),
                                notes.width == NotesWidth::Wide,
                                |settings| settings.notes.width = NotesWidth::Wide,
                            ),
                            (
                                Width::Full.label(),
                                notes.width == NotesWidth::Full,
                                |settings| settings.notes.width = NotesWidth::Full,
                            ),
                        ],
                        cx,
                    ),
                ],
            ),
            self.pref_group(
                "While writing",
                vec![
                    self.pref_switch(
                        ("Typewriter mode", "The line you write stays in the middle"),
                        notes.typewriter,
                        |settings| settings.notes.typewriter = !settings.notes.typewriter,
                        cx,
                    ),
                    self.pref_switch(
                        (
                            "Paragraph focus",
                            "Only the paragraph you write in is bright",
                        ),
                        notes.paragraph,
                        |settings| settings.notes.paragraph = !settings.notes.paragraph,
                        cx,
                    ),
                    self.pref_switch(
                        ("Linked references", "What links to a note stands under it"),
                        notes.references,
                        |settings| settings.notes.references = !settings.notes.references,
                        cx,
                    ),
                ],
            ),
            self.pref_group(
                "Math Results",
                vec![
                    self.pref_choice(
                        (
                            "Answers",
                            "Of a sum with = behind it. Insert: Enter or Space writes it. \
                             Suggest: Tab or Enter does",
                        ),
                        [
                            ("Insert", notes.math == MathResults::Insert, |settings| {
                                settings.notes.math = MathResults::Insert;
                            }),
                            ("Suggest", notes.math == MathResults::Suggest, |settings| {
                                settings.notes.math = MathResults::Suggest;
                            }),
                            ("Off", notes.math == MathResults::Off, |settings| {
                                settings.notes.math = MathResults::Off;
                            }),
                        ],
                        cx,
                    ),
                    self.pref_number(
                        ("Decimals", "At most this many"),
                        (u32::from(notes.math_places), "", 1),
                        Choices::MATH_PLACES,
                        |settings, places| settings.notes.math_places = places as u8,
                        cx,
                    ),
                    self.pref_switch(
                        ("Group as 12,50,000", "Lakhs and crores, not 1,250,000"),
                        notes.math_lakh,
                        |settings| settings.notes.math_lakh = !settings.notes.math_lakh,
                        cx,
                    ),
                ],
            ),
        ]
    }

    fn agent_prefs(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let look = self.look;

        vec![
            self.dim(
                "AI agents and scripts can find, read and change your notes with the command \
                 aujar notes. An open window shows the change within a second, and earlier \
                 versions are kept. They cannot reach the vault.",
            )
            .text_size(px(13.))
            .line_height(px(19.))
            .into_any_element(),
            self.pref_group(
                "",
                vec![
                    self.pref_button(
                        (
                            "Instructions for an agent",
                            "Paste them into its chat or its instructions file",
                        ),
                        "Copy",
                        |this, _, cx| this.copy_text(Some(FOR_AGENTS.to_owned()), cx),
                        cx,
                    ),
                    div()
                        .px(px(14.))
                        .py(px(12.))
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .text_color(rgb(look.ink2))
                        .child(FOR_AGENTS)
                        .into_any_element(),
                ],
            ),
        ]
    }

    fn shortcut_prefs(&self) -> Vec<AnyElement> {
        vec![
            self.pref_group(
                "",
                KEYS.map(|(name, keys)| self.pref(name, "", self.key(keys)))
                    .into(),
            ),
        ]
    }

    fn sync_prefs(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let look = self.look;
        let status = notes_sync::status();
        let synced = status.folder.is_some();
        let arrived = matches!(status.last, Some(Last::Done { waiting: 0, .. }));
        let copied = self.notes.mirror().is_some();
        let on = if self.sync_copy { copied } else { synced };
        let knob = div()
            .id("sync-on")
            .p(px(5.))
            .cursor_pointer()
            .child(self.knob(on))
            .on_click(cx.listener(move |this, _, window, cx| {
                match (this.sync_copy, on) {
                    (false, true) => this.ask(Confirm::LeaveSync, window, cx),
                    (false, false) => this.choose_sync_folder(window, cx),
                    (true, true) => this.stop_sync(),
                    (true, false) => this.choose_sync(window, cx),
                }

                cx.notify();
            }));
        let (title, about, note) = if self.sync_copy {
            (
                "Markdown Copy",
                "Every note as a file other programs can read",
                "The copy is not encrypted and goes one way: what is changed there does not come \
                 back. The vault is not copied.",
            )
        } else {
            (
                "Sync",
                "Your notes stay the same on all your computers",
                "Sync is not a backup: what you delete is deleted everywhere. Keep a copy of what \
                 is important, for example with Aujar\u{2019}s backups.",
            )
        };
        let choices = [("Your computers", false), ("Markdown copy", true)].map(|(name, copy)| {
            let on = self.sync_copy == copy;

            rounded_px(div(), 8.)
                .id(name)
                .h(px(30.))
                .px(px(14.))
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .border_1()
                .border_color(rgba(if on { look.line2 } else { 0 }))
                .text_color(rgb(if on { look.ink } else { look.ink2 }))
                .when(on, |this| this.bg(rgb(look.raise)))
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.sync_copy = copy;
                    cx.notify();
                }))
        });
        let mut groups = vec![
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(self.pref_group("", vec![self.pref(title, about, knob)]))
                .child(self.dim(note).px(px(4.)).line_height(px(18.)))
                .into_any_element(),
            div()
                .flex()
                .justify_center()
                .child(
                    rounded_px(div(), 10.)
                        .flex()
                        .p(px(3.))
                        .bg(rgba(look.fill2))
                        .children(choices),
                )
                .into_any_element(),
        ];

        if self.sync_copy {
            groups.extend(self.copy_prefs(cx));
        } else {
            groups.extend(self.computers_prefs(cx));
            groups.push(self.folder_prefs(synced && arrived, cx));
        }

        groups
    }

    /// A large card that says what something is for, with what to do about it.
    pub(super) fn pref_hero(
        &self,
        icon: &'static str,
        title: &'static str,
        about: &'static str,
        button: impl IntoElement,
        rest: Option<AnyElement>,
    ) -> AnyElement {
        let look = self.look;

        rounded_px(div(), 14.)
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.))
            .px(px(28.))
            .py(px(40.))
            .bg(rgba(look.fill))
            .border_1()
            .border_color(rgba(look.line))
            .child(self.icon(icon, 26., look.ink))
            .child(
                div()
                    .pt(px(6.))
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_center()
                    .child(title),
            )
            .child(
                self.dim(about)
                    .max_w(px(430.))
                    .text_size(px(13.5))
                    .line_height(px(21.))
                    .text_center(),
            )
            .child(div().pt(px(4.)).child(button))
            .children(rest)
            .into_any_element()
    }

    fn copy_prefs(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(folder) = self.notes.mirror() else {
            return vec![self.pref_hero(
                "icons/markdown.svg",
                "Read your notes anywhere",
                "Choose a folder that Dropbox, Google Drive, Nextcloud or another service uploads. \
                 Aujar keeps every note there as a Markdown file.",
                self.button("copy-choose", "Choose a Folder\u{2026}", true)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.choose_sync(window, cx);
                        cx.notify();
                    })),
                None,
            )];
        };

        vec![self.pref_group(
            "",
            vec![
                self.pref_button(
                    ("Copied to", folder.display().to_string()),
                    "Copy Now",
                    |this, _, cx| this.sync_now(true, cx),
                    cx,
                ),
                self.pref_button(
                    ("Stop copying", "The files that are there stay"),
                    "Stop",
                    |this, _, _| this.stop_sync(),
                    cx,
                ),
            ],
        )]
    }

    /// The folders, all of which are synced: marked when nothing is on its way.
    fn folder_prefs(&self, synced: bool, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let folders = self.notes.folders();
        let top = super::home::inside(&folders, "");
        let more = top.len().saturating_sub(FOLDERS);
        let mut rows: Vec<AnyElement> = top
            .into_iter()
            .take(FOLDERS)
            .map(|folder| {
                let count = self
                    .notes
                    .all()
                    .iter()
                    .filter(|note| note.place != Place::Trash && note.is_in(folder))
                    .count();

                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px(px(14.))
                    .py(px(9.))
                    .text_size(px(13.))
                    .child(self.icon("icons/folder.svg", 15., 0xd99a2b))
                    .child(div().flex_1().min_w_0().truncate().child(folder.to_owned()))
                    .child(self.dim(match count {
                        1 => "1 note".to_owned(),
                        count => format!("{count} notes"),
                    }))
                    .when(synced, |this| {
                        this.child(self.icon("icons/check.svg", 14., look.good))
                    })
                    .into_any_element()
            })
            .collect();

        if rows.is_empty() {
            rows.push(
                self.dim("There are no folders on this computer yet")
                    .px(px(14.))
                    .py(px(12.))
                    .text_size(px(13.))
                    .into_any_element(),
            );
        } else if more > 0 {
            rows.push(
                self.dim(format!("And {more} more"))
                    .px(px(14.))
                    .py(px(9.))
                    .into_any_element(),
            );
        }

        rows.push(
            div()
                .id("sync-add-folder")
                .flex()
                .items_center()
                .gap_3()
                .px(px(14.))
                .py(px(11.))
                .cursor_pointer()
                .text_size(px(13.))
                .hover(move |style| style.bg(rgba(look.fill)))
                .child(self.icon("icons/plus.svg", 15., look.ink))
                .child("Add a folder")
                .on_click(cx.listener(|this, _, window, cx| this.new_folder(window, cx)))
                .into_any_element(),
        );

        self.pref_group("Folders", rows)
    }

    fn privacy_prefs(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let vault = &self.settings.vault;
        let exists = vault_session::exists();
        let (state, label) = if vault_session::is_unlocked() {
            ("Unlocked", "Lock")
        } else if exists {
            ("Locked", "Unlock")
        } else {
            ("There is none yet. Notes need none", "Set Up")
        };
        let mut rows = vec![
            self.pref_button(
                ("Vault", state),
                label,
                |this, window, cx| this.lock_vault(window, cx),
                cx,
            ),
            self.pref_number(
                ("Lock the vault after", "Without use"),
                (vault.lock_minutes, " min", 1),
                Vault::LOCK_RANGE,
                |settings, minutes| settings.vault.lock_minutes = minutes,
                cx,
            ),
            self.pref_number(
                (
                    "Clear copied passwords after",
                    "Unless something else was copied meanwhile",
                ),
                (vault.clear_seconds, " s", 10),
                Vault::CLEAR_RANGE,
                |settings, seconds| settings.vault.clear_seconds = seconds,
                cx,
            ),
            self.pref_switch(
                (
                    "Ask in the launcher",
                    "For the master password, before it shows or copies a secret",
                ),
                vault.ask_in_launcher,
                |settings| settings.vault.ask_in_launcher = !settings.vault.ask_in_launcher,
                cx,
            ),
        ];

        if exists {
            rows.push(self.pref_button(
                ("Master password", ""),
                "Change\u{2026}",
                |this, window, cx| this.change_master(window, cx),
                cx,
            ));

            let set = pin::is_set(&aujar_vault::vault_path());
            let about = if set {
                "Set. It opens the vault on this computer until Aujar is started again"
            } else {
                "A few digits instead of the master password, until Aujar is started again"
            };

            rows.push(
                self.pref(
                    "PIN",
                    about,
                    div()
                        .flex()
                        .gap_2()
                        .when(set, |this| {
                            this.child(self.button("pin-remove", "Remove", false).on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.remove_pin(window, cx);
                                    cx.notify();
                                }),
                            ))
                        })
                        .child(
                            self.button(
                                "pin-set",
                                if set { "Change\u{2026}" } else { "Set\u{2026}" },
                                false,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.start_pin(window, cx);
                                },
                            )),
                        ),
                ),
            );
        }

        let mut passwords = vec![self.pref_switch(
            (
                "Check for leaked passwords",
                "Asks haveibeenpwned.com. It gets the first 5 of the 40 digits of each \
                 password's hash, never the password",
            ),
            vault.check_leaks,
            |settings| {
                settings.vault.check_leaks = !settings.vault.check_leaks;
                leaks::forget();
            },
            cx,
        )];

        if vault.check_leaks
            && let Some(state) = leaks::state()
        {
            passwords.push(self.pref("Last check", state, div()));
        }

        passwords.extend([
            self.pref_button(
                (
                    "Import passwords",
                    "A CSV file from a browser or another manager",
                ),
                "Import\u{2026}",
                |this, window, cx| this.import_csv(window, cx),
                cx,
            ),
            self.pref_button(
                ("Export passwords", "To a CSV file that is not encrypted"),
                "Export\u{2026}",
                |this, window, cx| {
                    if this.has_vault(window, cx) {
                        this.ask(Confirm::ExportCsv, window, cx);
                    }
                },
                cx,
            ),
        ]);

        let mut groups = vec![
            self.dim(
                "Notes and the vault are files on this computer. They leave it only in a sync \
                 folder that you choose, encrypted. \
                 The vault is encrypted with your master password; notes are not encrypted.",
            )
            .text_size(px(13.))
            .line_height(px(19.))
            .into_any_element(),
            self.pref_group("", rows),
            self.pref_group("Passwords", passwords),
        ];

        groups.extend(self.browser_prefs(cx));
        groups
    }

    fn trash_prefs(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let count = self.counts().of(&Page::Trash);
        let mut rows = vec![self.pref_button(
            (
                "In the Trash",
                match count {
                    0 => "Nothing".to_owned(),
                    1 => "1 item".to_owned(),
                    count => format!("{count} items"),
                },
            ),
            "Open",
            |this, window, cx| this.go(Page::Trash, window, cx),
            cx,
        )];

        if count > 0 {
            rows.push(
                self.pref(
                    "Empty the Trash",
                    "Deletes everything in it for good",
                    self.danger_button("prefs-empty", "Empty\u{2026}")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.ask(Confirm::EmptyTrash, window, cx);
                        })),
                ),
            );
        }

        vec![
            self.dim(format!(
                "What is deleted can be restored for {} days, then it is gone.",
                aujar_vault::notes::TRASH_DAYS
            ))
            .text_size(px(13.))
            .into_any_element(),
            self.pref_group("", rows),
        ]
    }

    fn change_prefs(&self) -> Vec<AnyElement> {
        CHANGES
            .iter()
            .map(|version| {
                let rows = version
                    .changes
                    .iter()
                    .map(|(title, about)| {
                        div()
                            .px(px(14.))
                            .py(px(10.))
                            .when(!title.is_empty(), |this| {
                                this.child(
                                    div()
                                        .pb(px(2.))
                                        .text_size(px(13.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(title.clone()),
                                )
                            })
                            .child(self.dim(about.clone()).line_height(px(17.)))
                            .into_any_element()
                    })
                    .collect();

                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(version.name.clone()),
                    )
                    .child(self.pref_group("", rows))
                    .into_any_element()
            })
            .collect()
    }

    fn about_prefs(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let place = |title: &'static str, path: PathBuf| {
            let there = path.exists();
            let shown = path.display().to_string();
            let button = there.then(|| {
                self.button(title, "Show", false)
                    .on_click(move |_, _, cx| cx.reveal_path(&path))
            });

            self.pref(
                title,
                if there {
                    shown
                } else {
                    format!("{shown} (not made yet)")
                },
                div().children(button),
            )
        };

        let look = self.look;
        let head = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.))
            .pt(px(8.))
            .pb(px(6.))
            .child(
                rounded_px(div(), 20.)
                    .size(px(84.))
                    .mb(px(8.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(rgb(look.raise))
                    .border_1()
                    .border_color(rgba(look.line2))
                    .child(gpui::img("aujar.png").size(px(68.))),
            )
            .child(
                div()
                    .text_size(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Aujar"),
            )
            .child(self.dim(format!("Version {}", env!("CARGO_PKG_VERSION"))))
            .child(
                self.dim(
                    "Notes and passwords that stay on your computer: no account, no telemetry.",
                )
                .text_size(px(13.))
                .text_center(),
            )
            .into_any_element();

        vec![
            head,
            self.pref_group(
                "",
                vec![
                    self.pref_button(
                        (
                            "Getting started",
                            "Puts this version\u{2019}s guide in a new folder. Your documents and \
                             earlier guides stay as they are",
                        ),
                        "Add Guide",
                        |this, window, cx| this.add_guide(window, cx),
                        cx,
                    ),
                    self.pref_button(
                        (
                            "What\u{2019}s new",
                            "The changes of this version and earlier ones",
                        ),
                        "Show",
                        |this, window, cx| this.open_prefs(Section::Changes, window, cx),
                        cx,
                    ),
                ],
            ),
            self.pref_group(
                "",
                vec![
                    self.pref_button(
                        ("Website", WEBSITE.trim_start_matches("https://")),
                        "Open",
                        |_, _, cx| cx.open_url(WEBSITE),
                        cx,
                    ),
                    self.pref_button(
                        ("Project page", REPOSITORY.trim_start_matches("https://")),
                        "Open",
                        |_, _, cx| cx.open_url(REPOSITORY),
                        cx,
                    ),
                    self.pref_button(
                        (
                            "Report a problem",
                            "Opens the form on GitHub. Nothing is sent by itself",
                        ),
                        "Open",
                        |_, _, cx| cx.open_url(&format!("{REPOSITORY}/issues/new/choose")),
                        cx,
                    ),
                    self.pref_button(
                        ("Version and system", system()),
                        "Copy",
                        |this, _, cx| {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(system()));
                            this.say("Copied");
                        },
                        cx,
                    ),
                ],
            ),
            self.pref_group(
                "Where things are kept",
                vec![
                    place("Notes", aujar_vault::notes_path()),
                    place("Vault file", aujar_vault::vault_path()),
                    place("Settings", Settings::path()),
                ],
            ),
            self.dim(format!(
                "Free software under the {} license",
                env!("CARGO_PKG_LICENSE")
            ))
            .text_center()
            .into_any_element(),
        ]
    }
}

/// What a bug report has to say first.
fn system() -> String {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let session = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
    let more = [desktop, session]
        .into_iter()
        .filter(|part| !part.is_empty())
        .map(|part| format!(", {part}"))
        .collect::<String>();

    format!(
        "Aujar {}, {} {}{more}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    )
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_changelog_is_read_by_version() {
        let text = "# Changelog\n\n## [Unreleased]\n\n### Added\n- **Notes.** Write `them`\n  down.\n\
            - Small things\n\n## [0.2.0] - 2026-12-15\n### Fixed\n- **A bug**: gone\n";
        let versions = changes(text);

        assert_eq!(versions.len(), 2);
        assert_eq!(versions[0].name, "Unreleased");
        assert_eq!(
            versions[0].changes[0],
            ("Notes".to_owned(), "Write them down.".to_owned())
        );
        assert_eq!(versions[0].changes[1].1, "Small things");
        assert_eq!(versions[1].name, "0.2.0 - 2026-12-15");
        assert!(!CHANGES.is_empty());
    }

    #[test]
    fn numbers_step_onto_round_ones_and_stay_in_range() {
        let range = 10..=300;

        assert_eq!(stepped(30, 10, true, &range), 40);
        assert_eq!(stepped(35, 10, false, &range), 30);
        assert_eq!(stepped(10, 10, false, &range), 10);
        assert_eq!(stepped(300, 10, true, &range), 300);
    }
}

// endregion: --- Tests
