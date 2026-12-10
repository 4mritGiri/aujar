# Vendored crates

## `gpui_platform_linux` 0.3.0 (Apache-2.0, see its `LICENSE-APACHE`)

GPUI's Linux platform crate (Zed's official crates.io release, <https://gpui.rs>), used by
`aujar-ui` through `[patch.crates-io]` in the root `Cargo.toml`. One change, marked `AUJAR PATCH`
in `src/linux/wayland/window.rs`: a fullscreen window opened with `WindowOptions::display_id` goes
fullscreen on **that** monitor (`xdg_toplevel.set_fullscreen(output)`, kept in
`WaylandSurfaceState::fullscreen_output`). Upstream always lets the compositor choose, which made
it impossible to dim every monitor at once (Aujar Snip opens one overlay per monitor).

To update: bump `gpui` and `gpui_platform` together in `apps/aujar-ui/Cargo.toml` (exact pins),
copy the matching release from `~/.cargo/registry/src/*/gpui_platform_linux-<version>/` over this
directory, re-apply the patch (search the old copy for `AUJAR PATCH`), then run `just check-ui`
and check snip on two monitors. `cargo tree -p aujar-ui -i gpui` must show a single `gpui`.
Worth offering upstream.
