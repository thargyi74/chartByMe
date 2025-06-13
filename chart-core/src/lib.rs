pub mod renderer;
pub mod chart;
pub mod indicators;
pub mod drawing;
pub mod themes;

use chart_common::*;

pub struct ChartEngine {
    config: ChartConfig,
    data: Vec<Candle>,
    indicators: Vec<IndicatorConfig>,
    drawings: Vec<DrawingTool>,
}

impl ChartEngine {
    pub fn new(config: ChartConfig) -> Self {
        Self {
            config,
            data: Vec::new(),
            indicators: Vec::new(),
            drawings: Vec::new(),
        }
    }

    pub fn set_data(&mut self, data: Vec<Candle>) {
        self.data = data;
    }

    pub fn add_indicator(&mut self, indicator: IndicatorConfig) {
        self.indicators.push(indicator);
    }

    pub fn add_drawing(&mut self, drawing: DrawingTool) {
        self.drawings.push(drawing);
    }

    pub fn get_data(&self) -> &[Candle] {
        &self.data
    }

    pub fn get_config(&self) -> &ChartConfig {
        &self.config
    }
}

pub use renderer::*;
pub use chart::*;
pub use indicators::*;
pub use drawing::*;
pub use themes::*;
