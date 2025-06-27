mod utils;

use wasm_bindgen::prelude::*;

// When the `wee_alloc` feature is enabled, use `wee_alloc` as the global
// allocator.
#[cfg(feature = "wee_alloc")]
#[global_allocator]
static ALLOC: wee_alloc::WeeAlloc = wee_alloc::WeeAlloc::INIT;

#[wasm_bindgen]
extern "C" {
    fn alert(s: &str);
}

#[wasm_bindgen]
pub fn greet() {
    alert("Hello, chart-web!");
}

use serde::{Deserialize, Serialize};
use chrono::{DateTime, Utc, TimeZone};

/// Minimal candle data structure for web build
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MinimalCandle {
    pub timestamp: DateTime<Utc>,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
}

/// Generate sample candle data for the web app
pub fn generate_sample_data(count: usize) -> Vec<MinimalCandle> {
    let mut data = Vec::new();
    let mut price = 50000.0;
    let mut timestamp = Utc.timestamp_opt(1640995200, 0).unwrap(); // Jan 1, 2022
    
    for _ in 0..count {
        let change = (js_sys::Math::random() - 0.5) * 2000.0;
        let open = price;
        let close = price + change;
        let high = open.max(close) + js_sys::Math::random() * 500.0;
        let low = open.min(close) - js_sys::Math::random() * 500.0;
        let volume = js_sys::Math::random() * 1000.0;
        
        data.push(MinimalCandle {
            timestamp,
            open,
            high,
            low,
            close,
            volume,
        });
        
        price = close;
        timestamp = timestamp + chrono::Duration::hours(1);
    }
    
    data
}

/// Main entry point for the web application
#[wasm_bindgen(start)]
pub fn main() {
    utils::set_panic_hook();
    
    // This gives us better error messages in debug mode.
    // It's disabled in release mode so it doesn't bloat up the file size.
    #[cfg(debug_assertions)]
    console_error_panic_hook::set_once();

    let web_options = eframe::WebOptions::default();
    
    wasm_bindgen_futures::spawn_local(async {
        let start_result = eframe::WebRunner::new()
            .start(
                "chartbyme_canvas", // hardcode it
                web_options,
                Box::new(|cc| Box::new(ChartByMeWebApp::new(cc))),
            )
            .await;

        // Remove the loading text and spinner:
        if let Some(loading_text) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("loading_text"))
        {
            match start_result {
                Ok(_) => {
                    loading_text.remove();
                }
                Err(e) => {
                    loading_text.set_inner_html(
                        "<p> The app has crashed. See the developer console for details. </p>",
                    );
                    panic!("Failed to start eframe: {e:?}");
                }
            }
        }
    });
}

/// Web application struct
pub struct ChartByMeWebApp {
    data: Vec<MinimalCandle>,
    show_sidebar: bool,
    show_toolbar: bool,
    symbol: String,
}

impl ChartByMeWebApp {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        Self {
            data: generate_sample_data(500),
            show_sidebar: true,
            show_toolbar: true,
            symbol: "BTC/USD".to_string(),
        }
    }
}

impl eframe::App for ChartByMeWebApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Top menu bar
        egui::TopBottomPanel::top("top_panel").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("New Chart").clicked() {
                        // TODO: Implement new chart
                    }
                    if ui.button("Save").clicked() {
                        // TODO: Implement saving
                    }
                });
                
                ui.menu_button("View", |ui| {
                    ui.checkbox(&mut self.show_toolbar, "Show Toolbar");
                    ui.checkbox(&mut self.show_sidebar, "Show Sidebar");
                });
                
                ui.menu_button("Data", |ui| {
                    if ui.button("Generate Sample Data").clicked() {
                        self.data = generate_sample_data(1000);
                    }
                });
                
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label("ChartByMe Web");
                });
            });
        });

        // Toolbar
        if self.show_toolbar {
            egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Symbol:");
                    ui.text_edit_singleline(&mut self.symbol);
                    
                    ui.separator();
                    
                    ui.label("Timeframe:");
                    ui.label("1h"); // Static for now
                });
            });
        }

        // Sidebar
        if self.show_sidebar {
            egui::SidePanel::right("sidebar")
                .default_width(250.0)
                .show(ctx, |ui| {
                    ui.vertical(|ui| {
                        ui.heading("Chart Settings");
                        ui.separator();
                        
                        ui.label("Chart Type:");
                        ui.label("Candlestick"); // Static for now
                        
                        ui.add_space(20.0);
                        ui.heading("Data Info");
                        ui.separator();
                        
                        ui.label(format!("Candles: {}", self.data.len()));
                        
                        if let (Some(first), Some(last)) = (self.data.first(), self.data.last()) {
                            ui.label(format!("From: {}", first.timestamp.format("%Y-%m-%d %H:%M")));
                            ui.label(format!("To: {}", last.timestamp.format("%Y-%m-%d %H:%M")));
                            ui.label(format!("Last Price: ${:.2}", last.close));
                            
                            let change = last.close - first.close;
                            let change_percent = (change / first.close) * 100.0;
                            let color = if change >= 0.0 { 
                                egui::Color32::from_rgb(38, 166, 154) 
                            } else { 
                                egui::Color32::from_rgb(239, 83, 80) 
                            };
                            
                            ui.colored_label(color, format!("Change: {:.2} ({:.2}%)", change, change_percent));
                        }
                    });
                });
        }

        // Main chart area
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("ChartByMe Web Chart");
            
            // Chart rendering
            let available_size = ui.available_size();
            let (response, painter) = ui.allocate_painter(available_size, egui::Sense::drag());
            
            // Draw chart background
            let rect = response.rect;
            painter.rect_filled(rect, egui::Rounding::ZERO, egui::Color32::from_gray(20));
            
            // Draw grid lines
            let grid_color = egui::Color32::from_gray(40);
            for i in 1..10 {
                let x = rect.left() + (rect.width() / 10.0) * i as f32;
                painter.line_segment([egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())], egui::Stroke::new(1.0, grid_color));
                
                let y = rect.top() + (rect.height() / 10.0) * i as f32;
                painter.line_segment([egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)], egui::Stroke::new(1.0, grid_color));
            }
            
            // Draw candlestick chart
            if !self.data.is_empty() {
                let visible_candles = 100.min(self.data.len());
                let candle_width = rect.width() / visible_candles as f32;
                let price_range = self.data.iter().take(visible_candles).map(|c| c.high).fold(0.0f64, f64::max) - 
                                 self.data.iter().take(visible_candles).map(|c| c.low).fold(f64::INFINITY, f64::min);
                
                if price_range > 0.0 {
                    let max_price = self.data.iter().take(visible_candles).map(|c| c.high).fold(0.0f64, f64::max);
                    
                    for (i, candle) in self.data.iter().take(visible_candles).enumerate() {
                        let x = rect.left() + (i as f32 * candle_width) + (candle_width / 2.0);
                        let high_y = rect.top() + ((max_price - candle.high) / price_range * rect.height() as f64) as f32;
                        let low_y = rect.top() + ((max_price - candle.low) / price_range * rect.height() as f64) as f32;
                        let open_y = rect.top() + ((max_price - candle.open) / price_range * rect.height() as f64) as f32;
                        let close_y = rect.top() + ((max_price - candle.close) / price_range * rect.height() as f64) as f32;
                        
                        let color = if candle.close >= candle.open {
                            egui::Color32::from_rgb(38, 166, 154)
                        } else {
                            egui::Color32::from_rgb(239, 83, 80)
                        };
                        
                        // Draw wick
                        painter.line_segment([egui::pos2(x, high_y), egui::pos2(x, low_y)], egui::Stroke::new(1.0, color));
                        
                        // Draw body
                        let body_rect = egui::Rect::from_min_max(
                            egui::pos2(x - candle_width * 0.3, open_y.min(close_y)),
                            egui::pos2(x + candle_width * 0.3, open_y.max(close_y))
                        );
                        painter.rect_filled(body_rect, egui::Rounding::ZERO, color);
                    }
                }
            }
            
            // Show loading message if no data
            if self.data.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.label("No data available. Generate sample data from the Data menu.");
                });
            }
        });
    }
}
