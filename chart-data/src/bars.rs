//! Aggregating bars into session-aligned timeframes.

use crate::session::SessionCalendar;
use chart_common::{Candle, TimeFrame};

/// Folds `next` into `into`: high/low widen, close and volume carry forward.
pub fn merge(into: &mut Candle, next: &Candle) {
    into.high = into.high.max(next.high);
    into.low = into.low.min(next.low);
    into.close = next.close;
    into.volume += next.volume;
}

/// Groups time-sorted `bars` into `tf` bars aligned to each session's open.
/// Bars outside a regular session are dropped.
pub fn aggregate(bars: &[Candle], tf: TimeFrame, cal: &SessionCalendar) -> Vec<Candle> {
    let mut out: Vec<Candle> = Vec::new();
    for bar in bars {
        let Some(start) = cal.bucket_start(bar.timestamp, tf) else {
            continue;
        };
        match out.last_mut() {
            Some(last) if last.timestamp == start => merge(last, bar),
            _ => out.push(Candle {
                timestamp: start,
                ..bar.clone()
            }),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::test_days::day;
    use crate::session::SessionCalendar;
    use chart_common::{Candle, TimeFrame};
    use chrono::{DateTime, Duration, TimeZone, Utc};

    fn utc(h: u32, m: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 7, 1, h, m, 0).unwrap()
    }

    fn bar(ts: DateTime<Utc>, open: f64, volume: f64) -> Candle {
        Candle {
            timestamp: ts,
            open,
            high: open + 0.5,
            low: open - 0.5,
            close: open + 0.25,
            volume,
        }
    }

    fn cal() -> SessionCalendar {
        SessionCalendar::new(vec![day(2026, 7, 1)])
    }

    fn thirty_minute_session() -> Vec<Candle> {
        (0..13)
            .map(|i| bar(utc(13, 30) + Duration::minutes(30 * i), 100.0 + i as f64, 10.0))
            .collect()
    }

    #[test]
    fn aggregates_minutes_into_5m() {
        let minutes: Vec<_> = (0..10)
            .map(|i| bar(utc(13, 30) + Duration::minutes(i), 100.0 + i as f64, 10.0))
            .collect();
        let out = aggregate(&minutes, TimeFrame::M5, &cal());
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].timestamp, utc(13, 30));
        assert_eq!(out[1].timestamp, utc(13, 35));
        assert_eq!(
            out[0],
            Candle {
                timestamp: utc(13, 30),
                open: 100.0,
                high: 104.5,
                low: 99.5,
                close: 104.25,
                volume: 50.0
            }
        );
    }

    #[test]
    fn aggregates_30m_into_hour_aligned_to_open() {
        let out = aggregate(&thirty_minute_session(), TimeFrame::H1, &cal());
        let times: Vec<_> = out.iter().map(|c| c.timestamp).collect();
        let expected: Vec<_> = (0..7).map(|i| utc(13, 30) + Duration::hours(i)).collect();
        assert_eq!(times, expected);
        assert_eq!(out[6].volume, 10.0, "last hour holds only the 15:30 bar");
    }

    #[test]
    fn drops_out_of_session_bars() {
        let bars = vec![bar(utc(12, 0), 100.0, 1.0), bar(utc(13, 30), 101.0, 1.0), bar(utc(20, 30), 102.0, 1.0)];
        let out = aggregate(&bars, TimeFrame::M30, &cal());
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].timestamp, utc(13, 30));
    }

    #[test]
    fn daily_from_30m_sums_session() {
        let out = aggregate(&thirty_minute_session(), TimeFrame::D1, &cal());
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].timestamp, utc(13, 30));
        assert_eq!(out[0].volume, 130.0);
        assert_eq!(out[0].open, 100.0);
        assert_eq!(out[0].close, 112.25);
    }
}
