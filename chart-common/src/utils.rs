use chrono::{DateTime, Utc};
use crate::types::*;

pub fn format_price(price: f64, decimals: usize) -> String {
    format!("{:.1$}", price, decimals)
}

pub fn format_volume(volume: f64) -> String {
    if volume >= 1_000_000_000.0 {
        format!("{:.2}B", volume / 1_000_000_000.0)
    } else if volume >= 1_000_000.0 {
        format!("{:.2}M", volume / 1_000_000.0)
    } else if volume >= 1_000.0 {
        format!("{:.2}K", volume / 1_000.0)
    } else {
        format!("{:.0}", volume)
    }
}

pub fn format_datetime(dt: &DateTime<Utc>, timeframe: TimeFrame) -> String {
    match timeframe {
        TimeFrame::M1 | TimeFrame::M5 | TimeFrame::M15 | TimeFrame::M30 => {
            dt.format("%H:%M").to_string()
        }
        TimeFrame::H1 | TimeFrame::H4 => {
            dt.format("%m/%d %H:%M").to_string()
        }
        TimeFrame::D1 => {
            dt.format("%Y-%m-%d").to_string()
        }
        TimeFrame::W1 | TimeFrame::MN1 => {
            dt.format("%Y-%m").to_string()
        }
    }
}

pub fn calculate_price_change(open: f64, close: f64) -> (f64, f64) {
    let change = close - open;
    let change_percent = if open != 0.0 { (change / open) * 100.0 } else { 0.0 };
    (change, change_percent)
}

pub fn validate_candle(candle: &Candle) -> bool {
    candle.high >= candle.low
        && candle.high >= candle.open
        && candle.high >= candle.close
        && candle.low <= candle.open
        && candle.low <= candle.close
        && candle.volume >= 0.0
        && candle.open > 0.0
        && candle.high > 0.0
        && candle.low > 0.0
        && candle.close > 0.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    #[test]
    fn test_format_price() {
        assert_eq!(format_price(123.456, 2), "123.46");
        assert_eq!(format_price(123.456, 4), "123.4560");
    }

    #[test]
    fn test_format_volume() {
        assert_eq!(format_volume(1_500_000_000.0), "1.50B");
        assert_eq!(format_volume(2_500_000.0), "2.50M");
        assert_eq!(format_volume(1_500.0), "1.50K");
        assert_eq!(format_volume(500.0), "500");
    }

    #[test]
    fn test_calculate_price_change() {
        let (change, percent) = calculate_price_change(100.0, 110.0);
        assert_eq!(change, 10.0);
        assert_eq!(percent, 10.0);
    }

    #[test]
    fn test_validate_candle() {
        let valid_candle = Candle {
            timestamp: Utc::now(),
            open: 100.0,
            high: 110.0,
            low: 95.0,
            close: 105.0,
            volume: 1000.0,
        };
        assert!(validate_candle(&valid_candle));

        let invalid_candle = Candle {
            timestamp: Utc::now(),
            open: 100.0,
            high: 90.0, // High less than open
            low: 95.0,
            close: 105.0,
            volume: 1000.0,
        };
        assert!(!validate_candle(&invalid_candle));
    }
}
