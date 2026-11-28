# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

ChartByMe is an early-stage Rust Cargo workspace for candlestick/OHLCV charting. It has a native desktop app and a WebAssembly web app, both built on egui/eframe 0.28. The web app shows **live SPY bars** for the New York regular session, streamed from Alpaca by a local helper program (`chart-server`). Much of the remaining library code is placeholder scaffolding (see "What is real vs. stub").

Design and plan for the live-data work: `docs/superpowers/specs/2026-11-28-spy-live-data-design.md` and `docs/superpowers/plans/2026-11-28-spy-live-data.md`.

## Commands

```bash
# Tests (all offline; the stream/server tests use WebSockets on 127.0.0.1)
cargo test -p chart-common -p chart-data -p chart-core -p chart-server

# Single test: filter by name
cargo test -p chart-data session::tests::dst_changes_shift_utc_open
cargo test -p chart-server hub::tests

# Live SPY chart (daily use, from the repo root)
cp config.example.toml config.local.toml   # then fill in your Alpaca key (file is gitignored)
(cd chart-web && trunk build --release)    # after every web-app change
cargo run -p chart-server --release        # serves chart-web/dist on 127.0.0.1:8787, opens the browser
#   flags: --config <path>, --no-open; set test_stream = true to use Alpaca's always-on fake feed

# Live chart during web development: run chart-server, then
cd chart-web && trunk serve                # Trunk proxies /ws to 127.0.0.1:8787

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
- `trunk build` and `trunk build --release` **work** with trunk 0.22.2 on stable 1.100 and write `chart-web/dist/` (about 8.5 MB debug / 3 MB release wasm). The first run downloads `wasm-bindgen` automatically. chart-web has no native unit tests (`eframe::WebRunner` is wasm-only); its logic lives in tested `chart_common::view` functions.
- `chart-server` doesn't depend on eframe, so it builds and tests on stable 1.100. rustc warns that the untyped float literals in `egui::Stroke::new(1.0, …)` in `chart-web/src/lib.rs` will become a hard error in a future release. Write them as `1.0_f32`.
- `wasm-pack`, listed in `chart-web/README.md`, isn't used by anything.
- `Cargo.lock` is gitignored, so dependency versions are re-resolved on fresh checkouts.

## Architecture

Crate dependency graph:

```
chart-common  ←  chart-data  ←  chart-core  ←  chart-desktop
      ↑              ↑                    (also depends on chart-common, chart-data)
      │              └──  chart-server  (native; no eframe/egui/wgpu)
      └──────────  chart-web  (depends ONLY on chart-common, not chart-data/chart-core)
```

### Live data flow

```
Alpaca REST (history, calendar) ─┐
Alpaca WebSocket (trades, bars) ─┴─▶ chart-server  ──/ws JSON──▶  chart-web in the browser
                                     127.0.0.1:8787, holds the key
```

- **Bars are built only in chart-server's `Hub`** (`chart-server/src/hub.rs`). The browser asks for a timeframe (`ClientMessage::Subscribe`) and gets `History`, then `Bar` upserts keyed by timestamp, plus `Status`. The message types are in `chart_common::protocol`.
- **Sessions:** regular hours only (9:30–16:00 America/New_York), with holidays and early closes from Alpaca's calendar. Intraday bars align to the 9:30 open like TradingView's regular-session charts; the last bar of a day can be short. 1h/4h/1d are aggregated from 30Min bars because Alpaca's hourly bars are clock-aligned. Logic: `chart_data::session` and `chart_data::bars`.
- **The latest session lives in a `MinuteStore`** (`chart_data::live`). It's seeded from REST 1Min bars, then fed by live trades (the forming minute) and minute bars (final, replacing the trade-built one). On Alpaca's free plan REST history excludes the latest 15 minutes, so a 60-second gap filler (`Hub::fill_gaps`) fetches missing minutes as they become available. Prior sessions come from REST with `history_feed` and are cached per timeframe (one fetch per timeframe at a time).
- **Failure handling:** REST requests time out after 30 s (`alpaca::rest::REQUEST_TIMEOUT`). If history fails, that browser gets an `Error` status and the server retries every 5 s (`server::HISTORY_RETRY`), then resends the real status. The calendar is loaded 5 years back and 30 days ahead, and `Hub::refresh_calendar` (hourly) reloads it when fewer than 10 days remain.
- **Provider seam:** `chart_data::MarketDataProvider` (async `bars`/`calendar` plus `live()` returning an mpsc receiver). `AlpacaProvider` implements it; `chart-server/src/fake.rs` is the in-memory test double; `chart-server/src/test_mode.rs` wraps a provider for Alpaca's test stream (an all-day UTC session, so fake trades show outside market hours).
- **Key safety:** the key lives only in `config.local.toml` (gitignored) or `APCA_API_KEY_ID`/`APCA_API_SECRET_KEY`. `Debug` output redacts it, and `/ws` rejects unknown `Origin`s. The helper binds 127.0.0.1 only.

- **chart-common**: the shared vocabulary. `Candle` (OHLCV + `DateTime<Utc>`), `TimeFrame` (M1…MN1 with `to_seconds()`), `ChartType`, `DataSource`, `ChartConfig`, `ChartState`, `DrawingTool`, `IndicatorConfig`, `Viewport`, plus `ChartError`/`ChartResult` and `AppConfig`. `lib.rs` glob re-exports `types`, `error` and `config`, so downstream code uses `use chart_common::*;`. `utils` (formatting, `validate_candle`) is **not** re-exported; call it as `chart_common::utils::…`.
- **chart-data**: session calendar, bar aggregation, the live `MinuteStore`, the `MarketDataProvider` trait and the Alpaca REST/stream client (feature `alpaca`, on by default). Also `DataGenerator` (seedable random walk) and stub `FileProvider`, `DataCache` and `DataProcessor`.
- **chart-core**: `ChartEngine` (holds config, candles, indicators, drawings) plus `chart::Chart`, which overlaps with it. Also `MovingAverage`, `RSI`, `DrawingEngine`, `ThemeManager` (Dark/Light) and a `ChartRenderer`.
- **chart-desktop** (`src/main.rs`): an eframe app that owns a `ChartEngine` seeded via `DataGenerator::new(Some(42))`. It paints candles inline in `CentralPanel` (first 100 only, no pan/zoom).
- **chart-web** (`src/lib.rs`, `src/feed.rs`): the most complete chart. It opens on 1m SPY bars from chart-server's `/ws` (on the page's own host), follows the newest candle until you pan (then "Jump to live"), and shows the feed status in the menu bar. It has a private `ChartRenderer` (price↔y mapping, candles, price axis, crosshair + OHLCV tooltip with New York time), `ChartView` and `ChartInteraction`. The Data menu's sample generators switch to offline sample mode (reload to go live). Entry point is `#[wasm_bindgen(start)] main()`.
- **chart-server** (`src/main.rs`, `config.rs`, `hub.rs`, `server.rs`): the local helper. axum serves `chart-web/dist` and `/ws`, with forming-bar updates throttled to one flush per 100 ms.

### What is real vs. stub

The two apps share **no** rendering or interaction code. Each draws with `egui::Painter` directly, and `chart-core::ChartRenderer::render_chart` is an empty `Ok(())`. Other stubs: `RSI::calculate` (returns all 50.0), `FileProvider`, `DataCache` and `DataProcessor` (only filters with `validate_candle`). Only `MovingAverage` is implemented. The `ChartRenderer` in `chart-core` and the one in `chart-web` are unrelated types with the same name.

### Cross-file gotchas

- **Alpaca fixtures are hand-written.** `chart-data/src/alpaca/fixtures/*.json` were written from the docs (the calendar docs page was missing). A real run on 2026-11-28 parsed Alpaca's live calendar and bars responses successfully, so the shapes match. Recorded responses would still make better regression fixtures.
- **Two sample-data generators.** `chart-web::generate_sample_data` reimplements the `chart-data` random walk with `js_sys::Math::random`, so it is not seedable and starts at a fixed 2022-01-01 timestamp. `chart-data::DataGenerator` ends at `Utc::now()`. Keep them in sync manually. chart-web can't simply depend on chart-data as-is. chart-data's default `alpaca` feature (tokio `full`, reqwest, tokio-tungstenite) won't build for wasm32. The pure modules (`session`, `bars`, `live`) don't need it, so `default-features = false` is the starting point.
- **Theme colors live in four places.** There are hex strings in `chart_common::ThemeConfig`, `[u8;3]` in `chart_core::Theme`, and hardcoded `Color32::from_rgb(38,166,154)` / `(239,83,80)` in both apps. Neither theme type is used by a UI.
- **Desktop controls are no-ops.** `ChartEngine::get_config()` returns `&ChartConfig` and there is no setter, so the desktop symbol, timeframe and chart-type widgets edit temporary copies.
- **DOM IDs are hardcoded.** `"chartbyme_canvas"` and `"loading_text"` in `chart-web/src/lib.rs` must match `chart-web/index.html`. The Rust code removes `loading_text` on startup.
- **The `web` features are empty.** In chart-common and chart-data, `web = []`. chart-web enables `chart-common/web`, but default features (reqwest) stay on. `ChartError::Network` uses `reqwest::Error` unconditionally, so `default-features = false` on chart-common breaks compilation unless that variant is feature-gated.
- **The minimal web variant isn't wired in.** `chart-web/Cargo-minimal.toml` and `src/lib-minimal.rs` are ignored by Cargo. They are a manual swap-in fallback that drops chart-common for a local `MinimalCandle` type. Nothing references them.
- **Release profile** sets `lto = true`, `codegen-units = 1` and `panic = "abort"`, so release builds are slow to compile.
