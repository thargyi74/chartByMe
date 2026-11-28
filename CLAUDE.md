# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

ChartByMe is an early-stage Rust Cargo workspace for candlestick/OHLCV charting. It has a native desktop app and a WebAssembly web app, both built on egui/eframe 0.28. Much of the library code is placeholder scaffolding (see "What is real vs. stub").

## Commands

```bash
# Library crates: these build and pass tests
cargo test -p chart-common -p chart-data -p chart-core

# Single test (only two test modules exist: chart-common/src/utils.rs, chart-data/src/generators.rs)
cargo test -p chart-common test_format_price
cargo test -p chart-data test_generate_candles

# Desktop app
cargo run -p chart-desktop            # add --release for optimized build

# Web app (from chart-web/; Trunk serves index.html on :8080 and opens a browser)
rustup target add wasm32-unknown-unknown
brew install trunk                    # or: cargo install --locked trunk
cd chart-web && trunk serve           # or: trunk build [--release]  → chart-web/dist/

# Lint / format (the README's intended gates)
cargo fmt --all
cargo clippy --workspace -- -D warnings
```

Known build state (verified on macOS, rustc 1.100):
- On macOS, `cargo build/check/test --workspace` and `cargo check -p chart-desktop` currently **fail**. `eframe 0.28` → `winit 0.29`/`glutin` → `objc2 0.4.1`, which no longer compiles on this toolchain. objc2 only builds for Apple targets, so other platforms are unverified (there, chart-web's missing wasm32 guards are the likely failure). The three library crates are unaffected. Use `-p` for them.
- With the older Rust 1.94 toolchain, which is also installed, the desktop app builds: `cargo +1.94 build -p chart-desktop`. On macOS 27, a **debug build aborts at launch**. objc2 0.4.1 checks Objective-C type encodings in debug builds only. Inside winit's `did_finish_launching`, that check rejects `NSScreen` array enumeration with `expected return to have type code 'q', but found 'Q'`, and the panic can't unwind. A likely but unverified workaround is to disable debug assertions for objc2 alone: add `--config 'profile.dev.package.objc2.debug-assertions=false'`. Upgrading eframe past 0.28 (which pins winit 0.29 and objc2 0.4) is the probable long-term fix for both this and the rustc 1.100 compile failure.
- `cargo clippy -- -D warnings` stops at its first failure, in `chart-common` (`derivable_impls` on `AppConfig`). chart-data and chart-core haven't been linted yet, so expect more hits there.
- The code is not rustfmt-clean: `cargo fmt --check` reports ~120 diffs. Running `cargo fmt --all` inside an unrelated change rewrites most of the repo, so format only the files you touch until a dedicated fmt commit lands.
- `chart-web` is a workspace member but calls `eframe::WebRunner`/`js_sys` with no `cfg(target_arch = "wasm32")` guards. It is only meant to build for `wasm32-unknown-unknown` via Trunk.
- `trunk build` **works** with trunk 0.22.2 on stable 1.100 and writes `chart-web/dist/` (about 8.5 MB of debug wasm). The first run downloads `wasm-bindgen` automatically. rustc warns that the untyped float literals in `egui::Stroke::new(1.0, …)` in `chart-web/src/lib.rs` will become a hard error in a future release. Write them as `1.0_f32`.
- `wasm-pack`, listed in `chart-web/README.md`, isn't used by anything.
- `Cargo.lock` is gitignored, so dependency versions are re-resolved on fresh checkouts.

## Architecture

Crate dependency graph:

```
chart-common  ←  chart-data  ←  chart-core  ←  chart-desktop
      ↑                                   (also depends on chart-common, chart-data)
      └──────────  chart-web  (depends ONLY on chart-common, not chart-data/chart-core)
```

- **chart-common**: the shared vocabulary. `Candle` (OHLCV + `DateTime<Utc>`), `TimeFrame` (M1…MN1 with `to_seconds()`), `ChartType`, `DataSource`, `ChartConfig`, `ChartState`, `DrawingTool`, `IndicatorConfig`, `Viewport`, plus `ChartError`/`ChartResult` and `AppConfig`. `lib.rs` glob re-exports `types`, `error` and `config`, so downstream code uses `use chart_common::*;`. `utils` (formatting, `validate_candle`) is **not** re-exported; call it as `chart_common::utils::…`.
- **chart-data**: `DataGenerator` (seedable `StdRng` random walk; the only real piece), the `DataProvider` trait, and stub `FileProvider`, `DataCache` and `DataProcessor`. Default features pull in tokio, reqwest and tungstenite, none of which are used yet.
- **chart-core**: `ChartEngine` (holds config, candles, indicators, drawings) plus `chart::Chart`, which overlaps with it. Also `MovingAverage`, `RSI`, `DrawingEngine`, `ThemeManager` (Dark/Light) and a `ChartRenderer`.
- **chart-desktop** (`src/main.rs`): an eframe app that owns a `ChartEngine` seeded via `DataGenerator::new(Some(42))`. It paints candles inline in `CentralPanel` (first 100 only, no pan/zoom).
- **chart-web** (`src/lib.rs`): the most complete chart. It has a private `ChartRenderer` (price↔y mapping, candles, price axis, crosshair + OHLCV tooltip), `ChartView` (visible window `start_index`/`visible_candles`, auto-scaled price range with 5% padding) and `ChartInteraction`. Drag pans, scroll wheel zooms. Entry point is `#[wasm_bindgen(start)] main()`.

### What is real vs. stub

The two apps share **no** rendering or interaction code. Each draws with `egui::Painter` directly, and `chart-core::ChartRenderer::render_chart` is an empty `Ok(())`. Other stubs: `RSI::calculate` (returns all 50.0), `FileProvider`, `DataCache`, `DataProcessor` (only filters with `validate_candle`), and `DataProvider` (no implementors). Only `MovingAverage` is implemented. The `ChartRenderer` in `chart-core` and the one in `chart-web` are unrelated types with the same name.

### Cross-file gotchas

- **Two sample-data generators.** `chart-web::generate_sample_data` reimplements the `chart-data` random walk with `js_sys::Math::random`, so it is not seedable and starts at a fixed 2022-01-01 timestamp. `chart-data::DataGenerator` ends at `Utc::now()`. Keep them in sync manually. chart-web can't simply depend on chart-data as-is. chart-data's default features (tokio `full`, reqwest, tungstenite) won't build for wasm32, and its `web` feature is empty. It would first need `default-features = false` plus real feature gating.
- **Theme colors live in four places.** There are hex strings in `chart_common::ThemeConfig`, `[u8;3]` in `chart_core::Theme`, and hardcoded `Color32::from_rgb(38,166,154)` / `(239,83,80)` in both apps. Neither theme type is used by a UI.
- **Desktop controls are no-ops.** `ChartEngine::get_config()` returns `&ChartConfig` and there is no setter, so the desktop symbol, timeframe and chart-type widgets edit temporary copies.
- **DOM IDs are hardcoded.** `"chartbyme_canvas"` and `"loading_text"` in `chart-web/src/lib.rs` must match `chart-web/index.html`. The Rust code removes `loading_text` on startup.
- **The `web` features are empty.** In chart-common and chart-data, `web = []`. chart-web enables `chart-common/web`, but default features (reqwest) stay on. `ChartError::Network` uses `reqwest::Error` unconditionally, so `default-features = false` on chart-common breaks compilation unless that variant is feature-gated.
- **The minimal web variant isn't wired in.** `chart-web/Cargo-minimal.toml` and `src/lib-minimal.rs` are ignored by Cargo. They are a manual swap-in fallback that drops chart-common for a local `MinimalCandle` type. Nothing references them.
- **Release profile** sets `lto = true`, `codegen-units = 1` and `panic = "abort"`, so release builds are slow to compile.
