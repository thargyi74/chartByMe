// Data cache module - placeholder for future implementations
use chart_common::*;
use std::collections::HashMap;

pub struct DataCache {
    cache: HashMap<String, Vec<Candle>>,
}

impl DataCache {
    pub fn new() -> Self {
        Self {
            cache: HashMap::new(),
        }
    }
    
    pub fn get(&self, key: &str) -> Option<&Vec<Candle>> {
        self.cache.get(key)
    }
    
    pub fn set(&mut self, key: String, data: Vec<Candle>) {
        self.cache.insert(key, data);
    }
}
