// Data providers module - placeholder for future implementations
use chart_common::*;

pub struct FileProvider {
    pub path: String,
}

impl FileProvider {
    pub fn new(path: String) -> Self {
        Self { path }
    }
}

// Future implementations for API providers, WebSocket providers, etc.
