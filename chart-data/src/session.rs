//! New York regular-session calendar and bar alignment.
//!
//! Bars line up with each session's open (9:30 ET) the way TradingView's
//! regular-session charts do, and the last bar of a day may be shorter.

use chart_common::TimeFrame;
use chrono::{DateTime, Duration, NaiveDate, Utc};

/// One regular trading session, with open/close already converted to UTC.
#[derive(Debug, Clone, PartialEq)]
pub struct TradingDay {
    pub date: NaiveDate,
    pub open: DateTime<Utc>,
    pub close: DateTime<Utc>,
}

/// Trading sessions sorted by open time.
#[derive(Debug, Clone, Default)]
pub struct SessionCalendar {
    days: Vec<TradingDay>,
}

fn intraday_seconds(tf: TimeFrame) -> Option<i64> {
    match tf {
        TimeFrame::M1 => Some(60),
        TimeFrame::M5 => Some(300),
        TimeFrame::M15 => Some(900),
        TimeFrame::M30 => Some(1800),
        TimeFrame::H1 => Some(3600),
        TimeFrame::H4 => Some(14400),
        TimeFrame::D1 | TimeFrame::W1 | TimeFrame::MN1 => None,
    }
}

impl SessionCalendar {
    pub fn new(mut days: Vec<TradingDay>) -> Self {
        days.sort_by_key(|d| d.open);
        Self { days }
    }

    pub fn days(&self) -> &[TradingDay] {
        &self.days
    }

    /// Number of sessions that opened at or before `ts`.
    fn opened_by(&self, ts: DateTime<Utc>) -> usize {
        self.days.partition_point(|d| d.open <= ts)
    }

    /// The session with `open <= ts < close`, if any.
    pub fn day_containing(&self, ts: DateTime<Utc>) -> Option<&TradingDay> {
        let day = &self.days[self.opened_by(ts).checked_sub(1)?];
        (ts < day.close).then_some(day)
    }

    /// Open time of the `tf` bar containing `ts`; `None` outside a session
    /// and for the unsupported W1/MN1 timeframes.
    pub fn bucket_start(&self, ts: DateTime<Utc>, tf: TimeFrame) -> Option<DateTime<Utc>> {
        let day = self.day_containing(ts)?;
        if tf == TimeFrame::D1 {
            return Some(day.open);
        }
        let secs = intraday_seconds(tf)?;
        let offset = (ts - day.open).num_seconds();
        Some(day.open + Duration::seconds(offset / secs * secs))
    }

    /// End of the bar that opens at `bucket_start`, cut short at the close.
    pub fn bucket_end(&self, bucket_start: DateTime<Utc>, tf: TimeFrame) -> DateTime<Utc> {
        let close = self.day_containing(bucket_start).map(|d| d.close);
        match (intraday_seconds(tf), close) {
            (Some(secs), Some(close)) => (bucket_start + Duration::seconds(secs)).min(close),
            (None, Some(close)) => close,
            (Some(secs), None) => bucket_start + Duration::seconds(secs),
            (None, None) => bucket_start,
        }
    }

    /// The most recent session that has opened by `now` (it may have closed).
    pub fn latest_session(&self, now: DateTime<Utc>) -> Option<&TradingDay> {
        self.opened_by(now).checked_sub(1).map(|i| &self.days[i])
    }

    /// The first session open strictly after `now`.
    pub fn next_open(&self, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
        self.days.get(self.opened_by(now)).map(|d| d.open)
    }

    /// The session `n` trading days before `day`, clamped to the first known
    /// day. `day` must come from this calendar.
    pub fn days_before(&self, day: &TradingDay, n: usize) -> &TradingDay {
        let i = self.days.iter().position(|d| d.date == day.date).unwrap_or(0);
        &self.days[i.saturating_sub(n)]
    }
}

/// Sessions of history needed for `bars` bars of `tf` (one extra for
/// early-close days). W1 and MN1 are unsupported and return 0.
pub fn sessions_needed(tf: TimeFrame, bars: usize) -> usize {
    let per_session = match tf {
        TimeFrame::M1 => 390,
        TimeFrame::M5 => 78,
        TimeFrame::M15 => 26,
        TimeFrame::M30 => 13,
        TimeFrame::H1 => 7,
        TimeFrame::H4 => 2,
        TimeFrame::D1 => 1,
        TimeFrame::W1 | TimeFrame::MN1 => return 0,
    };
    bars.div_ceil(per_session) + 1
}

#[cfg(test)]
pub(crate) mod test_days {
    use super::TradingDay;
    use chart_common::new_york_to_utc;
    use chrono::{NaiveDate, NaiveTime};

    pub fn day_closing(y: i32, m: u32, d: u32, close_h: u32) -> TradingDay {
        let date = NaiveDate::from_ymd_opt(y, m, d).unwrap();
        TradingDay {
            date,
            open: new_york_to_utc(date, NaiveTime::from_hms_opt(9, 30, 0).unwrap()),
            close: new_york_to_utc(date, NaiveTime::from_hms_opt(close_h, 0, 0).unwrap()),
        }
    }

    pub fn day(y: i32, m: u32, d: u32) -> TradingDay {
        day_closing(y, m, d, 16)
    }
}

#[cfg(test)]
mod tests {
    use super::test_days::{day, day_closing};
    use super::*;
    use chart_common::TimeFrame::*;
    use chrono::{DateTime, Duration, TimeZone, Utc};

    fn utc(y: i32, m: u32, d: u32, h: u32, min: u32, s: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(y, m, d, h, min, s).unwrap()
    }

    fn july1() -> SessionCalendar {
        SessionCalendar::new(vec![day(2026, 7, 1)])
    }

    #[test]
    fn aligns_intraday_buckets_to_930_open() {
        let cal = july1();
        assert_eq!(cal.bucket_start(utc(2026, 7, 1, 14, 47, 31), M1), Some(utc(2026, 7, 1, 14, 47, 0)));
        let ts = utc(2026, 7, 1, 14, 47, 0);
        assert_eq!(cal.bucket_start(ts, M5), Some(utc(2026, 7, 1, 14, 45, 0)));
        assert_eq!(cal.bucket_start(ts, M15), Some(utc(2026, 7, 1, 14, 45, 0)));
        assert_eq!(cal.bucket_start(ts, M30), Some(utc(2026, 7, 1, 14, 30, 0)));
        assert_eq!(cal.bucket_start(ts, H1), Some(utc(2026, 7, 1, 14, 30, 0)));
        assert_eq!(cal.bucket_start(ts, H4), Some(utc(2026, 7, 1, 13, 30, 0)));
        assert_eq!(cal.bucket_start(ts, D1), Some(utc(2026, 7, 1, 13, 30, 0)));
    }

    #[test]
    fn last_hour_bar_is_short() {
        let cal = july1();
        assert_eq!(cal.bucket_start(utc(2026, 7, 1, 19, 45, 0), H1), Some(utc(2026, 7, 1, 19, 30, 0)));
        assert_eq!(cal.bucket_end(utc(2026, 7, 1, 19, 30, 0), H1), utc(2026, 7, 1, 20, 0, 0));
        assert_eq!(cal.bucket_start(utc(2026, 7, 1, 19, 0, 0), H4), Some(utc(2026, 7, 1, 17, 30, 0)));
        assert_eq!(cal.bucket_end(utc(2026, 7, 1, 17, 30, 0), H4), utc(2026, 7, 1, 20, 0, 0));
    }

    #[test]
    fn dst_changes_shift_utc_open() {
        let days = vec![day(2026, 3, 6), day(2026, 3, 9), day(2026, 10, 30), day(2026, 11, 2)];
        let expected_opens = [
            utc(2026, 3, 6, 14, 30, 0),
            utc(2026, 3, 9, 13, 30, 0),
            utc(2026, 10, 30, 13, 30, 0),
            utc(2026, 11, 2, 14, 30, 0),
        ];
        let cal = SessionCalendar::new(days.clone());
        for (d, open) in days.iter().zip(expected_opens) {
            assert_eq!(d.open, open);
            assert_eq!(cal.bucket_start(open + Duration::minutes(1), H1), Some(open));
        }
    }

    #[test]
    fn early_close_day_ends_at_1300() {
        let cal = SessionCalendar::new(vec![day_closing(2026, 11, 27, 13)]);
        assert_eq!(cal.bucket_start(utc(2026, 11, 27, 17, 45, 0), H1), Some(utc(2026, 11, 27, 17, 30, 0)));
        assert_eq!(cal.bucket_end(utc(2026, 11, 27, 17, 30, 0), H1), utc(2026, 11, 27, 18, 0, 0));
        assert_eq!(cal.bucket_start(utc(2026, 11, 27, 18, 30, 0), M1), None);
    }

    #[test]
    fn outside_session_is_none() {
        let cal = july1();
        assert_eq!(cal.bucket_start(utc(2026, 7, 1, 13, 0, 0), M1), None);
        assert_eq!(cal.bucket_start(utc(2026, 7, 1, 20, 0, 0), M1), None);
        assert_eq!(cal.bucket_start(utc(2026, 7, 4, 15, 0, 0), M1), None);
    }

    #[test]
    fn latest_session_and_next_open() {
        let cal = SessionCalendar::new(vec![
            day_closing(2026, 11, 27, 13),
            day(2026, 11, 30),
            day(2026, 12, 1),
        ]);
        let sat = utc(2026, 11, 28, 15, 0, 0);
        assert_eq!(cal.latest_session(sat).unwrap().date, day(2026, 11, 27).date);
        assert_eq!(cal.next_open(sat), Some(utc(2026, 11, 30, 14, 30, 0)));
        assert_eq!(cal.next_open(utc(2026, 11, 30, 15, 0, 0)), Some(utc(2026, 12, 1, 14, 30, 0)));
    }

    #[test]
    fn sessions_needed_values() {
        assert_eq!(sessions_needed(M1, 1000), 4);
        assert_eq!(sessions_needed(H1, 1000), 144);
        assert_eq!(sessions_needed(D1, 1000), 1001);
    }
}
