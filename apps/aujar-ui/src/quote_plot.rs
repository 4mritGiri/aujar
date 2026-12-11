//! The quote card's plot: today's line (stocks, the NEPSE index) or daily candles (a NEPSE
//! company), drawn with paths, and what the pointer is over.
//!
//! Moving the pointer over the plot marks the nearest point (a guide line and a dot) or the
//! candle under it (a faint band); [`Plot::hover_lines`] say what it is. The pointer's place
//! is kept in [`LauncherView::quote_hover`] so it survives the redraws the draw-in animation
//! causes.

use crate::view::LauncherView;
use aujar_market::{AxisLabel, Candles, Chart, QuoteCard};
use gpui::{
    AnyElement, Bounds, DispatchPhase, MouseMoveEvent, PathBuilder, Pixels, WeakEntity, canvas,
    linear_color_stop, linear_gradient, point, prelude::*, px, rgb, rgba,
};

/// Line width and the dash of the previous-close line.
const LINE_W: f32 = 1.6;
const DASH: f32 = 3.0;
/// Share of a candle's slot its body fills.
const BODY: f32 = 0.7;
/// The dot on the hovered point.
const DOT_RADIUS: f32 = 3.5;
const DOT_SIDES: usize = 16;

/// `0xRRGGBB` with an alpha byte.
pub(crate) fn with_alpha(color: u32, alpha: u8) -> u32 {
    (color << 8) | alpha as u32
}

/// What the plot shows.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Plot {
    /// A price line (today, or a longer stretch).
    Line(Chart),
    /// Daily candles.
    Candles(Candles),
}

impl Plot {
    /// The card's candles when it has them (they say more), else its line.
    pub(crate) fn of(card: &QuoteCard) -> Option<Self> {
        card.candles
            .clone()
            .map(Self::Candles)
            .or_else(|| card.chart.clone().map(Self::Line))
    }

    /// `line` or `candles`: part of the draw-in animation's id, so switching redraws.
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::Line(_) => "line",
            Self::Candles(_) => "candles",
        }
    }

    pub(crate) fn high(&self) -> f64 {
        match self {
            Self::Line(chart) => chart.high(),
            Self::Candles(candles) => candles.high(),
        }
    }

    pub(crate) fn low(&self) -> f64 {
        match self {
            Self::Line(chart) => chart.low(),
            Self::Candles(candles) => candles.low(),
        }
    }

    pub(crate) fn labels(&self) -> &[AxisLabel] {
        match self {
            Self::Line(chart) => chart.labels(),
            Self::Candles(candles) => candles.labels(),
        }
    }

    /// The point or candle under `x` (0..1 across the plot).
    pub(crate) fn nearest(&self, x: f32) -> Option<usize> {
        match self {
            Self::Line(chart) => chart.nearest(x),
            Self::Candles(candles) => candles.nearest(x),
        }
    }

    /// Where item `index` sits across the plot, 0..1.
    pub(crate) fn x_of(&self, index: usize) -> Option<f32> {
        match self {
            Self::Line(chart) => chart.point(index).map(|(x, _)| x),
            Self::Candles(candles) => (index < candles.len()).then(|| candles.x_of(index)),
        }
    }

    /// The lines over the plot for item `index`: `13:45 · 2,621.29`, or a candle's date
    /// and then its four prices (one line would not fit a narrow pane).
    pub(crate) fn hover_lines(&self, index: usize) -> Vec<String> {
        match self {
            Self::Line(chart) => chart.hover_text(index).into_iter().collect(),
            Self::Candles(candles) => [candles.date_text(index), candles.prices_text(index)]
                .into_iter()
                .flatten()
                .collect(),
        }
    }
}

/// The colours the plot is drawn in (`0xRRGGBB`, or `0xRRGGBBAA` for the faint ones).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Ink {
    /// The line (green or red by the day's change).
    pub line: u32,
    pub rising: u32,
    pub falling: u32,
    /// The previous-close line, `0xRRGGBBAA`.
    pub guide: u32,
    /// The hover guide and band, `0xRRGGBBAA`.
    pub cross: u32,
}

/// Maps 0..1 plot fractions to window pixels.
#[derive(Clone, Copy)]
struct Frame {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
}

impl Frame {
    fn of(bounds: Bounds<Pixels>) -> Self {
        Self {
            left: f32::from(bounds.origin.x),
            top: f32::from(bounds.origin.y),
            width: f32::from(bounds.size.width),
            height: f32::from(bounds.size.height),
        }
    }

    fn x(&self, x: f32) -> f32 {
        self.left + x * self.width
    }

    fn y(&self, y: f32) -> f32 {
        self.top + y * self.height
    }

    fn at(&self, (x, y): (f32, f32)) -> gpui::Point<Pixels> {
        point(px(self.x(x)), px(self.y(y)))
    }
}

/// Add an axis-aligned rectangle (pixels) to a fill path.
fn rect(path: &mut PathBuilder, left: f32, top: f32, right: f32, bottom: f32) {
    path.move_to(point(px(left), px(top)));
    path.line_to(point(px(right), px(top)));
    path.line_to(point(px(right), px(bottom)));
    path.line_to(point(px(left), px(bottom)));
    path.close();
}

/// A vertical guide through the whole plot at `x` (0..1).
fn paint_guide(frame: Frame, x: f32, color: u32, window: &mut gpui::Window) {
    let mut guide = PathBuilder::stroke(px(1.));

    guide.move_to(frame.at((x, 0.0)));
    guide.line_to(frame.at((x, 1.0)));

    if let Ok(path) = guide.build() {
        window.paint_path(path, rgba(color));
    }
}

/// A filled dot at `(x, y)` (0..1), as a many-sided polygon.
fn paint_dot(frame: Frame, at: (f32, f32), color: u32, window: &mut gpui::Window) {
    let (cx, cy) = (frame.x(at.0), frame.y(at.1));
    let mut dot = PathBuilder::fill();

    for side in 0..=DOT_SIDES {
        let angle = side as f32 / DOT_SIDES as f32 * std::f32::consts::TAU;
        let corner = point(
            px(cx + DOT_RADIUS * angle.cos()),
            px(cy + DOT_RADIUS * angle.sin()),
        );

        if side == 0 {
            dot.move_to(corner);
        } else {
            dot.line_to(corner);
        }
    }

    dot.close();

    if let Ok(path) = dot.build() {
        window.paint_path(path, rgb(color));
    }
}

/// The line revealed up to `progress` (0..1): the area under it, the previous close, and the
/// hovered point.
fn paint_line(
    chart: &Chart,
    frame: Frame,
    progress: f32,
    hovered: Option<usize>,
    ink: Ink,
    window: &mut gpui::Window,
) {
    let shown = chart.revealed(progress);

    if let Some(baseline) = chart.baseline() {
        let y = chart.y_of(baseline);
        let mut dashed = PathBuilder::stroke(px(1.)).dash_array(&[px(DASH), px(DASH)]);

        dashed.move_to(frame.at((0.0, y)));
        dashed.line_to(frame.at((1.0, y)));

        if let Ok(path) = dashed.build() {
            window.paint_path(path, rgba(ink.guide));
        }
    }

    let (Some(first), Some(last)) = (shown.first().copied(), shown.last().copied()) else {
        return;
    };

    if shown.len() < 2 {
        return;
    }

    // The area under the line, fading downwards.
    let mut area = PathBuilder::fill();

    area.move_to(frame.at((first.0, 1.0)));

    for point in &shown {
        area.line_to(frame.at(*point));
    }

    area.line_to(frame.at((last.0, 1.0)));
    area.close();

    if let Ok(path) = area.build() {
        window.paint_path(
            path,
            linear_gradient(
                180.,
                linear_color_stop(rgba(with_alpha(ink.line, 0x48)), 0.),
                linear_color_stop(rgba(with_alpha(ink.line, 0x00)), 1.),
            ),
        );
    }

    let mut stroke = PathBuilder::stroke(px(LINE_W));

    stroke.move_to(frame.at(first));

    for point in shown.iter().skip(1) {
        stroke.line_to(frame.at(*point));
    }

    if let Ok(path) = stroke.build() {
        window.paint_path(path, rgb(ink.line));
    }

    // Only a point that has been drawn in.
    if let Some(at) = hovered
        .and_then(|index| chart.point(index))
        .filter(|(x, _)| *x <= last.0)
    {
        paint_guide(frame, at.0, ink.cross, window);
        paint_dot(frame, at, ink.line, window);
    }
}

/// The first `progress` (0..1) of the candles, rising and falling in their colours, with a
/// band behind the hovered one.
fn paint_candles(
    candles: &Candles,
    frame: Frame,
    progress: f32,
    hovered: Option<usize>,
    ink: Ink,
    window: &mut gpui::Window,
) {
    let shown = candles.revealed(progress);
    let slot = candles.slot() * frame.width;
    let body = (slot * BODY).max(1.0);

    if let Some(index) = hovered.filter(|index| *index < shown) {
        let centre = frame.x(candles.x_of(index));
        let mut band = PathBuilder::fill();

        rect(
            &mut band,
            centre - slot / 2.0,
            frame.top,
            centre + slot / 2.0,
            frame.y(1.0),
        );

        if let Ok(path) = band.build() {
            window.paint_path(path, rgba(ink.cross));
        }
    }

    for (rising, color) in [(true, ink.rising), (false, ink.falling)] {
        let mut wicks = PathBuilder::stroke(px(1.));
        let mut bodies = PathBuilder::fill();
        let mut any = false;

        for bar in candles
            .bars()
            .take(shown)
            .filter(|bar| bar.rising == rising)
        {
            let centre = frame.x(bar.x);
            let top = frame.y(bar.open.min(bar.close));
            // A day that closed where it opened still gets a visible body.
            let bottom = frame.y(bar.open.max(bar.close)).max(top + 1.0);

            wicks.move_to(point(px(centre), px(frame.y(bar.high))));
            wicks.line_to(point(px(centre), px(frame.y(bar.low))));
            rect(
                &mut bodies,
                centre - body / 2.0,
                top,
                centre + body / 2.0,
                bottom,
            );
            any = true;
        }

        if !any {
            continue;
        }

        if let Ok(path) = wicks.build() {
            window.paint_path(path, rgb(color));
        }

        if let Ok(path) = bodies.build() {
            window.paint_path(path, rgb(color));
        }
    }
}

/// The plot as an element, revealed up to `progress`. `hover` is the pointer's place across
/// it (0..1) when over it; moving over or off the plot updates the view's
/// [`LauncherView::quote_hover`].
pub(crate) fn plot_canvas(
    plot: Plot,
    progress: f32,
    hover: Option<f32>,
    ink: Ink,
    view: WeakEntity<LauncherView>,
) -> AnyElement {
    let hovered = hover.and_then(|x| plot.nearest(x));

    canvas(
        |_bounds, _window, _cx| {},
        move |bounds, (), window, _cx| {
            let frame = Frame::of(bounds);

            match &plot {
                Plot::Line(chart) => paint_line(chart, frame, progress, hovered, ink, window),
                Plot::Candles(candles) => {
                    paint_candles(candles, frame, progress, hovered, ink, window)
                }
            }

            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _window, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }

                let next = bounds.contains(&event.position).then(|| {
                    ((f32::from(event.position.x) - frame.left) / frame.width.max(1.0))
                        .clamp(0.0, 1.0)
                });

                // Redraw only when the marked point changes (or the pointer leaves).
                if next.and_then(|x| plot.nearest(x)) != hovered {
                    let _ = view.update(cx, |this, cx| {
                        this.quote_hover = next;
                        cx.notify();
                    });
                }
            });
        },
    )
    .size_full()
    .into_any_element()
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;
    use aujar_market::{Candle, ChartConfig, MarketError};

    #[test]
    fn alpha_is_appended() {
        assert_eq!(with_alpha(0x1f9d63, 0x48), 0x1f9d6348);
    }

    #[test]
    fn plots_answer_the_pointer() -> Result<(), MarketError> {
        let config = ChartConfig::new(100, 4, 0)?;
        let chart = Chart::build(&[(0, 1.0), (60, 2.0)], None, None, &config)?;
        let day = |n: i64| Candle {
            time: n * 86_400,
            open: 10.0,
            high: 12.0,
            low: 9.0,
            close: 11.0,
        };
        let candles = Candles::build(&[day(0), day(1)], &config)?;

        assert_eq!(
            Plot::Line(chart.clone()).hover_lines(1),
            ["00:01 \u{b7} 2.00"]
        );

        let plot = Plot::Candles(candles);

        assert_eq!(plot.kind(), "candles");
        assert_eq!(plot.nearest(0.9), Some(1));
        assert_eq!(plot.x_of(1), Some(0.75));
        assert_eq!(plot.x_of(2), None);
        assert_eq!((plot.low(), plot.high()), (9.0, 12.0));
        assert_eq!(
            plot.hover_lines(0),
            ["1 Jan 1970", "O 10.00  H 12.00  L 9.00  C 11.00"]
        );
        assert!(plot.hover_lines(2).is_empty());
        assert_eq!(Plot::Line(chart).hover_lines(0), ["00:00 \u{b7} 1.00"]);

        Ok(())
    }
}

// endregion: --- Tests
