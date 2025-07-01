# ChartByMe Web Application

## Overview

The ChartByMe web application is a professional, interactive charting tool built with Rust, WebAssembly, and egui. It provides TradingView-style chart functionality that runs directly in the browser.

## Features

### Chart Rendering

- **Professional Candlestick Charts**: High-quality OHLCV candlestick rendering with proper bullish/bearish coloring
- **Interactive Crosshair**: Real-time price tracking with detailed OHLCV tooltips
- **Price Axis**: Professional price labels with automatic scaling
- **Grid Lines**: Clean grid overlay for better chart readability
- **Auto-scaling**: Automatic price range adjustment based on visible data

### User Interactions

- **Panning**: Drag to scroll through historical data
- **Zooming**: Mouse wheel to zoom in/out on the chart
- **Hover Information**: Real-time price and candle data on mouse hover
- **Chart Controls**: Sidebar controls for chart customization

### Configuration

- **Symbol Selection**: Configurable trading pair/symbol
- **Timeframe Selection**: Multiple timeframe options (1m, 5m, 15m, 30m, 1h, 4h, 1d)
- **Chart Type Selection**: Support for different chart types (Candlestick, Line, Area, Bar)
- **View Controls**: Adjustable visible candles count and start position
- **Toggle Options**: Show/hide crosshair, toolbar, and sidebar

### Data Management

- **Sample Data Generation**: Built-in realistic market data generator
- **Multiple Data Sizes**: Generate 100, 500, or 1000 candles
- **Realistic Price Movement**: Volatility-based price simulation with trends

## Architecture

### Technology Stack

- **Rust**: Core application logic
- **WebAssembly (WASM)**: Browser compatibility
- **egui**: Immediate mode GUI framework
- **eframe**: Web framework for egui
- **Trunk**: Build tool and development server

### Project Structure

```
chart-web/
├── src/
│   ├── lib.rs          # Main application logic
│   ├── utils.rs        # Utility functions
│   └── ...
├── index.html          # HTML template
├── Cargo.toml          # Dependencies and configuration
├── Trunk.toml          # Trunk build configuration
└── dist/               # Built artifacts
```

### Core Components

#### ChartByMeWebApp

Main application struct containing:

- Chart configuration (symbol, timeframe, chart type)
- Market data (candlestick data)
- Chart view state (zoom, pan position)
- Interaction state (crosshair, selections)
- UI state (show/hide panels)

#### ChartRenderer

Static utility class for chart rendering:

- Candlestick rendering with proper styling
- Price axis with automatic label generation
- Crosshair with price tracking
- Price-to-pixel coordinate conversion

#### ChartView

Chart viewport management:

- Visible candles count
- Start index for panning
- Price range calculation
- Auto-scaling functionality

#### ChartInteraction

User interaction state:

- Crosshair position tracking
- Selected candle information
- Hover state management

## Building and Running

### Prerequisites

- Rust (latest stable)
- wasm-pack: `cargo install wasm-pack`
- Trunk: `cargo install trunk`
- wasm32-unknown-unknown target: `rustup target add wasm32-unknown-unknown`

### Development

```bash
# Navigate to web app directory
cd chart-web

# Start development server
trunk serve --port 8080

# Open browser to http://localhost:8080
```

### Production Build

```bash
# Build for production
trunk build --release

# Serve built files from dist/
```

## Integration with Modular Architecture

The web application integrates with the broader ChartByMe ecosystem:

### chart-common

- Shared data types (Candle, ChartConfig, TimeFrame, etc.)
- Common error handling
- Configuration structures

### Future Integrations

- **chart-data**: Real-time data feeds, file loading, API integration
- **chart-core**: Advanced rendering, technical indicators, drawing tools
- **Python ML Bridge**: Machine learning analysis and predictions

## Browser Compatibility

The application targets modern browsers with WebAssembly support:

- Chrome/Chromium 57+
- Firefox 52+
- Safari 11+
- Edge 16+

## Performance

The web application is optimized for performance:

- WebAssembly for near-native speed
- Efficient rendering with minimal redraws
- Responsive interactions even with large datasets
- Memory-efficient data structures

## Next Steps

### Immediate Enhancements

1. **Technical Indicators**: Moving averages, RSI, MACD
2. **Drawing Tools**: Trend lines, shapes, annotations
3. **Multiple Timeframes**: Chart time frame switching
4. **Data Export**: Save/load chart configurations

### Advanced Features

1. **Real-time Data**: WebSocket integration for live market data
2. **Multiple Charts**: Split-screen and overlay capabilities
3. **Custom Themes**: Dark/light themes and color customization
4. **Advanced Analytics**: Volume analysis, pattern recognition

### Mobile Support

1. **Touch Interactions**: Pan, zoom, and selection for mobile
2. **Responsive Layout**: Mobile-optimized UI
3. **Progressive Web App**: Offline capability and app-like experience

## Contributing

The codebase follows Rust best practices with clear separation of concerns. Key areas for contribution:

- Chart rendering enhancements
- New indicator implementations
- UI/UX improvements
- Performance optimizations
- Browser compatibility testing
