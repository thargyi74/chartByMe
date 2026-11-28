use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Represents a single OHLCV (Open, High, Low, Close, Volume) candle
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Candle {
    pub timestamp: DateTime<Utc>,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
}

/// Time frame for chart data
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum TimeFrame {
    M1,   // 1 minute
    M5,   // 5 minutes
    M15,  // 15 minutes
    M30,  // 30 minutes
    H1,   // 1 hour
    H4,   // 4 hours
    D1,   // 1 day
    W1,   // 1 week
    MN1,  // 1 month
}

impl TimeFrame {
    pub fn to_seconds(&self) -> u64 {
        match self {
            TimeFrame::M1 => 60,
            TimeFrame::M5 => 300,
            TimeFrame::M15 => 900,
            TimeFrame::M30 => 1800,
            TimeFrame::H1 => 3600,
            TimeFrame::H4 => 14400,
            TimeFrame::D1 => 86400,
            TimeFrame::W1 => 604800,
            TimeFrame::MN1 => 2592000, // Approximate
        }
    }
}

/// Chart type enumeration
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum ChartType {
    Candlestick,
    Line,
    Area,
    Bar,
    HeikinAshi,
}

/// Data source configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DataSource {
    File { path: String },
    Api { endpoint: String, headers: Option<std::collections::HashMap<String, String>> },
    WebSocket { url: String },
    Generated { count: usize, seed: Option<u64> },
}

/// Chart configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChartConfig {
    pub id: Uuid,
    pub title: String,
    pub symbol: String,
    pub timeframe: TimeFrame,
    pub chart_type: ChartType,
    pub data_source: DataSource,
    pub theme: String,
}

impl Default for ChartConfig {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            title: "Chart".to_string(),
            symbol: "BTCUSD".to_string(),
            timeframe: TimeFrame::H1,
            chart_type: ChartType::Candlestick,
            data_source: DataSource::Generated { count: 1000, seed: None },
            theme: "dark".to_string(),
        }
    }
}

/// Point for drawing tools
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// Drawing tool types
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DrawingTool {
    Line { start: Point, end: Point },
    Rectangle { top_left: Point, bottom_right: Point },
    Circle { center: Point, radius: f64 },
    Text { position: Point, content: String },
}

/// Technical indicator configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndicatorConfig {
    pub id: Uuid,
    pub name: String,
    pub indicator_type: String,
    pub parameters: std::collections::HashMap<String, serde_json::Value>,
    pub visible: bool,
}

/// Viewport configuration for chart display
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Viewport {
    pub start_time: DateTime<Utc>,
    pub end_time: DateTime<Utc>,
    pub min_price: f64,
    pub max_price: f64,
}

/// Chart state that can be saved/loaded
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChartState {
    pub config: ChartConfig,
    pub viewport: Option<Viewport>,
    pub indicators: Vec<IndicatorConfig>,
    pub drawings: Vec<DrawingTool>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}
