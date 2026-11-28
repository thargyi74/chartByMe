//! Pure chart-view math shared by the chart front ends.

use crate::Candle;

/// "Nice" price-axis ticks between `min` and `max`, roughly `target` of them.
///
/// The step is the smallest of 1, 2, 2.5 or 5 × 10^k that is at least
/// `(max - min) / target`; ticks are the step's multiples inside the range.
pub fn price_ticks(min: f64, max: f64, target: usize) -> Vec<f64> {
    if !(max > min) || target == 0 {
        return vec![min];
    }
    let raw = (max - min) / target as f64;
    let magnitude = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0]
        .iter()
        .map(|m| m * magnitude)
        .find(|s| *s >= raw * (1.0 - 1e-9))
        .unwrap_or(10.0 * magnitude);
    let first = (min / step - 1e-9).ceil() as i64;
    let last = (max / step + 1e-9).floor() as i64;
    (first..=last).map(|k| k as f64 * step).collect()
}

/// The absolute index of the candle under the pointer.
///
/// `x_fraction` is the pointer's position across the chart (0 = left edge,
/// 1 = right edge); candles are drawn left to right starting at `start`.
pub fn candle_at_x(x_fraction: f32, start: usize, visible: usize, len: usize) -> Option<usize> {
    if !(0.0..1.0).contains(&x_fraction) {
        return None;
    }
    let index = start + (x_fraction * visible as f32).floor() as usize;
    (index < len).then_some(index)
}

/// The first visible index that keeps the newest candle in view.
pub fn follow_start(len: usize, visible: usize) -> usize {
    len.saturating_sub(visible)
}

/// Inserts `candle` into time-sorted `candles`, replacing any candle with the
/// same timestamp.
pub fn upsert_candle(candles: &mut Vec<Candle>, candle: Candle) {
    match candles.binary_search_by_key(&candle.timestamp, |c| c.timestamp) {
        Ok(i) => candles[i] = candle,
        Err(i) => candles.insert(i, candle),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Candle;
    use chrono::{Duration, TimeZone, Utc};

    fn approx(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn price_ticks_for_spy_minute_range() {
        let ticks = price_ticks(589.13, 590.87, 8);
        assert_eq!(ticks.len(), 7);
        assert!(approx(ticks[0], 589.25), "first tick {}", ticks[0]);
        assert!(approx(ticks[6], 590.75), "last tick {}", ticks[6]);
    }

    #[test]
    fn price_ticks_for_large_range() {
        let ticks = price_ticks(0.0, 100000.0, 8);
        let expected = [0.0, 20000.0, 40000.0, 60000.0, 80000.0, 100000.0];
        assert_eq!(ticks.len(), expected.len(), "{ticks:?}");
        for (t, e) in ticks.iter().zip(expected) {
            assert!(approx(*t, e), "{ticks:?}");
        }
    }

    #[test]
    fn price_ticks_degenerate() {
        assert_eq!(price_ticks(590.0, 590.0, 8), vec![590.0]);
    }

    #[test]
    fn candle_at_x_offsets_by_start_index() {
        assert_eq!(candle_at_x(0.0, 100, 50, 200), Some(100));
        assert_eq!(candle_at_x(0.999, 100, 50, 200), Some(149));
        assert_eq!(candle_at_x(0.5, 190, 50, 200), None);
        assert_eq!(candle_at_x(-0.1, 100, 50, 200), None);
        assert_eq!(candle_at_x(1.0, 100, 50, 200), None);
    }

    #[test]
    fn follow_start_shows_latest() {
        assert_eq!(follow_start(1000, 100), 900);
        assert_eq!(follow_start(50, 100), 0);
    }

    #[test]
    fn upsert_candle_appends_replaces_and_inserts() {
        let t0 = Utc.with_ymd_and_hms(2026, 7, 1, 13, 30, 0).unwrap();
        let at = |i: i64, close: f64| Candle {
            timestamp: t0 + Duration::minutes(i),
            open: 100.0,
            high: 101.0,
            low: 99.0,
            close,
            volume: 10.0,
        };
        let mut candles = vec![at(0, 100.0), at(2, 100.0)];
        upsert_candle(&mut candles, at(3, 100.0));
        upsert_candle(&mut candles, at(2, 100.5));
        upsert_candle(&mut candles, at(1, 100.0));
        let times: Vec<_> = candles.iter().map(|c| c.timestamp).collect();
        assert_eq!(
            times,
            vec![
                t0,
                t0 + Duration::minutes(1),
                t0 + Duration::minutes(2),
                t0 + Duration::minutes(3)
            ]
        );
        assert_eq!(candles[2].close, 100.5);
    }
}
