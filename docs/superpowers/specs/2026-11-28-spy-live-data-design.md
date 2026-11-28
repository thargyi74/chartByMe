# Live SPY data for the ChartByMe web app — design

Date: 2026-11-28
Status: draft, awaiting approval

## Intent

The owner wants ChartByMe to chart real SPY and SPX prices and run their own trading scripts on them. They will rewrite all of their TradingView Pine Scripts in Rust. This first milestone is **live SPY data for the New York market, in the web app, in their default browser**. SPX and the Pine Script rewrites come later. This design must not block them.

Labels used in this document:
- **[owner]**: the owner said it.
- **[call]**: my proposal. The owner can overrule it.
- **[builder]**: left to whoever builds it.

## Goals

- **[owner]** Live SPY prices: while the market is open, the newest candle moves as trades happen.
- **[owner]** Runs in the web app (`chart-web`), opened in the default browser.
- **[owner]** A small helper program on the Mac connects to the data provider and passes data to the browser. The browser never talks to the provider directly.
- **[call, accepted with option 2]** Provider is Alpaca, starting on its free plan.
- **[call]** On open, the chart shows recent history, then continues live.

## Non-goals (this milestone)

- SPX, other symbols, or several symbols at once.
- Indicators and Pine Script rewrites.
- Pre-market and after-hours data.
- The desktop app (`chart-desktop`). It stays untouched.
- Placing trades, alerts, or notifications.
- Hosting the web app anywhere except the owner's Mac.

## Anti-goals (failures even if it "works")

- **The API key leaks.** It must never reach the browser, git, or logs.
- **The chart looks live when it isn't.** A dropped connection or stale feed must be visible on screen.
- **Times are in the wrong zone.** They must be New York time, not UTC or the Mac's local zone, and they must follow daylight saving.
- **Out-of-session trades leak in.** Pre-market or after-hours trades must not land in regular-session candles.
- **Bars don't match TradingView.** Intraday bars must line up the way TradingView's regular-session bars do. For example, hourly bars start at 9:30, not 10:00. Otherwise the rewritten scripts can't be checked against TradingView.

## Constraints

- **Toolchain.** `chart-web` builds with Trunk on stable Rust (verified). The full workspace does not build on macOS with rustc 1.100, because eframe 0.28 pulls in objc2 0.4.1. The new helper must not depend on eframe, so `cargo run -p <helper>` builds on stable. Never use `cargo build --workspace` to verify.
- **Alpaca free plan.** These terms come from third-party summaries. Verify them against Alpaca's docs before building:
  - Live data comes from the IEX exchange only, a few percent of US volume.
  - Price history from all exchanges (SIP) excludes the latest 15 minutes.
  - About 200 REST calls per minute.
  - One live WebSocket connection per account, with a cap of about 30 symbols.
- **Browser limits.** The browser's native WebSocket can't send custom headers, and some users report Alpaca refusing browser connections. This is why the helper exists.
- **Testing on the owner's Mac.** The owner has asked not to run things on their Mac without asking. Check with them before any run that uses their Alpaca key or launches the app. Unit tests that need no network are fine to write. Ask before running them too.
- **Secrets file.** `config.local.toml` is already in `.gitignore`. Use it.

## Approaches considered

1. **Browser connects to Alpaca directly.** This has the fewest moving parts. Rejected because the API key would sit in the page, and browser connections are reportedly refused.
2. **Local helper program (chosen [owner]).** A native Rust program holds the key, talks to Alpaca, and serves the chart over localhost. Adding SPX or switching to the paid feed later touches only the helper.
3. *Other options:*
   - **Desktop app:** the owner prefers the browser.
   - **Massive (formerly Polygon):** live data starts at about $199 a month.
   - **Finnhub:** price history isn't free.

## Design

### Pieces

```
Alpaca REST (history) ─┐
Alpaca WebSocket (live)┴─▶ chart-server (native, 127.0.0.1 only, holds key)
                                 │  serves chart-web/dist + WebSocket /ws
                                 ▼
                        chart-web in default browser
```

- **[call] New binary crate `chart-server` in the workspace.** It needs no eframe, egui, or wgpu.
  - **[builder]** Pick the HTTP and WebSocket server library. `axum` is suggested.
  - tokio, reqwest and tokio-tungstenite are already dependencies of `chart-data`.
- **[call] The Alpaca client lives in `chart-data`, behind a provider interface.** The existing `DataProvider` trait is synchronous and has no implementors.
  - **[builder]** Redesign it to support both history and an async live subscription.
  - SPX will likely need a second provider later, because Alpaca doesn't appear to carry index data. So the interface must not assume Alpaca.

### Data rules

- **Symbol:** SPY only.
- **[call] Session:** regular hours only, 9:30 a.m. to 4:00 p.m. America/New_York.
  - Get holidays and early closes (for example, 1:00 p.m. days) from Alpaca's market calendar, not a hard-coded table.
  - Drop trades and bars outside the session.
- **[call] Timeframes:** keep the web app's existing dropdown: 1m, 5m, 15m, 30m, 1h, 4h, 1d.
- **[owner] 1m is the main view:** the chart opens on 1m bars.
- **[owner OK] Free-plan 15-minute limit:** Alpaca's docs show the free plan limits *all* stock history, IEX included, to data older than 15 minutes. The latest session is built from three sources:
  - REST 1Min bars, up to whatever the plan allows
  - the live stream
  - a 60-second gap filler that fetches missing minutes as they become available
  
  Starting the helper mid-session leaves the newest ~15 minutes empty at first. They fill in automatically. Starting before 9:30, or using the paid plan, avoids the gap.
- **[call] Bar alignment matches TradingView regular-session charts.**
  - Intraday bars line up with the 9:30 open.
  - The last bar of a day can be shorter. For example, the final 1h bar runs 15:30–16:00.
  - Alpaca's own 1-hour and 4-hour bars are clock-aligned (10:00, 11:00, …), so build those from smaller bars.
  - **[builder]** Choose the source size: 1m, or 30m, which already lines up with 9:30.
- **[call] Feeds are two separate settings: `history_feed` and `live_feed`.**
  - **Default on the free plan:** IEX for both. Candles stay consistent, with no fake volume drop where history meets live.
  - **Checking scripts against TradingView:** set `history_feed = "sip"`. The free plan allows all-exchange history older than 15 minutes, so this needs no code change.
  - **Paid plan:** SIP for both.
  - **Known cost on the free plan with IEX:** IEX volume is roughly 2–3% of TradingView's. Volume-based scripts (VWAP, OBV, volume filters) can't be checked against TradingView, and highs and lows will differ noticeably. The status line names the feed.
  - **Verify** that the free plan allows IEX history up to the present. If it doesn't, tell the owner before choosing a fallback.
- **[call] History depth:** at least 1,000 bars of the selected timeframe. Make it configurable.
- **[call] Price adjustment:** adjust for splits only, not dividends. This matches TradingView's default chart. In Alpaca terms, that's `adjustment=split`.
- **[call] Timestamps:** each bar is stamped with its *open* time, stored in UTC and displayed in New York time. This matches TradingView.
- **Daily bars:** check whether Alpaca's 1Day bars include after-hours trades. If they do, build daily bars from regular-session intraday bars instead.
- **[call] Who builds the bars:** the helper builds all bars, including the forming one.
  - The browser says which timeframe it wants.
  - The helper sends history at that timeframe, then updates to the current bar.
  - This keeps one source of truth, so the later Rust indicators can run in the helper or the browser and see identical bars.

### Live behavior

- **One upstream connection:** the helper keeps exactly one WebSocket to Alpaca, shared by all browser tabs, because the free plan allows one.
- **Channels:** subscribe to SPY trades, so the forming candle moves with each trade, and minute bars, which replace the forming 1m bar at each minute close.
  - Also take Alpaca's bar corrections if offered.
  - **[builder]** Confirm the channel names with Alpaca's docs.
- **[call] The forming bar:**
  - A forming bar longer than a minute (for example, the current 1h bar) is the finished 1m bars plus the current minute.
  - The current minute is built from raw trades. It won't exactly match Alpaca's final minute bar, because Alpaca excludes some trade types.
  - Accept a small correction at each minute close, when Alpaca's bar replaces the trade-built one. Don't reimplement trade-type rules.
- **Out-of-session trades:** IEX trades from about 8:00 a.m. to 5:00 p.m. ET, so the session filter really matters for live trades.
- **[builder] Update rate:** throttle forming-bar updates to the browser, for example to about 10 per second.
- **[builder] Message format:** pick the format between helper and browser. JSON is fine. Reuse `chart_common::Candle`, which both sides already share.
- **[call] Reconnects:**
  - The helper reconnects to Alpaca with backoff and refetches bars to fill any gap.
  - The browser reconnects to the helper if it restarts.
- **[call] Status is always visible.** It shows one of:
  - "Live (IEX feed)" or "Live (SIP)"
  - "Reconnecting…"
  - "Market closed — opens <day> 9:30 ET"
  - "Error: <short reason>"
- **Market closed:** show history up to the last close.

### Browser changes (`chart-web`)

- **[call] Startup data:** replace `generate_sample_data` at startup with data from the helper. Keep the "Generate sample" menu items for offline work.
- **[builder] WebSocket client:** `ewebsock` is a good fit with egui. Raw `web-sys` WebSocket also works. Request a repaint when a message arrives.
- **[call] Times:** show New York time. At minimum, add the candle's date and time to the crosshair tooltip.
  - **[builder]** Decide whether to add a time axis.
- **[call] Follow live:**
  - Open on the latest bars, with new bars scrolling in.
  - Panning back stops following, and a "Jump to live" control resumes it.
  - The current pan and zoom clamping assumes data that doesn't change, and must handle data that keeps growing.
- **[call] Symbol:** shown as SPY, read-only, for now.
- **Timeframe:** changing it asks the helper for that timeframe.
- **Connection address:** the browser connects to `/ws` on the page's own host, not a hard-coded port. The same build then works both behind the `trunk serve` proxy and when served by the helper.
- **Existing bugs live data will expose.** Fix these as part of this work:
  - **Crosshair lookup** (`chart-web/src/lib.rs` ~544–552): `candle_index` counts from the visible window, but it's checked against `start_index..end_index` and used as an index into the full data. Once the chart follows live data, `start_index` is above 0, so the tooltip shows the wrong candle or none. Index with `start_index + candle_index`.
  - **Price axis labels** (`chart-web/src/lib.rs:154`): they use `{:.0}`, which suited 50,000-scale sample prices. On a 1m SPY chart spanning a dollar or two, they produce repeated labels. Use two decimals and sensible tick steps.

### Key and config

- The owner creates a free Alpaca account and an API key ID plus secret.
  - **Verify** whether paper-account keys can read market data.
- **[call] Key location:** `config.local.toml` at the repo root, which is gitignored. Alpaca's usual environment variables (`APCA_API_KEY_ID`, `APCA_API_SECRET_KEY`) override it.
  - Commit a `config.example.toml` with placeholder values.
- **Paper or live key:** config must say which kind of key it holds. Alpaca's market-calendar endpoint is on the Trading API, whose host differs for paper and live accounts. The market-data host is the same for both.
- **[call] Listening address:** the helper listens on `127.0.0.1` only, never `0.0.0.0`.
- **[call] Origin check:** the helper rejects `/ws` connections whose `Origin` isn't its own page or the `trunk serve` page. Otherwise any website open in the browser could connect to it. The key never travels over `/ws`, so this is hygiene, not a leak fix.

### Running it

- **[call] Daily use:**
  1. Run `trunk build --release` in `chart-web` after every change to the web app.
  2. Run `cargo run -p chart-server --release`. It serves `chart-web/dist` and opens the default browser.
  - Only a debug `trunk build` has been verified so far. The release build hasn't been run yet.
- **[call] Development:** run `trunk serve` with a Trunk `[[proxy]]` that forwards `/ws` (with `ws = true`) to the helper.
- **[builder]** Decide whether a script should wrap the two steps.

## Testing

Live behavior otherwise only happens during New York market hours, and the owner restricts what runs on their Mac. So most testing must not depend on either:

- **Unit tests for bar building**, with no network:
  - alignment to the 9:30 open for every timeframe, including the short last bar
  - both daylight-saving changes (March and November)
  - an early-close day
  - dropping pre-market and after-hours trades
  - forming-bar updates, and the minute-close correction
  - New York time display
- **Recorded fixtures.** Capture real Alpaca history responses and stream messages once. Replay them into the bar builder and the helper's `/ws` output.
- **Alpaca's test stream.** Alpaca runs a test stream that's live at all times. Verify the details in Alpaca's docs: likely `wss://stream.data.alpaca.markets/v2/test` with fake symbol `FAKEPACA`. Use it to exercise live, reconnect and UI behavior outside market hours.
- **Permission.** Ask the owner before each kind of run on their Mac: builds, unit tests, and anything using their Alpaca key or opening the browser.

## Success looks like

During market hours, the owner runs one command and the default browser opens to:

- SPY on 1m, showing recent history.
- The current candle moving with trades, and a new candle each minute.
- A visible "Live (IEX feed)" status.
- Switching to 1h shows bars starting 9:30, 10:30, ….

After hours, it shows history and "Market closed".

Unplugging Wi-Fi shows "Reconnecting…", and the chart recovers by itself, without gaps.

## Later (designed for, not built now)

- **SPX:** probably a second provider behind the same interface.
- **Pine Script rewrites:** Rust indicators that read the same bars. Whether they run in the helper or the browser (WASM) is decided then.
  - `chart-core` can't compile to WASM today: it depends on wgpu, and on `chart-data` with tokio `full`.
- **Paid SIP feed:** a config change only.
