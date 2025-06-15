// Chart module - main chart implementation
use chart_common::*;

pub struct Chart {
    pub config: ChartConfig,
    pub data: Vec<Candle>,
    pub viewport: Option<Viewport>,
}

impl Chart {
    pub fn new(config: ChartConfig) -> Self {
        Self {
            config,
            data: Vec::new(),
            viewport: None,
        }
    }
    
    pub fn set_data(&mut self, data: Vec<Candle>) {
        self.data = data;
        self.update_viewport();
    }
    
    pub fn update_viewport(&mut self) {
        if !self.data.is_empty() {
            let start_time = self.data.first().unwrap().timestamp;
            let end_time = self.data.last().unwrap().timestamp;
            let min_price = self.data.iter().map(|c| c.low).fold(f64::INFINITY, f64::min);
            let max_price = self.data.iter().map(|c| c.high).fold(0.0f64, f64::max);
            
            self.viewport = Some(Viewport {
                start_time,
                end_time,
                min_price,
                max_price,
            });
        }
    }
}
