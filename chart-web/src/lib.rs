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

use chrono::{Utc, TimeZone, Duration};
use chart_common::{Candle, ChartConfig, ChartType, TimeFrame};

/// Chart view state for panning and zooming
#[derive(Debug, Clone)]
pub struct ChartView {
    pub visible_candles: usize,
    pub start_index: usize,
    pub price_range: (f64, f64),
    pub auto_scale: bool,
}

impl Default for ChartView {
    fn default() -> Self {
        Self {
            visible_candles: 100,
            start_index: 0,
            price_range: (0.0, 100000.0),
            auto_scale: true,
        }
    }
}

/// Chart interaction state
#[derive(Debug, Clone)]
pub struct ChartInteraction {
    pub crosshair_pos: Option<egui::Pos2>,
    pub show_crosshair: bool,
    pub selected_candle: Option<usize>,
}

impl Default for ChartInteraction {
    fn default() -> Self {
        Self {
            crosshair_pos: None,
            show_crosshair: true,
            selected_candle: None,
        }
    }
}

/// Chart rendering utilities
struct ChartRenderer;

impl ChartRenderer {
    fn calculate_price_range(candles: &[Candle]) -> (f64, f64) {
        if candles.is_empty() {
            return (0.0, 1.0);
        }
        
        let mut min_price = f64::INFINITY;
        let mut max_price = f64::NEG_INFINITY;
        
        for candle in candles {
            min_price = min_price.min(candle.low);
            max_price = max_price.max(candle.high);
        }
        
        // Add some padding
        let range = max_price - min_price;
        let padding = range * 0.05;
        (min_price - padding, max_price + padding)
    }
    
    fn price_to_y(price: f64, min_price: f64, max_price: f64, rect: egui::Rect) -> f32 {
        let normalized = (max_price - price) / (max_price - min_price);
        rect.top() + (normalized as f32 * rect.height())
    }
    
    fn render_candlestick(
        painter: &egui::Painter,
        candle: &Candle,
        x: f32,
        width: f32,
        min_price: f64,
        max_price: f64,
        rect: egui::Rect,
    ) {
        let high_y = Self::price_to_y(candle.high, min_price, max_price, rect);
        let low_y = Self::price_to_y(candle.low, min_price, max_price, rect);
        let open_y = Self::price_to_y(candle.open, min_price, max_price, rect);
        let close_y = Self::price_to_y(candle.close, min_price, max_price, rect);
        
        let is_bullish = candle.close >= candle.open;
        let color = if is_bullish {
            egui::Color32::from_rgb(38, 166, 154) // Green
        } else {
            egui::Color32::from_rgb(239, 83, 80) // Red
        };
        
        // Draw wick (high-low line)
        painter.line_segment(
            [egui::pos2(x, high_y), egui::pos2(x, low_y)],
            egui::Stroke::new(1.0, color),
        );
        
        // Draw body
        let body_width = width * 0.8;
        let body_rect = egui::Rect::from_min_max(
            egui::pos2(x - body_width / 2.0, open_y.min(close_y)),
            egui::pos2(x + body_width / 2.0, open_y.max(close_y)),
        );
        
        if is_bullish {
            // Hollow candle for bullish
            painter.rect_stroke(body_rect, egui::Rounding::ZERO, egui::Stroke::new(1.0, color));
        } else {
            // Filled candle for bearish
            painter.rect_filled(body_rect, egui::Rounding::ZERO, color);
        }
    }
    
    fn render_price_axis(
        ui: &mut egui::Ui,
        rect: egui::Rect,
        min_price: f64,
        max_price: f64,
    ) {
        let price_range = max_price - min_price;
        let step_count = 8;
        let price_step = price_range / step_count as f64;
        
        for i in 0..=step_count {
            let price = min_price + (i as f64 * price_step);
            let y = Self::price_to_y(price, min_price, max_price, rect);
            
            // Draw price line
            ui.painter().line_segment(
                [egui::pos2(rect.right() - 5.0, y), egui::pos2(rect.right(), y)],
                egui::Stroke::new(1.0, egui::Color32::GRAY),
            );
            
            // Draw price label
            let text = format!("{:.0}", price);
            ui.painter().text(
                egui::pos2(rect.right() + 5.0, y),
                egui::Align2::LEFT_CENTER,
                text,
                egui::FontId::monospace(12.0),
                egui::Color32::LIGHT_GRAY,
            );
        }
    }
    
    fn render_crosshair(
        painter: &egui::Painter,
        pos: egui::Pos2,
        rect: egui::Rect,
        price: f64,
        candle: Option<&Candle>,
    ) {
        let crosshair_color = egui::Color32::from_rgba_unmultiplied(255, 255, 255, 128);
        
        // Vertical line
        painter.line_segment(
            [egui::pos2(pos.x, rect.top()), egui::pos2(pos.x, rect.bottom())],
            egui::Stroke::new(1.0, crosshair_color),
        );
        
        // Horizontal line
        painter.line_segment(
            [egui::pos2(rect.left(), pos.y), egui::pos2(rect.right(), pos.y)],
            egui::Stroke::new(1.0, crosshair_color),
        );
        
        // Price label
        let price_text = format!("{:.2}", price);
        let text_rect = egui::Rect::from_min_size(
            egui::pos2(rect.right() + 2.0, pos.y - 8.0),
            egui::vec2(60.0, 16.0),
        );
        painter.rect_filled(text_rect, egui::Rounding::same(2.0), egui::Color32::BLACK);
        painter.text(
            text_rect.center(),
            egui::Align2::CENTER_CENTER,
            price_text,
            egui::FontId::monospace(12.0),
            egui::Color32::WHITE,
        );
        
        // Candle info tooltip
        if let Some(candle) = candle {
            let tooltip_text = format!(
                "O: {:.2}\nH: {:.2}\nL: {:.2}\nC: {:.2}\nV: {:.0}",
                candle.open, candle.high, candle.low, candle.close, candle.volume
            );
            
            let tooltip_pos = egui::pos2(pos.x + 10.0, pos.y - 50.0);
            let tooltip_rect = egui::Rect::from_min_size(tooltip_pos, egui::vec2(100.0, 70.0));
            
            painter.rect_filled(
                tooltip_rect,
                egui::Rounding::same(4.0),
                egui::Color32::from_rgba_unmultiplied(0, 0, 0, 200),
            );
            painter.rect_stroke(
                tooltip_rect,
                egui::Rounding::same(4.0),
                egui::Stroke::new(1.0, egui::Color32::GRAY),
            );
            painter.text(
                tooltip_rect.center(),
                egui::Align2::CENTER_CENTER,
                tooltip_text,
                egui::FontId::monospace(10.0),
                egui::Color32::WHITE,
            );
        }
    }
}

/// Generate sample candle data for the web app using JS random
pub fn generate_sample_data(count: usize) -> Vec<Candle> {
    let mut data = Vec::new();
    let mut price = 50000.0;
    let mut timestamp = Utc.timestamp_opt(1640995200, 0).unwrap(); // Jan 1, 2022
    
    for _ in 0..count {
        // Generate realistic price movement using JS random
        let volatility = 0.02; // 2% volatility
        let trend = (js_sys::Math::random() - 0.5) * 0.002; // Small trend bias
        
        let open = price;
        let price_change = price * (trend + (js_sys::Math::random() - 0.5) * volatility);
        let close = open + price_change;
        
        // Generate high and low based on open/close
        let max_oc = open.max(close);
        let min_oc = open.min(close);
        
        let wick_factor = 0.01; // 1% additional wick range
        let high = max_oc + (price * wick_factor * js_sys::Math::random());
        let low = min_oc - (price * wick_factor * js_sys::Math::random());
        
        // Generate volume
        let base_volume = 1000.0;
        let volume = base_volume * (0.5 + js_sys::Math::random() * 1.5);
        
        data.push(Candle {
            timestamp,
            open,
            high,
            low,
            close,
            volume,
        });
        
        price = close;
        timestamp = timestamp + Duration::hours(1);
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
                Box::new(|cc| Ok(Box::new(ChartByMeWebApp::new(cc)))),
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
    config: ChartConfig,
    data: Vec<Candle>,
    view: ChartView,
    interaction: ChartInteraction,
    show_sidebar: bool,
    show_toolbar: bool,
}

impl ChartByMeWebApp {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        Self {
            config: ChartConfig::default(),
            data: generate_sample_data(500),
            view: ChartView::default(),
            interaction: ChartInteraction::default(),
            show_sidebar: true,
            show_toolbar: true,
        }
    }
    
    fn update_view(&mut self) {
        if self.view.auto_scale && !self.data.is_empty() {
            let start = self.view.start_index;
            let end = (start + self.view.visible_candles).min(self.data.len());
            if start < end {
                let visible_data = &self.data[start..end];
                self.view.price_range = ChartRenderer::calculate_price_range(visible_data);
            }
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
                    if ui.button("Generate 100 Candles").clicked() {
                        self.data = generate_sample_data(100);
                        self.view = ChartView::default();
                    }
                    if ui.button("Generate 500 Candles").clicked() {
                        self.data = generate_sample_data(500);
                        self.view = ChartView::default();
                    }
                    if ui.button("Generate 1000 Candles").clicked() {
                        self.data = generate_sample_data(1000);
                        self.view = ChartView::default();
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
                    ui.text_edit_singleline(&mut self.config.symbol);
                    
                    ui.separator();
                    
                    ui.label("Timeframe:");
                    egui::ComboBox::from_id_source("timeframe")
                        .selected_text(format!("{:?}", self.config.timeframe))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.config.timeframe, TimeFrame::M1, "1m");
                            ui.selectable_value(&mut self.config.timeframe, TimeFrame::M5, "5m");
                            ui.selectable_value(&mut self.config.timeframe, TimeFrame::M15, "15m");
                            ui.selectable_value(&mut self.config.timeframe, TimeFrame::M30, "30m");
                            ui.selectable_value(&mut self.config.timeframe, TimeFrame::H1, "1h");
                            ui.selectable_value(&mut self.config.timeframe, TimeFrame::H4, "4h");
                            ui.selectable_value(&mut self.config.timeframe, TimeFrame::D1, "1d");
                        });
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
                        egui::ComboBox::from_id_source("chart_type")
                            .selected_text(format!("{:?}", self.config.chart_type))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.config.chart_type, ChartType::Candlestick, "Candlestick");
                                ui.selectable_value(&mut self.config.chart_type, ChartType::Line, "Line");
                                ui.selectable_value(&mut self.config.chart_type, ChartType::Area, "Area");
                                ui.selectable_value(&mut self.config.chart_type, ChartType::Bar, "Bar");
                            });
                        
                        ui.add_space(20.0);
                        ui.heading("Chart Controls");
                        ui.separator();
                        
                        ui.horizontal(|ui| {
                            ui.label("Visible Candles:");
                            ui.add(egui::DragValue::new(&mut self.view.visible_candles).range(10..=1000));
                        });
                        
                        ui.horizontal(|ui| {
                            ui.label("Start Index:");
                            ui.add(egui::DragValue::new(&mut self.view.start_index).range(0..=self.data.len().saturating_sub(1)));
                        });
                        
                        ui.checkbox(&mut self.view.auto_scale, "Auto Scale");
                        ui.checkbox(&mut self.interaction.show_crosshair, "Show Crosshair");
                        
                        if ui.button("Reset View").clicked() {
                            self.view = ChartView::default();
                        }
                        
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
            
            // Update chart view
            self.update_view();
            
            // Chart rendering
            let available_size = ui.available_size();
            let chart_rect = egui::Rect::from_min_size(
                ui.cursor().min,
                egui::vec2(available_size.x - 80.0, available_size.y - 30.0), // Leave space for price axis
            );
            
            let (response, painter) = ui.allocate_painter(available_size, egui::Sense::drag());
            
            // Draw chart background
            let rect = response.rect;
            painter.rect_filled(rect, egui::Rounding::ZERO, egui::Color32::from_gray(20));
            
            // Draw grid lines
            let grid_color = egui::Color32::from_gray(40);
            for i in 1..10 {
                let x = chart_rect.left() + (chart_rect.width() / 10.0) * i as f32;
                painter.line_segment([egui::pos2(x, chart_rect.top()), egui::pos2(x, chart_rect.bottom())], egui::Stroke::new(1.0, grid_color));
                
                let y = chart_rect.top() + (chart_rect.height() / 10.0) * i as f32;
                painter.line_segment([egui::pos2(chart_rect.left(), y), egui::pos2(chart_rect.right(), y)], egui::Stroke::new(1.0, grid_color));
            }
            
            // Draw candlestick chart
            if !self.data.is_empty() {
                let start_idx = self.view.start_index;
                let end_idx = (start_idx + self.view.visible_candles).min(self.data.len());
                let visible_data = &self.data[start_idx..end_idx];
                
                if !visible_data.is_empty() {
                    let candle_width = chart_rect.width() / visible_data.len() as f32;
                    let (min_price, max_price) = self.view.price_range;
                    
                    // Render each candlestick
                    for (i, candle) in visible_data.iter().enumerate() {
                        let x = chart_rect.left() + (i as f32 * candle_width) + (candle_width / 2.0);
                        ChartRenderer::render_candlestick(
                            &painter,
                            candle,
                            x,
                            candle_width,
                            min_price,
                            max_price,
                            chart_rect,
                        );
                    }
                    
                    // Render price axis
                    ChartRenderer::render_price_axis(ui, chart_rect, min_price, max_price);
                }
            }
            
            // Draw crosshair
            if self.interaction.show_crosshair {
                if let Some(crosshair_pos) = self.interaction.crosshair_pos {
                    let price_ratio = (crosshair_pos.y - chart_rect.top()) / chart_rect.height();
                    let price = self.view.price_range.1 - (price_ratio as f64 * (self.view.price_range.1 - self.view.price_range.0));
                    let candle_index = ((crosshair_pos.x - chart_rect.left()) / chart_rect.width() * self.view.visible_candles as f32).round() as usize;
                    
                    // Clamp to visible range
                    let start_index = self.view.start_index;
                    let end_index = (start_index + self.view.visible_candles).min(self.data.len());
                    let visible_range = start_index..end_index;
                    
                    let candle = if visible_range.contains(&candle_index) {
                        Some(&self.data[candle_index])
                    } else {
                        None
                    };
                    
                    ChartRenderer::render_crosshair(&painter, crosshair_pos, chart_rect, price, candle);
                }
            }
            
            // Handle mouse interactions for panning/zooming
            if response.hovered() {
                if let Some(hover_pos) = response.hover_pos() {
                    if chart_rect.contains(hover_pos) {
                        self.interaction.crosshair_pos = Some(hover_pos);
                    }
                }
            } else {
                self.interaction.crosshair_pos = None;
            }
            
            if response.dragged() {
                let delta_x = response.drag_delta().x;
                let candles_per_pixel = self.view.visible_candles as f32 / chart_rect.width();
                let candle_delta = (delta_x * candles_per_pixel) as i32;
                
                self.view.start_index = (self.view.start_index as i32 - candle_delta)
                    .max(0)
                    .min(self.data.len().saturating_sub(self.view.visible_candles) as i32) as usize;
            }
            
            // Zoom with scroll wheel
            if response.hover_pos().is_some() {
                ui.input(|i| {
                    let scroll_delta = i.raw_scroll_delta.y;
                    if scroll_delta != 0.0 {
                        let zoom_factor = if scroll_delta > 0.0 { 0.9 } else { 1.1 };
                        self.view.visible_candles = ((self.view.visible_candles as f32 * zoom_factor) as usize)
                            .max(10)
                            .min(self.data.len());
                    }
                });
            }
            
            // Show loading message if no data
            if self.data.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.label("No data available. Generate sample data from the Data menu.");
                });
            }
        });
        
        // Update interaction state on mouse move
        if let Some(pos) = ctx.pointer_interact_pos() {
            self.interaction.crosshair_pos = Some(pos);
        }
    }
}
