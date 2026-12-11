use super::*;

/// 2026-10-12 00:00 UTC in unix seconds.
const START: i64 = 1_791_763_200;
const NPT: i64 = 5 * 3600 + 45 * 60;

fn config() -> Result<ChartConfig, MarketError> {
    ChartConfig::new(200, 6, NPT)
}

fn candle(day: i64, open: f64, close: f64) -> Candle {
    Candle {
        time: START + day * DAY,
        open,
        high: open.max(close) + 2.0,
        low: open.min(close) - 2.0,
        close,
    }
}

fn days(count: i64) -> Vec<Candle> {
    (0..count)
        .map(|day| candle(day, 100.0 + day as f64, 101.0 + day as f64))
        .collect()
}

#[test]
fn needs_two_usable_candles() -> Result<(), MarketError> {
    let mut broken = candle(1, 1.0, 2.0);

    broken.close = f64::NAN;

    assert_eq!(
        Candles::build(&[candle(0, 1.0, 2.0), broken], &config()?),
        Err(MarketError::TooFewPoints(1))
    );

    Ok(())
}

#[test]
fn candles_are_sorted_deduplicated_and_cover_their_bodies() -> Result<(), MarketError> {
    let mut odd = candle(1, 50.0, 60.0);

    // A source that sends a high below the close: the wick still covers the body.
    odd.high = 55.0;

    let candles = Candles::build(
        &[odd, candle(0, 40.0, 45.0), candle(1, 70.0, 65.0)],
        &config()?,
    )?;

    assert_eq!(candles.len(), 2);
    // The later of the two day-1 candles wins.
    assert_eq!(candles.get(1).map(|c| c.open), Some(70.0));
    assert_eq!(candles.get(0).map(Candle::is_rising), Some(true));
    assert_eq!(candles.get(1).map(Candle::is_rising), Some(false));
    assert_eq!(candles.low(), 38.0);
    assert_eq!(candles.high(), 72.0);

    let odd_only = Candles::build(&[odd, candle(0, 40.0, 45.0)], &config()?)?;

    assert_eq!(odd_only.get(1).map(|c| c.high), Some(60.0));

    Ok(())
}

#[test]
fn only_the_most_recent_are_kept() -> Result<(), MarketError> {
    let small = ChartConfig::new(10, 6, NPT)?;
    let candles = Candles::build(&days(30), &small)?;

    assert_eq!(candles.len(), 10);
    assert_eq!(candles.get(0).map(|c| c.time), Some(START + 20 * DAY));

    Ok(())
}

#[test]
fn bars_sit_in_their_slots() -> Result<(), MarketError> {
    let candles = Candles::build(&days(4), &config()?)?;
    let bars: Vec<CandleBar> = candles.bars().collect();

    assert_eq!(candles.slot(), 0.25);
    assert_eq!(bars.len(), 4);
    assert_eq!(bars[0].x, 0.125);
    assert_eq!(bars[3].x, 0.875);
    assert!(
        bars.iter()
            .all(|bar| bar.rising && bar.high <= bar.close && bar.close <= bar.open)
    );
    assert_eq!(bars[3].high, 0.0);
    assert_eq!(bars[0].low, 1.0);

    Ok(())
}

#[test]
fn the_pointer_picks_the_slot_under_it() -> Result<(), MarketError> {
    let candles = Candles::build(&days(4), &config()?)?;

    assert_eq!(candles.nearest(-0.5), Some(0));
    assert_eq!(candles.nearest(0.3), Some(1));
    assert_eq!(candles.nearest(0.99), Some(3));
    assert_eq!(candles.nearest(1.0), Some(3));
    assert_eq!(candles.revealed(0.0), 0);
    assert_eq!(candles.revealed(0.5), 2);
    assert_eq!(candles.revealed(1.0), 4);

    Ok(())
}

#[test]
fn hover_text_has_the_local_date_and_all_four_prices() -> Result<(), MarketError> {
    let candles = Candles::build(&days(3), &config()?)?;

    assert_eq!(
        candles.hover_text(1).as_deref(),
        Some("13 Oct 2026 \u{b7} O 101.00  H 104.00  L 99.00  C 102.00")
    );
    assert_eq!(candles.hover_text(3), None);

    Ok(())
}

#[test]
fn months_are_labelled_where_they_begin() -> Result<(), MarketError> {
    // 2026-10-12 for 100 days: November, December and January 2027 begin inside.
    let candles = Candles::build(&days(100), &config()?)?;
    let texts: Vec<&str> = candles.labels().iter().map(|l| l.text.as_str()).collect();

    assert_eq!(texts, ["Nov", "Dec", "Jan 2027"]);
    // 1 Nov is day 20: the centre of slot 20 of 100.
    assert!((candles.labels()[0].at - 0.205).abs() < 1e-6);

    let few = Candles::build(&days(100), &ChartConfig::new(200, 1, NPT)?)?;

    assert_eq!(few.labels().len(), 1);

    Ok(())
}

#[test]
fn a_window_zooms_in_on_some_candles() -> Result<(), MarketError> {
    let all = Candles::build(&days(120), &config()?)?;
    let last_month = all.window(98..120, 6)?;

    assert_eq!(last_month.len(), 22);
    assert_eq!(last_month.get(0), all.get(98));
    // The scale fits the window only: the earlier, lower candles are gone.
    assert!(last_month.low() > all.low());
    // A few weeks open at most one month: the labels are days.
    assert!(
        last_month
            .labels()
            .iter()
            .all(|label| label.text.contains(' ')),
        "{:?}",
        last_month.labels()
    );
    // Cut to the candles there are; fewer than two cannot be drawn.
    assert_eq!(all.window(110..500, 6)?.len(), 10);
    assert_eq!(all.window(119..120, 6), Err(MarketError::TooFewPoints(1)));

    Ok(())
}

#[test]
fn the_crosshair_reads_a_price_off_the_scale() -> Result<(), MarketError> {
    let candles = Candles::build(&days(10), &config()?)?;

    assert_eq!(candles.price_at(0.0), candles.high());
    assert_eq!(candles.price_at(1.0), candles.low());
    assert_eq!(candles.price_at(2.0), candles.low());
    assert!((candles.y_of(candles.price_at(0.25)) - 0.25).abs() < 1e-4);

    Ok(())
}
