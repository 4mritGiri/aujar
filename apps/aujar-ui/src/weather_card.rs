//! The weather card in the preview pane, Spotlight style:
//!
//! - the place, the condition, the chance of rain and today's high and low beside a large
//!   temperature, with an animated icon (the sun turns, clouds float);
//! - the next hours as a strip of columns (scrolls sideways when the pane is narrow);
//! - the next days with an icon, the chance of rain, the high and the low;
//! - feels like, humidity and wind; then the quick settings (°C / °F).
//!
//! Behind it all, a sky for the current weather and time of day, animated unless animations
//! are off in Appearance (see `weather_scene`).

use crate::LauncherView;
use crate::weather_scene::{self, LOOP_SECS, STILL_T, Shape};
use aujar_weather::{Sky, Units, WeatherCard};
use gpui::{
    Animation, AnimationExt, AnyElement, FontWeight, Transformation, div, linear_color_stop,
    linear_gradient, percentage, prelude::*, px, rgb, rgba, svg,
};
use std::time::Duration;

/// Text on the sky: white, and two dimmer whites (`0xRRGGBBAA`).
const ON_SKY: u32 = 0xffffffff;
const ON_SKY_DIM: u32 = 0xffffffd0;
const ON_SKY_FAINT: u32 = 0xffffff99;
/// Hairlines and chips on the sky.
const SKY_LINE: u32 = 0xffffff2e;
const SKY_CHIP: u32 = 0xffffff1f;
/// The chance-of-rain text.
const RAIN_TEXT: u32 = 0xa9d8ffff;
/// Show the chance of rain from this percent up (below it is noise).
const RAIN_SHOWN_FROM: u8 = 20;
/// Icon sizes: the header, the hourly strip and the daily list.
const HEADER_ICON: f32 = 54.0;
const HOUR_ICON: f32 = 22.0;
const DAY_ICON: f32 = 18.0;
/// Width of one hour column.
const HOUR_W: f32 = 46.0;
/// How long the header icon takes to turn once (sun) or float up and down (others).
const ICON_LOOP: Duration = Duration::from_secs(20);

/// The glyph and its colour for a sky (`0xRRGGBB`).
fn glyph(sky: Sky, is_day: bool) -> (&'static str, u32) {
    match (sky, is_day) {
        (Sky::Clear, true) => ("icons/sun.svg", 0xffd23f),
        (Sky::Clear, false) => ("icons/moon.svg", 0xf3e9b5),
        (Sky::PartlyCloudy | Sky::Cloudy, _) => ("icons/cloud.svg", 0xeef3f8),
        (Sky::Fog, _) => ("icons/fog.svg", 0xe2e7eb),
        (Sky::Drizzle | Sky::Rain, _) => ("icons/rain.svg", 0xd6e8fa),
        (Sky::Snow, _) => ("icons/snow.svg", 0xffffff),
        (Sky::Storm, _) => ("icons/storm.svg", 0xffe27a),
    }
}

/// A static weather icon. Partly cloudy is a small sun (or moon) behind a cloud.
fn sky_icon(sky: Sky, is_day: bool, size: f32) -> AnyElement {
    if sky != Sky::PartlyCloudy {
        let (path, color) = glyph(sky, is_day);

        return svg()
            .path(path)
            .size(px(size))
            .flex_shrink_0()
            .text_color(rgb(color))
            .into_any_element();
    }

    let (body, body_color) = glyph(Sky::Clear, is_day);
    let (cloud, cloud_color) = glyph(Sky::Cloudy, is_day);

    div()
        .relative()
        .size(px(size))
        .flex_shrink_0()
        .child(
            svg()
                .path(body)
                .absolute()
                .top_0()
                .right_0()
                .size(px(size * 0.66))
                .text_color(rgb(body_color)),
        )
        .child(
            svg()
                .path(cloud)
                .absolute()
                .bottom_0()
                .left_0()
                .size(px(size * 0.8))
                .text_color(rgb(cloud_color)),
        )
        .into_any_element()
}

/// The header icon, alive: the sun turns slowly, everything else floats up and down.
fn animated_icon(sky: Sky, is_day: bool, size: f32, animate: bool) -> AnyElement {
    if !animate {
        return sky_icon(sky, is_day, size);
    }

    if sky == Sky::Clear && is_day {
        let (path, color) = glyph(sky, is_day);

        return svg()
            .path(path)
            .size(px(size))
            .flex_shrink_0()
            .text_color(rgb(color))
            .with_animation(
                "weather-sun",
                Animation::new(ICON_LOOP).repeat(),
                |icon, t| icon.with_transformation(Transformation::rotate(percentage(t))),
            )
            .into_any_element();
    }

    div()
        .relative()
        .size(px(size))
        .flex_shrink_0()
        .child(
            div()
                .absolute()
                .left_0()
                .child(sky_icon(sky, is_day, size))
                .with_animation(
                    "weather-float",
                    Animation::new(ICON_LOOP / 4).repeat(),
                    |icon, t| icon.top(px((std::f32::consts::TAU * t).sin() * 2.5)),
                ),
        )
        .into_any_element()
}

/// `20%` when the chance of rain is worth showing.
fn rain_chance(chance: Option<u8>) -> Option<String> {
    chance
        .filter(|chance| *chance >= RAIN_SHOWN_FROM)
        .map(|chance| format!("{chance}%"))
}

fn hairline() -> AnyElement {
    div()
        .h(px(1.))
        .w_full()
        .flex_shrink_0()
        .bg(rgba(SKY_LINE))
        .into_any_element()
}

fn white(alpha: f32) -> u32 {
    0xffffff00 | (alpha.clamp(0.0, 1.0) * 255.0).round() as u32
}

impl LauncherView {
    /// The weather pane: the animated sky with the card on top. `quick` is the quick settings
    /// card, drawn last.
    pub(crate) fn render_weather_pane(
        &self,
        card: &WeatherCard,
        quick: Option<AnyElement>,
    ) -> AnyElement {
        let content = div()
            .id("preview")
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.preview_scroll)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .gap_3()
                    .w_full()
                    .p_4()
                    .text_color(rgba(ON_SKY))
                    .child(self.weather_header(card))
                    .child(hairline())
                    .child(self.weather_hours(card))
                    .child(hairline())
                    .children(card.days.iter().map(|day| self.weather_day(day)))
                    .child(self.weather_facts(card))
                    .children(quick),
            );

        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .child(self.weather_sky(card))
            .child(content)
            .into_any_element()
    }

    /// The gradient and, over it, the particles of the current loop position.
    fn weather_sky(&self, card: &WeatherCard) -> AnyElement {
        let backdrop = weather_scene::backdrop(card.sky, card.is_day);
        let size = (self.preview_width(), self.settings.appearance.height as f32);
        let (sky, is_day) = (card.sky, card.is_day);
        let base = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .bg(linear_gradient(
                180.,
                linear_color_stop(rgb(backdrop.top), 0.),
                linear_color_stop(rgb(backdrop.bottom), 1.),
            ));

        if !self.settings.appearance.animations {
            return base
                .children(scene_layer(sky, is_day, STILL_T, size))
                .into_any_element();
        }

        base.with_animation(
            "weather-sky",
            Animation::new(Duration::from_secs(LOOP_SECS)).repeat(),
            move |sky_layer, t| sky_layer.children(scene_layer(sky, is_day, t, size)),
        )
        .into_any_element()
    }

    /// Place, condition, rain and high/low on the left; the temperature, large, on the right.
    fn weather_header(&self, card: &WeatherCard) -> AnyElement {
        let place = card
            .place
            .split(", ")
            .next()
            .unwrap_or(&card.place)
            .to_owned();
        let mut lines = vec![card.condition.clone()];

        if let Some(chance) = card.precipitation_chance {
            lines.push(format!("Chance of rain: {chance}%"));
        }

        if let (Some(high), Some(low)) = (card.high, card.low) {
            lines.push(format!(
                "High: {}  Low: {}",
                Units::degrees(high),
                Units::degrees(low)
            ));
        }

        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .child(animated_icon(
                card.sky,
                card.is_day,
                HEADER_ICON,
                self.settings.appearance.animations,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .gap(px(2.))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::MEDIUM)
                            .truncate()
                            .child(place),
                    )
                    .children(lines.into_iter().map(|line| {
                        div()
                            .text_xs()
                            .text_color(rgba(ON_SKY_DIM))
                            .truncate()
                            .child(line)
                    })),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(px(46.))
                    .line_height(px(50.))
                    .font_weight(FontWeight::LIGHT)
                    .child(Units::degrees(card.temperature)),
            )
            .into_any_element()
    }

    /// Now and the next hours: label, icon, chance of rain (when likely) and temperature.
    fn weather_hours(&self, card: &WeatherCard) -> AnyElement {
        div()
            .id("weather-hours")
            .flex()
            .flex_row()
            .w_full()
            .overflow_x_scroll()
            .children(card.hours.iter().enumerate().map(|(index, hour)| {
                let now = index == 0;

                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .w(px(HOUR_W))
                    .flex_shrink_0()
                    .child(
                        div()
                            .text_xs()
                            .when(now, |this| this.font_weight(FontWeight::SEMIBOLD))
                            .when(!now, |this| this.text_color(rgba(ON_SKY_DIM)))
                            .child(hour.label.clone()),
                    )
                    .child(sky_icon(hour.sky, hour.is_day, HOUR_ICON))
                    .child(
                        div()
                            .h(px(12.))
                            .text_size(px(10.))
                            .text_color(rgba(RAIN_TEXT))
                            .children(rain_chance(hour.precipitation_chance)),
                    )
                    .child(
                        div()
                            .text_sm()
                            .when(now, |this| this.font_weight(FontWeight::SEMIBOLD))
                            .child(Units::degrees(hour.temperature)),
                    )
            }))
            .into_any_element()
    }

    /// One day: name, icon with its chance of rain, high and low.
    fn weather_day(&self, day: &aujar_weather::Day) -> AnyElement {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .py(px(3.))
            .child(div().w(px(64.)).text_sm().child(day.label.clone()))
            .child(sky_icon(day.sky, true, DAY_ICON))
            .child(
                div()
                    .w(px(36.))
                    .text_xs()
                    .text_color(rgba(RAIN_TEXT))
                    .children(rain_chance(day.precipitation_chance)),
            )
            .child(div().flex_1())
            .child(
                div()
                    .w(px(36.))
                    .flex()
                    .justify_end()
                    .text_sm()
                    .child(Units::degrees(day.high)),
            )
            .child(
                div()
                    .w(px(36.))
                    .flex()
                    .justify_end()
                    .text_sm()
                    .text_color(rgba(ON_SKY_FAINT))
                    .child(Units::degrees(day.low)),
            )
            .into_any_element()
    }

    /// Feels like, humidity and wind as small chips.
    fn weather_facts(&self, card: &WeatherCard) -> AnyElement {
        let mut facts = Vec::new();

        if let Some(feels) = card.feels_like {
            facts.push(format!("Feels {}", Units::degrees(feels)));
        }

        if let Some(humidity) = card.humidity {
            facts.push(format!("Humidity {humidity}%"));
        }

        if let Some(wind) = card.wind {
            facts.push(format!("Wind {}", card.units.wind(wind)));
        }

        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap_2()
            .pt_1()
            .children(facts.into_iter().map(|fact| {
                div()
                    .px_2()
                    .py(px(2.))
                    .rounded_full()
                    .bg(rgba(SKY_CHIP))
                    .text_xs()
                    .text_color(rgba(ON_SKY_DIM))
                    .child(fact)
            }))
            .into_any_element()
    }
}

/// The particles at loop position `t`, as absolutely placed white shapes.
fn scene_layer(sky: Sky, is_day: bool, t: f32, size: (f32, f32)) -> Vec<AnyElement> {
    weather_scene::particles(sky, is_day, t, size)
        .into_iter()
        .map(|particle| {
            let shape = div()
                .absolute()
                .left(px(particle.x))
                .top(px(particle.y))
                .w(px(particle.w))
                .h(px(particle.h))
                .bg(rgba(white(particle.alpha)));

            match particle.shape {
                Shape::Streak | Shape::Dot | Shape::Blob => shape.rounded_full(),
                Shape::Flash => shape,
            }
            .into_any_element()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rain_chance_hides_small_numbers() {
        assert_eq!(rain_chance(Some(5)), None);
        assert_eq!(rain_chance(Some(20)).as_deref(), Some("20%"));
        assert_eq!(rain_chance(None), None);
    }

    #[test]
    fn white_keeps_the_alpha_in_range() {
        assert_eq!(white(0.0), 0xffffff00);
        assert_eq!(white(1.0), 0xffffffff);
        assert_eq!(white(7.0), 0xffffffff);
    }

    #[test]
    fn every_sky_has_a_glyph() {
        for sky in [
            Sky::Clear,
            Sky::PartlyCloudy,
            Sky::Cloudy,
            Sky::Fog,
            Sky::Drizzle,
            Sky::Rain,
            Sky::Snow,
            Sky::Storm,
        ] {
            for is_day in [true, false] {
                assert!(glyph(sky, is_day).0.starts_with("icons/"));
            }
        }
    }
}
