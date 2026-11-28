//! Localhost HTTP + WebSocket server: serves chart-web and streams bars.

use crate::hub::{Hub, HubUpdate};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::http::{header::ORIGIN, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use chart_common::{ClientMessage, ServerMessage, TimeFrame};
use chart_data::MarketDataProvider;
use chrono::{DateTime, Utc};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast::error::RecvError;
use tower_http::services::ServeDir;

/// Pages allowed to open `/ws`: the helper's own page and `trunk serve`'s.
pub fn allowed_origins(port: u16) -> Vec<String> {
    vec![
        format!("http://127.0.0.1:{port}"),
        format!("http://localhost:{port}"),
        "http://127.0.0.1:8080".to_string(),
        "http://localhost:8080".to_string(),
    ]
}

struct AppState<P> {
    hub: Arc<Hub<P>>,
    allowed: Vec<String>,
}

pub fn router<P: MarketDataProvider>(hub: Arc<Hub<P>>, dist_dir: PathBuf, allowed: Vec<String>) -> Router {
    Router::new()
        .route("/ws", get(ws_handler::<P>))
        .fallback_service(ServeDir::new(dist_dir))
        .with_state(Arc::new(AppState { hub, allowed }))
}

async fn ws_handler<P: MarketDataProvider>(
    State(state): State<Arc<AppState<P>>>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    // Browsers always send Origin; any other web page must not get in.
    if let Some(origin) = headers.get(ORIGIN) {
        let allowed = origin
            .to_str()
            .map(|o| state.allowed.iter().any(|a| a == o))
            .unwrap_or(false);
        if !allowed {
            return StatusCode::FORBIDDEN.into_response();
        }
    }
    let hub = state.hub.clone();
    upgrade.on_upgrade(move |socket| client_session(socket, hub))
}

async fn send(socket: &mut WebSocket, msg: &ServerMessage) -> Result<(), ()> {
    let text = serde_json::to_string(msg).map_err(|_| ())?;
    socket.send(Message::Text(text.into())).await.map_err(|_| ())
}

async fn send_history<P: MarketDataProvider>(
    socket: &mut WebSocket,
    hub: &Hub<P>,
    timeframe: TimeFrame,
) -> Result<(), ()> {
    match hub.history(timeframe).await {
        Ok(candles) => send(socket, &ServerMessage::History { timeframe, candles }).await,
        // History failures are transient (network); the client keeps its
        // status line and live bars still arrive.
        Err(_) => Ok(()),
    }
}

fn parse_subscribe(text: &str) -> Option<TimeFrame> {
    match serde_json::from_str(text).ok()? {
        ClientMessage::Subscribe { timeframe, .. } => Some(timeframe),
    }
}

/// Forming-bar updates go out at most every 100 ms; each flush sends every
/// bar touched since the last one, so corrections and backfill are never lost.
const FLUSH_EVERY: Duration = Duration::from_millis(100);

async fn client_session<P: MarketDataProvider>(mut socket: WebSocket, hub: Arc<Hub<P>>) {
    let mut updates = hub.subscribe_updates();
    let mut timeframe = loop {
        match socket.recv().await {
            Some(Ok(Message::Text(text))) => {
                if let Some(tf) = parse_subscribe(&text) {
                    break tf;
                }
            }
            Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return,
            Some(Ok(_)) => {}
        }
    };
    if send(&mut socket, &ServerMessage::Status { status: hub.status(Utc::now()) }).await.is_err()
        || send_history(&mut socket, &hub, timeframe).await.is_err()
    {
        return;
    }
    let mut pending: BTreeSet<DateTime<Utc>> = BTreeSet::new();
    let mut flush = tokio::time::interval(FLUSH_EVERY);
    loop {
        tokio::select! {
            update = updates.recv() => match update {
                Ok(HubUpdate::Minute(minute)) => {
                    pending.insert(minute);
                }
                Ok(HubUpdate::Status(status)) => {
                    if send(&mut socket, &ServerMessage::Status { status }).await.is_err() {
                        return;
                    }
                }
                Err(RecvError::Lagged(_)) => {
                    pending.clear();
                    if send_history(&mut socket, &hub, timeframe).await.is_err() {
                        return;
                    }
                }
                Err(RecvError::Closed) => return,
            },
            frame = socket.recv() => match frame {
                Some(Ok(Message::Text(text))) => {
                    if let Some(tf) = parse_subscribe(&text) {
                        timeframe = tf;
                        pending.clear();
                        if send_history(&mut socket, &hub, timeframe).await.is_err() {
                            return;
                        }
                    }
                }
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return,
                Some(Ok(_)) => {}
            },
            _ = flush.tick() => {
                let mut sent = BTreeSet::new();
                for minute in std::mem::take(&mut pending) {
                    if let Some(candle) = hub.bucket_bar(timeframe, minute) {
                        if sent.insert(candle.timestamp)
                            && send(&mut socket, &ServerMessage::Bar { timeframe, candle }).await.is_err()
                        {
                            return;
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{provider_on_july_1, utc};
    use crate::hub::Hub;
    use chart_common::{ClientMessage, FeedLabel, ServerMessage, TimeFrame};
    use chart_data::LiveEvent;
    use futures_util::{SinkExt, StreamExt};
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use tokio_tungstenite::tungstenite::Message;

    type Client = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

    struct Running {
        addr: std::net::SocketAddr,
        hub: std::sync::Arc<Hub<crate::fake::FakeProvider>>,
        _dist: tempfile::TempDir,
    }

    async fn start() -> Running {
        let hub = Hub::new(provider_on_july_1(), "SPY".into(), FeedLabel::Iex, 1000, utc(2026, 7, 1, 15, 0))
            .await
            .unwrap();
        let dist = tempfile::tempdir().unwrap();
        std::fs::write(dist.path().join("index.html"), "ok").unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = router(hub.clone(), dist.path().to_path_buf(), allowed_origins(addr.port()));
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Running { addr, hub, _dist: dist }
    }

    async fn connect(addr: std::net::SocketAddr) -> Client {
        tokio_tungstenite::connect_async(format!("ws://{addr}/ws")).await.unwrap().0
    }

    async fn subscribe(ws: &mut Client, tf: TimeFrame) {
        let msg = ClientMessage::Subscribe {
            symbol: "SPY".into(),
            timeframe: tf,
        };
        ws.send(Message::Text(serde_json::to_string(&msg).unwrap().into())).await.unwrap();
    }

    async fn next_message(ws: &mut Client, within: Duration) -> Option<ServerMessage> {
        loop {
            let frame = tokio::time::timeout(within, ws.next()).await.ok()??.ok()?;
            if let Message::Text(text) = frame {
                return Some(serde_json::from_str(&text).unwrap());
            }
        }
    }

    #[tokio::test]
    async fn subscribe_returns_status_then_history() {
        let running = start().await;
        let mut ws = connect(running.addr).await;
        subscribe(&mut ws, TimeFrame::H1).await;
        let first = next_message(&mut ws, Duration::from_secs(2)).await.unwrap();
        assert!(matches!(first, ServerMessage::Status { .. }), "{first:?}");
        match next_message(&mut ws, Duration::from_secs(2)).await.unwrap() {
            ServerMessage::History { timeframe, candles } => {
                assert_eq!(timeframe, TimeFrame::H1);
                assert_eq!(candles.len(), 16);
            }
            other => panic!("expected history, got {other:?}"),
        }
    }

    async fn subscribed_h1(running: &Running) -> Client {
        let mut ws = connect(running.addr).await;
        subscribe(&mut ws, TimeFrame::H1).await;
        next_message(&mut ws, Duration::from_secs(2)).await.unwrap(); // status
        next_message(&mut ws, Duration::from_secs(2)).await.unwrap(); // history
        ws
    }

    fn trade(second: i64, price: f64) -> LiveEvent {
        LiveEvent::Trade {
            ts: utc(2026, 7, 1, 14, 45) + chrono::Duration::seconds(second),
            price,
            size: 1.0,
        }
    }

    #[tokio::test]
    async fn live_trade_reaches_client_as_bar() {
        let running = start().await;
        let mut ws = subscribed_h1(&running).await;
        running.hub.on_live_event_at(trade(10, 101.0), utc(2026, 7, 1, 14, 45));
        loop {
            match next_message(&mut ws, Duration::from_millis(500)).await.expect("bar within 500ms") {
                ServerMessage::Bar { timeframe, candle } => {
                    assert_eq!(timeframe, TimeFrame::H1);
                    assert_eq!(candle.timestamp, utc(2026, 7, 1, 14, 30));
                    break;
                }
                ServerMessage::Status { .. } => continue,
                other => panic!("unexpected {other:?}"),
            }
        }
    }

    #[tokio::test]
    async fn forming_updates_are_throttled() {
        let running = start().await;
        let mut ws = subscribed_h1(&running).await;
        for i in 0..50 {
            running
                .hub
                .on_live_event_at(trade(i, 100.0 + i as f64 * 0.01), utc(2026, 7, 1, 14, 45));
        }
        let mut bars = Vec::new();
        let deadline = tokio::time::Instant::now() + Duration::from_millis(250);
        while let Some(msg) = next_message(&mut ws, deadline - tokio::time::Instant::now()).await {
            if let ServerMessage::Bar { candle, .. } = msg {
                bars.push(candle);
            }
        }
        assert!(!bars.is_empty() && bars.len() <= 2, "got {} bars", bars.len());
        assert!((bars.last().unwrap().close - 100.49).abs() < 1e-9);
    }

    #[tokio::test]
    async fn rejects_foreign_origin() {
        let running = start().await;
        let mut evil = format!("ws://{}/ws", running.addr).into_client_request().unwrap();
        evil.headers_mut().insert("Origin", "https://evil.example".parse().unwrap());
        match tokio_tungstenite::connect_async(evil).await {
            Err(tokio_tungstenite::tungstenite::Error::Http(response)) => assert_eq!(response.status(), 403),
            other => panic!("expected HTTP 403, got {:?}", other.map(|_| ())),
        }
        let mut trunk = format!("ws://{}/ws", running.addr).into_client_request().unwrap();
        trunk.headers_mut().insert("Origin", "http://localhost:8080".parse().unwrap());
        assert!(tokio_tungstenite::connect_async(trunk).await.is_ok());
    }

    #[tokio::test]
    async fn serves_dist_index() {
        let running = start().await;
        let mut tcp = tokio::net::TcpStream::connect(running.addr).await.unwrap();
        tcp.write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").await.unwrap();
        let mut response = String::new();
        tcp.read_to_string(&mut response).await.unwrap();
        assert!(response.starts_with("HTTP/1.1 200"), "{response}");
        assert!(response.ends_with("ok"), "{response}");
    }
}
