//! A QR code, drawn so that a phone can read it.

use aujar_adb::QrMatrix;
use gpui::{Div, div, prelude::*, px, rgb};

/// The empty border the standard asks for, in modules.
const QUIET: usize = 4;

/// Runs of dark and light modules on white, whatever the theme; each `module` pixels large.
pub fn qr_view(matrix: &QrMatrix, module: f32) -> Div {
    let side = matrix.width() + 2 * QUIET;
    let dark =
        |x: usize, y: usize| x >= QUIET && y >= QUIET && matrix.is_dark(x - QUIET, y - QUIET);

    let rows = (0..side).map(|y| {
        let mut row = div().flex().flex_row().h(px(module));
        let mut x = 0;

        while x < side {
            let color = dark(x, y);
            let start = x;

            while x < side && dark(x, y) == color {
                x += 1;
            }

            row = row.child(
                div()
                    .h_full()
                    .w(px(module * (x - start) as f32))
                    .bg(rgb(if color { 0x000000 } else { 0xffffff })),
            );
        }

        row
    });

    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .bg(rgb(0xffffff))
        .children(rows)
}
