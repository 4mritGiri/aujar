//! The parts of a password entry that the Notes & Vault window and the launcher both draw: its
//! tile, the strength meter, a password in colors and the ring of a one-time code.

use crate::theme::{MONO, rounded_px};
use aujar_vault::{Kind, generate::Strength};
use gpui::{
    AnyElement, Div, FontWeight, PathBuilder, Rgba, canvas, div, point, prelude::*, px, rgb,
};

/// The colors they are drawn in (`track` is what a meter or ring runs over).
#[derive(Clone, Copy)]
pub struct Ink {
    pub text: u32,
    pub dim: u32,
    pub accent: u32,
    pub digit: u32,
    pub good: u32,
    pub warn: u32,
    pub bad: u32,
    pub track: Rgba,
}

/// Backgrounds of the letter tiles, picked by the title.
const TILES: [u32; 8] = [
    0x2f6f9f, 0x7a3b46, 0x3f7355, 0x6a4c93, 0x8a5a2b, 0x2b7a78, 0x4a5568, 0x9c4a36,
];

fn tile_color(title: &str) -> u32 {
    let sum = title.bytes().fold(0_usize, |sum, byte| {
        sum.wrapping_mul(31).wrapping_add(byte.into())
    });

    TILES[sum % TILES.len()]
}

/// The icon and the name of each kind of entry.
pub fn kind_look(kind: Kind) -> (&'static str, &'static str) {
    match kind {
        Kind::Login => ("icons/key.svg", "Login"),
        Kind::Note => ("icons/shield.svg", "Secure Note"),
        Kind::Card => ("icons/card.svg", "Card"),
        Kind::Address => ("icons/map-pin.svg", "Address"),
    }
}

/// The first letter of `title` on a color of its own.
pub fn letter_tile(title: &str, side: f32) -> Div {
    let letter = title.trim().chars().next().map_or_else(
        || "?".to_owned(),
        |letter| letter.to_uppercase().collect::<String>(),
    );

    rounded_px(div(), side * 0.27)
        .size(px(side))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(tile_color(title)))
        .text_color(rgb(0xffffff))
        .text_size(px(side * 0.42))
        .font_weight(FontWeight::SEMIBOLD)
        .child(letter)
}

/// Four segments and a word.
pub fn strength_meter(strength: Strength, ink: Ink) -> AnyElement {
    let (filled, color) = match strength {
        Strength::Weak => (1, ink.bad),
        Strength::Fair => (2, ink.warn),
        Strength::Strong => (4, ink.good),
    };

    div()
        .flex()
        .items_center()
        .gap(px(7.))
        .text_size(px(11.))
        .text_color(rgb(color))
        .child(div().flex().gap(px(3.)).children((0..4).map(|index| {
            div()
                .w(px(20.))
                .h(px(3.))
                .rounded_full()
                .bg(if index < filled {
                    rgb(color)
                } else {
                    ink.track
                })
        })))
        .child(strength.label())
        .into_any_element()
}

/// `text` with its digits and symbols in colors of their own.
pub fn colored(text: &str, ink: Ink) -> Div {
    div()
        .flex()
        .flex_wrap()
        .font_family(MONO)
        .children(text.chars().map(move |letter| {
            let color = if letter.is_numeric() {
                ink.digit
            } else if letter.is_alphabetic() || letter == ' ' {
                ink.text
            } else {
                ink.warn
            };

            div()
                .text_color(rgb(color))
                .when(letter == ' ', |this| this.w(px(8.)))
                .child(letter.to_string())
        }))
}

/// The seconds a one-time code has left, in a ring that runs out.
pub fn ring(left: u64, ink: Ink) -> AnyElement {
    const STEPS: usize = 48;

    let part = (left as f32 / 30.).min(1.);
    let color = if left <= 5 { ink.bad } else { ink.accent };

    div()
        .relative()
        .size(px(32.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(10.5))
        .text_color(rgb(ink.dim))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    let mut arc = |part: f32, color: Rgba| {
                        let mut line = PathBuilder::stroke(px(2.5));
                        let steps = ((STEPS as f32 * part).round() as usize).max(1);

                        for step in 0..=steps {
                            let turn = part * step as f32 / steps as f32;
                            let angle = std::f32::consts::TAU * (turn - 0.25);
                            let at = bounds.center()
                                + point(px(angle.cos() * 13.5), px(angle.sin() * 13.5));

                            if step == 0 {
                                line.move_to(at);
                            } else {
                                line.line_to(at);
                            }
                        }

                        if let Ok(path) = line.build() {
                            window.paint_path(path, color);
                        }
                    };

                    arc(1., ink.track);
                    arc(part, rgb(color));
                },
            )
            .absolute()
            .inset_0(),
        )
        .child(left.to_string())
        .into_any_element()
}
