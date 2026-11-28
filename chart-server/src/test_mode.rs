//! Test-stream mode: lets Alpaca's always-on test stream drive the chart
//! outside market hours.
//!
//! The hub only accepts trades inside a regular session, so this wrapper
//! adds an all-day session (UTC midnight to midnight) for today and serves no
//! REST minutes for it, so fake test prices never mix with real SPY minutes.
//! Prior sessions still come from real history.

use chart_common::{Candle, ChartResult, TimeFrame};
use chart_data::session::TradingDay;
use chart_data::{FeedRole, LiveEvent, MarketDataProvider};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use tokio::sync::mpsc;

pub struct TestStreamProvider<P> {
    inner: P,
    today: TradingDay,
}

impl<P> TestStreamProvider<P> {
    pub fn new(inner: P, now: DateTime<Utc>) -> Self {
        let date = now.date_naive();
        let open = date.and_hms_opt(0, 0, 0).expect("midnight exists").and_utc();
        Self {
            inner,
            today: TradingDay {
                date,
                open,
                close: open + Duration::days(1),
            },
        }
    }
}

impl<P: MarketDataProvider> MarketDataProvider for TestStreamProvider<P> {
    async fn bars(
        &self,
        symbol: &str,
        tf: TimeFrame,
        start: DateTime<Utc>,
        role: FeedRole,
    ) -> ChartResult<Vec<Candle>> {
        match role {
            FeedRole::Live => Ok(Vec::new()),
            FeedRole::History => self.inner.bars(symbol, tf, start, role).await,
        }
    }

    async fn calendar(&self, start: NaiveDate, end: NaiveDate) -> ChartResult<Vec<TradingDay>> {
        let today = &self.today;
        let mut days: Vec<TradingDay> = self
            .inner
            .calendar(start, end)
            .await?
            .into_iter()
            .filter(|d| !(d.open < today.close && d.close > today.open))
            .collect();
        days.push(today.clone());
        Ok(days)
    }

    fn live(&self, symbol: &str) -> mpsc::Receiver<LiveEvent> {
        self.inner.live(symbol)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{provider_on_july_1, utc};
    use chart_common::TimeFrame;
    use chart_data::{FeedRole, MarketDataProvider};

    #[tokio::test]
    async fn adds_an_all_day_session_for_today() {
        let now = utc(2026, 7, 1, 23, 0);
        let p = TestStreamProvider::new(provider_on_july_1(), now);
        let days = p
            .calendar(now.date_naive() - chrono::Days::new(7), now.date_naive())
            .await
            .unwrap();
        let today: Vec<_> = days.iter().filter(|d| d.open <= now && now < d.close).collect();
        assert_eq!(today.len(), 1, "exactly one session covers now");
        assert_eq!(today[0].open, utc(2026, 7, 1, 0, 0));
        assert_eq!(today[0].close, utc(2026, 7, 2, 0, 0));
        assert!(
            !days.iter().any(|d| d.open == utc(2026, 7, 1, 13, 30)),
            "the real session for the same day is replaced"
        );
        assert!(days.iter().any(|d| d.open == utc(2026, 6, 30, 13, 30)), "other days stay");
    }

    #[tokio::test]
    async fn live_role_bars_are_empty_and_history_passes_through() {
        let now = utc(2026, 7, 1, 23, 0);
        let p = TestStreamProvider::new(provider_on_july_1(), now);
        let live = p.bars("SPY", TimeFrame::M1, utc(2026, 7, 1, 0, 0), FeedRole::Live).await.unwrap();
        assert!(live.is_empty());
        let history = p
            .bars("SPY", TimeFrame::M30, utc(2026, 6, 29, 13, 30), FeedRole::History)
            .await
            .unwrap();
        assert_eq!(history.len(), 27);
    }
}
