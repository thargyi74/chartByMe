//! Alpaca live stock stream: auth, subscribe, parse, reconnect with backoff.

use super::AlpacaCredentials;
use crate::LiveEvent;
use chart_common::{Candle, ChartResult};
use chrono::{DateTime, Utc};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

/// Which Alpaca stock stream to connect to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamTarget {
    Iex,
    Sip,
    /// Alpaca's always-on test stream (fake data, any time of day).
    Test,
}

pub fn stream_url(target: StreamTarget) -> &'static str {
    match target {
        StreamTarget::Iex => "wss://stream.data.alpaca.markets/v2/iex",
        StreamTarget::Sip => "wss://stream.data.alpaca.markets/v2/sip",
        StreamTarget::Test => "wss://stream.data.alpaca.markets/v2/test",
    }
}

/// The only symbol the test stream serves.
pub const TEST_SYMBOL: &str = "FAKEPACA";

#[derive(Debug, Clone, PartialEq)]
pub enum StreamEvent {
    Authenticated,
    Trade {
        ts: DateTime<Utc>,
        price: f64,
        size: f64,
    },
    Bar(Candle),
    UpdatedBar(Candle),
    Error {
        code: u16,
        message: String,
    },
}

#[derive(Deserialize)]
struct RawStreamBar {
    t: DateTime<Utc>,
    o: f64,
    h: f64,
    l: f64,
    c: f64,
    v: f64,
}

impl From<RawStreamBar> for Candle {
    fn from(b: RawStreamBar) -> Self {
        Candle {
            timestamp: b.t,
            open: b.o,
            high: b.h,
            low: b.l,
            close: b.c,
            volume: b.v,
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "T")]
enum RawStreamMessage {
    #[serde(rename = "success")]
    Success { msg: String },
    #[serde(rename = "t")]
    Trade { t: DateTime<Utc>, p: f64, s: f64 },
    #[serde(rename = "b")]
    Bar(RawStreamBar),
    #[serde(rename = "u")]
    UpdatedBar(RawStreamBar),
    #[serde(rename = "error")]
    Error { code: u16, msg: String },
    #[serde(other)]
    Other,
}

/// Parses one stream frame (always a JSON array). Welcome messages,
/// subscription confirmations and unknown message types are skipped.
pub fn parse_stream_message(text: &str) -> ChartResult<Vec<StreamEvent>> {
    let raw: Vec<RawStreamMessage> = serde_json::from_str(text)?;
    Ok(raw
        .into_iter()
        .filter_map(|m| match m {
            RawStreamMessage::Success { msg } if msg == "authenticated" => Some(StreamEvent::Authenticated),
            RawStreamMessage::Success { .. } | RawStreamMessage::Other => None,
            RawStreamMessage::Trade { t, p, s } => Some(StreamEvent::Trade {
                ts: t,
                price: p,
                size: s,
            }),
            RawStreamMessage::Bar(b) => Some(StreamEvent::Bar(b.into())),
            RawStreamMessage::UpdatedBar(b) => Some(StreamEvent::UpdatedBar(b.into())),
            RawStreamMessage::Error { code, msg } => Some(StreamEvent::Error { code, message: msg }),
        })
        .collect())
}

pub fn auth_message(creds: &AlpacaCredentials) -> String {
    serde_json::json!({"action": "auth", "key": creds.key_id, "secret": creds.secret}).to_string()
}

pub fn subscribe_message(symbol: &str) -> String {
    serde_json::json!({
        "action": "subscribe",
        "trades": [symbol],
        "bars": [symbol],
        "updatedBars": [symbol],
    })
    .to_string()
}

/// Errors that retrying cannot fix: bad key, symbol/connection limits,
/// plan does not include the feed.
pub fn is_fatal(code: u16) -> bool {
    matches!(code, 402 | 405 | 406 | 409 | 410)
}

/// 1, 2, 4, 8, 16 seconds, then 30 seconds.
pub fn backoff_delay(attempt: u32) -> Duration {
    Duration::from_secs(2u64.saturating_pow(attempt).min(30))
}

/// Reconnect and liveness timing for [`run_stream`].
#[derive(Debug, Clone, Copy)]
pub struct StreamTiming {
    pub backoff: fn(u32) -> Duration,
    /// How often to ping Alpaca so a quiet connection still produces frames.
    pub ping_every: Duration,
    /// No frame at all (data or pong) for this long means the connection is
    /// dead, for example half-open after Wi-Fi drops or the laptop sleeps.
    pub idle_timeout: Duration,
}

impl Default for StreamTiming {
    fn default() -> Self {
        Self {
            backoff: backoff_delay,
            ping_every: Duration::from_secs(15),
            idle_timeout: Duration::from_secs(40),
        }
    }
}

enum SessionEnd {
    /// The connection dropped; `authenticated` says whether it got that far.
    Dropped { authenticated: bool },
    /// Alpaca sent an error message and the session ended.
    Rejected {
        code: u16,
        message: String,
        authenticated: bool,
    },
    ReceiverGone,
}

/// Runs one connection until it drops, fails for good, or nobody listens.
async fn run_session(
    url: &str,
    creds: &AlpacaCredentials,
    symbol: &str,
    tx: &mpsc::Sender<LiveEvent>,
    timing: &StreamTiming,
) -> SessionEnd {
    let Ok((ws, _)) = tokio_tungstenite::connect_async(url).await else {
        return SessionEnd::Dropped { authenticated: false };
    };
    let (mut write, mut read) = ws.split();
    if write.send(Message::Text(auth_message(creds).into())).await.is_err() {
        return SessionEnd::Dropped { authenticated: false };
    }
    let mut authenticated = false;
    let mut ping = tokio::time::interval(timing.ping_every);
    ping.tick().await; // the first tick completes immediately
    let mut deadline = tokio::time::Instant::now() + timing.idle_timeout;
    loop {
        let frame = tokio::select! {
            frame = read.next() => frame,
            _ = ping.tick() => {
                if write.send(Message::Ping(Default::default())).await.is_err() {
                    return SessionEnd::Dropped { authenticated };
                }
                continue;
            }
            _ = tokio::time::sleep_until(deadline) => return SessionEnd::Dropped { authenticated },
        };
        let Some(frame) = frame else {
            break;
        };
        deadline = tokio::time::Instant::now() + timing.idle_timeout;
        let text = match frame {
            Ok(Message::Text(text)) => text,
            Ok(Message::Close(_)) | Err(_) => break,
            Ok(_) => continue,
        };
        let Ok(events) = parse_stream_message(&text) else {
            continue;
        };
        for event in events {
            let live = match event {
                StreamEvent::Authenticated => {
                    if write.send(Message::Text(subscribe_message(symbol).into())).await.is_err() {
                        return SessionEnd::Dropped { authenticated };
                    }
                    authenticated = true;
                    LiveEvent::Connected
                }
                StreamEvent::Trade { ts, price, size } => LiveEvent::Trade { ts, price, size },
                StreamEvent::Bar(c) | StreamEvent::UpdatedBar(c) => LiveEvent::MinuteBar(c),
                StreamEvent::Error { code, message } => {
                    return SessionEnd::Rejected {
                        code,
                        message,
                        authenticated,
                    }
                }
            };
            if tx.send(live).await.is_err() {
                return SessionEnd::ReceiverGone;
            }
        }
    }
    SessionEnd::Dropped { authenticated }
}

/// Keeps one live connection open, reconnecting with backoff after drops or
/// a silent connection.
/// Returns after a fatal error or once `tx`'s receiver is dropped. Never
/// logs the credentials.
pub async fn run_stream(
    url: String,
    creds: AlpacaCredentials,
    symbol: String,
    tx: mpsc::Sender<LiveEvent>,
    timing: StreamTiming,
) {
    let mut attempt = 0u32;
    let mut ever_authenticated = false;
    loop {
        let authenticated = match run_session(&url, &creds, &symbol, &tx, &timing).await {
            SessionEnd::ReceiverGone => return,
            SessionEnd::Rejected {
                code,
                message,
                authenticated,
            } => {
                ever_authenticated |= authenticated;
                // After a drop Alpaca may still count our old connection, so a
                // connection-limit error then is temporary, not a second copy.
                let temporary = code == 406 && ever_authenticated;
                if is_fatal(code) && !temporary {
                    let _ = tx.send(LiveEvent::Fatal(message)).await;
                    return;
                }
                authenticated
            }
            SessionEnd::Dropped { authenticated } => authenticated,
        };
        ever_authenticated |= authenticated;
        if authenticated {
            attempt = 0;
        }
        if tx.send(LiveEvent::Disconnected).await.is_err() {
            return;
        }
        tokio::time::sleep((timing.backoff)(attempt)).await;
        attempt = attempt.saturating_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LiveEvent;
    use futures_util::{SinkExt, StreamExt};
    use std::time::Duration;
    use tokio::net::TcpListener;
    use tokio::sync::mpsc;
    use tokio_tungstenite::tungstenite::Message;

    const TRADE_AND_BAR: &str = r#"[{"T":"t","i":96921,"S":"SPY","x":"V","p":589.12,"s":100,"t":"2026-07-01T14:00:05.123456789Z","c":["@"],"z":"B"},{"T":"b","S":"SPY","o":588.9,"h":589.2,"l":588.8,"c":589.1,"v":49378,"n":461,"vw":589.0,"t":"2026-07-01T13:59:00Z"}]"#;

    fn creds() -> AlpacaCredentials {
        AlpacaCredentials {
            key_id: "K".into(),
            secret: "S".into(),
        }
    }

    #[test]
    fn parses_trade_and_bar_batch() {
        let events = parse_stream_message(TRADE_AND_BAR).unwrap();
        assert_eq!(events.len(), 2);
        assert!(
            matches!(events[0], StreamEvent::Trade { price, size, .. } if price == 589.12 && size == 100.0),
            "{events:?}"
        );
        assert!(matches!(&events[1], StreamEvent::Bar(c) if c.close == 589.1 && c.volume == 49378.0));
    }

    #[test]
    fn parses_updated_bar() {
        let json = r#"[{"T":"u","S":"SPY","o":588.9,"h":589.2,"l":588.8,"c":589.1,"v":49378,"n":461,"vw":589.0,"t":"2026-07-01T13:59:00Z"}]"#;
        let events = parse_stream_message(json).unwrap();
        assert!(matches!(&events[..], [StreamEvent::UpdatedBar(_)]), "{events:?}");
    }

    #[test]
    fn parses_auth_and_errors() {
        assert!(parse_stream_message(r#"[{"T":"success","msg":"connected"}]"#).unwrap().is_empty());
        assert_eq!(
            parse_stream_message(r#"[{"T":"success","msg":"authenticated"}]"#).unwrap(),
            vec![StreamEvent::Authenticated]
        );
        assert_eq!(
            parse_stream_message(r#"[{"T":"error","code":406,"msg":"connection limit exceeded"}]"#).unwrap(),
            vec![StreamEvent::Error {
                code: 406,
                message: "connection limit exceeded".into()
            }]
        );
    }

    #[test]
    fn messages_match_alpaca_protocol() {
        let auth: serde_json::Value = serde_json::from_str(&auth_message(&creds())).unwrap();
        assert_eq!(auth, serde_json::json!({"action":"auth","key":"K","secret":"S"}));
        let sub: serde_json::Value = serde_json::from_str(&subscribe_message("SPY")).unwrap();
        assert_eq!(
            sub,
            serde_json::json!({"action":"subscribe","trades":["SPY"],"bars":["SPY"],"updatedBars":["SPY"]})
        );
    }

    #[test]
    fn fatal_codes() {
        for code in [402, 405, 406, 409, 410] {
            assert!(is_fatal(code), "{code} should be fatal");
        }
        for code in [407, 500] {
            assert!(!is_fatal(code), "{code} should be retried");
        }
    }

    #[test]
    fn backoff_schedule() {
        assert_eq!(backoff_delay(0), Duration::from_secs(1));
        assert_eq!(backoff_delay(1), Duration::from_secs(2));
        assert_eq!(backoff_delay(4), Duration::from_secs(16));
        assert_eq!(backoff_delay(5), Duration::from_secs(30));
        assert_eq!(backoff_delay(10), Duration::from_secs(30));
    }

    /// Plays Alpaca's side of the handshake on one accepted connection.
    async fn handshake(
        listener: &TcpListener,
    ) -> tokio_tungstenite::WebSocketStream<tokio::net::TcpStream> {
        let (tcp, _) = listener.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
        ws.send(Message::Text(r#"[{"T":"success","msg":"connected"}]"#.into())).await.unwrap();
        let auth = ws.next().await.unwrap().unwrap();
        assert!(auth.to_text().unwrap().contains("\"auth\""));
        ws
    }

    async fn authenticate(ws: &mut tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>) {
        ws.send(Message::Text(r#"[{"T":"success","msg":"authenticated"}]"#.into())).await.unwrap();
        let sub = ws.next().await.unwrap().unwrap();
        assert!(sub.to_text().unwrap().contains("\"subscribe\""));
    }

    fn fast_timing() -> StreamTiming {
        StreamTiming {
            backoff: |_| Duration::from_millis(10),
            ping_every: Duration::from_millis(50),
            idle_timeout: Duration::from_millis(300),
        }
    }

    #[tokio::test]
    async fn detects_a_silent_connection() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            // Authenticate, then go silent without closing (a half-open
            // connection after Wi-Fi drops): never read, so pings go unanswered.
            let mut first = handshake(&listener).await;
            authenticate(&mut first).await;
            let mut second = handshake(&listener).await;
            authenticate(&mut second).await;
            tokio::time::sleep(Duration::from_secs(10)).await;
            drop(first);
        });
        let (tx, mut rx) = mpsc::channel(16);
        let client = tokio::spawn(run_stream(url, creds(), "SPY".into(), tx, fast_timing()));

        assert_eq!(next_event(&mut rx).await, LiveEvent::Connected);
        assert_eq!(next_event(&mut rx).await, LiveEvent::Disconnected);
        assert_eq!(next_event(&mut rx).await, LiveEvent::Connected);
        client.abort();
        server.abort();
    }

    async fn next_event(rx: &mut mpsc::Receiver<LiveEvent>) -> LiveEvent {
        tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .expect("event within 5s")
            .expect("channel open")
    }

    #[tokio::test]
    async fn reconnects_after_server_closes() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let mut first = handshake(&listener).await;
            authenticate(&mut first).await;
            first.send(Message::Text(TRADE_AND_BAR.into())).await.unwrap();
            first.close(None).await.unwrap();
            let mut second = handshake(&listener).await;
            authenticate(&mut second).await;
            tokio::time::sleep(Duration::from_secs(10)).await;
        });
        let (tx, mut rx) = mpsc::channel(16);
        let client = tokio::spawn(run_stream(url, creds(), "SPY".into(), tx, fast_timing()));

        assert_eq!(next_event(&mut rx).await, LiveEvent::Connected);
        assert!(matches!(next_event(&mut rx).await, LiveEvent::Trade { price, .. } if price == 589.12));
        assert!(matches!(next_event(&mut rx).await, LiveEvent::MinuteBar(_)));
        assert_eq!(next_event(&mut rx).await, LiveEvent::Disconnected);
        assert_eq!(next_event(&mut rx).await, LiveEvent::Connected);
        client.abort();
        server.abort();
    }

    #[tokio::test]
    async fn connection_limit_after_a_reconnect_is_retried() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let mut first = handshake(&listener).await;
            authenticate(&mut first).await;
            first.close(None).await.unwrap();
            // Alpaca may still hold the old connection when we come back.
            let mut second = handshake(&listener).await;
            second
                .send(Message::Text(r#"[{"T":"error","code":406,"msg":"connection limit exceeded"}]"#.into()))
                .await
                .unwrap();
            let _ = second.close(None).await;
            let mut third = handshake(&listener).await;
            authenticate(&mut third).await;
            tokio::time::sleep(Duration::from_secs(10)).await;
        });
        let (tx, mut rx) = mpsc::channel(16);
        let client = tokio::spawn(run_stream(url, creds(), "SPY".into(), tx, fast_timing()));

        assert_eq!(next_event(&mut rx).await, LiveEvent::Connected);
        assert_eq!(next_event(&mut rx).await, LiveEvent::Disconnected);
        assert_eq!(next_event(&mut rx).await, LiveEvent::Disconnected);
        assert_eq!(next_event(&mut rx).await, LiveEvent::Connected);
        client.abort();
        server.abort();
    }

    #[tokio::test]
    async fn stops_on_fatal_error() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let (tx, mut rx) = mpsc::channel(16);
        let client = tokio::spawn(run_stream(url, creds(), "SPY".into(), tx, fast_timing()));

        let mut ws = handshake(&listener).await;
        ws.send(Message::Text(r#"[{"T":"error","code":402,"msg":"auth failed"}]"#.into())).await.unwrap();
        let _ = ws.close(None).await;

        assert_eq!(next_event(&mut rx).await, LiveEvent::Fatal("auth failed".into()));
        tokio::time::timeout(Duration::from_secs(5), client).await.expect("run_stream returns").unwrap();
        assert!(
            tokio::time::timeout(Duration::from_millis(200), listener.accept()).await.is_err(),
            "no reconnect after a fatal error"
        );
    }
}
