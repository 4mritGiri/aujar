use super::*;
use crate::assets;
use crate::view::launcher::chips::{
    APP_GROUPS, FILE_KINDS, app_group, chip_label, cycle_index, group_icon, is_listing_query,
    scope_keeps, scoped_query,
};
use crate::view::launcher::grid::{grid_columns, grid_rows, grid_step, is_image_name};
use crate::view::launcher::query::ghost_text;
use crate::view::launcher::scope::Quick;
use crate::view::launcher::tips::TIPS;

#[test]
fn every_chip_and_token_icon_is_built_in_and_the_types_differ() {
    use gpui::AssetSource;

    let mut icons: Vec<&str> = Vec::new();

    icons.extend(FILE_KINDS.iter().map(|(_, _, icon)| *icon));
    icons.extend(APP_GROUPS.iter().map(|group| group_icon(group)));
    icons.extend(Quick::ALL.iter().map(|quick| quick.icon()));

    for icon in &icons {
        assert!(
            assets::Assets.load(icon).unwrap().is_some(),
            "{icon} is not built in"
        );
    }

    // PDFs, pictures, videos and the rest must not all look alike.
    let mut file_icons: Vec<&str> = FILE_KINDS.iter().map(|(_, _, icon)| *icon).collect();

    file_icons.sort_unstable();
    file_icons.dedup();
    assert_eq!(file_icons.len(), FILE_KINDS.len());

    // Groups may share an icon only when the meaning is the same; at least most differ.
    let mut group_icons: Vec<&str> = APP_GROUPS.iter().map(|g| group_icon(g)).collect();

    group_icons.sort_unstable();
    group_icons.dedup();
    assert!(group_icons.len() >= 8, "{group_icons:?}");
}

#[test]
#[allow(clippy::single_range_in_vec_init)]
fn grid_sections_count_their_header_and_rows() {
    // Only recents: a header, then rows of five.
    assert_eq!(grid_rows(&[0..7], 5, true), [1, 1, 1, 1, 1, 2, 2]);
    // Three suggestions, five more recents: header 0, one row, header 2, one row.
    assert_eq!(grid_rows(&[0..3, 3..8], 5, true), [1, 1, 1, 3, 3, 3, 3, 3]);
    // Five suggestions fill a row; recents start after their own header.
    assert_eq!(grid_rows(&[0..5, 5..7], 5, true), [1, 1, 1, 1, 1, 3, 3]);
    assert!(grid_rows(&[], 5, true).is_empty());
    // Applications: no headers; the most used row, the hairline, then all of them.
    assert_eq!(grid_rows(&[0..2, 2..7], 4, false), [0, 0, 2, 2, 2, 2, 3]);
    assert_eq!(grid_rows(&[0..5], 4, false), [0, 0, 0, 0, 1]);
}

#[test]
fn up_and_down_keep_the_column_across_sections() {
    // A short row of three on top, then nine tiles four to a row.
    let sections = [0..3, 3..12];

    // Down from the top row into the same column below.
    assert_eq!(grid_step(&sections, 4, 1, true), 4);
    // Down within a section.
    assert_eq!(grid_step(&sections, 4, 4, true), 8);
    // The last row is short: the last tile.
    assert_eq!(grid_step(&sections, 4, 10, true), 11);
    assert_eq!(grid_step(&sections, 4, 8, true), 11);
    // The bottom stays put.
    assert_eq!(grid_step(&sections, 4, 11, true), 11);
    // Up from the fourth column of the big section: the short row has no fourth tile.
    assert_eq!(grid_step(&sections, 4, 6, false), 2);
    assert_eq!(grid_step(&sections, 4, 8, false), 4);
    // The top stays put.
    assert_eq!(grid_step(&sections, 4, 1, false), 1);
    // Up into a section that ends in a short row: that row, same column.
    assert_eq!(grid_step(&[0..6, 6..10], 4, 7, false), 5);
    assert_eq!(grid_step(&[0..6, 6..10], 4, 6, false), 4);
}

#[test]
fn wider_cards_fit_more_tiles() {
    assert_eq!(grid_columns(720), 7);
    assert_eq!(grid_columns(560), 5);
    // Never fewer than four or more than eight.
    assert_eq!(grid_columns(200), 4);
    assert_eq!(grid_columns(2000), 8);
}

#[test]
fn pictures_get_thumbnails() {
    assert!(is_image_name("shot.PNG"));
    assert!(is_image_name("a.b.jpeg"));
    assert!(is_image_name("x.webp"));
    assert!(!is_image_name("report.pdf"));
    assert!(!is_image_name("png"));
    assert!(!is_image_name("photo.png.zip"));
}

#[test]
fn the_fade_eases_out_between_zero_and_one() {
    assert_eq!(ease_out_cubic(0.0), 0.0);
    assert_eq!(ease_out_cubic(1.0), 1.0);
    // Out-of-range input (a late frame) is held at the ends.
    assert_eq!(ease_out_cubic(-1.0), 0.0);
    assert_eq!(ease_out_cubic(2.0), 1.0);

    // Fast at first: well over halfway at the halfway point; and never going backwards.
    assert!(ease_out_cubic(0.5) > 0.8);

    let mut previous = 0.0;

    for step in 0..=20 {
        let value = ease_out_cubic(step as f32 / 20.0);

        assert!(value >= previous);
        previous = value;
    }

    // Quick enough not to feel slow, long enough to be seen.
    assert!((80..=250).contains(&OPEN_MS) && (60..=200).contains(&CLOSE_MS));
    const { assert!(CLOSE_MS <= OPEN_MS) };
}

#[test]
fn chips_cycle_and_wrap() {
    // Four positions: All, A, B, C.
    assert_eq!(cycle_index(4, 0, 1), 1);
    assert_eq!(cycle_index(4, 3, 1), 0);
    assert_eq!(cycle_index(4, 0, -1), 3);
    assert_eq!(cycle_index(4, 2, -1), 1);
    assert_eq!(cycle_index(1, 0, 1), 0);
    assert_eq!(cycle_index(0, 0, 1), 0);
}

#[test]
fn every_button_says_what_it_does() {
    for quick in Quick::ALL {
        assert!(!quick.hint(false).is_empty());
        assert_ne!(quick.hint(false), quick.hint(true));
    }
}

#[test]
fn the_window_fits_its_content() {
    use aujar_config::Appearance;

    // The row alone, the row with a short card, the row with the full card.
    const { assert!(ROW_H < ROW_H + ROW_GAP + CARD_SHORT_H) };
    assert!(CARD_SHORT_H < *Appearance::HEIGHT_RANGE.start() as f32);

    // Never taller than the window the launcher opens with.
    let mut settings = Settings::default();

    for height in [
        *Appearance::HEIGHT_RANGE.start(),
        *Appearance::HEIGHT_RANGE.end(),
    ] {
        settings.appearance.height = height;
        assert!(ROW_H + ROW_GAP + height as f32 <= opening_height(&settings));
    }
}

#[test]
fn the_bar_completes_with_the_title_of_the_result() {
    let hit = |kind: &str, title: &str| SearchHit {
        id: "x".into(),
        title: title.into(),
        subtitle: None,
        kind: kind.into(),
        score: 0,
        icon: None,
        detail: None,
        weather: None,
        quote: None,
    };

    assert_eq!(
        ghost_text("fire", &hit("application", "Firefox")).as_deref(),
        Some(" \u{2014} Firefox")
    );
    // Typing the whole title adds nothing; case does not matter.
    assert_eq!(ghost_text("FIREFOX", &hit("application", "Firefox")), None);
    assert_eq!(ghost_text("  ", &hit("application", "Firefox")), None);

    // The web-search row and clipboard entries do not complete the text.
    assert_eq!(
        ghost_text("fire", &hit("web", "Search the web for fire")),
        None
    );
    assert_eq!(ghost_text("fire", &hit("clip", "fire alarm")), None);

    // A long title is cut.
    let long = ghost_text("a", &hit("file", &"x".repeat(100))).unwrap();
    assert!(long.chars().count() < 50, "{long}");
}

#[test]
fn app_groups_come_from_the_daemon_detail() {
    let hit = |detail: Option<&str>| SearchHit {
        id: "apps:x.desktop".into(),
        title: "X".into(),
        subtitle: None,
        kind: "application".into(),
        score: 0,
        icon: None,
        detail: detail.map(str::to_owned),
        weather: None,
        quote: None,
    };

    assert_eq!(app_group(&hit(Some("group:Internet"))), Some("Internet"));
    assert_eq!(app_group(&hit(Some("something else"))), None);
    assert_eq!(app_group(&hit(None)), None);
    assert!(APP_GROUPS.contains(&"Other"));
}

#[test]
fn quick_buttons_have_titles() {
    for quick in Quick::ALL {
        assert!(!quick.title().is_empty());
    }

    assert_eq!(Quick::Applications.title(), "Applications");
}

#[test]
fn typed_text_searches_inside_the_scope() {
    // No scope: the text is the query, untouched.
    assert_eq!(scoped_query(None, None, "  fire "), "  fire ");

    // An empty field lists everything in the scope.
    assert_eq!(
        scoped_query(Some(Quick::Applications), None, ""),
        "kind:app"
    );
    assert_eq!(
        scoped_query(Some(Quick::Applications), None, "   "),
        "kind:app"
    );
    assert_eq!(scoped_query(Some(Quick::Actions), None, ""), "kind:action");
    assert_eq!(scoped_query(Some(Quick::Files), None, ""), "kind:recent");
    assert_eq!(scoped_query(Some(Quick::Clipboard), None, ""), "clip");

    // Text narrows it.
    assert_eq!(
        scoped_query(Some(Quick::Applications), None, " fire "),
        "kind:app fire"
    );
    assert_eq!(
        scoped_query(Some(Quick::Actions), None, "lock"),
        "kind:action lock"
    );
    assert_eq!(
        scoped_query(Some(Quick::Clipboard), None, "url"),
        "clip url"
    );
    assert_eq!(
        scoped_query(Some(Quick::Files), None, "invoice"),
        "kind:file invoice"
    );

    // A file-type chip searches by kind, with or without text.
    assert_eq!(
        scoped_query(Some(Quick::Files), Some("pdf"), ""),
        "kind:pdf"
    );
    assert_eq!(
        scoped_query(Some(Quick::Files), Some("pdf"), " invoice "),
        "kind:pdf invoice"
    );
    // The chip only belongs to the Files view.
    assert_eq!(scoped_query(None, Some("pdf"), "x"), "x");
    assert_eq!(
        scoped_query(Some(Quick::Applications), Some("pdf"), "x"),
        "kind:app x"
    );

    // Every scoped query with text is still a listing (no web row, no top hit), except
    // Files and Clipboard, which have their own handling.
    assert!(is_listing_query("kind:app fire"));
    assert!(is_listing_query("kind:action lock"));
    assert!(!is_listing_query("kind:apple"));
}

#[test]
fn every_tip_is_something_the_launcher_understands() {
    for tip in &TIPS {
        assert!(!tip.title.is_empty() && !tip.example.is_empty() && !tip.fill.is_empty());
        // What a click types is the start of what the example shows.
        assert!(
            tip.example.starts_with(tip.fill.trim_end()),
            "{} / {}",
            tip.example,
            tip.fill
        );
    }

    // Clicks fill the field, so no two tips may do the same thing.
    let mut fills: Vec<&str> = TIPS.iter().map(|tip| tip.fill).collect();

    fills.sort_unstable();
    fills.dedup();
    assert_eq!(fills.len(), TIPS.len());

    for (label, kind, _) in FILE_KINDS {
        assert!(!label.is_empty() && !kind.contains(' '));
    }
}

#[test]
fn a_scope_shows_only_its_own_kinds() {
    assert!(scope_keeps(Quick::Applications, "application"));
    assert!(!scope_keeps(Quick::Applications, "file"));
    assert!(!scope_keeps(Quick::Applications, "web"));
    assert!(scope_keeps(Quick::Files, "file"));
    assert!(scope_keeps(Quick::Files, "folder"));
    assert!(!scope_keeps(Quick::Files, "application"));
    assert!(scope_keeps(Quick::Actions, "system"));
    assert!(!scope_keeps(Quick::Actions, "application"));
    assert!(scope_keeps(Quick::Clipboard, "clip"));
}

#[test]
fn listing_queries_are_the_quick_button_queries() {
    assert!(is_listing_query("kind:app"));
    assert!(is_listing_query("kind:action"));
    assert!(is_listing_query("kind:recent"));
    assert!(!is_listing_query("kind:pdf"));
    // Text after the trigger is still a listing: it searches inside the scope.
    assert!(is_listing_query("kind:app firefox"));
    assert!(is_listing_query("kind:action lock"));
    assert!(!is_listing_query("kind:apple"));
    assert!(!is_listing_query("firefox"));

    // Every button except Clipboard (which has its own `clip` view) lists something.
    for quick in Quick::ALL {
        if quick != Quick::Clipboard {
            assert!(is_listing_query(quick.query()), "{quick:?}");
        }
    }
}

#[test]
fn only_real_result_kinds_get_a_chip() {
    assert_eq!(chip_label(Section::Applications), Some("Applications"));
    assert_eq!(chip_label(Section::Commands), Some("Actions"));
    assert_eq!(chip_label(Section::Files), Some("Files"));
    assert_eq!(chip_label(Section::Clipboard), Some("Clipboard"));

    for section in [
        Section::Recent,
        Section::RecentFiles,
        Section::Frequent,
        Section::Answer,
        Section::Emoji,
        Section::Snippets,
        Section::Notes,
        Section::Vault,
        Section::Lookup,
        Section::TopHit,
    ] {
        assert_eq!(chip_label(section), None, "{section:?}");
    }
}

#[test]
fn only_power_actions_need_confirmation() {
    assert!(is_dangerous("system:shutdown"));
    assert!(!is_dangerous("system:lock"));
    assert!(!is_dangerous("apps:firefox.desktop"));
}

#[test]
fn settings_pages_answer_to_their_names_and_keywords() {
    let keys = |query: &str| -> Vec<&str> {
        settings_pages_for(query)
            .into_iter()
            .map(|page| page.key())
            .collect()
    };

    assert_eq!(keys("android"), ["android"]);
    assert_eq!(keys("adb"), ["android"]);
    assert_eq!(keys("android settings"), ["android"]);
    assert_eq!(keys("appear"), ["appearance"]);
    assert_eq!(keys("patro"), ["patro"]);
    assert_eq!(keys("nexdesk"), ["nexdesk"]);
    // Too short, or words that name no page: nothing.
    assert!(keys("an").is_empty());
    assert!(keys("settings").is_empty());
    assert!(keys("firefox").is_empty());
    // Never more than two pages, so a search is not swamped.
    assert!(keys("backup").len() <= 2);
}
