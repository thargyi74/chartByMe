use chart_common::*;
use rand::prelude::*;
use chrono::{Duration, Utc};

pub struct DataGenerator {
    rng: StdRng,
}

impl DataGenerator {
    pub fn new(seed: Option<u64>) -> Self {
        let rng = match seed {
            Some(s) => StdRng::seed_from_u64(s),
            None => StdRng::from_entropy(),
        };
        Self { rng }
    }

    pub fn generate_candles(&mut self, count: usize, timeframe: TimeFrame, base_price: f64) -> Vec<Candle> {
        let mut candles = Vec::with_capacity(count);
        let mut current_price = base_price;
        let mut current_time = Utc::now() - Duration::seconds((count as i64) * timeframe.to_seconds() as i64);
        
        for _ in 0..count {
            let candle = self.generate_single_candle(current_time, current_price, timeframe);
            current_price = candle.close;
            current_time = current_time + Duration::seconds(timeframe.to_seconds() as i64);
            candles.push(candle);
        }
        
        candles
    }

    fn generate_single_candle(&mut self, timestamp: chrono::DateTime<Utc>, base_price: f64, _timeframe: TimeFrame) -> Candle {
        // Generate realistic price movement
        let volatility = 0.02; // 2% volatility
        let trend = self.rng.gen_range(-0.001..0.001); // Small trend bias
        
        let open = base_price;
        let price_change = base_price * (trend + self.rng.gen_range(-volatility..volatility));
        let close = open + price_change;
        
        // Generate high and low based on open/close
        let max_oc = open.max(close);
        let min_oc = open.min(close);
        
        let wick_factor = 0.01; // 1% additional wick range
        let high = max_oc + (base_price * wick_factor * self.rng.gen::<f64>());
        let low = min_oc - (base_price * wick_factor * self.rng.gen::<f64>());
        
        // Generate volume
        let base_volume = 1000.0;
        let volume = base_volume * self.rng.gen_range(0.5..2.0);
        
        Candle {
            timestamp,
            open,
            high,
            low,
            close,
            volume,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_candles() {
        let mut generator = DataGenerator::new(Some(42));
        let candles = generator.generate_candles(100, TimeFrame::H1, 50000.0);
        
        assert_eq!(candles.len(), 100);
        
        // Validate each candle
        for candle in &candles {
            assert!(chart_common::utils::validate_candle(candle));
        }
        
        // Check time progression
        for window in candles.windows(2) {
            assert!(window[1].timestamp > window[0].timestamp);
        }
    }
}
