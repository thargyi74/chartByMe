pub mod providers;
pub mod generators;
pub mod cache;
pub mod processors;
pub mod session;
pub mod bars;
pub mod live;
#[cfg(feature = "alpaca")]
pub mod alpaca;

use chart_common::*;
use chrono::{DateTime, Utc};

/// Which configured feed a request is for. Providers map roles to their own
/// feeds (for Alpaca: `history_feed` vs `live_feed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedRole {
    History,
    Live,
}

/// Events from a provider's live connection.
#[derive(Debug, Clone, PartialEq)]
pub enum LiveEvent {
    Connected,
    Disconnected,
    /// The connection stopped for good (for example a rejected key).
    Fatal(String),
    Trade {
        ts: DateTime<Utc>,
        price: f64,
        size: f64,
    },
    /// A final (or corrected) one-minute bar.
    MinuteBar(Candle),
}

/// A source of historical bars, the market calendar and a live feed.
#[cfg(feature = "tokio")]
pub trait MarketDataProvider: Send + Sync + 'static {
    fn bars(
        &self,
        symbol: &str,
        tf: TimeFrame,
        start: DateTime<Utc>,
        role: FeedRole,
    ) -> impl std::future::Future<Output = ChartResult<Vec<Candle>>> + Send;

    fn calendar(
        &self,
        start: chrono::NaiveDate,
        end: chrono::NaiveDate,
    ) -> impl std::future::Future<Output = ChartResult<Vec<session::TradingDay>>> + Send;

    /// Starts the live connection on its own task.
    fn live(&self, symbol: &str) -> tokio::sync::mpsc::Receiver<LiveEvent>;
}

pub use generators::*;
