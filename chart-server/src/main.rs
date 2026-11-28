mod config;
#[cfg(test)]
mod fake;
mod hub;

use std::process::ExitCode;

fn main() -> ExitCode {
    let text = std::fs::read_to_string("config.local.toml").ok();
    match config::parse_config(text.as_deref(), &|name| std::env::var(name).ok()) {
        Ok(cfg) => {
            println!("chart-server: config OK (port {})", cfg.server.port);
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Error: {e}");
            ExitCode::FAILURE
        }
    }
}
