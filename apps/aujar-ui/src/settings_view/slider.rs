//! Slider controls: a labelled track bound to a numeric setting.
//!
//! Dragging previews the value live (the launcher restyles itself as you drag); releasing the
//! button saves it once. The track's bounds are recorded while painting so a pointer position
//! can be turned into a value by the [`SliderScale`] from the settings model.

use super::SettingsView;
use aujar_config::{Appearance, Settings};
use aujar_settings_model::SliderScale;
use gpui::{
    AnyElement, Bounds, Context, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point,
    SharedString, canvas, div, prelude::*, px, rgb, rgba,
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

/// Every numeric setting drawn as a slider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum SliderId {
    Opacity,
    CornerRadius,
    Width,
    Height,
    PreviewWidth,
}

impl SliderId {
    fn label(self) -> &'static str {
        match self {
            Self::Opacity => "Surface Opacity",
            Self::CornerRadius => "Corner Radius",
            Self::Width => "Launcher Width",
            Self::Height => "Results Height",
            Self::PreviewWidth => "Preview Width",
        }
    }

    fn unit(self) -> &'static str {
        match self {
            Self::Opacity => "%",
            Self::CornerRadius | Self::Width | Self::Height | Self::PreviewWidth => " px",
        }
    }

    fn range_and_step(self) -> (std::ops::RangeInclusive<u32>, u32) {
        match self {
            Self::Opacity => (Appearance::OPACITY_RANGE, 1),
            Self::CornerRadius => (Appearance::CORNER_RADIUS_RANGE, 1),
            Self::Width => (Appearance::WIDTH_RANGE, 10),
            Self::Height => (Appearance::HEIGHT_RANGE, 10),
            Self::PreviewWidth => (Appearance::PREVIEW_WIDTH_RANGE, 4),
        }
    }

    /// The scale, or `None` if a range in `aujar-config` were ever made empty.
    fn scale(self) -> Option<SliderScale> {
        let (range, step) = self.range_and_step();

        match SliderScale::new(range, step) {
            Ok(scale) => Some(scale),
            Err(error) => {
                tracing::warn!(slider = ?self, %error, "slider has no usable range");
                None
            }
        }
    }

    fn get(self, settings: &Settings) -> u32 {
        match self {
            Self::Opacity => settings.appearance.opacity,
            Self::CornerRadius => settings.appearance.corner_radius,
            Self::Width => settings.appearance.width,
            Self::Height => settings.appearance.height,
            Self::PreviewWidth => settings.appearance.preview_width,
        }
    }

    fn set(self, settings: &mut Settings, value: u32) {
        match self {
            Self::Opacity => settings.appearance.opacity = value,
            Self::CornerRadius => settings.appearance.corner_radius = value,
            Self::Width => settings.appearance.width = value,
            Self::Height => settings.appearance.height = value,
            Self::PreviewWidth => settings.appearance.preview_width = value,
        }
    }
}

/// Track bounds per slider, written while painting and read on pointer events.
pub(super) type TrackBounds = Rc<RefCell<HashMap<SliderId, Bounds<Pixels>>>>;

const TRACK_H: f32 = 6.0;
const KNOB: f32 = 16.0;

impl SettingsView {
    /// A slider row: label and value above, the track below.
    pub(super) fn slider(&self, id: SliderId, cx: &mut Context<Self>) -> AnyElement {
        let pal = self.palette;
        let value = id.get(&self.settings);
        let fraction = id.scale().map_or(0.0, |scale| scale.fraction_of(value));
        let tracks = self.sliders.clone();

        let track = div()
            .id(SharedString::from(format!("slider-{id:?}")))
            .relative()
            .flex()
            .items_center()
            .w_full()
            .h(px(KNOB + 4.0))
            .cursor_pointer()
            .child(
                canvas(
                    move |bounds, _, _| {
                        tracks.borrow_mut().insert(id, bounds);
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(TRACK_H))
                    .rounded_full()
                    .bg(rgb(pal.switch_off))
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .h_full()
                            .w(gpui::relative(fraction))
                            .rounded_full()
                            .bg(rgb(pal.accent)),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .top(px(2.0))
                    .left(gpui::relative(fraction))
                    .ml(px(-KNOB / 2.0))
                    .size(px(KNOB))
                    .rounded_full()
                    .bg(rgb(pal.accent))
                    .border_2()
                    .border_color(rgb(0xffffff)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.dragging = Some(id);
                    this.drag_to(id, event.position, cx);
                }),
            );

        div()
            .flex()
            .flex_col()
            .gap_2()
            .px_4()
            .py_3()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .text_sm()
                    .child(div().text_color(rgb(pal.text)).child(id.label()))
                    .child(
                        div()
                            .text_color(rgb(pal.text_dim))
                            .child(format!("{value}{}", id.unit())),
                    ),
            )
            .child(track)
            .into_any_element()
    }

    /// A card holding several sliders, like the "surface" card of the Appearance page.
    pub(super) fn slider_card(&self, ids: &[SliderId], cx: &mut Context<Self>) -> AnyElement {
        let pal = self.palette;

        crate::theme::rounded_px(div(), 12.)
            .flex()
            .flex_col()
            .flex_shrink_0()
            .py_1()
            .border_1()
            .border_color(rgba(pal.border))
            .bg(rgba(pal.subtle))
            .children(ids.iter().map(|id| self.slider(*id, cx)))
            .into_any_element()
    }

    /// Pointer moved anywhere over the panel: follow it while a slider is held, and save when
    /// the button turns out to be released (the up event may have gone elsewhere).
    pub(super) fn slider_mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(id) = self.dragging else {
            return;
        };

        if event.pressed_button == Some(MouseButton::Left) {
            self.drag_to(id, event.position, cx);
        } else {
            self.end_drag(cx);
        }
    }

    /// Release: save the value the drag ended on.
    pub(super) fn end_drag(&mut self, cx: &mut Context<Self>) {
        if self.dragging.take().is_some() {
            self.mutate(cx, |_| {});
        }
    }

    fn drag_to(&mut self, id: SliderId, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(bounds) = self.sliders.borrow().get(&id).copied() else {
            return;
        };
        let Some(scale) = id.scale() else {
            return;
        };

        let width = f32::from(bounds.size.width);

        if width <= 0.0 {
            return;
        }

        let fraction = (f32::from(position.x) - f32::from(bounds.origin.x)) / width;
        let value = scale.value_at(fraction);

        if value != id.get(&self.settings) {
            self.preview(cx, |settings| id.set(settings, value));
        }
    }
}
