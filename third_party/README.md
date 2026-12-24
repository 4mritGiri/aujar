# Vendored crates

## `gpui_platform_linux` 0.3.0 (Apache-2.0, see its `LICENSE-APACHE`)

GPUI's Linux platform crate (Zed's official crates.io release, <https://gpui.rs>), used by
`aujar-ui` through `[patch.crates-io]` in the root `Cargo.toml`. Two changes, marked `AUJAR PATCH`.

In `src/linux/wayland/window.rs`: a fullscreen window opened with `WindowOptions::display_id` goes
fullscreen on **that** monitor (`xdg_toplevel.set_fullscreen(output)`, kept in
`WaylandSurfaceState::fullscreen_output`). Upstream always lets the compositor choose, which made
it impossible to dim every monitor at once (Aujar Snip opens one overlay per monitor).

In `src/linux/x11/{client,clipboard}.rs` and `src/linux/wayland/{client,clipboard}.rs`: a picture
written to the clipboard is offered to other programs as a picture. Upstream only sends the text
of what was copied, so a copied snip, history picture or board came out empty elsewhere.

To update: bump `gpui` and `gpui_platform` together in `apps/aujar-ui/Cargo.toml` (exact pins),
copy the matching release from `~/.cargo/registry/src/*/gpui_platform_linux-<version>/` over this
directory, re-apply the patches (search the old copy for `AUJAR PATCH`), then run `just check-ui`
and check snip on two monitors and pasting a copied snip into another program. `cargo tree -p aujar-ui -i gpui` must show a single `gpui`.
Worth offering upstream.
