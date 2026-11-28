# Live SPY Data Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Stream live SPY candles for the New York regular session from Alpaca into the ChartByMe web app, through a local helper program that holds the API key.

**Architecture:**
- **chart-common** gains:
  - the browser↔helper message types
  - New York time helpers
  - pure chart-view math
- **chart-data** gains:
  - session calendar and bar aggregation
  - a minute store for the latest session
  - an Alpaca REST and stream client behind a provider-agnostic `MarketDataProvider` trait
- **chart-server** (new, native only) runs:
  - a `Hub` that owns all bar-building
  - an axum server on 127.0.0.1 that serves `chart-web/dist`
  - the `/ws` endpoint
- **chart-web** connects to `/ws` with ewebsock and renders history plus upserted live bars.

**Tech Stack:**
- Rust 2021, tokio 1
- reqwest 0.11 (already used)
- tokio-tungstenite 0.30 (`native-tls`)
- axum 0.8 (`ws`), tower-http (`fs`)
- chrono-tz 0.10, toml 1, open 5
- ewebsock 0.8 (chart-web)
- Trunk 0.22

**Spec:** `docs/superpowers/specs/2026-11-28-spy-live-data-design.md`

## Global Constraints

### Market rules
- **Session:** regular hours only, 9:30 a.m. to 4:00 p.m. America/New_York. Holidays and early closes come from Alpaca's market calendar, not a hard-coded table.
- **Out-of-session data:** drop trades and bars outside the session. IEX trades from about 8:00 a.m. to 5:00 p.m. ET.
- **Timestamps:** each bar is stamped with its *open* time, stored in UTC and displayed in New York time.
- **Bar alignment:** intraday bars line up with the 9:30 open. The last bar of a day can be shorter: the final 1h bar runs 15:30–16:00.
- **Timeframes:** 1m, 5m, 15m, 30m, 1h, 4h, 1d. 1h, 4h and 1d are built from 30Min bars. 1m to 30m come straight from Alpaca at that size.
- **Price adjustment:** `adjustment=split`.
- **History depth:** at least 1,000 bars of the selected timeframe (`history_bars`, default 1000).

### Feeds
- **Settings:** `history_feed` and `live_feed`, both defaulting to `iex`.
- **Default timeframe:** 1m [owner: "I mainly want to see 1 min bars"]. The other timeframes stay available.
- **[owner OK] Free-plan 15-minute limit:** the free plan limits all stock history, IEX included, to data older than 15 minutes. So the latest session is built from three sources:
  - REST 1Min bars, from session open to whatever the plan allows
  - the live stream
  - a 60-second gap filler that refetches 1Min bars from `settled_until`, with no `end`
- **Prior sessions:** come from REST with `history_feed`.

### Security
- **Key:** never in the browser, git, or logs. The key lives in `config.local.toml`, which is gitignored. `APCA_API_KEY_ID` and `APCA_API_SECRET_KEY` override it. `Debug` output redacts secrets.
- **Listening:** the helper listens on `127.0.0.1` only. `/ws` rejects any `Origin` outside its allowed list. A missing `Origin` is allowed.

### Status text (exact)
- `Live (IEX feed)`, `Live (SIP)`, and `Live (TEST stream)` (test stream only)
- `Reconnecting…`
- `Market closed — opens <Ddd> <H:MM> ET`
- `Error: <short reason>`

### Build and test rules
- `chart-server` must not depend on eframe, egui or wgpu.
- Never verify with `cargo build --workspace`. It fails on macOS with rustc 1.100. Always use `-p <crate>`.
- `chart-desktop` stays untouched.

### Runs on the owner's Mac
- **May run freely:**
  - (a) builds: `cargo build/test -p …` and `trunk build`
  - (b) offline unit tests, including tests that use a WebSocket on 127.0.0.1
- **Ask the owner each time:** (c) anything using their Alpaca key, opening the browser, or connecting to Alpaca.

### Other
- **Commit messages:** plain imperative sentences, matching the repo's history.

## Review Focus

These five failure modes are pinned by the named tests:

1. **Helper started on a weekend, holiday, or before 9:30:** shows history up to the last close and `Market closed — opens Mon 9:30 ET`, with no panic on an empty minute store. Test: Task 7 `market_closed_on_weekend`.
2. **Opened mid-session on the free plan:** the newest ~15 minutes arrive late and must slot in by timestamp, without duplicates. Tests:
   - Task 2 `upsert_candle_appends_replaces_and_inserts`
   - Task 7 `fill_gaps_upserts_and_is_idempotent`
3. **Rapid timeframe switching:** a late `History` or `Bar` for the old timeframe must not be drawn. Test: Task 1 `timeframe_of_message`. chart-web drops any message whose timeframe isn't the current one.
4. **Wrong key, or a second copy running (Alpaca 402/406):** shows `Error: auth failed` or `Error: connection limit exceeded`, with no retry loop and no key in the output. Tests:
   - Task 5 `stops_on_fatal_error`
   - Task 6 `config_debug_hides_secrets`
5. **Wi-Fi drop or laptop sleep mid-session:** reconnects with backoff, and the gap fills without duplicate candles. Tests:
   - Task 5 `reconnects_after_server_closes`
   - Task 3 `final_minute_bar_replaces_trade_built_bar`
   - Task 7 `fill_gaps_upserts_and_is_idempotent`

---

### Task 1: Shared time helpers and wire protocol (chart-common)

**Files:**
- Modify: `chart-common/Cargo.toml` (add `chrono-tz = "0.10"`)
- Modify: `chart-common/src/types.rs` (add `PartialEq` to `Candle`'s derives)
- Modify: `chart-common/src/lib.rs` (add `pub mod time; pub mod protocol;` and re-export both)
- Create: `chart-common/src/time.rs`
- Create: `chart-common/src/protocol.rs`

**Interfaces:**
- Produces, in `time.rs`:
  - `pub const NEW_YORK: chrono_tz::Tz`
  - `pub fn new_york_to_utc(date: NaiveDate, time: NaiveTime) -> DateTime<Utc>`
  - `pub fn format_new_york(ts: DateTime<Utc>, tf: TimeFrame) -> String`
- Produces, in `protocol.rs`:
  - `ClientMessage::Subscribe { symbol: String, timeframe: TimeFrame }`
  - `ServerMessage::{ History { timeframe, candles: Vec<Candle> }, Bar { timeframe, candle: Candle }, Status { status: FeedStatus } }`
  - `ServerMessage::timeframe(&self) -> Option<TimeFrame>`
  - `FeedStatus::{ Live { feed: FeedLabel }, Reconnecting, MarketClosed { next_open: DateTime<Utc> }, Error { message: String } }`
  - `FeedLabel::{ Iex, Sip, Test }`
  - `FeedStatus::text(&self) -> String`
- Serde layout:
  - Messages are `#[serde(tag = "type", rename_all = "snake_case")]`.
  - `FeedStatus` is `#[serde(tag = "state", rename_all = "snake_case")]`.
  - All types derive `Debug, Clone, PartialEq, Serialize, Deserialize`.

- [ ] **Step 1: Write failing tests**

  In `time.rs`:
  - `formats_summer_bar_in_new_york_time`: `format_new_york(2026-07-01T13:30:00Z, M5) == "2026-07-01 09:30 ET"`
  - `formats_winter_bar_in_new_york_time`: `2026-12-01T14:30:00Z, M5` gives `"2026-12-01 09:30 ET"`
  - `formats_daily_bar_as_date`: `2026-12-01T14:30:00Z, D1` gives `"2026-12-01"`
  - `new_york_to_utc_follows_dst`, each at 09:30:
    - 2026-03-06 gives 14:30Z
    - 2026-03-09 gives 13:30Z
    - 2026-10-30 gives 13:30Z
    - 2026-11-02 gives 14:30Z

  In `protocol.rs`:
  - `client_subscribe_json_shape`: `serde_json::to_string(&ClientMessage::Subscribe{symbol:"SPY".into(), timeframe: TimeFrame::M5})` equals `{"type":"subscribe","symbol":"SPY","timeframe":"M5"}`
  - `server_messages_round_trip`: one `History`, one `Bar`, and one each `Status` variant serialize and deserialize back to equal values
  - `status_text_matches_spec_copy`:
    - `Live{Iex}` gives `"Live (IEX feed)"`
    - `Live{Sip}` gives `"Live (SIP)"`
    - `Live{Test}` gives `"Live (TEST stream)"`
    - `Reconnecting` gives `"Reconnecting…"`
    - `MarketClosed{next_open: 2026-11-30T14:30:00Z}` gives `"Market closed — opens Mon 9:30 ET"`
    - `Error{message:"auth failed"}` gives `"Error: auth failed"`
  - `timeframe_of_message`: `History{timeframe:M5,..}.timeframe() == Some(M5)`, and `Status{..}.timeframe() == None`

- [ ] **Step 2: Run and confirm they fail**

  Run `cargo test -p chart-common`. Expected: compile errors for the missing modules.

- [ ] **Step 3: Implement**

  - **Intraday format:** `"%Y-%m-%d %H:%M ET"`. D1, W1 and MN1 use `"%Y-%m-%d"`.
  - **Next-open format:** `"%a %-H:%M"` in New York time.
  - **`new_york_to_utc`:** use `NEW_YORK.from_local_datetime(..).single()`. 9:30 and 16:00 are never ambiguous.

- [ ] **Step 4: Run and confirm they pass**

  Run `cargo test -p chart-common`. Expected: all pass, including the 4 existing utils tests.

- [ ] **Step 5: Commit**

  Message: "Add New York time helpers and live feed protocol"

### Task 2: Pure chart-view math (chart-common)

**Files:**
- Create: `chart-common/src/view.rs`
- Modify: `chart-common/src/lib.rs` (add `pub mod view;`, not glob re-exported)

**Interfaces:**
- Produces:
  - `pub fn price_ticks(min: f64, max: f64, target: usize) -> Vec<f64>`
  - `pub fn candle_at_x(x_fraction: f32, start: usize, visible: usize, len: usize) -> Option<usize>`, which returns an absolute index
  - `pub fn follow_start(len: usize, visible: usize) -> usize`
  - `pub fn upsert_candle(candles: &mut Vec<Candle>, candle: Candle)`, where candles are sorted by timestamp

- [ ] **Step 1: Write failing tests**

  - `price_ticks_for_spy_minute_range`: `price_ticks(589.13, 590.87, 8)` has 7 ticks, the first ≈ 589.25 and the last ≈ 590.75 (step 0.25)
  - `price_ticks_for_large_range`: `price_ticks(0.0, 100000.0, 8) == [0, 20000, 40000, 60000, 80000, 100000]`
  - `price_ticks_degenerate`: `price_ticks(590.0, 590.0, 8) == [590.0]`
  - `candle_at_x_offsets_by_start_index`:
    - `(0.0,100,50,200)` gives `Some(100)`
    - `(0.999,100,50,200)` gives `Some(149)`
    - `(0.5,190,50,200)` gives `None`
    - `(-0.1,..)` gives `None`
    - `(1.0,..)` gives `None`
  - `follow_start_shows_latest`: `follow_start(1000,100) == 900` and `follow_start(50,100) == 0`
  - `upsert_candle_appends_replaces_and_inserts`:
    - start with candles at t0 and t2
    - upsert t3 (appended)
    - upsert t2 with a new close (replaced)
    - upsert t1 (inserted)
    - result: timestamps `[t0,t1,t2,t3]`, and t2 has the new close

- [ ] **Step 2: Run and confirm they fail**

  Run `cargo test -p chart-common view`. Expected: FAIL, missing functions.

- [ ] **Step 3: Implement**

  - **`price_ticks`:**
    1. raw step = `(max-min)/target`
    2. step = the smallest of {1, 2, 2.5, 5}×10^k that is ≥ raw
    3. ticks run from `ceil(min/step)*step` to `max`, inclusive
    4. if `max <= min`, return `vec![min]`
  - **`candle_at_x`:** `start + floor(x_fraction*visible)`. Return `None` unless `0 ≤ x_fraction < 1` and the result is `< len`.
  - **`upsert_candle`:** binary search by timestamp.

- [ ] **Step 4: Run and confirm they pass**

  Run `cargo test -p chart-common`. Expected: PASS.

- [ ] **Step 5: Commit**

  Message: "Add chart view math for ticks, crosshair lookup and live upserts"

### Task 3: Session calendar, aggregation and minute store (chart-data)

**Files:**
- Create: `chart-data/src/session.rs`
- Create: `chart-data/src/bars.rs`
- Create: `chart-data/src/live.rs`
- Modify: `chart-data/src/lib.rs` (declare the modules)

**Interfaces:**
- Produces, in `session.rs`:
  - `pub struct TradingDay { pub date: NaiveDate, pub open: DateTime<Utc>, pub close: DateTime<Utc> }` (Clone, Debug, PartialEq)
  - `pub struct SessionCalendar`, with:
    - `new(Vec<TradingDay>) -> Self` (sorts the days)
    - `day_containing(ts) -> Option<&TradingDay>` (`open <= ts < close`)
    - `bucket_start(ts, tf) -> Option<DateTime<Utc>>`
    - `bucket_end(bucket_start, tf) -> DateTime<Utc>` (`min(start + tf, close)`)
    - `latest_session(now) -> Option<&TradingDay>` (the last day with `open <= now`)
    - `next_open(now) -> Option<DateTime<Utc>>`
    - `days_before(day: &TradingDay, n: usize) -> &TradingDay` (the n-th earlier day, clamped to the first)
  - `pub fn sessions_needed(tf: TimeFrame, bars: usize) -> usize` = `ceil(bars / bars_per_session) + 1`
    - bars per session: M1 390, M5 78, M15 26, M30 13, H1 7, H4 2, D1 1
    - W1 and MN1 are unsupported: `bucket_start` returns `None`, and `sessions_needed` returns 0
- Produces, in `bars.rs`:
  - `pub fn aggregate(bars: &[Candle], tf: TimeFrame, cal: &SessionCalendar) -> Vec<Candle>`
  - Input is sorted. Each bar goes into `bucket_start`'s bucket, and `None` bars are dropped.
  - Merging: open from the first bar, high is the max, low is the min, close from the last bar, volume is the sum. The output is stamped with the bucket start.
- Produces, in `live.rs`:
  - `pub struct MinuteStore`, with:
    - `new(session: TradingDay)`
    - `session(&self) -> &TradingDay`
    - `on_trade(&mut self, ts, price: f64, size: f64) -> Option<DateTime<Utc>>`, which returns the minute it changed
    - `upsert_minute(&mut self, bar: Candle) -> bool`
    - `bars(&self) -> Vec<Candle>`: final minutes plus the forming minute, sorted
  - `pub fn bucket_bar(store: &MinuteStore, cal: &SessionCalendar, tf: TimeFrame, minute: DateTime<Utc>) -> Option<Candle>`: the aggregate of the minutes in the bucket containing `minute`
  - `MinuteStore` rules:
    - Trades outside `[session.open, session.close)` are ignored.
    - A trade for a minute older than the forming minute is ignored.
    - When a new minute starts, the previous forming minute moves into the finals provisionally.
    - `upsert_minute` replaces any minute with the same timestamp, and clears the forming bar if it's the same minute.

- [ ] **Step 1: Write failing tests**

  Build days in tests with `new_york_to_utc` from Task 1.

  `session.rs`:
  - `aligns_intraday_buckets_to_930_open`, on 2026-07-01:
    - ts 14:47:31Z: M1 gives 14:47Z
    - ts 14:47Z: M5 and M15 give 14:45Z; M30 and H1 give 14:30Z; H4 and D1 give 13:30Z
  - `last_hour_bar_is_short`:
    - `bucket_start(19:45Z,H1) == 19:30Z` and `bucket_end(19:30Z,H1) == 20:00Z`
    - `bucket_start(19:00Z,H4) == 17:30Z` and `bucket_end(17:30Z,H4) == 20:00Z`
  - `dst_changes_shift_utc_open`: the opens of 2026-03-06, 03-09, 10-30 and 11-02 are 14:30Z, 13:30Z, 13:30Z and 14:30Z, and `bucket_start(open + 1min, H1) == open`
  - `early_close_day_ends_at_1300`, on 2026-11-27 (close 18:00Z):
    - `bucket_start(17:45Z,H1) == 17:30Z` and `bucket_end == 18:00Z`
    - `bucket_start(18:30Z,M1) == None`
  - `outside_session_is_none`: 2026-07-01 13:00Z, 2026-07-01 20:00Z, and Saturday 2026-07-04 15:00Z all give `None`
  - `latest_session_and_next_open`: with days [11-27 early close, 11-30, 12-01]:
    - now Sat 2026-11-28 15:00Z: latest is 11-27, and next_open is 2026-11-30 14:30Z
    - now 2026-11-30 15:00Z: next_open is 2026-12-01 14:30Z
  - `sessions_needed_values`: M1 gives 4, H1 gives 144, D1 gives 1001

  `bars.rs`:
  - `aggregates_minutes_into_5m`: ten 1m bars from 13:30Z with o=100+i, h=o+0.5, l=o−0.5, c=o+0.25, v=10
    - result: 2 bars at 13:30Z and 13:35Z
    - first bar: o 100, h 104.5, l 99.5, c 104.25, v 50
  - `aggregates_30m_into_hour_aligned_to_open`: 13 bars from 13:30Z to 19:30Z on 2026-07-01 give 7 H1 bars at 13:30Z, 14:30Z, …, 19:30Z. The last comes from one input bar.
  - `drops_out_of_session_bars`: 30m bars at 12:00Z, 13:30Z and 20:30Z give 1 bar, at 13:30Z
  - `daily_from_30m_sums_session`: the 13 bars give one D1 bar at 13:30Z with the summed volume, the first open and the last close

  `live.rs` (session 2026-07-01):
  - `trades_build_forming_minute`: trades at 14:00:05 (100, 10), 14:00:20 (101, 5) and 14:00:40 (99.5, 1) give one bar at 14:00Z: o 100, h 101, l 99.5, c 99.5, v 16
  - `new_minute_keeps_previous_forming_bar`: a further trade at 14:01:02 gives `bars().len() == 2`
  - `final_minute_bar_replaces_trade_built_bar`: `upsert_minute(14:00Z o100 h101.2 l99.4 c99.6 v20)` makes `bars()[0]` equal that bar
  - `ignores_out_of_session_trades`: a trade at 12:15Z returns `None`, and `bars()` stays empty
  - `backfill_inserts_in_order`: upsert 13:31Z, then 13:30Z, gives timestamps `[13:30Z, 13:31Z]`
  - `bucket_bar_combines_finished_and_forming`: final minutes 14:30–14:44 (v=10 each) plus a forming 14:45 trade (c=101, v=5) give `bucket_bar(H1, 14:45Z)` with ts 14:30Z, v 155, c 101

- [ ] **Step 2: Run and confirm they fail**

  Run `cargo test -p chart-data`. Expected: compile errors for the missing items.

- [ ] **Step 3: Implement**

  - **`bucket_start`:** for intraday, `open + floor((ts-open)/tf_secs)*tf_secs`. For D1, `open`.
  - **`MinuteStore` internals:** a `BTreeMap<DateTime<Utc>, Candle>` for final minutes, plus `Option<Candle>` for the forming minute.

- [ ] **Step 4: Run and confirm they pass**

  Run `cargo test -p chart-data`. Expected: PASS, including the existing generator test.

- [ ] **Step 5: Commit**

  Message: "Add New York session calendar, bar aggregation and minute store"

### Task 4: Provider trait and Alpaca REST client (chart-data)

**Files:**
- Modify: `chart-data/Cargo.toml`:
  - add feature `alpaca = ["tokio", "reqwest", "tokio-tungstenite"]` to `default`
  - change `tokio-tungstenite = { version = "0.30", features = ["native-tls"], optional = true }`
  - remove the direct `tungstenite` dependency
  - add `futures-util = "0.3"`
- Modify: `chart-data/src/lib.rs`: replace the unused sync `DataProvider` trait with `MarketDataProvider`, `FeedRole` and `LiveEvent`. Gate `pub mod alpaca;` behind `#[cfg(feature = "alpaca")]`.
- Create: `chart-data/src/alpaca/mod.rs`
- Create: `chart-data/src/alpaca/rest.rs`
- Create: `chart-data/src/alpaca/fixtures/bars_page.json`
- Create: `chart-data/src/alpaca/fixtures/calendar.json`

**Interfaces:**
- Produces, in `lib.rs`:
  - `pub enum FeedRole { History, Live }`
  - `pub enum LiveEvent { Connected, Disconnected, Fatal(String), Trade { ts: DateTime<Utc>, price: f64, size: f64 }, MinuteBar(Candle) }`
  - The trait:

    ```rust
    pub trait MarketDataProvider: Send + Sync + 'static {
        fn bars(&self, symbol: &str, tf: TimeFrame, start: DateTime<Utc>, role: FeedRole)
            -> impl Future<Output = ChartResult<Vec<Candle>>> + Send;
        fn calendar(&self, start: NaiveDate, end: NaiveDate)
            -> impl Future<Output = ChartResult<Vec<TradingDay>>> + Send;
        fn live(&self, symbol: &str) -> tokio::sync::mpsc::Receiver<LiveEvent>; // spawns its own task
    }
    ```
- Produces, in `alpaca`:
  - `pub enum Feed { Iex, Sip }` (serde lowercase, with `as_str()`)
  - `pub struct AlpacaCredentials { pub key_id: String, pub secret: String }` with a manual `Debug` that prints `AlpacaCredentials { .. }`
  - `pub fn alpaca_timeframe(tf) -> &'static str`
  - `pub fn bars_query(symbol, tf, start, feed, page_token: Option<&str>) -> Vec<(&'static str, String)>`
  - `pub fn parse_bars_page(json: &str, symbol: &str) -> ChartResult<(Vec<Candle>, Option<String>)>`
  - `pub fn parse_calendar(json: &str) -> ChartResult<Vec<TradingDay>>`
  - `pub struct AlpacaRest`, with:
    - `new(creds, paper: bool)`
    - `async fn bars(..)`, which follows `next_page_token` until it is null
    - `async fn calendar(..)`
  - `pub struct AlpacaProvider { rest, history_feed: Feed, live_feed: Feed, test_stream: bool }`, which implements `MarketDataProvider`. `live()` is finished in Task 5. Until then, it returns a receiver that closes immediately.
- Values pinned from Alpaca's docs:
  - **Data host:** `https://data.alpaca.markets`, path `/v2/stocks/bars`
  - **Headers:** `APCA-API-KEY-ID` and `APCA-API-SECRET-KEY`
  - **Trading host (calendar):** `https://paper-api.alpaca.markets` if `paper`, else `https://api.alpaca.markets`, path `/v2/calendar`
  - **Query:** `symbols`, `timeframe`, `start` (RFC 3339), `limit=10000`, `feed`, `adjustment=split`, `sort=asc`, and optional `page_token`
  - **No `end` parameter:** the API then returns the latest data the plan allows.

- [ ] **Step 1: Write the fixture files**

  - **`bars_page.json`:** the documented response shape: `{"bars":{"SPY":[{"c":589.2,"h":589.3,"l":589.1,"n":65,"o":589.15,"t":"2026-07-01T13:30:00Z","v":1118,"vw":589.2}]},"next_page_token":"abc"}`
  - **`calendar.json`:** `[{"date":"2026-11-27","open":"09:30","close":"13:00","session_open":"0400","session_close":"2000","settlement_date":"2026-11-30"}]`
  - The calendar shape is unverified, because the docs page returned 404. Task 10 replaces it with a recorded response.

- [ ] **Step 2: Write failing tests**

  - `parses_bars_page`: one candle with o 589.15, h 589.3, l 589.1, c 589.2, v 1118, at 2026-07-01T13:30:00Z, and token `Some("abc")`
  - `parses_last_page`: `{"bars":{},"next_page_token":null}` gives an empty list and `None`
  - `parses_calendar_with_early_close`: gives `TradingDay{date: 2026-11-27, open: 14:30Z, close: 18:00Z}`
  - `timeframe_strings`:
    - M1 gives `1Min`, M5 `5Min`, M15 `15Min`, M30 `30Min`, H1 `1Hour`, D1 `1Day`
  - `bars_query_pins_spec_values`: for `("SPY", M30, 2026-07-01T13:30:00Z, Iex, None)`, the query:
    - contains `("symbols","SPY")`, `("timeframe","30Min")`, `("start","2026-07-01T13:30:00Z")`, `("limit","10000")`, `("feed","iex")`, `("adjustment","split")` and `("sort","asc")`
    - has no `end` key
    - gains `("page_token","abc")` when a token is passed
  - `credentials_debug_hides_secret`: `format!("{:?}", creds)` contains neither the key ID nor the secret

- [ ] **Step 3: Run and confirm they fail**

  Run `cargo test -p chart-data alpaca`. Expected: FAIL.

- [ ] **Step 4: Implement**

  The rest is specified by the Interfaces block and the tests.

- [ ] **Step 5: Run and confirm they pass**

  Run `cargo test -p chart-data`. Expected: PASS.

- [ ] **Step 6: Commit**

  Message: "Add market data provider trait and Alpaca REST client"

### Task 5: Alpaca live stream with reconnect (chart-data)

**Files:**
- Create: `chart-data/src/alpaca/stream.rs`
- Modify: `chart-data/src/alpaca/mod.rs` (finish `AlpacaProvider::live`)

**Interfaces:**
- Consumes: `LiveEvent` and `AlpacaCredentials` (Task 4).
- Produces:
  - `pub enum StreamTarget { Iex, Sip, Test }`
  - `pub fn stream_url(t) -> &'static str`:
    - `wss://stream.data.alpaca.markets/v2/iex`
    - `wss://stream.data.alpaca.markets/v2/sip`
    - `wss://stream.data.alpaca.markets/v2/test`
  - `pub const TEST_SYMBOL: &str = "FAKEPACA"`
  - `pub enum StreamEvent { Authenticated, Trade { ts, price, size }, Bar(Candle), UpdatedBar(Candle), Error { code: u16, message: String } }`
  - `pub fn parse_stream_message(text: &str) -> ChartResult<Vec<StreamEvent>>`. Every message is a JSON array. It ignores `{"T":"success","msg":"connected"}`, `subscription`, and unknown `T` values.
  - `pub fn auth_message(&AlpacaCredentials) -> String`
  - `pub fn subscribe_message(symbol) -> String`
  - `pub fn is_fatal(code: u16) -> bool`: true for 402, 405, 406, 409 and 410
  - `pub fn backoff_delay(attempt: u32) -> Duration`: 1, 2, 4, 8 and 16 seconds, then 30 seconds from then on
  - `pub async fn run_stream(url: String, creds: AlpacaCredentials, symbol: String, tx: mpsc::Sender<LiveEvent>, backoff: fn(u32) -> Duration)`
- `run_stream` behavior:
  1. Connect and send auth. On `Authenticated`, send the subscribe message, emit `Connected`, and reset `attempt`.
  2. `Trade` becomes `LiveEvent::Trade`. `Bar` and `UpdatedBar` become `MinuteBar`.
  3. A fatal error emits `Fatal(message)` and returns.
  4. A non-fatal error, a close, or an I/O failure emits `Disconnected`, sleeps `backoff(attempt)`, and retries.
  5. It returns when `tx` is closed.
  6. It never logs `creds`.
- `AlpacaProvider::live`:
  - spawns `run_stream` with `backoff_delay`
  - uses `StreamTarget::Test` and `TEST_SYMBOL` when `test_stream` is true
  - otherwise uses the target matching `live_feed`

- [ ] **Step 1: Write failing tests**

  - `parses_trade_and_bar_batch`: `[{"T":"t","i":96921,"S":"SPY","x":"V","p":589.12,"s":100,"t":"2026-07-01T14:00:05.123456789Z","c":["@"],"z":"B"},{"T":"b","S":"SPY","o":588.9,"h":589.2,"l":588.8,"c":589.1,"v":49378,"n":461,"vw":589.0,"t":"2026-07-01T13:59:00Z"}]` gives `[Trade{price:589.12,size:100.0,..}, Bar(..)]`
  - `parses_updated_bar`: the same bar with `"T":"u"` gives `UpdatedBar`
  - `parses_auth_and_errors`:
    - `[{"T":"success","msg":"connected"}]` gives `[]`
    - `[{"T":"success","msg":"authenticated"}]` gives `[Authenticated]`
    - `[{"T":"error","code":406,"msg":"connection limit exceeded"}]` gives `[Error{code:406, message:"connection limit exceeded"}]`
  - `messages_match_alpaca_protocol`, compared as `serde_json::Value`:
    - auth is `{"action":"auth","key":"K","secret":"S"}`
    - subscribe is `{"action":"subscribe","trades":["SPY"],"bars":["SPY"],"updatedBars":["SPY"]}`
  - `fatal_codes`: 402, 405, 406, 409 and 410 are fatal; 407 and 500 are not
  - `backoff_schedule`: 0 gives 1s, 1 gives 2s, 4 gives 16s, 5 gives 30s, 10 gives 30s
  - `reconnects_after_server_closes` (`#[tokio::test]`): a `tokio_tungstenite::accept_async` server on `127.0.0.1:0`:
    - sends `connected`, reads auth, sends `authenticated`, reads subscribe, sends one trade batch, then closes
    - on the second accept, repeats the handshake and stays open
    - `run_stream` runs with `|_| Duration::from_millis(10)`
    - received events in order: `Connected, Trade, Disconnected, Connected`
  - `stops_on_fatal_error`: the server answers auth with `[{"T":"error","code":402,"msg":"auth failed"}]`. Events are `[Fatal("auth failed")]`, the task finishes, and there's no second accept within 200 ms.

- [ ] **Step 2: Run and confirm they fail**

  Run `cargo test -p chart-data stream`. Expected: FAIL.

- [ ] **Step 3: Implement**

  The rest is specified by the Interfaces block and the tests.

- [ ] **Step 4: Run and confirm they pass**

  Run `cargo test -p chart-data`. Expected: PASS.

- [ ] **Step 5: Commit**

  Message: "Add Alpaca live stream client with backoff and fatal-error handling"

### Task 6: chart-server crate and config

**Files:**
- Modify: `Cargo.toml` (add `"chart-server"` to `members`)
- Create: `chart-server/Cargo.toml`:
  - dependencies:
    - chart-common and chart-data (by path)
    - `tokio` with `full`
    - `axum = { version = "0.8", features = ["ws"] }`
    - `tower-http` with `fs`. Use the version that shares axum 0.8's `tower`; check with `cargo tree -p chart-server -i tower`.
    - `futures-util = "0.3"`, `serde`, `toml = "1"`, `open = "5"`, `chrono`
  - dev-dependencies: `tokio-tungstenite = "0.30"`, `tempfile = "3"`
- Create: `chart-server/src/main.rs` (just loads config in this task)
- Create: `chart-server/src/config.rs`
- Create: `config.example.toml` (repo root, placeholder values, with comments)

**Interfaces:**
- Consumes: `Feed` (Task 4).
- Produces:
  - `pub struct Config { pub alpaca: AlpacaSection, pub server: ServerSection }`
  - `pub struct AlpacaSection { pub key_id: String, pub secret_key: String, pub paper: bool, pub history_feed: Feed, pub live_feed: Feed, pub test_stream: bool }`
    - defaults: `paper = true`, both feeds `iex`, `test_stream = false`
  - `pub struct ServerSection { pub port: u16, pub history_bars: usize, pub dist_dir: PathBuf }`
    - defaults: `8787`, `1000`, `"chart-web/dist"`
  - `pub fn parse_config(toml_text: Option<&str>, env: &dyn Fn(&str) -> Option<String>) -> ChartResult<Config>`
- Config rules:
  - `APCA_API_KEY_ID` and `APCA_API_SECRET_KEY` from `env` override the file.
  - `Debug` on `AlpacaSection` prints neither the key nor the secret.

- [ ] **Step 1: Write failing tests**

  - `defaults_apply_when_only_keys_given`: a file with just `key_id`/`secret_key` gives port 8787, history_bars 1000, iex/iex, `paper`, and no test stream
  - `env_overrides_file_keys`
  - `missing_key_is_an_error`: `parse_config(None, &|_| None)` gives an `Err` whose text mentions both `config.local.toml` and `APCA_API_KEY_ID`
  - `config_debug_hides_secrets`
  - `rejects_unknown_feed`: `history_feed = "xyz"` gives `Err`

- [ ] **Step 2: Run and confirm they fail**

  Run `cargo test -p chart-server`. Expected: FAIL.

- [ ] **Step 3: Implement**

  - `config.rs` as specified above.
  - `config.example.toml` mirrors every key, with placeholder values.

- [ ] **Step 4: Run and confirm they pass**

  Run `cargo test -p chart-server`. Expected: PASS.

  Also run `cargo tree -p chart-server -i eframe`. Expected: the package is not found, proving chart-server doesn't pull in eframe.

- [ ] **Step 5: Commit**

  Message: "Add chart-server crate with local Alpaca config"

### Task 7: Hub — one source of truth for bars and status (chart-server)

**Files:**
- Create: `chart-server/src/hub.rs`
- Create: `chart-server/src/fake.rs` (`#[cfg(test)]` `FakeProvider`, which records `bars` calls and returns canned data)

**Interfaces:**
- Consumes: `MarketDataProvider`, `FeedRole`, `LiveEvent`, `SessionCalendar`, `sessions_needed`, `aggregate`, `MinuteStore`, `bucket_bar`, `FeedStatus`, `FeedLabel`.
- Produces:
  - `pub enum HubUpdate { Minute(DateTime<Utc>), Status(FeedStatus) }`
  - `pub struct Hub<P>`, with:
    - `pub async fn new(provider: P, symbol: String, label: FeedLabel, history_bars: usize, now: DateTime<Utc>) -> ChartResult<Arc<Self>>`
    - `pub async fn history(&self, tf) -> ChartResult<Vec<Candle>>`
    - `pub fn bucket_bar(&self, tf, minute) -> Option<Candle>`
    - `pub fn status(&self, now) -> FeedStatus`
    - `pub fn subscribe_updates(&self) -> broadcast::Receiver<HubUpdate>`
    - `pub fn on_live_event(&self, ev: LiveEvent)`
    - `pub async fn fill_gaps(&self)`
    - `pub fn tick(&self, now)`
- Rules:
  - **Locking:** state is in a `std::sync::Mutex`. Never hold it across `.await`.
  - **Status:**
    - `Fatal` beats everything.
    - Otherwise, not connected gives `Reconnecting`.
    - Otherwise, outside a session gives `MarketClosed{next_open}`.
    - Otherwise, `Live{label}`.
- Algorithm (the parts the signatures don't settle):

```
new:
  fetch calendar from now-5y to now+30d
  latest = cal.latest_session(now)
  store = MinuteStore::new(latest)
  seed the store from provider.bars(symbol, M1, latest.open, Live)
  settled_until = last seeded minute + 1min, or latest.open if none

history(tf):
  if cache lacks tf:
    start = cal.days_before(latest, sessions_needed(tf, history_bars)).open
    src = tf if tf <= M30, else M30
    raw = provider.bars(symbol, src, start, History)
    cache[tf] = aggregate(raw where ts < latest.open, tf, cal)
  return cache[tf] ++ aggregate(store.bars(), tf, cal)

on_live_event:
  Trade           -> store.on_trade, then broadcast Minute(m) if changed
  MinuteBar       -> store.upsert_minute, then broadcast Minute(bar.ts)
  Connected,
  Disconnected,
  Fatal           -> update state, then broadcast Status(status(now))

fill_gaps:
  bars = provider.bars(symbol, M1, settled_until, Live)
  upsert each bar and broadcast Minute
  if any bars: settled_until = last ts + 1min

tick(now):
  if cal.latest_session(now) is a different day than the store's:
    append aggregate(store.bars(), tf) to every cached tf
    replace the store with MinuteStore::new(new session)
    settled_until = new open
  if status(now) differs from the last broadcast status: broadcast it
```

- [ ] **Step 1: Write failing tests**

  All use `FakeProvider` with calendar days 2026-06-29, 06-30, 07-01, 07-02 and 07-06.

  - `history_combines_prior_sessions_and_store`:
    - now 2026-07-01 15:00Z; the fake returns 30m bars for 06-29 and 06-30 (13 each), and seeded minutes 13:30–14:44 on 07-01
    - `history(H1)` has 16 bars: 7 + 7 + the 13:30Z and 14:30Z bars of 07-01. The last is at 14:30Z.
  - `history_requests_use_source_timeframes`: the recorded calls are:
    - `(M1, 07-01 13:30Z, Live)` from `new`
    - `(M5, _, History)` from `history(M5)`
    - `(M30, _, History)` from `history(H1)`
  - `market_closed_on_weekend`:
    - now Sat 2026-07-04 15:00Z, then `on_live_event(Connected)`
    - `status == MarketClosed{next_open: 2026-07-06T13:30:00Z}`
    - `history(M5)` is `Ok`, with no panic on an empty store
  - `status_follows_connection_events`, in session:
    - `Connected` gives `Live{Iex}`
    - `Disconnected` gives `Reconnecting`
    - `Fatal("auth failed")` gives `Error{"auth failed"}`, and it stays an error after a later `Connected`
  - `trade_broadcasts_changed_minute`:
    - a `Trade` at 14:45:10Z makes the receiver get `Minute(14:45Z)`
    - `bucket_bar(H1, 14:45Z)` then has ts 14:30Z
  - `fill_gaps_upserts_and_is_idempotent`:
    - the fake returns M1 bars 14:30–14:44 for the first Live call after seeding stops at 14:29
    - after `fill_gaps`, the store contains them and 15 `Minute` updates were sent
    - a second `fill_gaps` asks for `start == 14:45Z`, and the fake returns `[]`; the store length is unchanged
  - `tick_rolls_to_new_session_at_open`:
    - created on Thu 2026-07-02 at 21:00Z; `history(H1)` is cached
    - `tick(2026-07-06T13:31:00Z)` makes the store's session 07-06, and the cached H1 now ends with 07-02's 15:30 bar (19:30Z)
    - the next `fill_gaps` asks for `start == 2026-07-06T13:30:00Z`
  - `tick_broadcasts_status_change_at_close`: connected; `tick(19:59Z)` sends nothing new, and `tick(20:00Z)` broadcasts `MarketClosed`

- [ ] **Step 2: Run and confirm they fail**

  Run `cargo test -p chart-server hub`. Expected: FAIL.

- [ ] **Step 3: Implement**

  Follow the algorithm above.

- [ ] **Step 4: Run and confirm they pass**

  Run `cargo test -p chart-server`. Expected: PASS.

- [ ] **Step 5: Commit**

  Message: "Add hub that builds session-aligned SPY bars and feed status"

### Task 8: Local HTTP/WebSocket server and main wiring (chart-server)

**Files:**
- Create: `chart-server/src/server.rs`
- Modify: `chart-server/src/main.rs`

**Interfaces:**
- Consumes: `Hub`, `HubUpdate`, `ClientMessage`, `ServerMessage`, and `Config` (Tasks 6–7).
- Produces:
  - `pub fn allowed_origins(port: u16) -> Vec<String>`: `http://127.0.0.1:{port}`, `http://localhost:{port}`, `http://127.0.0.1:8080` and `http://localhost:8080`
  - `pub fn router<P: MarketDataProvider>(hub: Arc<Hub<P>>, dist_dir: PathBuf, allowed: Vec<String>) -> axum::Router`, which serves `GET /ws` and a `ServeDir(dist_dir)` fallback
- `/ws` connection behavior:
  1. Reject a present but unlisted `Origin` with 403.
  2. Wait for `Subscribe`, then send `Status`, then `History`.
  3. Loop on `select!` over three sources:
     - **Hub updates:**
       - `Minute(m)`: add the bucket of `m` for the current tf to a pending set.
       - `Status`: send it now.
     - **Client messages:** a new `Subscribe` sends the new `History` and clears the pending set.
     - **A 100 ms interval:** flush the pending set as `Bar` messages from `hub.bucket_bar`.
  4. A lagged broadcast receiver means: resend the full `History`.
- `main` behavior:
  - flags: `--config <path>` (default `config.local.toml`) and `--no-open`
  - builds an `AlpacaProvider` from the config, then calls `Hub::new(.., Utc::now())`
  - on error, prints `Error: {e}` (never the config) and exits 1
  - spawns:
    - a forwarder from `provider.live(symbol)` to `hub.on_live_event`
    - `fill_gaps` every 60 s
    - `tick(Utc::now())` every 5 s
  - binds `127.0.0.1:{port}` and prints `ChartByMe live data at http://127.0.0.1:{port}/`
  - if `dist_dir/index.html` is missing, prints `Run trunk build --release in chart-web first`
  - opens the browser with `open::that` unless `--no-open`
  - symbol: `"SPY"`
  - label: `Test` if `test_stream`; else `Sip` if `live_feed == Sip`; else `Iex`

- [ ] **Step 1: Write failing tests**

  `#[tokio::test]`, binding `127.0.0.1:0`, with a `FakeProvider` hub set up as in Task 7, and a tempdir `dist` with `index.html` containing `ok`.

  - `subscribe_returns_status_then_history`: sending `Subscribe{SPY,H1}` makes the first message `Status` and the second `History{H1, 16 candles}`
  - `live_trade_reaches_client_as_bar`: after subscribing, `hub.on_live_event(Trade at 14:45:10Z)` makes the client receive `Bar{H1, ts 14:30Z}` within 500 ms
  - `forming_updates_are_throttled`: 50 trades in one minute, sent back to back, give ≤ 2 `Bar` messages within 150 ms. The last one's close equals the last trade's price.
  - `rejects_foreign_origin`:
    - a handshake with `Origin: https://evil.example` gets HTTP 403
    - a handshake with `Origin: http://localhost:8080` upgrades
  - `serves_dist_index`: `GET /` returns `ok`

- [ ] **Step 2: Run and confirm they fail**

  Run `cargo test -p chart-server server`. Expected: FAIL.

- [ ] **Step 3: Implement**

  `server.rs` first, then the `main` wiring.

- [ ] **Step 4: Run tests and a build**

  Run `cargo test -p chart-server && cargo build -p chart-server`. Expected: PASS, and the build succeeds.

  Do **not** run the binary. That's a (c) action.

- [ ] **Step 5: Commit**

  Message: "Serve chart-web and live bars from chart-server on localhost"

### Task 9: Live feed in the web app (chart-web)

**Files:**
- Modify: `chart-web/Cargo.toml` (add `ewebsock = "0.8"`; add `"Location"` to the `web-sys` features)
- Create: `chart-web/src/feed.rs`
- Modify: `chart-web/src/lib.rs`

**Interfaces:**
- Consumes:
  - `ClientMessage`, `ServerMessage`, `FeedStatus` and `format_new_york` (Task 1)
  - `chart_common::view::{price_ticks, candle_at_x, follow_start, upsert_candle}` (Task 2)
- Produces:
  - `pub struct LiveFeed`, with:
    - `pub fn connect(ctx: &egui::Context) -> Option<LiveFeed>`, using `ewebsock::connect_with_wakeup`. The wakeup calls `ctx.request_repaint()`.
    - `pub fn subscribe(&mut self, tf: TimeFrame)`
    - `pub fn poll(&mut self) -> (Vec<ServerMessage>, bool /*closed*/)`
  - `fn ws_url() -> Option<String>`: `ws://` or `wss://` (matching `location.protocol`) + `location.host` + `/ws`
- `lib.rs` changes:
  1. **Startup:** set `config.timeframe = TimeFrame::M1`, the owner's main view. `data` starts empty, with `feed = LiveFeed::connect` and `following = true`. On every `ewebsock::WsEvent::Opened`, including after reconnects, send `subscribe(config.timeframe)`.
  2. **Each frame:**
     - poll the feed, and apply only messages whose `timeframe()` is `None` or equals `config.timeframe`
     - `History`: replace the data
     - `Bar`: `upsert_candle`
     - while `following`, set `view.start_index = follow_start(data.len(), view.visible_candles)`
     - if the feed is closed: show `Reconnecting…`, and retry `connect` every 2 s, using `ctx.input(|i| i.time)`
  3. **Timeframe change:** comparing the ComboBox value before and after (~lines 400–410) shows a change. Then clear the data and call `subscribe(new)`.
  4. **Symbol:** replace the toolbar text box (line 395) with the label `SPY`.
  5. **Status:** the right side of the top menu bar (~line 384) shows `status.text()`. Before any status arrives, it shows `Reconnecting…`. In sample mode, it shows `Sample data (offline)`.
  6. **Following:**
     - dragging (~line 572) sets `following = false`
     - a `Jump to live` toolbar button, shown while not following, sets it back to true
     - zoom keeps following if it was on
  7. **Crosshair (~lines 544–552):** replace the lookup with `candle_at_x((pos.x - chart_rect.left()) / chart_rect.width(), start_index, visible_candles, data.len())`.
  8. **Tooltip:** the first line is `format_new_york(candle.timestamp, config.timeframe)`.
  9. **Price axis (~line 154):** ticks come from `price_ticks(min, max, 8)`, with labels as `format!("{:.2}", p)`.
  10. **Zoom clamp (~line 588):** `.min(self.data.len().max(10))`, so an empty chart can't zoom to 0 visible candles.
  11. **Sample menu items:** keep them. Choosing one drops the feed (`feed = None`, `following = false`).

- [ ] **Step 1: Build**

  Run `cd chart-web && trunk build`.

  chart-web can't run native unit tests: `eframe::WebRunner` is wasm-only, and its logic lives in the already-tested chart-common functions.

  Expected: `✅ success`, with no errors.

- [ ] **Step 2: Commit**

  Message: "Connect chart-web to live bars from chart-server"

### Task 10: Run wiring, docs, release build and live verification

**Files:**
- Modify: `chart-web/Trunk.toml`: add

  ```toml
  [[proxy]]
  backend = "ws://127.0.0.1:8787/ws"
  ws = true
  ```
- Modify: `CLAUDE.md`:
  - **Commands:** `cargo test -p chart-server`; the daily-use and development run steps from the spec's "Running it"; the `config.local.toml` setup
  - **Architecture:** the chart-server pieces, the hub's bar-building and the free-plan 15-minute gap filler
  - **Remove:** the "release build not verified" note, once Step 1 passes
- Replace: `chart-data/src/alpaca/fixtures/calendar.json` and `bars_page.json` with recorded responses (Step 3)

- [ ] **Step 1: Release build**

  Run `cd chart-web && trunk build --release`. Expected: `✅ success`.

- [ ] **Step 2: (c) Ask the owner, then use the test stream**

  The owner:
  1. copies `config.example.toml` to `config.local.toml`
  2. fills in their key and sets `test_stream = true`
  3. approves the run

  Then run `cargo run -p chart-server --release`.

  Expected:
  - the terminal prints the URL, and the default browser opens
  - the status shows `Live (TEST stream)`
  - the candles move

  Then stop the helper. Expected: the browser shows `Reconnecting…`. Restart the helper, and the browser recovers by itself.

- [ ] **Step 3: (c) Record fixtures, with the owner's approval**

  The owner exports `APCA_API_KEY_ID` and `APCA_API_SECRET_KEY` in their shell and runs these commands with the `!` prefix:
  - `curl -s -H "APCA-API-KEY-ID: $APCA_API_KEY_ID" -H "APCA-API-SECRET-KEY: $APCA_API_SECRET_KEY" "https://paper-api.alpaca.markets/v2/calendar?start=2026-11-20&end=2026-12-02"`
  - the matching `data.alpaca.markets/v2/stocks/bars?symbols=SPY&timeframe=30Min&start=…&limit=3&feed=iex&adjustment=split` request

  Save the bodies, which contain no key, over the fixtures.

  Run `cargo test -p chart-data alpaca`. If a parser fails, fix the parser to match the real shape. Don't edit the fixture.

- [ ] **Step 4: (c) Market-hours check, with the owner's approval**

  Set `test_stream = false`, and check the spec's "Success looks like" list during New York market hours:
  - SPY 1m shows history, with the candle moving
  - `Live (IEX feed)` appears
  - 1h bars start at 9:30, 10:30, …
  - after hours, it shows `Market closed`
  - Wi-Fi off gives `Reconnecting…`, then recovery with no gaps (once 15 min have passed on the free plan)

- [ ] **Step 5: Commit**

  Message: "Add Trunk proxy, recorded Alpaca fixtures and live-data docs"
