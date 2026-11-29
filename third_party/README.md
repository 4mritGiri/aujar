# Vendored crates

## `gpui-pre-linux` 0.3.3 (Apache-2.0, see its `LICENSE-APACHE`)

GPUI's Linux platform crate, used by `aujar-ui` through `[patch.crates-io]` in the root
`Cargo.toml`. One change, marked `AUJAR PATCH` in `src/linux/wayland/window.rs`: a fullscreen
window opened with `WindowOptions::display_id` goes fullscreen on **that** monitor
(`xdg_toplevel.set_fullscreen(output)`). Upstream always lets the compositor choose, which made
it impossible to dim every monitor at once (Aujar Snip opens one overlay per monitor).

To update: copy the new release from `~/.cargo/registry/src/*/gpui-pre-linux-<version>/`, re-apply
the patch (search for `AUJAR PATCH`), and bump the version in the root `Cargo.toml` pins. Worth
offering upstream.
