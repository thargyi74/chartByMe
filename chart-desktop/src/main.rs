use eframe::egui;
use chart_common::*;
use chart_core::ChartEngine;
use chart_data::DataGenerator;

fn main() -> Result<(), eframe::Error> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([800.0, 600.0]),
        ..Default::default()
    };

    eframe::run_native(
        "ChartByMe",
        options,
        Box::new(|cc| {
            // Setup custom fonts if needed
            configure_fonts(&cc.egui_ctx);
            
            Ok(Box::new(ChartByMeApp::new(cc)))
        }),
    )
}

fn configure_fonts(ctx: &egui::Context) {
    let fonts = egui::FontDefinitions::default();
    
    // You can add custom fonts here
    // fonts.font_data.insert(
    //     "custom_font".to_owned(),
    //     egui::FontData::from_static(include_bytes!("../assets/fonts/custom.ttf")),
    // );
    
    ctx.set_fonts(fonts);
}

struct ChartByMeApp {
    chart_engine: ChartEngine,
    show_sidebar: bool,
    show_toolbar: bool,
}

impl ChartByMeApp {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let config = ChartConfig::default();
        let mut chart_engine = ChartEngine::new(config);
        
        // Generate some sample data
        let mut generator = DataGenerator::new(Some(42));
        let data = generator.generate_candles(500, TimeFrame::H1, 50000.0);
        chart_engine.set_data(data);
        
        Self {
            chart_engine,
            show_sidebar: true,
            show_toolbar: true,
        }
    }
}

impl eframe::App for ChartByMeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Top menu bar
        egui::TopBottomPanel::top("top_panel").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("New Chart").clicked() {
                        // TODO: Implement new chart
                    }
                    if ui.button("Open...").clicked() {
                        // TODO: Implement file opening
                    }
                    if ui.button("Save").clicked() {
                        // TODO: Implement saving
                    }
                    ui.separator();
                    if ui.button("Exit").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
                
                ui.menu_button("View", |ui| {
                    ui.checkbox(&mut self.show_toolbar, "Show Toolbar");
                    ui.checkbox(&mut self.show_sidebar, "Show Sidebar");
                });
                
                ui.menu_button("Data", |ui| {
                    if ui.button("Generate Sample Data").clicked() {
                        let mut generator = DataGenerator::new(None);
                        let data = generator.generate_candles(1000, TimeFrame::H1, 50000.0);
                        self.chart_engine.set_data(data);
                    }
                });
            });
        });

        // Toolbar
        if self.show_toolbar {
            egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Symbol:");
                    ui.text_edit_singleline(&mut self.chart_engine.get_config().symbol.clone());
                    
                    ui.separator();
                    
                    ui.label("Timeframe:");
                    let mut current_timeframe = self.chart_engine.get_config().timeframe;
                    egui::ComboBox::from_label("")
                        .selected_text(format!("{:?}", current_timeframe))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut current_timeframe, TimeFrame::M1, "1m");
                            ui.selectable_value(&mut current_timeframe, TimeFrame::M5, "5m");
                            ui.selectable_value(&mut current_timeframe, TimeFrame::M15, "15m");
                            ui.selectable_value(&mut current_timeframe, TimeFrame::H1, "1h");
                            ui.selectable_value(&mut current_timeframe, TimeFrame::D1, "1d");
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
                        let mut current_chart_type = self.chart_engine.get_config().chart_type;
                        egui::ComboBox::from_label("")
                            .selected_text(format!("{:?}", current_chart_type))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut current_chart_type, ChartType::Candlestick, "Candlestick");
                                ui.selectable_value(&mut current_chart_type, ChartType::Line, "Line");
                                ui.selectable_value(&mut current_chart_type, ChartType::Area, "Area");
                                ui.selectable_value(&mut current_chart_type, ChartType::Bar, "Bar");
                            });
                        
                        ui.add_space(20.0);
                        ui.heading("Data Info");
                        ui.separator();
                        
                        let data = self.chart_engine.get_data();
                        ui.label(format!("Candles: {}", data.len()));
                        
                        if let (Some(first), Some(last)) = (data.first(), data.last()) {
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
            ui.heading("Chart Area");
            
            // Placeholder for actual chart rendering
            let available_size = ui.available_size();
            let (response, painter) = ui.allocate_painter(available_size, egui::Sense::drag());
            
            // Draw a simple placeholder chart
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
            
            // Draw simple candlestick representation
            let data = self.chart_engine.get_data();
            if !data.is_empty() {
                let candle_width = rect.width() / data.len().min(100) as f32;
                let price_range = data.iter().map(|c| c.high).fold(0.0f64, f64::max) - 
                                 data.iter().map(|c| c.low).fold(f64::INFINITY, f64::min);
                
                if price_range > 0.0 {
                    for (i, candle) in data.iter().take(100).enumerate() {
                        let x = rect.left() + (i as f32 * candle_width) + (candle_width / 2.0);
                        let high_y = rect.top() + ((data.iter().map(|c| c.high).fold(0.0f64, f64::max) - candle.high) / price_range * rect.height() as f64) as f32;
                        let low_y = rect.top() + ((data.iter().map(|c| c.high).fold(0.0f64, f64::max) - candle.low) / price_range * rect.height() as f64) as f32;
                        let open_y = rect.top() + ((data.iter().map(|c| c.high).fold(0.0f64, f64::max) - candle.open) / price_range * rect.height() as f64) as f32;
                        let close_y = rect.top() + ((data.iter().map(|c| c.high).fold(0.0f64, f64::max) - candle.close) / price_range * rect.height() as f64) as f32;
                        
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
            if data.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.label("No data available. Generate sample data from the Data menu.");
                });
            }
        });

        // Status bar
        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Ready");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!("FPS: {:.1}", ctx.input(|i| i.unstable_dt).recip()));
                });
            });
        });
    }
}
