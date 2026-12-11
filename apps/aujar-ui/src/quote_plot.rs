//! The quote card's plot: today's line (stocks, the NEPSE index) or daily candles (a NEPSE
//! company), drawn with paths, and what the pointer is over.
//!
//! Moving the pointer over the plot draws a crosshair: the nearest point (a guide line and a
//! dot) or the candle under it (a faint band), and a level line at the pointer's height;
//! [`Plot::hover_lines`] say what it is. The pointer's place is kept in
//! [`LauncherView::quote_hover`] so it survives the redraws the draw-in animation causes.
//!
//! The wheel zooms around the pointer, dragging or scrolling sideways pans, and a double-click
//! goes back to the opening view ([`crate::quote_zoom`]); the view is kept in
//! [`LauncherView::quote_view`].

use crate::quote_zoom::{Drag, View};
use crate::view::LauncherView;
use aujar_market::{AxisLabel, Candles, Chart, QuoteCard};
use gpui::{
    AnyElement, Bounds, DispatchPhase, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PathBuilder, Pixels, ScrollEvent, WeakEntity, canvas, linear_color_stop, linear_gradient,
    point, prelude::*, px, rgb, rgba,
};
use std::ops::Range;

/// Line width and the dash of the previous-close line.
const LINE_W: f32 = 1.6;
const DASH: f32 = 3.0;
/// Share of a candle's slot its body fills.
const BODY: f32 = 0.7;
/// The dot on the hovered point.
const DOT_RADIUS: f32 = 3.5;
const DOT_SIDES: usize = 16;
/// Labels under a zoomed-in plot.
const AXIS_LABELS: usize = 6;
/// A mouse wheel's line, in pixels.
const WHEEL_LINE: f32 = 20.0;
/// How far (pixels) the pointer moves up or down before the level line is redrawn.
const LEVEL_STEP: f32 = 1.5;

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

    /// Points or candles in the plot.
    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Line(chart) => chart.len(),
            Self::Candles(candles) => candles.len(),
        }
    }

    pub(crate) fn is_candles(&self) -> bool {
        matches!(self, Self::Candles(_))
    }

    /// Items `range` as a plot of their own, for a zoomed-in view. The whole range is the plot
    /// itself; `None` when it cannot be cut (a line from an older daemon has no times).
    pub(crate) fn window(&self, range: Range<usize>) -> Option<Self> {
        if range == (0..self.len()) {
            return Some(self.clone());
        }

        match self {
            Self::Line(chart) => chart.window(range, AXIS_LABELS).ok().map(Self::Line),
            Self::Candles(candles) => candles.window(range, AXIS_LABELS).ok().map(Self::Candles),
        }
    }

    /// The price at height `y` (0 at the top, 1 at the bottom).
    pub(crate) fn value_at(&self, y: f32) -> f64 {
        match self {
            Self::Line(chart) => chart.value_at(y),
            Self::Candles(candles) => candles.price_at(y),
        }
    }

    /// When item `index` was, for the time axis: `13:45`, or a candle's `12 Oct 2026`.
    pub(crate) fn axis_text(&self, index: usize) -> Option<String> {
        match self {
            Self::Line(chart) => chart.time_text(index),
            Self::Candles(candles) => candles.date_text(index),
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

    /// A window position as 0..1 fractions across and down the plot.
    fn fraction(&self, at: gpui::Point<Pixels>) -> (f32, f32) {
        (
            ((f32::from(at.x) - self.left) / self.width.max(1.0)).clamp(0.0, 1.0),
            ((f32::from(at.y) - self.top) / self.height.max(1.0)).clamp(0.0, 1.0),
        )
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

/// The crosshair's level: a dashed line across the plot at height `y` (0..1).
fn paint_level(frame: Frame, y: f32, color: u32, window: &mut gpui::Window) {
    let mut level = PathBuilder::stroke(px(1.)).dash_array(&[px(DASH), px(DASH)]);

    level.move_to(frame.at((0.0, y)));
    level.line_to(frame.at((1.0, y)));

    if let Ok(path) = level.build() {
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

/// Which view of which card the plot shows, so its handlers can change it.
#[derive(Debug, Clone)]
pub(crate) struct Nav {
    /// The card and plot kind the view belongs to.
    pub key: String,
    /// Items in the whole series.
    pub total: usize,
    /// The view drawn.
    pub view: View,
}

impl LauncherView {
    /// The view of the plot under `key`, or `fallback` when it has not been zoomed or panned.
    pub(crate) fn plot_view(&self, key: &str, fallback: View) -> View {
        self.quote_view
            .as_ref()
            .filter(|(owner, _)| owner == key)
            .map_or(fallback, |(_, view)| *view)
    }
}

/// The plot as an element, revealed up to `progress`. `hover` is the pointer's place over it
/// (0..1 across and down) when over it. Moving over or off the plot updates the view's
/// [`LauncherView::quote_hover`]; the wheel, a drag and a double-click change its
/// [`LauncherView::quote_view`].
pub(crate) fn plot_canvas(
    plot: Plot,
    progress: f32,
    hover: Option<(f32, f32)>,
    ink: Ink,
    nav: Nav,
    view: WeakEntity<LauncherView>,
) -> AnyElement {
    let hovered = hover.and_then(|(x, _)| plot.nearest(x));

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

            if let Some((_, y)) = hover {
                paint_level(frame, y, ink.cross, window);
            }

            listen(
                plot.clone(),
                bounds,
                frame,
                hover,
                nav.clone(),
                view.clone(),
                window,
            );
        },
    )
    .size_full()
    .into_any_element()
}

/// The plot's pointer, wheel and button handlers for this frame.
fn listen(
    plot: Plot,
    bounds: Bounds<Pixels>,
    frame: Frame,
    hover: Option<(f32, f32)>,
    nav: Nav,
    view: WeakEntity<LauncherView>,
    window: &mut gpui::Window,
) {
    let hovered = hover.and_then(|(x, _)| plot.nearest(x));

    {
        let (nav, view) = (nav.clone(), view.clone());

        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _window, cx| {
            if phase != DispatchPhase::Bubble {
                return;
            }

            let next = bounds
                .contains(&event.position)
                .then(|| frame.fraction(event.position));
            let dragging = event.pressed_button == Some(MouseButton::Left);

            let _ = view.update(cx, |this, cx| {
                // A drag pans: right shows earlier items, as if pulling the plot.
                if let Some(drag) = this.quote_drag.as_ref().filter(|drag| drag.key == nav.key) {
                    if !dragging {
                        this.quote_drag = None;
                    } else {
                        let moved = f32::from(event.position.x) - drag.x;
                        let items = -moved / frame.width.max(1.0) * drag.from.len;
                        let panned = drag.from.pan(items, nav.total);

                        if panned.range(nav.total) != nav.view.range(nav.total) {
                            this.quote_view = Some((nav.key.clone(), panned));
                            cx.notify();
                        }
                    }
                }

                // Redraw only when the marked item changes, the pointer moves up or down a
                // little, or it leaves.
                let level_moved = match (next, hover) {
                    (Some((_, y)), Some((_, before))) => {
                        (y - before).abs() * frame.height >= LEVEL_STEP
                    }
                    (None, None) => false,
                    _ => true,
                };

                if level_moved || next.and_then(|(x, _)| plot.nearest(x)) != hovered {
                    this.quote_hover = next;
                    cx.notify();
                }
            });
        });
    }

    {
        let (nav, view) = (nav.clone(), view.clone());

        window.on_mouse_event(move |event: &MouseDownEvent, phase, _window, cx| {
            if phase != DispatchPhase::Bubble
                || event.button != MouseButton::Left
                || !bounds.contains(&event.position)
            {
                return;
            }

            cx.stop_propagation();

            let _ = view.update(cx, |this, cx| {
                if event.click_count >= 2 {
                    // Back to the opening view.
                    this.quote_view = None;
                    this.quote_drag = None;
                } else {
                    this.quote_drag = Some(Drag {
                        key: nav.key.clone(),
                        x: f32::from(event.position.x),
                        from: this.plot_view(&nav.key, nav.view),
                    });
                }

                cx.notify();
            });
        });
    }

    {
        let view = view.clone();

        window.on_mouse_event(move |event: &MouseUpEvent, phase, _window, cx| {
            if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
                return;
            }

            let _ = view.update(cx, |this, _cx| this.quote_drag = None);
        });
    }

    window.on_mouse_event(move |event: &ScrollEvent, phase, _window, cx| {
        if phase != DispatchPhase::Bubble || !bounds.contains(&event.position) {
            return;
        }

        // The wheel belongs to the plot here, not to the pane around it.
        cx.stop_propagation();

        let delta = event.delta.pixel_delta(px(WHEEL_LINE));
        let (dx, dy) = (f32::from(delta.x), f32::from(delta.y));
        let (anchor, _) = frame.fraction(event.position);

        let _ = view.update(cx, |this, cx| {
            // Several wheel events can arrive before the next frame: build on the latest.
            let current = this.plot_view(&nav.key, nav.view);
            let next = if dx.abs() > dy.abs() {
                current.pan(-dx / frame.width.max(1.0) * current.len, nav.total)
            } else {
                current.zoom(dy, anchor, nav.total)
            };

            if next != current {
                this.quote_view = Some((nav.key.clone(), next));
                cx.notify();
            }
        });
    });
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
