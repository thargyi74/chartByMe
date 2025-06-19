// Drawing tools module
use chart_common::*;

pub struct DrawingEngine {
    tools: Vec<DrawingTool>,
}

impl DrawingEngine {
    pub fn new() -> Self {
        Self {
            tools: Vec::new(),
        }
    }
    
    pub fn add_tool(&mut self, tool: DrawingTool) {
        self.tools.push(tool);
    }
    
    pub fn remove_tool(&mut self, index: usize) {
        if index < self.tools.len() {
            self.tools.remove(index);
        }
    }
    
    pub fn get_tools(&self) -> &[DrawingTool] {
        &self.tools
    }
}
