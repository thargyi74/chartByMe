//! Alpaca market data: historical bars, market calendar and the live stream.

pub mod rest;
pub mod stream;

pub use rest::*;
pub use stream::*;

use crate::session::TradingDay;
use crate::{FeedRole, LiveEvent, MarketDataProvider};
use chart_common::{Candle, ChartResult, TimeFrame};
use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use tokio::sync::mpsc;

/// Alpaca stock data feed: IEX (free plan) or SIP (all exchanges).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Feed {
    Iex,
    Sip,
}

impl Feed {
    pub fn as_str(&self) -> &'static str {
        match self {
            Feed::Iex => "iex",
            Feed::Sip => "sip",
        }
    }
}

/// API key pair. `Debug` never prints either value.
#[derive(Clone)]
pub struct AlpacaCredentials {
    pub key_id: String,
    pub secret: String,
}

impl std::fmt::Debug for AlpacaCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AlpacaCredentials { .. }")
    }
}

/// Alpaca as a [`MarketDataProvider`].
pub struct AlpacaProvider {
    pub rest: AlpacaRest,
    pub creds: AlpacaCredentials,
    pub history_feed: Feed,
    pub live_feed: Feed,
    pub test_stream: bool,
}

impl MarketDataProvider for AlpacaProvider {
    async fn bars(
        &self,
        symbol: &str,
        tf: TimeFrame,
        start: DateTime<Utc>,
        role: FeedRole,
    ) -> ChartResult<Vec<Candle>> {
        let feed = match role {
            FeedRole::History => self.history_feed,
            FeedRole::Live => self.live_feed,
        };
        self.rest.bars(symbol, tf, start, feed).await
    }

    async fn calendar(&self, start: NaiveDate, end: NaiveDate) -> ChartResult<Vec<TradingDay>> {
        self.rest.calendar(start, end).await
    }

    fn live(&self, symbol: &str) -> mpsc::Receiver<LiveEvent> {
        let (tx, rx) = mpsc::channel(1024);
        let (target, symbol) = if self.test_stream {
            (StreamTarget::Test, TEST_SYMBOL.to_string())
        } else {
            let target = match self.live_feed {
                Feed::Iex => StreamTarget::Iex,
                Feed::Sip => StreamTarget::Sip,
            };
            (target, symbol.to_string())
        };
        tokio::spawn(run_stream(
            stream_url(target).to_string(),
            self.creds.clone(),
            symbol,
            tx,
            StreamTiming::default(),
        ));
        rx
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_debug_hides_secret() {
        let creds = AlpacaCredentials {
            key_id: "PKTESTKEYID123".into(),
            secret: "supersecretvalue".into(),
        };
        let printed = format!("{creds:?}");
        assert!(!printed.contains("PKTESTKEYID123"), "{printed}");
        assert!(!printed.contains("supersecretvalue"), "{printed}");
    }
}
