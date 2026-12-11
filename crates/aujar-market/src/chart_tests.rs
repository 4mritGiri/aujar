use super::*;

/// 2026-10-12 09:30 New York (UTC-4) in unix seconds.
const OPEN: i64 = 1_791_811_800;
const CLOSE: i64 = OPEN + 6 * HOUR + 1800;
const NEW_YORK: i64 = -4 * HOUR;

fn config() -> Result<ChartConfig, MarketError> {
    ChartConfig::new(200, 8, NEW_YORK)
}

fn series(count: i64, every: i64) -> Vec<(i64, f64)> {
    (0..count)
        .map(|i| (OPEN + i * every, 100.0 + (i % 7) as f64))
        .collect()
}

#[test]
fn config_is_validated() {
    assert!(ChartConfig::new(1, 8, 0).is_err());
    assert!(ChartConfig::new(200, 13, 0).is_err());
    assert!(ChartConfig::new(200, 8, 15 * HOUR).is_err());
}

#[test]
fn needs_two_usable_points() -> Result<(), MarketError> {
    let config = config()?;

    assert_eq!(
        Chart::build(&[(OPEN, 1.0), (OPEN + 60, f64::NAN)], None, None, &config),
        Err(MarketError::TooFewPoints(1))
    );

    Ok(())
}

#[test]
fn a_session_leaves_room_for_the_rest_of_the_day() -> Result<(), MarketError> {
    let points = series(13, 15 * 60); // the first three hours
    let chart = Chart::build(&points, Some((OPEN, CLOSE)), Some(99.0), &config()?)?;
    let last = chart.points().last().map(|(x, _)| x).unwrap_or(1.0);

    assert!(last < 0.5, "{last}");
    assert_eq!(chart.low(), 99.0);
    assert_eq!(chart.y_of(chart.high()), 0.0);
    assert_eq!(chart.y_of(chart.low()), 1.0);

    Ok(())
}

#[test]
fn hour_labels_are_local_time() -> Result<(), MarketError> {
    let points = series(27, 15 * 60);
    let chart = Chart::build(&points, Some((OPEN, CLOSE)), None, &config()?)?;
    let texts: Vec<&str> = chart
        .labels()
        .iter()
        .map(|label| label.text.as_str())
        .collect();

    assert_eq!(texts, ["10", "11", "12", "13", "14", "15", "16"]);
    assert!(
        chart
            .labels()
            .iter()
            .all(|label| (0.0..=1.0).contains(&label.at))
    );

    Ok(())
}

#[test]
fn long_series_are_thinned() -> Result<(), MarketError> {
    let small = ChartConfig::new(50, 3, 0)?;
    let chart = Chart::build(&series(400, 60), None, None, &small)?;

    assert_eq!(chart.len(), 50);
    assert!(chart.labels().len() <= 3);

    Ok(())
}

#[test]
fn flat_series_still_have_a_range() -> Result<(), MarketError> {
    let chart = Chart::build(&[(OPEN, 5.0), (OPEN + 60, 5.0)], None, None, &config()?)?;

    assert!(chart.high() > chart.low());

    Ok(())
}

#[test]
fn the_line_draws_in() -> Result<(), MarketError> {
    let chart = Chart::build(&series(10, 60), None, None, &config()?)?;

    assert!(chart.revealed(0.0).len() <= 1);
    assert_eq!(chart.revealed(1.0).len(), chart.len());

    let half = chart.revealed(0.5);

    assert!(half.last().is_some_and(|(x, _)| (*x - 0.5).abs() < 1e-4));

    Ok(())
}

#[test]
fn the_pointer_finds_the_nearest_point() -> Result<(), MarketError> {
    // Ten points a minute apart span the plot: point i sits at x = i / 9.
    let chart = Chart::build(&series(10, 60), None, None, &config()?)?;

    assert_eq!(chart.nearest(0.0), Some(0));
    assert_eq!(chart.nearest(-1.0), Some(0));
    assert_eq!(chart.nearest(0.5 / 9.0 - 0.01), Some(0));
    assert_eq!(chart.nearest(4.0 / 9.0 + 0.01), Some(4));
    assert_eq!(chart.nearest(2.0), Some(9));
    assert_eq!(chart.value(9), Some(102.0));
    assert!(chart.point(10).is_none());

    Ok(())
}

#[test]
fn hover_text_is_local_time_and_price() -> Result<(), MarketError> {
    let chart = Chart::build(&series(27, 15 * 60), Some((OPEN, CLOSE)), None, &config()?)?;

    // 09:30 New York, then 15 minutes later.
    assert_eq!(chart.hover_text(0).as_deref(), Some("09:30 \u{b7} 100.00"));
    assert_eq!(chart.time_text(1).as_deref(), Some("09:45"));

    let days: Vec<(i64, f64)> = (0..5).map(|i| (OPEN + i * DAY, 10.0)).collect();
    let long = Chart::build(&days, None, None, &config()?)?;

    assert_eq!(long.time_text(0).as_deref(), Some("12 Oct"));

    Ok(())
}

#[test]
fn charts_from_older_daemons_still_hover() -> Result<(), MarketError> {
    let chart = Chart::build(&series(3, 60), None, None, &config()?)?;
    let mut json = serde_json::to_value(&chart).map_err(|_| MarketError::TooFewPoints(0))?;

    if let Some(map) = json.as_object_mut() {
        map.remove("times");
        map.remove("utc_offset");
    }

    let old: Chart = serde_json::from_value(json).map_err(|_| MarketError::TooFewPoints(0))?;

    assert_eq!(old.time_text(0), None);
    assert_eq!(old.hover_text(0).as_deref(), Some("100.00"));

    Ok(())
}

#[test]
fn a_window_zooms_in_on_some_points() -> Result<(), MarketError> {
    let chart = Chart::build(&series(60, 300), None, Some(50.0), &config()?)?;
    let close_up = chart.window(30..60, 4)?;

    assert_eq!(close_up.len(), 30);
    assert_eq!(close_up.value(0), chart.value(30));
    // Spread across the width, without the previous close squashing it.
    assert_eq!(close_up.point(0).map(|(x, _)| x), Some(0.0));
    assert_eq!(close_up.baseline(), None);
    assert_eq!(chart.window(59..60, 4), Err(MarketError::TooFewPoints(1)));

    // The crosshair's price at a height.
    assert_eq!(chart.value_at(0.0), chart.high());
    assert_eq!(chart.value_at(1.0), chart.low());

    Ok(())
}
