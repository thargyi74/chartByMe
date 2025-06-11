pub mod providers;
pub mod generators;
pub mod cache;
pub mod processors;

use chart_common::*;

pub trait DataProvider {
    fn fetch_data(&self, symbol: &str, timeframe: TimeFrame, limit: Option<usize>) -> ChartResult<Vec<Candle>>;
}

pub use generators::*;
