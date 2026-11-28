//! chart-server: holds the Alpaca key, builds SPY bars, and serves the
//! ChartByMe web app plus live bars on 127.0.0.1.

mod config;
#[cfg(test)]
mod fake;
mod hub;
mod server;
mod test_mode;

use chart_common::FeedLabel;
use chart_data::alpaca::{AlpacaCredentials, AlpacaProvider, AlpacaRest, Feed};
use chart_data::MarketDataProvider;
use chrono::Utc;
use hub::Hub;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

const SYMBOL: &str = "SPY";

fn arg_value(args: &[String], flag: &str) -> Option<String> {
    args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned()
}

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let config_path = arg_value(&args, "--config").unwrap_or_else(|| "config.local.toml".to_string());
    let no_open = args.iter().any(|a| a == "--no-open");

    let text = std::fs::read_to_string(&config_path).ok();
    let cfg = match config::parse_config(text.as_deref(), &|name| std::env::var(name).ok()) {
        Ok(cfg) => cfg,
        Err(e) => {
            eprintln!("Error: {e}");
            return ExitCode::FAILURE;
        }
    };

    let creds = AlpacaCredentials {
        key_id: cfg.alpaca.key_id.clone(),
        secret: cfg.alpaca.secret_key.clone(),
    };
    let alpaca = AlpacaProvider {
        rest: AlpacaRest::new(creds.clone(), cfg.alpaca.paper),
        creds,
        history_feed: cfg.alpaca.history_feed,
        live_feed: cfg.alpaca.live_feed,
        test_stream: cfg.alpaca.test_stream,
    };
    let result = if cfg.alpaca.test_stream {
        run(test_mode::TestStreamProvider::new(alpaca, Utc::now()), FeedLabel::Test, &cfg, no_open, false).await
    } else {
        let label = if cfg.alpaca.live_feed == Feed::Sip { FeedLabel::Sip } else { FeedLabel::Iex };
        run(alpaca, label, &cfg, no_open, true).await
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("Error: {message}");
            ExitCode::FAILURE
        }
    }
}

async fn run<P: MarketDataProvider>(
    provider: P,
    label: FeedLabel,
    cfg: &config::Config,
    no_open: bool,
    fill_gaps: bool,
) -> Result<(), String> {
    // Start the live connection first so no trades are missed while history loads.
    let mut live = provider.live(SYMBOL);
    let hub = Hub::new(provider, SYMBOL.to_string(), label, cfg.server.history_bars, Utc::now())
        .await
        .map_err(|e| e.to_string())?;

    let forwarder = Arc::clone(&hub);
    tokio::spawn(async move {
        while let Some(event) = live.recv().await {
            forwarder.on_live_event(event);
        }
    });
    if fill_gaps {
        let filler = Arc::clone(&hub);
        tokio::spawn(async move {
            let mut every = tokio::time::interval(Duration::from_secs(60));
            loop {
                every.tick().await;
                filler.fill_gaps().await;
            }
        });
    }
    let refresher = Arc::clone(&hub);
    tokio::spawn(async move {
        let mut every = tokio::time::interval(Duration::from_secs(60 * 60));
        loop {
            every.tick().await;
            refresher.refresh_calendar(Utc::now()).await;
        }
    });
    let ticker = Arc::clone(&hub);
    tokio::spawn(async move {
        let mut every = tokio::time::interval(Duration::from_secs(5));
        loop {
            every.tick().await;
            ticker.tick(Utc::now());
        }
    });

    if !cfg.server.dist_dir.join("index.html").exists() {
        eprintln!("Run trunk build --release in chart-web first");
    }
    let port = cfg.server.port;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|e| format!("cannot listen on 127.0.0.1:{port}: {e}"))?;
    let url = format!("http://127.0.0.1:{port}/");
    println!("ChartByMe live data at {url}");
    if !no_open {
        let _ = open::that(&url);
    }
    let app = server::router(
        hub,
        cfg.server.dist_dir.clone(),
        server::allowed_origins(port),
        server::HISTORY_RETRY,
    );
    axum::serve(listener, app).await.map_err(|e| e.to_string())
}
