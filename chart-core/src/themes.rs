// Theme system module
use chart_common::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Theme {
    pub name: String,
    pub background_color: [u8; 3],
    pub grid_color: [u8; 3],
    pub candle_up_color: [u8; 3],
    pub candle_down_color: [u8; 3],
    pub text_color: [u8; 3],
    pub border_color: [u8; 3],
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            name: "Dark".to_string(),
            background_color: [30, 30, 30],
            grid_color: [45, 45, 48],
            candle_up_color: [38, 166, 154],
            candle_down_color: [239, 83, 80],
            text_color: [255, 255, 255],
            border_color: [62, 62, 66],
        }
    }
}

pub struct ThemeManager {
    themes: Vec<Theme>,
    current_theme: usize,
}

impl ThemeManager {
    pub fn new() -> Self {
        let mut themes = Vec::new();
        themes.push(Theme::default());
        
        // Light theme
        themes.push(Theme {
            name: "Light".to_string(),
            background_color: [255, 255, 255],
            grid_color: [240, 240, 240],
            candle_up_color: [76, 175, 80],
            candle_down_color: [244, 67, 54],
            text_color: [0, 0, 0],
            border_color: [224, 224, 224],
        });
        
        Self {
            themes,
            current_theme: 0,
        }
    }
    
    pub fn get_current_theme(&self) -> &Theme {
        &self.themes[self.current_theme]
    }
    
    pub fn set_theme(&mut self, index: usize) {
        if index < self.themes.len() {
            self.current_theme = index;
        }
    }
    
    pub fn get_themes(&self) -> &[Theme] {
        &self.themes
    }
}
