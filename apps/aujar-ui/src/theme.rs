//! Colors for the launcher (and the settings shown in it), derived from the user's settings.

use aujar_config::{Settings, Theme};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    /// Card background, `0xRRGGBBAA`.
    pub card: u32,
    pub border: u32,
    pub divider: u32,
    pub text: u32,
    pub text_dim: u32,
    /// Fainter than `text_dim`: section titles and trailing labels.
    pub text_faint: u32,
    /// The accent: buttons, links, focus, the active switch.
    pub accent: u32,
    /// Selected result, menu item or tile, `0xRRGGBBAA`: a soft accent tint under normal text,
    /// with no outline (macOS-like, never a solid slab). `row_selected_edge` outlines the item
    /// pane's buttons.
    pub row_selected: u32,
    pub row_selected_edge: u32,
    /// The same for a dangerous item (shut down, delete).
    pub row_selected_danger: u32,
    pub on_accent: u32,
    pub on_accent_dim: u32,
    /// Highlight behind selected text in the search field, `0xRRGGBBAA`.
    pub selection: u32,
    pub hover: u32,
    /// Footer bar and keycap background.
    pub subtle: u32,
    pub keycap_border: u32,
    pub danger: u32,
    pub switch_off: u32,
    /// Price up / score win.
    pub positive: u32,
    /// Price down.
    pub negative: u32,
    /// Context menu background (opaque enough to read over any result).
    pub menu: u32,
    /// Settings sidebar background, `0xRRGGBBAA`.
    pub sidebar: u32,
    /// Selected sidebar item background: the accent, softly tinted, `0xRRGGBBAA`.
    pub accent_soft: u32,
    /// Pill in the settings title bar, `0xRRGGBBAA`.
    pub pill: u32,
    /// Accent lightened enough to read as an icon or label on a dark surface.
    pub accent_fg: u32,
    /// Window corner radius in pixels.
    pub radius: f32,
}

/// Replace the alpha byte of a `0xRRGGBBAA` color.
const fn with_alpha(color: u32, alpha: u8) -> u32 {
    (color & 0xffff_ff00) | alpha as u32
}

/// Blend `color` (`0xRRGGBB`) toward white by `percent` (0..=100).
const fn mix_white(color: u32, percent: u32) -> u32 {
    const fn channel(color: u32, shift: u32, percent: u32) -> u32 {
        let value = (color >> shift) & 0xff;

        value + (255 - value) * percent / 100
    }

    (channel(color, 16, percent) << 16)
        | (channel(color, 8, percent) << 8)
        | channel(color, 0, percent)
}

/// The typeface that looks written by hand, on boards: Kalam, which has Nepali letters too.
pub const HAND: &str = "Kalam";
pub static HAND_BYTES: &[u8] = include_bytes!("../assets/fonts/Kalam-Regular.ttf");

/// A monospace font every desktop has.
pub const MONO: &str = if cfg!(windows) {
    "Consolas"
} else if cfg!(target_os = "macos") {
    "Menlo"
} else {
    "DejaVu Sans Mono"
};

/// Give any styled element the same corner radius, in pixels, on all four corners (GPUI only
/// ships fixed `rounded_*` sizes).
pub fn rounded_px<E: gpui::Styled>(mut element: E, radius: f32) -> E {
    let radius = gpui::AbsoluteLength::Pixels(gpui::px(radius));
    let radii = &mut element.style().corner_radii;

    radii.top_left = Some(radius);
    radii.top_right = Some(radius);
    radii.bottom_right = Some(radius);
    radii.bottom_left = Some(radius);

    element
}

/// A small text bubble shown when the mouse rests on an icon-only button. After three spaces
/// come the keys that do the same, each drawn as a key; other lines go under it.
struct HoverTip {
    text: gpui::SharedString,
    bg: u32,
    fg: u32,
    border: u32,
}

impl gpui::Render for HoverTip {
    fn render(
        &mut self,
        _window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        use gpui::{ParentElement, Styled};

        let (name, keys, under) = tip_parts(&self.text);
        let key = |key: &str| {
            rounded_px(gpui::div(), 5.)
                .px(gpui::px(5.))
                .bg(gpui::rgba((self.fg << 8) | 0x1c))
                .child(key.to_owned())
        };

        let mut bubble = rounded_px(gpui::div(), 9.);

        if let Some(font) = ui_font(cx) {
            bubble = bubble.font_family(font);
        }

        bubble
            .px(gpui::px(10.))
            .py(gpui::px(5.))
            .max_w(gpui::px(340.))
            .text_xs()
            .border_1()
            .border_color(gpui::rgba(self.border))
            .bg(gpui::rgba(self.bg))
            .text_color(gpui::rgb(self.fg))
            .shadow_md()
            .child(
                gpui::div()
                    .flex()
                    .items_center()
                    .gap(gpui::px(4.))
                    .child(gpui::div().min_w_0().child(name.to_owned()))
                    .children(keys.into_iter().map(key)),
            )
            .children(under.map(|under| {
                gpui::div()
                    .text_color(gpui::rgba((self.fg << 8) | 0xc8))
                    .child(under.to_owned())
            }))
    }
}

/// What a tip says, the keys after it, and what is under that.
fn tip_parts(tip: &str) -> (&str, Vec<&str>, Option<&str>) {
    let (first, under) = match tip.split_once('\n') {
        Some((first, under)) => (first, Some(under)),
        None => (tip, None),
    };
    let (name, keys) = first.split_once("   ").unwrap_or((first, ""));
    // "Ctrl++": the last key is the plus itself.
    let (keys, plus) = match keys.strip_suffix("++") {
        Some(keys) => (keys, true),
        None => (keys, false),
    };
    let mut keys: Vec<&str> = keys.split('+').filter(|key| !key.is_empty()).collect();

    if plus {
        keys.push("+");
    }

    (name, keys, under)
}

/// A `.tooltip(..)` builder showing `text` with background `bg` and border `border`
/// (`0xRRGGBBAA`) and text colour `fg` (`0xRRGGBB`).
pub fn tooltip(
    text: impl Into<gpui::SharedString>,
    bg: u32,
    fg: u32,
    border: u32,
) -> impl Fn(&mut gpui::Window, &mut gpui::App) -> gpui::AnyView + 'static {
    let text: gpui::SharedString = text.into();

    move |_window, cx| {
        use gpui::AppContext;

        cx.new(|_| HoverTip {
            text: text.clone(),
            bg,
            fg,
            border,
        })
        .into()
    }
}

/// Scale the alpha byte of a `0xRRGGBBAA` color by `percent` (0..=100).
const fn scale_alpha(color: u32, percent: u32) -> u32 {
    let alpha = (color & 0xff) * percent / 100;

    with_alpha(color, alpha as u8)
}

impl Palette {
    pub fn from_settings(settings: &Settings) -> Self {
        let accent = settings.appearance.accent.rgb();
        let opacity = settings.appearance.opacity.clamp(60, 100);
        let radius = settings.appearance.corner_radius.min(28) as f32;

        let mut palette = match settings.appearance.theme {
            // Neutral graphite, like macOS: no blue cast, so the accent is the only color.
            Theme::Dark => Self {
                card: 0x1e1e21ff,
                border: 0xffffff17,
                divider: 0xffffff0f,
                text: 0xf5f5f7,
                text_dim: 0x9d9da6,
                text_faint: 0x6e6e77,
                accent,
                row_selected: (accent << 8) | 0x3d,
                row_selected_edge: (accent << 8) | 0x59,
                row_selected_danger: 0xff6b8140,
                on_accent: 0xffffff,
                on_accent_dim: 0xffffffc4,
                selection: (accent << 8) | 0x77,
                hover: 0xffffff0d,
                subtle: 0xffffff08,
                keycap_border: 0xffffff1a,
                danger: 0xff6b81,
                switch_off: 0x48484f,
                positive: 0x34d27b,
                negative: 0xff6b6b,
                menu: 0x2a2a2efc,
                sidebar: 0xffffff06,
                accent_soft: (accent << 8) | 0x38,
                pill: 0xffffff0d,
                accent_fg: mix_white(accent, 40),
                radius,
            },
            Theme::Light => Self {
                card: 0xf8f8faff,
                border: 0x0000001f,
                divider: 0x00000012,
                text: 0x1c1c21,
                text_dim: 0x62626c,
                text_faint: 0x8e8e98,
                accent,
                row_selected: (accent << 8) | 0x1f,
                row_selected_edge: (accent << 8) | 0x47,
                row_selected_danger: 0xd1264a2e,
                on_accent: 0xffffff,
                on_accent_dim: 0xffffffd0,
                selection: (accent << 8) | 0x55,
                hover: 0x0000000b,
                subtle: 0x00000008,
                keycap_border: 0x00000022,
                danger: 0xd1264a,
                switch_off: 0xc4c4cc,
                positive: 0x1a9d57,
                negative: 0xd93636,
                menu: 0xffffffff,
                sidebar: 0x00000007,
                accent_soft: (accent << 8) | 0x26,
                pill: 0x0000000a,
                accent_fg: accent,
                radius,
            },
        };

        // Opacity only affects the big surfaces; text and controls stay crisp. At 100 % the card is
        // solid: without the desktop blurring what is behind (GNOME does not), see-through text
        // under the results looks muddy, not glassy.
        // Where the desktop blurs behind the window, a translucent card reads as glass.
        if settings.appearance.blur {
            palette.card = with_alpha(palette.card, 0xd6);
        }

        palette.card = scale_alpha(palette.card, opacity);
        palette.menu = scale_alpha(palette.menu, (opacity + 4).min(100));

        palette
    }
}

/// The interface typeface: the first of these that is installed (Inter is the closest open
/// relative of Apple's San Francisco), else `None` for the system default. Looked up once.
pub fn ui_font(cx: &gpui::App) -> Option<gpui::SharedString> {
    use std::sync::OnceLock;

    const PREFERRED: [&str; 4] = ["Inter", "SF Pro Text", "Inter Variable", "Cantarell"];
    static FONT: OnceLock<Option<&'static str>> = OnceLock::new();

    let font = FONT.get_or_init(|| {
        let installed = cx.text_system().all_font_names();

        PREFERRED
            .into_iter()
            .find(|family| installed.iter().any(|name| name == family))
    });

    font.map(gpui::SharedString::new_static)
}

/// A picture as wide as its container and exactly as tall as its proportions need.
///
/// `img(path).w_full()` alone is not enough: GPUI then lays the image out at its full pixel
/// height, so a 1920x1080 screenshot in a 500 px pane left a tall empty band above it. The
/// proportions come from the file's header (read once per file, kept for the session).
pub fn picture_full_width(path: std::path::PathBuf) -> gpui::AnyElement {
    use gpui::{IntoElement, ParentElement, Styled};

    match picture_ratio(&path) {
        Some(ratio) => gpui::div()
            .w_full()
            .aspect_ratio(ratio)
            .child(gpui::img(path).size_full())
            .into_any_element(),
        None => gpui::img(path).w_full().into_any_element(),
    }
}

/// Width over height of the picture at `path`, when its header can be read.
fn picture_ratio(path: &std::path::Path) -> Option<f32> {
    use std::{cell::RefCell, collections::HashMap, path::PathBuf};

    thread_local! {
        static RATIOS: RefCell<HashMap<PathBuf, Option<f32>>> = RefCell::new(HashMap::new());
    }

    RATIOS.with(|ratios| {
        let mut ratios = ratios.borrow_mut();

        if let Some(ratio) = ratios.get(path) {
            return *ratio;
        }

        // A picture still being written reads as nothing: do not remember that.
        let ratio = image::image_dimensions(path)
            .ok()
            .filter(|(width, height)| *width > 0 && *height > 0)
            .map(|(width, height)| width as f32 / height as f32);

        if ratio.is_some() {
            if ratios.len() > 512 {
                ratios.clear();
            }

            ratios.insert(path.to_path_buf(), ratio);
        }

        ratio
    })
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::tip_parts;

    #[test]
    fn a_tip_has_its_keys_apart() {
        assert_eq!(tip_parts("Close"), ("Close", vec![], None));
        assert_eq!(
            tip_parts("Bold   Ctrl+B\nMarkdown: **text**"),
            ("Bold", vec!["Ctrl", "B"], Some("Markdown: **text**"))
        );
        assert_eq!(tip_parts("In   Ctrl++"), ("In", vec!["Ctrl", "+"], None));
        assert_eq!(tip_parts("Fit   0"), ("Fit", vec!["0"], None));
        // An address in a tip is left alone.
        assert_eq!(
            tip_parts("https://a.b/c+d"),
            ("https://a.b/c+d", vec![], None)
        );
    }
}

// endregion: --- Tests
