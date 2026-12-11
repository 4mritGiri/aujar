use super::*;

#[test]
fn a_view_is_kept_within_the_series() {
    assert_eq!(View::all(240).range(240), 0..240);
    assert_eq!(View::last(125, 240).range(240), 115..240);
    // Fewer items than asked for: all of them.
    assert_eq!(View::last(125, 40).range(40), 0..40);

    let past_the_end = View {
        start: 230.0,
        len: 50.0,
    };

    assert_eq!(past_the_end.range(240), 190..240);
}

#[test]
fn the_wheel_zooms_around_the_pointer() {
    let view = View::all(200);
    let closer = view.zoom(40.0, 1.0, 200);

    assert!(closer.len < view.len);
    // Pinned at the right edge: the newest item stays where it was.
    assert_eq!(closer.range(200).end, 200);

    let pinned_left = view.zoom(40.0, 0.0, 200);

    assert_eq!(pinned_left.range(200).start, 0);
    // Zooming out again ends at the whole series, never beyond.
    assert_eq!(closer.zoom(-10_000.0, 0.5, 200), View::all(200));
}

#[test]
fn zooming_in_stops_at_a_few_items() {
    let view = View::all(200).zoom(100_000.0, 0.5, 200);

    assert_eq!(view.len, MIN_VISIBLE);
    // A series shorter than that shows all of it.
    assert_eq!(View::all(5).zoom(100.0, 0.5, 5).range(5), 0..5);
}

#[test]
fn small_scrolls_add_up() {
    let mut view = View::all(200);

    for _ in 0..50 {
        view = view.zoom(1.0, 0.5, 200);
    }

    assert!(view.len < 125.0, "{view:?}");
}

#[test]
fn panning_stops_at_the_ends() {
    let view = View::last(50, 200);

    assert_eq!(view.pan(-30.0, 200).range(200), 120..170);
    assert_eq!(view.pan(-1000.0, 200).range(200), 0..50);
    assert_eq!(view.pan(1000.0, 200).range(200), 150..200);
}

#[test]
fn spans_pick_the_newest_candles() {
    assert_eq!(Span::Month.view(245).range(245), 224..245);
    assert_eq!(Span::of(Span::Quarter.view(245), 245), Some(Span::Quarter));
    // A year when there is less than a year: all of it, and that is the 1Y view.
    assert_eq!(Span::Year.view(245).range(245), 0..245);
    assert_eq!(Span::of(View::all(245), 245), Some(Span::Year));
    assert_eq!(Span::of(View::last(40, 245), 245), None);
    assert_eq!(default_view(true, 245), Span::Half.view(245));
    assert_eq!(default_view(false, 245), View::all(245));
}
