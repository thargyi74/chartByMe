//! chart-server settings from `config.local.toml` plus environment overrides.
//!
//! The key and secret never appear in `Debug` output or error messages.

use chart_common::{ChartError, ChartResult};
use chart_data::alpaca::Feed;
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Config {
    pub alpaca: AlpacaSection,
    pub server: ServerSection,
}

#[derive(Clone)]
pub struct AlpacaSection {
    pub key_id: String,
    pub secret_key: String,
    /// Paper-trading keys use a different Trading API host (market calendar).
    pub paper: bool,
    pub history_feed: Feed,
    pub live_feed: Feed,
    /// Use Alpaca's always-on test stream instead of real SPY trades.
    pub test_stream: bool,
}

impl std::fmt::Debug for AlpacaSection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AlpacaSection")
            .field("key_id", &"<redacted>")
            .field("secret_key", &"<redacted>")
            .field("paper", &self.paper)
            .field("history_feed", &self.history_feed)
            .field("live_feed", &self.live_feed)
            .field("test_stream", &self.test_stream)
            .finish()
    }
}

#[derive(Debug, Clone)]
pub struct ServerSection {
    pub port: u16,
    pub history_bars: usize,
    pub dist_dir: PathBuf,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FileConfig {
    alpaca: FileAlpaca,
    server: FileServer,
}

#[derive(Deserialize)]
#[serde(default)]
struct FileAlpaca {
    key_id: Option<String>,
    secret_key: Option<String>,
    paper: bool,
    history_feed: Feed,
    live_feed: Feed,
    test_stream: bool,
}

impl Default for FileAlpaca {
    fn default() -> Self {
        Self {
            key_id: None,
            secret_key: None,
            paper: true,
            history_feed: Feed::Iex,
            live_feed: Feed::Iex,
            test_stream: false,
        }
    }
}

#[derive(Deserialize)]
#[serde(default)]
struct FileServer {
    port: u16,
    history_bars: usize,
    dist_dir: PathBuf,
}

impl Default for FileServer {
    fn default() -> Self {
        Self {
            port: 8787,
            history_bars: 1000,
            dist_dir: PathBuf::from("chart-web/dist"),
        }
    }
}

const MISSING_KEY: &str = "Missing Alpaca key: set key_id and secret_key in config.local.toml, \
or the APCA_API_KEY_ID and APCA_API_SECRET_KEY environment variables";

/// Builds the config from the file's text (if any) and `env` lookups.
pub fn parse_config(
    toml_text: Option<&str>,
    env: &dyn Fn(&str) -> Option<String>,
) -> ChartResult<Config> {
    let file: FileConfig = match toml_text {
        // `message()` leaves out the source snippet, which could echo the key.
        Some(text) => toml::from_str(text)
            .map_err(|e| ChartError::Config(format!("config.local.toml: {}", e.message())))?,
        None => FileConfig::default(),
    };
    let pick = |env_name: &str, from_file: Option<String>| {
        env(env_name)
            .or(from_file)
            .filter(|v| !v.trim().is_empty())
            .ok_or_else(|| ChartError::Config(MISSING_KEY.to_string()))
    };
    Ok(Config {
        alpaca: AlpacaSection {
            key_id: pick("APCA_API_KEY_ID", file.alpaca.key_id)?,
            secret_key: pick("APCA_API_SECRET_KEY", file.alpaca.secret_key)?,
            paper: file.alpaca.paper,
            history_feed: file.alpaca.history_feed,
            live_feed: file.alpaca.live_feed,
            test_stream: file.alpaca.test_stream,
        },
        server: ServerSection {
            port: file.server.port,
            history_bars: file.server.history_bars,
            dist_dir: file.server.dist_dir,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chart_data::alpaca::Feed;

    const KEYS_ONLY: &str = r#"
[alpaca]
key_id = "PKFILEKEY"
secret_key = "filesecret"
"#;

    fn no_env(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn defaults_apply_when_only_keys_given() {
        let c = parse_config(Some(KEYS_ONLY), &no_env).unwrap();
        assert_eq!(c.server.port, 8787);
        assert_eq!(c.server.history_bars, 1000);
        assert_eq!(c.server.dist_dir, std::path::PathBuf::from("chart-web/dist"));
        assert_eq!(c.alpaca.history_feed, Feed::Iex);
        assert_eq!(c.alpaca.live_feed, Feed::Iex);
        assert!(c.alpaca.paper);
        assert!(!c.alpaca.test_stream);
        assert_eq!(c.alpaca.key_id, "PKFILEKEY");
    }

    #[test]
    fn env_overrides_file_keys() {
        let env = |name: &str| match name {
            "APCA_API_KEY_ID" => Some("PKENVKEY".to_string()),
            "APCA_API_SECRET_KEY" => Some("envsecret".to_string()),
            _ => None,
        };
        let c = parse_config(Some(KEYS_ONLY), &env).unwrap();
        assert_eq!(c.alpaca.key_id, "PKENVKEY");
        assert_eq!(c.alpaca.secret_key, "envsecret");
    }

    #[test]
    fn missing_key_is_an_error() {
        let err = parse_config(None, &no_env).unwrap_err().to_string();
        assert!(err.contains("config.local.toml"), "{err}");
        assert!(err.contains("APCA_API_KEY_ID"), "{err}");
    }

    #[test]
    fn config_debug_hides_secrets() {
        let c = parse_config(Some(KEYS_ONLY), &no_env).unwrap();
        let printed = format!("{c:?}");
        assert!(!printed.contains("PKFILEKEY"), "{printed}");
        assert!(!printed.contains("filesecret"), "{printed}");
    }

    #[test]
    fn rejects_unknown_feed() {
        let text = format!("{KEYS_ONLY}history_feed = \"xyz\"\n");
        assert!(parse_config(Some(&text), &no_env).is_err());
    }
}
