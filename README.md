# ChartByMe

A high-performance, cross-platform charting application built in Rust with TradingView-quality visualization capabilities.

## Architecture Overview

```
chartByMe/
├── chart-core/          # Core charting engine and rendering
├── chart-data/          # Data management, sources, and processing
├── chart-web/           # WebAssembly web implementation
├── chart-desktop/       # Native desktop application (eframe)
└── chart-common/        # Shared types, utilities, and traits
```

## Features

- **Multi-Platform**: Web (WASM), Desktop (Windows/Mac/Linux)
- **High Performance**: GPU-accelerated rendering with wgpu and egui
- **Data Flexibility**: File loading, data generation, extensible data sources
- **Interactive**: Real-time pan/zoom, crosshair with OHLCV tooltips
- **Professional**: TradingView-quality candlestick charts

## Quick Start

### Prerequisites

- Rust 1.70+ with `wasm32-unknown-unknown` target
- Git
- For web development: `cargo install trunk`
- Optional: Python 3.8+ (for future ML components)

### Development

```bash
# Clone and setup
git clone <repo-url>
cd chartByMe

# Run desktop app
cargo run -p chart-desktop

# Build web version (requires trunk)
cargo install trunk
cd chart-web
trunk serve --port 8080
```

### Available Commands

```bash
# Build all components
cargo build --workspace

# Run tests
cargo test --workspace

# Run tests for specific crate
cargo test -p chart-common
cargo test -p chart-data
cargo test -p chart-core

# Format code
cargo fmt --all

# Check for issues
cargo clippy --workspace -- -D warnings

# Check without building
cargo check --workspace

# Run desktop app with optimizations
cargo run -p chart-desktop --release
```

### Project Structure

```
chartByMe/
├── chart-common/        # Shared types and utilities
│   ├── src/
│   │   ├── types.rs     # Core data types (Candle, ChartConfig, etc.)
│   │   ├── error.rs     # Error handling
│   │   ├── config.rs    # Application configuration
│   │   └── utils.rs     # Utility functions
│   └── Cargo.toml
├── chart-data/          # Data management
│   ├── src/
│   │   ├── providers.rs # Data source implementations
│   │   ├── generators.rs # Sample data generation
│   │   ├── processors.rs # Data processing
│   │   └── cache.rs     # Data caching
│   └── Cargo.toml
├── chart-core/          # Core charting engine
│   ├── src/
│   │   ├── chart.rs     # Chart types and logic
│   │   ├── renderer.rs  # Rendering engine
│   │   ├── indicators.rs # Technical indicators
│   │   ├── drawing.rs   # Drawing tools
│   │   └── themes.rs    # Theme system
│   └── Cargo.toml
├── chart-desktop/       # Desktop application
│   ├── src/
│   │   └── main.rs      # egui-based desktop app
│   └── Cargo.toml
├── chart-web/           # Web application
│   ├── src/
│   │   └── lib.rs       # WebAssembly implementation
│   ├── index.html
│   └── Cargo.toml
└── README.md
```

#### Module Descriptions

- **chart-common**: Contains all shared types, error handling, and utilities
- **chart-data**: Handles all data operations (loading, generation, caching, API calls)
- **chart-core**: Core charting engine with rendering and chart logic
- **chart-desktop**: Desktop application using egui for immediate mode GUI
- **chart-web**: Web application using WebAssembly

## Current Status

ChartByMe is in active development with the following features implemented:

### Features Implemented (MVP)

- ✅ **Basic project structure**: Modular workspace architecture
- ✅ **Desktop Application**: Cross-platform native app with egui
- ✅ **Web Application**: WebAssembly implementation with trunk build system
- ✅ **Professional Charts**: High-quality candlestick rendering
- ✅ **Interactive Features**: Pan, zoom, crosshair with OHLCV tooltips
- ✅ **Sample Data**: Built-in data generation for testing
- ✅ **Configuration Management**: Centralized config system
- ✅ **Error Handling**: Comprehensive error management

### Next Steps

- 🔄 **GPU Rendering**: Proper chart rendering with wgpu
- 🔄 **File Data Loading**: CSV and JSON data import
- 🔄 **API Integration**: Real-time market data connections
- 🔄 **Technical Indicators**: MA, RSI, MACD implementations
- 🔄 **Drawing Tools**: Trend lines, shapes, annotations
- 🔄 **Real-time Streaming**: Live data feeds

## Development Phases

1. **MVP** ✅: Basic candlestick charts with sample data generation
2. **Core Features**: Technical indicators, drawing tools, themes
3. **Data Integration**: API connections, file loading, real-time market feeds
4. **ML Integration**: Python analysis tools and custom indicators
5. **Platform Expansion**: Mobile apps and advanced analytics

## Architecture Notes

The modular architecture allows for:

- **Easy testing**: Individual components can be tested independently
- **Platform-specific implementations**: Clean separation between core logic and platform code
- **Future expansion**: Mobile platforms and advanced features
- **Clean separation of concerns**: Each crate has a well-defined responsibility

## Contributing

1. **Create a feature branch** from main
2. **Make your changes** following Rust best practices
3. **Run tests**: `cargo test --workspace`
4. **Format code**: `cargo fmt --all`
5. **Check with clippy**: `cargo clippy --workspace -- -D warnings`
6. **Submit a pull request** with a clear description

All contributions are welcome! Whether it's bug fixes, new features, documentation improvements, or performance optimizations.

## License

MIT License
