//! Live minute bars for the latest session.
//!
//! Final minute bars (from the stream's minute bars or REST backfill) are the
//! source of truth; the current minute is built from trades until its final
//! bar arrives and replaces it.

use crate::bars::aggregate;
use crate::session::{SessionCalendar, TradingDay};
use chart_common::view::upsert_candle;
use chart_common::{Candle, TimeFrame};
use chrono::{DateTime, Duration, DurationRound, Utc};
use std::collections::BTreeMap;

pub struct MinuteStore {
    session: TradingDay,
    finals: BTreeMap<DateTime<Utc>, Candle>,
    forming: Option<Candle>,
}

impl MinuteStore {
    pub fn new(session: TradingDay) -> Self {
        Self {
            session,
            finals: BTreeMap::new(),
            forming: None,
        }
    }

    pub fn session(&self) -> &TradingDay {
        &self.session
    }

    fn in_session(&self, ts: DateTime<Utc>) -> bool {
        ts >= self.session.open && ts < self.session.close
    }

    /// Applies one trade; returns the minute it changed, if any.
    pub fn on_trade(&mut self, ts: DateTime<Utc>, price: f64, size: f64) -> Option<DateTime<Utc>> {
        if !self.in_session(ts) {
            return None;
        }
        let minute = ts.duration_trunc(Duration::minutes(1)).ok()?;
        if let Some(forming) = self.forming.as_mut() {
            if forming.timestamp == minute {
                forming.high = forming.high.max(price);
                forming.low = forming.low.min(price);
                forming.close = price;
                forming.volume += size;
                return Some(minute);
            }
            if minute < forming.timestamp {
                return None; // late trade; the minute's final bar will settle it
            }
        }
        if self.finals.contains_key(&minute) {
            return None; // this minute already has its final bar
        }
        if let Some(previous) = self.forming.take() {
            // Keep the trade-built bar until its final bar replaces it.
            self.finals.entry(previous.timestamp).or_insert(previous);
        }
        self.forming = Some(Candle {
            timestamp: minute,
            open: price,
            high: price,
            low: price,
            close: price,
            volume: size,
        });
        Some(minute)
    }

    /// Inserts or replaces a final minute bar; returns whether anything changed.
    pub fn upsert_minute(&mut self, bar: Candle) -> bool {
        if !self.in_session(bar.timestamp) {
            return false;
        }
        if self.forming.as_ref().is_some_and(|f| f.timestamp == bar.timestamp) {
            self.forming = None;
        }
        let previous = self.finals.insert(bar.timestamp, bar.clone());
        previous.as_ref() != Some(&bar)
    }

    /// All minutes of the session so far, final and forming, sorted.
    pub fn bars(&self) -> Vec<Candle> {
        let mut bars: Vec<Candle> = self.finals.values().cloned().collect();
        if let Some(forming) = &self.forming {
            upsert_candle(&mut bars, forming.clone());
        }
        bars
    }
}

/// The `tf` bar containing `minute`, built from the store's minutes.
pub fn bucket_bar(
    store: &MinuteStore,
    cal: &SessionCalendar,
    tf: TimeFrame,
    minute: DateTime<Utc>,
) -> Option<Candle> {
    let start = cal.bucket_start(minute, tf)?;
    let end = cal.bucket_end(start, tf);
    let in_bucket: Vec<Candle> = store
        .bars()
        .into_iter()
        .filter(|c| c.timestamp >= start && c.timestamp < end)
        .collect();
    aggregate(&in_bucket, tf, cal).into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::test_days::day;
    use crate::session::SessionCalendar;
    use chart_common::{Candle, TimeFrame};
    use chrono::{DateTime, Duration, TimeZone, Utc};

    fn utc(h: u32, m: u32, s: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 7, 1, h, m, s).unwrap()
    }

    fn store() -> MinuteStore {
        MinuteStore::new(day(2026, 7, 1))
    }

    fn minute(ts: DateTime<Utc>, close: f64, volume: f64) -> Candle {
        Candle {
            timestamp: ts,
            open: close,
            high: close,
            low: close,
            close,
            volume,
        }
    }

    #[test]
    fn trades_build_forming_minute() {
        let mut s = store();
        s.on_trade(utc(14, 0, 5), 100.0, 10.0);
        s.on_trade(utc(14, 0, 20), 101.0, 5.0);
        s.on_trade(utc(14, 0, 40), 99.5, 1.0);
        assert_eq!(
            s.bars(),
            vec![Candle {
                timestamp: utc(14, 0, 0),
                open: 100.0,
                high: 101.0,
                low: 99.5,
                close: 99.5,
                volume: 16.0
            }]
        );
    }

    #[test]
    fn new_minute_keeps_previous_forming_bar() {
        let mut s = store();
        s.on_trade(utc(14, 0, 5), 100.0, 10.0);
        s.on_trade(utc(14, 1, 2), 100.2, 3.0);
        assert_eq!(s.bars().len(), 2);
    }

    #[test]
    fn final_minute_bar_replaces_trade_built_bar() {
        let mut s = store();
        s.on_trade(utc(14, 0, 5), 100.0, 10.0);
        let final_bar = Candle {
            timestamp: utc(14, 0, 0),
            open: 100.0,
            high: 101.2,
            low: 99.4,
            close: 99.6,
            volume: 20.0,
        };
        assert!(s.upsert_minute(final_bar.clone()));
        assert_eq!(s.bars()[0], final_bar);
        assert_eq!(s.bars().len(), 1);
    }

    #[test]
    fn ignores_out_of_session_trades() {
        let mut s = store();
        assert_eq!(s.on_trade(utc(12, 15, 0), 100.0, 1.0), None);
        assert!(s.bars().is_empty());
    }

    #[test]
    fn backfill_inserts_in_order() {
        let mut s = store();
        s.upsert_minute(minute(utc(13, 31, 0), 100.0, 1.0));
        s.upsert_minute(minute(utc(13, 30, 0), 100.0, 1.0));
        let times: Vec<_> = s.bars().iter().map(|c| c.timestamp).collect();
        assert_eq!(times, vec![utc(13, 30, 0), utc(13, 31, 0)]);
    }

    #[test]
    fn bucket_bar_combines_finished_and_forming() {
        let mut s = store();
        for i in 0..15 {
            s.upsert_minute(minute(utc(14, 30, 0) + Duration::minutes(i), 100.0, 10.0));
        }
        s.on_trade(utc(14, 45, 10), 101.0, 5.0);
        let cal = SessionCalendar::new(vec![day(2026, 7, 1)]);
        let bar = bucket_bar(&s, &cal, TimeFrame::H1, utc(14, 45, 0)).unwrap();
        assert_eq!(bar.timestamp, utc(14, 30, 0));
        assert_eq!(bar.volume, 155.0);
        assert_eq!(bar.close, 101.0);
    }
}
