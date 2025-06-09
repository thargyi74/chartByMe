use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub theme: ThemeConfig,
    pub data: DataConfig,
    pub performance: PerformanceConfig,
    pub ui: UiConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeConfig {
    pub name: String,
    pub background_color: String,
    pub grid_color: String,
    pub candle_up_color: String,
    pub candle_down_color: String,
    pub text_color: String,
    pub border_color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataConfig {
    pub default_symbol: String,
    pub default_timeframe: String,
    pub max_candles: usize,
    pub cache_duration_minutes: u64,
    pub api_endpoints: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerformanceConfig {
    pub max_fps: u32,
    pub enable_gpu_acceleration: bool,
    pub memory_limit_mb: usize,
    pub background_processing: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiConfig {
    pub show_toolbar: bool,
    pub show_sidebar: bool,
    pub show_status_bar: bool,
    pub auto_save_interval_minutes: u64,
    pub default_window_size: (u32, u32),
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ThemeConfig::default(),
            data: DataConfig::default(),
            performance: PerformanceConfig::default(),
            ui: UiConfig::default(),
        }
    }
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            name: "Dark".to_string(),
            background_color: "#1e1e1e".to_string(),
            grid_color: "#2d2d30".to_string(),
            candle_up_color: "#26a69a".to_string(),
            candle_down_color: "#ef5350".to_string(),
            text_color: "#ffffff".to_string(),
            border_color: "#3e3e42".to_string(),
        }
    }
}

impl Default for DataConfig {
    fn default() -> Self {
        Self {
            default_symbol: "BTCUSD".to_string(),
            default_timeframe: "H1".to_string(),
            max_candles: 10000,
            cache_duration_minutes: 60,
            api_endpoints: HashMap::new(),
        }
    }
}

impl Default for PerformanceConfig {
    fn default() -> Self {
        Self {
            max_fps: 60,
            enable_gpu_acceleration: true,
            memory_limit_mb: 512,
            background_processing: true,
        }
    }
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            show_toolbar: true,
            show_sidebar: true,
            show_status_bar: true,
            auto_save_interval_minutes: 5,
            default_window_size: (1200, 800),
        }
    }
}
