# MessAuto

macOS menu-bar (background, no Dock icon) app written in Rust that extracts SMS and email verification codes from the built-in Messages and Mail apps, then pastes/types them via simulated keyboard input. Rust edition 2024; `publish = false`.

## Commands

```bash
cargo run                 # dev run (add --test to spawn demo floating windows)
cargo test                # tests currently live only in src/parser.rs
cargo build --release     # release build
cargo packager --release  # bundle MessAuto.app (needs `cargo install cargo-packager --locked`)
```

CI (`.github/workflows/main.yml`) runs only on `v*` tags: builds both aarch64 and x86_64-apple-darwin, packages DMGs, signs `.app.tar.gz` updater archives, and uploads per-arch `update-aarch64.json` / `update-x64.json` manifests. Changing release/packaging behavior means touching this file too.

## Architecture

- `src/main.rs` — startup order matters: i18n locale detection → logging → config load → Full Disk Access check → launch-at-login sync → floating-window branch → tokio runtime + monitor actor + tray app.
- `src/tray.rs` — tray-icon + winit event loop; all menu items and config toggles.
- `src/monitor/` — tokio actor (`actor.rs`) driven by `MonitorCommand` over mpsc; `watcher.rs` wraps the `notify` crate; `message.rs` reads `~/Library/Messages/chat.db` via the system `sqlite3 -json` binary as a subprocess; `email.rs` parses `~/Library/Mail/V10` `.emlx` files with the `emlx` crate.
- `src/parser.rs` — verification-code extraction: keyword match first, then `fancy_regex` candidates, then closest-candidate filtering. Keywords/regex are **passed in as arguments** (callers supply them from the shared config); an invalid user regex falls back to `Config::DEFAULT_VERIFICATION_REGEX` instead of panicking.
- `src/delivery.rs` — shared `deliver_code(code, source, &config)` used by both monitors: floating window takes precedence, then direct input, then clipboard (+optional auto paste / auto enter).
- `src/ipc.rs` + `src/floating_window/` — the floating window is a **separate process**: the same binary is re-spawned with `--floating-window <code> <source>` args and renders an eframe/egui window (`floating_window/app.rs`). This branch is handled at the top of `main()` so child processes skip permission dialogs. `ipc::parse_args` is the contract between parent and child — keep both sides in sync.
- `src/clipboard.rs`, `src/notification.rs`, `src/updater.rs` — clipboard/enigo input simulation, notifications, cargo-packager-updater auto-update.

## Configuration & data (runtime, not in repo)

- User config: `<config_dir>/messauto/config.toml` (TOML, user-editable regex/keywords; see `src/config.rs`).
- Logs: `<config_dir>/messauto/logs/app.log` (rotated to `app.log.1` past 5 MB); logging writes to both stdout and file via `LogTarget`.
- Config model: one `Arc<Mutex<Config>>` created in `main()` is shared by tray and monitors; do **not** call `Config::load()` per message — `Config::reload_if_changed()` does mtime-based hot reload when the user edits the file, and `Config::load()` must not re-save on success (it would clobber concurrent tray saves).

## Conventions & constraints

- **i18n is mandatory**: all user-facing strings go through `rust_i18n::t!()` with keys in `locales/app.yml` (en + zh-CN). Register the locale dir only in `main.rs` (`i18n!("./locales")`); other modules just use `t!`. **Gotcha:** editing only `locales/app.yml` does not trigger a cargo rebuild (the macro doesn't track it as a dependency) — `touch src/main.rs` after yml-only changes. Every key referenced by `t!` must exist in app.yml or the raw key is logged.
- macOS-only APIs throughout (tray-icon, enigo, `dirs`, auto-launch, sys-locale). App runs as an LSUIElement background app (`background-app = true` in `[package.metadata.packager.macos]`, signing identity `MessAuto_SC`).
- Requires user-granted Full Disk Access (chat.db) and Accessibility (keyboard simulation) — see README; permission regressions are runtime failures, not compile errors.
- `cargo-packager-updater` is the crates.io crate. It used to point at a git fork (`github.com/LeeeSe/cargo-packager`) that added `UpdaterBuilder::proxy()`; that fork was deleted from GitHub in 2026-12, so the dependency moved back to crates.io and the updater no longer routes through the system proxy.
- UI assets: menu icons in `resources/svg` + `resources/png` (both formats are used), PingFang TTF fonts bundled for the floating window.
- Floating-window mode forces the "Don't Occupy Clipboard" behavior (typed input, not clipboard paste).

## Before sensitive changes

- Read `README.md` (and `docs/README-CN.md` — keep the two in sync when editing docs) before changing user-facing behavior or release flow.
- Verify parser changes with `cargo test` plus realistic message samples; extraction accuracy is the core product behavior.
