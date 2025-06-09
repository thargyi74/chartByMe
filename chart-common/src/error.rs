use thiserror::Error;

#[derive(Error, Debug)]
pub enum ChartError {
    #[error("Data source error: {0}")]
    DataSource(String),
    
    #[error("Rendering error: {0}")]
    Rendering(String),
    
    #[error("Configuration error: {0}")]
    Config(String),
    
    #[error("Network error: {0}")]
    Network(#[from] reqwest::Error),
    
    #[error("JSON parsing error: {0}")]
    Json(#[from] serde_json::Error),
    
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    
    #[error("Invalid timeframe")]
    InvalidTimeFrame,
    
    #[error("Invalid data format")]
    InvalidDataFormat,
    
    #[error("Chart not found: {id}")]
    ChartNotFound { id: String },
    
    #[error("Unknown error: {0}")]
    Unknown(String),
}

pub type ChartResult<T> = Result<T, ChartError>;
