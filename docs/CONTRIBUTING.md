# Contributing

Keep domain logic in modules/crates and keep UI/platform-specific code at the boundary. Prefer small public APIs, typed errors, deterministic tests, and reusable services over copy-pasted utility implementations.

Before submitting a change:

```bash
just check      # fmt, clippy -D warnings and tests for the workspace (without the UI)
just check-ui   # clippy -D warnings for aujar-ui
cargo test -p aujar-ui
```

`just ci` runs everything CI runs (MSRV, Mouse Borders, cargo-deny when installed); run it before a PR.

## Code conventions

These follow the rust10x conventions, adapted where noted.

### Layout

- `lib.rs`, `main.rs` and `mod.rs` only wire modules: module docs, `mod` lines and `pub use`
  re-exports, inside a `// region:    --- Modules` / `// endregion: --- Modules` pair. Code lives
  in named files (`physics/world.rs`, not `physics/mod.rs`). `main.rs` calls one function
  (`app::run()`).
- One concern per file. A large type is split into files that each add one `impl` block for one
  concern (see `apps/aujar-ui/src/view/launcher/`), and the parent `mod.rs` says which file
  holds what.
- Helpers shared across a crate go in `support/` (`support::files`, `support::time`, ...).
- A library keeps its public paths flat: modules stay private and the crate root re-exports
  them (`aujar_ipc::Request`, not `aujar_ipc::contract::Request`). Moving code between modules
  must not change a public path.

### Visibility

- In a binary, items in private modules are plain `pub`; the private module is what limits
  them.
- In a library, use `pub(crate)` for helpers other modules share (`version_mismatch`), and
  `pub` only for the public API.

### Errors

- Libraries return typed errors (`thiserror`); binaries and boundaries may use `anyhow`.
- `unwrap()` and `expect()` are denied outside tests (workspace lints). Handle the case, or
  return an error. Do not swap `unwrap()` for `expect()`.
- A poisoned lock is recovered (`unwrap_or_else(|poisoned| poisoned.into_inner())`), not
  propagated as a panic, when the guarded data stays valid.

### Tests

- Tests go at the end of the file, in a `// region:    --- Tests` region. With six or more
  tests, they move to a sibling `<file>_tests.rs`:

  ```rust
  // region:    --- Tests

  #[cfg(test)]
  #[path = "world_tests.rs"]
  mod tests;

  // endregion: --- Tests
  ```

- **Names describe the behaviour as a sentence**: `daemon_refuses_garbage_and_unknown_requests`,
  not `test_incoming_parse_err`. The module path already names the subject (`wire::tests::`),
  so `cargo test wire::` selects a module's tests. (This differs from rust10x's
  `test_<module>_<fn>_<variant>`; the codebase's ~1,000 tests use sentences.)
- A test with more than a few lines of setup uses `// -- Setup & Fixtures`, `// -- Exec` and
  `// -- Check` markers. A test whose setup can fail may return `Result<()>` and use `?`.
- Put decisions in pure functions so they can be tested without a window, a socket or a
  clock (for example `has_more_below` for the launcher's scroll hint, or
  `aujar_settings_model` for the settings panel).

### UI

- Nothing drawn should change the measurement that decides whether it is drawn. A hint that
  appears when a pane overflows must not take height from that pane, or both layouts become
  stable and timing picks one. Draw such things over the content (`absolute()`).
- A view that needs a re-render after layout asks for the next frame
  (`window.on_next_frame(...)`); a notify while drawing does not schedule one.

### Not yet following the layout

The rules above apply to new code and to files being reworked. A small crate whose `lib.rs` is
a few dozen lines can stay as it is. These larger files still hold code in `lib.rs`, `main.rs`
or `mod.rs`:

- `apps/aujar-launcher/src/main.rs` (the `aujar` CLI), `apps/aujar-mwb/src/main.rs`;
- `crates/aujar-mwb-cli`, `aujar-core`, `aujar-log` and `aujar-hotkeys` (`lib.rs`);
- `modules/text-extractor`, `awake`, `launcher` and `image-resizer` (`lib.rs`);
- `crates/aujar-daemon/src/unix/mod.rs` and
  `modules/mouse-borders/src/backend/{mod.rs, linux/mod.rs, macos/mod.rs, windows/mod.rs}`,
  to be moved once macOS and Windows CI can build and test them.

`unsafe_code` is not denied workspace-wide until macOS and Windows CI can check the FFI code.
