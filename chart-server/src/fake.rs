//! In-memory `MarketDataProvider` for tests.

use chart_common::{new_york_to_utc, Candle, ChartResult, TimeFrame};
use chart_data::session::TradingDay;
use chart_data::{FeedRole, LiveEvent, MarketDataProvider};
use chrono::{DateTime, Duration, NaiveDate, NaiveTime, TimeZone, Utc};
use std::collections::HashMap;
use std::sync::Mutex;
use tokio::sync::mpsc;

pub type Call = (TimeFrame, DateTime<Utc>, FeedRole);

#[derive(Default)]
pub struct FakeProvider {
    pub days: Vec<TradingDay>,
    /// Bars served for `FeedRole::History`, per requested timeframe.
    pub history: HashMap<TimeFrame, Vec<Candle>>,
    /// One-minute bars served for `FeedRole::Live` (seed and gap filler).
    pub live_minutes: Mutex<Vec<Candle>>,
    /// Like a plan without real-time history: `Live` requests starting after
    /// this time fail.
    pub live_rejects_start_after: Option<DateTime<Utc>>,
    /// The next this-many `History` requests fail, like a network blip.
    pub history_failures: Mutex<u32>,
    pub calls: Mutex<Vec<Call>>,
}

impl MarketDataProvider for FakeProvider {
    async fn bars(
        &self,
        _symbol: &str,
        tf: TimeFrame,
        start: DateTime<Utc>,
        role: FeedRole,
    ) -> ChartResult<Vec<Candle>> {
        // Like a real request, give other tasks a chance to run meanwhile.
        tokio::task::yield_now().await;
        self.calls.lock().unwrap().push((tf, start, role));
        if role == FeedRole::Live && self.live_rejects_start_after.is_some_and(|limit| start > limit) {
            return Err(chart_common::ChartError::DataSource("recent data not permitted".into()));
        }
        if role == FeedRole::History {
            let mut failures = self.history_failures.lock().unwrap();
            if *failures > 0 {
                *failures -= 1;
                return Err(chart_common::ChartError::DataSource("history unavailable".into()));
            }
        }
        let source = match role {
            FeedRole::History => self.history.get(&tf).cloned().unwrap_or_default(),
            FeedRole::Live => self.live_minutes.lock().unwrap().clone(),
        };
        Ok(source.into_iter().filter(|c| c.timestamp >= start).collect())
    }

    async fn calendar(&self, start: NaiveDate, end: NaiveDate) -> ChartResult<Vec<TradingDay>> {
        Ok(self
            .days
            .iter()
            .filter(|d| d.date >= start && d.date <= end)
            .cloned()
            .collect())
    }

    fn live(&self, _symbol: &str) -> mpsc::Receiver<LiveEvent> {
        mpsc::channel(1).1
    }
}

pub fn utc(y: i32, m: u32, d: u32, h: u32, min: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(y, m, d, h, min, 0).unwrap()
}

pub fn trading_day(y: i32, m: u32, d: u32) -> TradingDay {
    let date = NaiveDate::from_ymd_opt(y, m, d).unwrap();
    TradingDay {
        date,
        open: new_york_to_utc(date, NaiveTime::from_hms_opt(9, 30, 0).unwrap()),
        close: new_york_to_utc(date, NaiveTime::from_hms_opt(16, 0, 0).unwrap()),
    }
}

/// Mon 2026-06-29 .. Mon 2026-07-06 (07-03 is the Independence Day holiday).
pub fn summer_days() -> Vec<TradingDay> {
    vec![
        trading_day(2026, 6, 29),
        trading_day(2026, 6, 30),
        trading_day(2026, 7, 1),
        trading_day(2026, 7, 2),
        trading_day(2026, 7, 6),
    ]
}

pub fn flat(ts: DateTime<Utc>, price: f64, volume: f64) -> Candle {
    Candle {
        timestamp: ts,
        open: price,
        high: price,
        low: price,
        close: price,
        volume,
    }
}

/// `count` bars of `step` minutes starting at `start`.
pub fn run(start: DateTime<Utc>, step: i64, count: i64) -> Vec<Candle> {
    (0..count)
        .map(|i| flat(start + Duration::minutes(step * i), 100.0 + i as f64 * 0.01, 10.0))
        .collect()
}

/// Prior sessions 06-29 and 06-30 as 30m bars (plus one 07-01 bar that must
/// be ignored), and 07-01 seeded with 1m bars 13:30–14:44.
pub fn provider_on_july_1() -> FakeProvider {
    let mut thirty = run(utc(2026, 6, 29, 13, 30), 30, 13);
    thirty.extend(run(utc(2026, 6, 30, 13, 30), 30, 13));
    thirty.extend(run(utc(2026, 7, 1, 13, 30), 30, 1));
    FakeProvider {
        days: summer_days(),
        history: HashMap::from([(TimeFrame::M30, thirty)]),
        live_minutes: Mutex::new(run(utc(2026, 7, 1, 13, 30), 1, 75)),
        ..Default::default()
    }
}
