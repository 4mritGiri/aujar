//! The catalog of settings pages: what each page is called, how it is described, which group
//! it belongs to and which words find it.

/// A filter chip under the launcher's search field while settings are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    /// How the launcher looks and what it searches.
    Workspace,
    /// Tools that act on this computer's screen and power.
    Utilities,
    /// Features that talk to other machines.
    Network,
    /// Backups and history.
    Data,
}

impl Group {
    /// Every group, in chip order.
    pub const ALL: [Group; 4] = [
        Group::Workspace,
        Group::Utilities,
        Group::Network,
        Group::Data,
    ];

    /// The chip's label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Workspace => "Workspace",
            Self::Utilities => "Utilities",
            Self::Network => "Network",
            Self::Data => "Data",
        }
    }

    /// The sidebar section the group's pages are listed under.
    pub const fn section(self) -> Section {
        match self {
            Self::Workspace => Section::Workspace,
            Self::Utilities | Self::Network => Section::UtilitiesNetwork,
            Self::Data => Section::Data,
        }
    }
}

/// A heading in the settings sidebar. Utilities and Network share one to keep the list short.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    /// "Workspace".
    Workspace,
    /// "Utilities & Network".
    UtilitiesNetwork,
    /// "Data & Resilience".
    Data,
}

impl Section {
    /// Every section, top to bottom.
    pub const ALL: [Section; 3] = [Section::Workspace, Section::UtilitiesNetwork, Section::Data];

    /// The heading shown above the section's pages.
    pub const fn heading(self) -> &'static str {
        match self {
            Self::Workspace => "Workspace",
            Self::UtilitiesNetwork => "Utilities & Network",
            Self::Data => "Data & Resilience",
        }
    }
}

/// One settings page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PageId {
    /// Theme, accent, opacity, corners, width and what the launcher shows.
    Appearance,
    /// Which providers the launcher searches.
    Search,
    /// Search engine and keyword shortcuts.
    Web,
    /// Indexed folders.
    Files,
    /// Shortcuts, config file and about.
    General,
    /// Screen color picker.
    ColorPicker,
    /// OCR of a screen area.
    TextExtractor,
    /// Keep the computer awake.
    Awake,
    /// The Nepali calendar: festivals, tithis, the top-bar date and your notes.
    Patro,
    /// One keyboard and mouse across machines.
    MouseBorders,
    /// Saved remote desktop connections.
    NexDesk,
    /// Android wireless debugging: pair a phone and connect adb.
    Android,
    /// Database backups.
    Backup,
    /// Launch and clipboard history.
    History,
    /// What Aujar keeps on disk: caches, history, logs; clean or delete them.
    Storage,
}

/// Static description of a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageMeta {
    /// Short name for the sidebar, e.g. `Search plugins`.
    pub title: &'static str,
    /// Longer name for the page header, e.g. `Search Plugins & Providers`.
    pub heading: &'static str,
    /// One line under the header.
    pub blurb: &'static str,
    /// The chip that shows this page.
    pub group: Group,
    /// Extra words that find the page in the settings filter (lowercase, space separated).
    pub keywords: &'static str,
}

impl PageId {
    /// Every page in sidebar order: grouped by [`Section`], then as listed here.
    pub const ALL: [PageId; 15] = [
        PageId::Appearance,
        PageId::Search,
        PageId::Web,
        PageId::Files,
        PageId::General,
        PageId::ColorPicker,
        PageId::TextExtractor,
        PageId::Awake,
        PageId::Patro,
        PageId::MouseBorders,
        PageId::NexDesk,
        PageId::Android,
        PageId::Backup,
        PageId::History,
        PageId::Storage,
    ];

    /// The page's static description.
    pub const fn meta(self) -> PageMeta {
        match self {
            Self::Appearance => PageMeta {
                title: "Appearance",
                heading: "Appearance & Surface Geometry",
                blurb: "Live theme, accent, backdrop blur and launcher size",
                group: Group::Workspace,
                keywords: "theme dark light accent color colour opacity transparency translucent \
                           blur corner radius rounded width height size resize split divider side results icons footer hints preview \
                           recent frequent close click away move drag movable position launcher \
                           spotlight top center animations fade",
            },
            Self::Search => PageMeta {
                title: "Search plugins",
                heading: "Search Plugins & Providers",
                blurb: "Choose what the launcher can find and answer",
                group: Group::Workspace,
                keywords: "plugins providers applications apps files folders windows system \
                           clipboard calculator units currency dictionary weather stocks nepse \
                           nepal sports shell online nexdesk rdp wifi bluetooth display sound \
                           settings pages emoji symbols snippets",
            },
            Self::Web => PageMeta {
                title: "Web search",
                heading: "Web Search & Shortcuts",
                blurb: "Where the \"search the web\" row and keyword shortcuts go",
                group: Group::Workspace,
                keywords: "web search engine duckduckgo google brave bing startpage shortcuts \
                           keyword url",
            },
            Self::Files => PageMeta {
                title: "Files",
                heading: "Indexed Files",
                blurb: "Which folders the launcher looks through",
                group: Group::Workspace,
                keywords: "files index indexed roots depth folders directories",
            },
            Self::General => PageMeta {
                title: "General",
                heading: "General",
                blurb: "Shortcuts, config file and about",
                group: Group::Workspace,
                keywords: "general shortcut shortcuts keyboard keys config file about version",
            },
            Self::ColorPicker => PageMeta {
                title: "Color Picker",
                heading: "Color Picker",
                blurb: "Pick colors from your screen, refine them, and copy a format",
                group: Group::Utilities,
                keywords: "color colour picker eyedropper hex rgb hsl format history sample \
                           screen",
            },
            Self::TextExtractor => PageMeta {
                title: "Text Extractor",
                heading: "Text Extractor",
                blurb: "Copy the text in any part of your screen",
                group: Group::Utilities,
                keywords: "text extractor ocr tesseract recognise recognize copy text screen \
                           screenshot language languages nepali english grim slurp maim scrot \
                           portal snip",
            },
            Self::Awake => PageMeta {
                title: "Awake",
                heading: "Awake",
                blurb: "Keep your computer from sleeping",
                group: Group::Utilities,
                keywords: "awake sleep suspend keep on caffeine screen idle lock timer prevent \
                           stay",
            },
            Self::Patro => PageMeta {
                title: "Patro",
                heading: "Patro \u{b7} Nepali Calendar",
                blurb: "Festivals, tithis, the top-bar date and your notes",
                group: Group::Utilities,
                keywords: "patro nepali calendar bs bikram sambat date miti tithi festival \
                           festivals holiday holidays hamro events notes note top bar panel \
                           gnome",
            },
            Self::MouseBorders => PageMeta {
                title: "Mouse Borders",
                heading: "Mouse Borders \u{b7} Desk Topology",
                blurb: "Use one keyboard and mouse across your computers",
                group: Group::Network,
                keywords: "mouse keyboard share machines network clipboard files cursor kvm \
                           peers subnet topology pairing",
            },
            Self::NexDesk => PageMeta {
                title: "NexDesk",
                heading: "NexDesk Connections",
                blurb: "Open your saved remote desktop connections",
                group: Group::Network,
                keywords: "nexdesk rdp remote desktop connection connections open install \
                           installed",
            },
            Self::Android => PageMeta {
                title: "Android",
                heading: "Android \u{b7} Wireless Debugging",
                blurb: "Pair a phone with a QR code and connect adb over Wi-Fi",
                group: Group::Network,
                keywords: "android adb phone tablet wireless debugging wifi pair pairing qr \
                           code connect disconnect device devices usb developer",
            },
            Self::Backup => PageMeta {
                title: "Backup",
                heading: "Backup & Restore",
                blurb: "Back up databases from this computer or any server",
                group: Group::Data,
                keywords: "backup backups database databases postgres postgresql pg mysql \
                           mariadb sqlite dump pg_dump cluster clusters server servers ssh \
                           docker cron schedule restore retention encrypt gpg port ports",
            },
            Self::History => PageMeta {
                title: "History",
                heading: "History",
                blurb: "Recent items and the clipboard",
                group: Group::Data,
                keywords: "history recent frequent clear clipboard clip launch",
            },
            Self::Storage => PageMeta {
                title: "Storage",
                heading: "Storage",
                blurb: "What Aujar keeps on this computer, and cleaning it up",
                group: Group::Data,
                keywords: "storage disk space size cache caches clean cleanup clear delete free                            thumbnails previews logs data folder usage",
            },
        }
    }

    /// A stable short name for the page (`color-picker`), used in result ids.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Appearance => "appearance",
            Self::Search => "search",
            Self::Web => "web",
            Self::Files => "files",
            Self::General => "general",
            Self::ColorPicker => "color-picker",
            Self::TextExtractor => "text-extractor",
            Self::Awake => "awake",
            Self::Patro => "patro",
            Self::MouseBorders => "mouse-borders",
            Self::NexDesk => "nexdesk",
            Self::Android => "android",
            Self::Backup => "backup",
            Self::History => "history",
            Self::Storage => "storage",
        }
    }

    /// The page with that [`PageId::key`].
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|page| page.key() == key)
    }

    /// The pages of one sidebar section, in sidebar order.
    pub fn in_section(section: Section) -> impl Iterator<Item = PageId> {
        Self::ALL
            .into_iter()
            .filter(move |page| page.meta().group.section() == section)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_is_in_exactly_one_section() {
        let listed: usize = Section::ALL
            .into_iter()
            .map(|section| PageId::in_section(section).count())
            .sum();

        assert_eq!(listed, PageId::ALL.len());
    }

    #[test]
    fn sidebar_order_keeps_sections_together() {
        let sections: Vec<Section> = PageId::ALL
            .into_iter()
            .map(|page| page.meta().group.section())
            .collect();
        let mut seen: Vec<Section> = Vec::new();

        for section in sections {
            if seen.last() != Some(&section) {
                assert!(!seen.contains(&section), "{section:?} is split");
                seen.push(section);
            }
        }

        assert_eq!(seen, Section::ALL);
    }

    #[test]
    fn keys_are_unique_and_round_trip() {
        for page in PageId::ALL {
            assert_eq!(PageId::from_key(page.key()), Some(page));
        }

        assert_eq!(PageId::from_key("nope"), None);
    }

    #[test]
    fn utilities_and_network_share_a_heading() {
        assert_eq!(Group::Utilities.section(), Group::Network.section());
        assert_eq!(Group::Network.section().heading(), "Utilities & Network");
    }

    #[test]
    fn keywords_are_lowercase_and_titles_are_unique() {
        let mut titles: Vec<&str> = PageId::ALL.iter().map(|page| page.meta().title).collect();

        for page in PageId::ALL {
            let keywords = page.meta().keywords;

            assert_eq!(keywords, keywords.to_lowercase(), "{page:?}");
        }

        titles.sort_unstable();
        titles.dedup();
        assert_eq!(titles.len(), PageId::ALL.len());
    }
}
