//! New York market time helpers.

use crate::TimeFrame;
use chrono::{DateTime, NaiveDate, NaiveTime, TimeZone, Utc};

/// The exchange time zone for US equities (handles daylight saving).
pub const NEW_YORK: chrono_tz::Tz = chrono_tz::America::New_York;

/// Converts a New York wall-clock date and time to UTC.
///
/// Market open/close times (9:30, 16:00, early closes) never fall in a
/// daylight-saving gap or overlap, so the conversion is unambiguous.
pub fn new_york_to_utc(date: NaiveDate, time: NaiveTime) -> DateTime<Utc> {
    NEW_YORK
        .from_local_datetime(&date.and_time(time))
        .single()
        .expect("market times are never ambiguous in New York")
        .with_timezone(&Utc)
}

/// Formats a bar's open time in New York time for display.
pub fn format_new_york(ts: DateTime<Utc>, tf: TimeFrame) -> String {
    let local = ts.with_timezone(&NEW_YORK);
    match tf {
        TimeFrame::D1 | TimeFrame::W1 | TimeFrame::MN1 => local.format("%Y-%m-%d").to_string(),
        _ => local.format("%Y-%m-%d %H:%M ET").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TimeFrame;
    use chrono::{DateTime, NaiveDate, NaiveTime, TimeZone, Utc};

    fn utc(y: i32, m: u32, d: u32, h: u32, min: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(y, m, d, h, min, 0).unwrap()
    }

    #[test]
    fn formats_summer_bar_in_new_york_time() {
        assert_eq!(
            format_new_york(utc(2026, 7, 1, 13, 30), TimeFrame::M5),
            "2026-07-01 09:30 ET"
        );
    }

    #[test]
    fn formats_winter_bar_in_new_york_time() {
        assert_eq!(
            format_new_york(utc(2026, 12, 1, 14, 30), TimeFrame::M5),
            "2026-12-01 09:30 ET"
        );
    }

    #[test]
    fn formats_daily_bar_as_date() {
        assert_eq!(
            format_new_york(utc(2026, 12, 1, 14, 30), TimeFrame::D1),
            "2026-12-01"
        );
    }

    #[test]
    fn new_york_to_utc_follows_dst() {
        let open = NaiveTime::from_hms_opt(9, 30, 0).unwrap();
        let d = |y, m, day| NaiveDate::from_ymd_opt(y, m, day).unwrap();
        assert_eq!(new_york_to_utc(d(2026, 3, 6), open), utc(2026, 3, 6, 14, 30));
        assert_eq!(new_york_to_utc(d(2026, 3, 9), open), utc(2026, 3, 9, 13, 30));
        assert_eq!(new_york_to_utc(d(2026, 10, 30), open), utc(2026, 10, 30, 13, 30));
        assert_eq!(new_york_to_utc(d(2026, 11, 2), open), utc(2026, 11, 2, 14, 30));
    }
}
