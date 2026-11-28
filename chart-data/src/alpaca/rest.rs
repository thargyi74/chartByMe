//! Alpaca REST: historical bars and the market calendar.

use super::{AlpacaCredentials, Feed};
use crate::session::TradingDay;
use chart_common::{new_york_to_utc, Candle, ChartError, ChartResult, TimeFrame};
use chrono::{DateTime, NaiveDate, NaiveTime, SecondsFormat, Utc};
use serde::Deserialize;
use std::collections::HashMap;

pub const DATA_BASE: &str = "https://data.alpaca.markets";
pub const PAPER_TRADING_BASE: &str = "https://paper-api.alpaca.markets";
pub const LIVE_TRADING_BASE: &str = "https://api.alpaca.markets";

/// Alpaca's `timeframe` query value.
pub fn alpaca_timeframe(tf: TimeFrame) -> &'static str {
    match tf {
        TimeFrame::M1 => "1Min",
        TimeFrame::M5 => "5Min",
        TimeFrame::M15 => "15Min",
        TimeFrame::M30 => "30Min",
        TimeFrame::H1 => "1Hour",
        TimeFrame::H4 => "4Hour",
        TimeFrame::D1 => "1Day",
        TimeFrame::W1 => "1Week",
        TimeFrame::MN1 => "1Month",
    }
}

/// Query for `/v2/stocks/bars`. There is deliberately no `end`: Alpaca then
/// returns the newest data the account's plan allows.
pub fn bars_query(
    symbol: &str,
    tf: TimeFrame,
    start: DateTime<Utc>,
    feed: Feed,
    page_token: Option<&str>,
) -> Vec<(&'static str, String)> {
    let mut q = vec![
        ("symbols", symbol.to_string()),
        ("timeframe", alpaca_timeframe(tf).to_string()),
        ("start", start.to_rfc3339_opts(SecondsFormat::Secs, true)),
        ("limit", "10000".to_string()),
        ("feed", feed.as_str().to_string()),
        ("adjustment", "split".to_string()),
        ("sort", "asc".to_string()),
    ];
    if let Some(token) = page_token {
        q.push(("page_token", token.to_string()));
    }
    q
}

#[derive(Deserialize)]
struct RawBar {
    t: DateTime<Utc>,
    o: f64,
    h: f64,
    l: f64,
    c: f64,
    v: f64,
}

#[derive(Deserialize)]
struct BarsPage {
    #[serde(default)]
    bars: HashMap<String, Vec<RawBar>>,
    next_page_token: Option<String>,
}

/// One page of `/v2/stocks/bars`: the symbol's candles and the next page token.
pub fn parse_bars_page(json: &str, symbol: &str) -> ChartResult<(Vec<Candle>, Option<String>)> {
    let mut page: BarsPage = serde_json::from_str(json)?;
    let candles = page
        .bars
        .remove(symbol)
        .unwrap_or_default()
        .into_iter()
        .map(|b| Candle {
            timestamp: b.t,
            open: b.o,
            high: b.h,
            low: b.l,
            close: b.c,
            volume: b.v,
        })
        .collect();
    Ok((candles, page.next_page_token))
}

#[derive(Deserialize)]
struct RawCalendarDay {
    date: NaiveDate,
    open: String,
    close: String,
}

fn parse_ny_time(s: &str) -> ChartResult<NaiveTime> {
    NaiveTime::parse_from_str(s, "%H:%M")
        .map_err(|_| ChartError::DataSource(format!("unexpected calendar time {s:?}")))
}

/// `/v2/calendar`: regular-session open/close per trading day (New York time).
pub fn parse_calendar(json: &str) -> ChartResult<Vec<TradingDay>> {
    let raw: Vec<RawCalendarDay> = serde_json::from_str(json)?;
    raw.into_iter()
        .map(|d| {
            Ok(TradingDay {
                date: d.date,
                open: new_york_to_utc(d.date, parse_ny_time(&d.open)?),
                close: new_york_to_utc(d.date, parse_ny_time(&d.close)?),
            })
        })
        .collect()
}

/// Alpaca REST client. The key travels only in request headers.
/// Longest a REST request may take; reqwest has no limit by default, and a
/// hung request would freeze the browser session waiting on it.
pub const REQUEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

fn http_client(timeout: std::time::Duration) -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(timeout)
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

pub struct AlpacaRest {
    client: reqwest::Client,
    creds: AlpacaCredentials,
    data_base: String,
    trading_base: String,
}

impl AlpacaRest {
    /// `paper` picks the Trading API host that serves the market calendar.
    /// Fails requests that take longer than `timeout` instead of waiting
    /// forever on a stalled connection.
    pub fn with_timeout(mut self, timeout: std::time::Duration) -> Self {
        self.client = http_client(timeout);
        self
    }

    pub fn new(creds: AlpacaCredentials, paper: bool) -> Self {
        let trading = if paper { PAPER_TRADING_BASE } else { LIVE_TRADING_BASE };
        Self::with_bases(creds, DATA_BASE, trading)
    }

    pub fn with_bases(
        creds: AlpacaCredentials,
        data_base: impl Into<String>,
        trading_base: impl Into<String>,
    ) -> Self {
        Self {
            client: http_client(REQUEST_TIMEOUT),
            creds,
            data_base: data_base.into(),
            trading_base: trading_base.into(),
        }
    }

    async fn get_text(&self, url: String, query: &[(&str, String)]) -> ChartResult<String> {
        let response = self
            .client
            .get(url)
            .header("APCA-API-KEY-ID", &self.creds.key_id)
            .header("APCA-API-SECRET-KEY", &self.creds.secret)
            .query(query)
            .send()
            .await?;
        let status = response.status();
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err(ChartError::DataSource(format!(
                "Alpaca rejected the request (HTTP {}): check your API key and plan",
                status.as_u16()
            )));
        }
        if !status.is_success() {
            return Err(ChartError::DataSource(format!("Alpaca HTTP {}", status.as_u16())));
        }
        Ok(response.text().await?)
    }

    /// All bars from `start` to the newest the plan allows, following pages.
    pub async fn bars(
        &self,
        symbol: &str,
        tf: TimeFrame,
        start: DateTime<Utc>,
        feed: Feed,
    ) -> ChartResult<Vec<Candle>> {
        let url = format!("{}/v2/stocks/bars", self.data_base);
        let mut all = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let query = bars_query(symbol, tf, start, feed, token.as_deref());
            let (mut candles, next) = parse_bars_page(&self.get_text(url.clone(), &query).await?, symbol)?;
            all.append(&mut candles);
            match next {
                Some(t) if !t.is_empty() => token = Some(t),
                _ => return Ok(all),
            }
        }
    }

    pub async fn calendar(&self, start: NaiveDate, end: NaiveDate) -> ChartResult<Vec<TradingDay>> {
        let url = format!("{}/v2/calendar", self.trading_base);
        let query = [("start", start.to_string()), ("end", end.to_string())];
        parse_calendar(&self.get_text(url, &query).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chart_common::TimeFrame;
    use chrono::{NaiveDate, TimeZone, Utc};

    #[tokio::test]
    async fn a_hung_request_times_out() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        // Accept connections but never answer, like a stalled network.
        let server = tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((socket, _)) = listener.accept().await {
                held.push(socket);
            }
        });
        let creds = AlpacaCredentials {
            key_id: "k".into(),
            secret: "s".into(),
        };
        let rest = AlpacaRest::with_bases(creds, base.clone(), base).with_timeout(std::time::Duration::from_millis(200));
        let day = NaiveDate::from_ymd_opt(2026, 7, 1).unwrap();
        let result = tokio::time::timeout(std::time::Duration::from_secs(3), rest.calendar(day, day)).await;
        assert!(matches!(result, Ok(Err(_))), "the request must fail on its own, not hang");
        server.abort();
    }

    #[test]
    fn parses_bars_page() {
        let (candles, token) = parse_bars_page(include_str!("fixtures/bars_page.json"), "SPY").unwrap();
        assert_eq!(candles.len(), 1);
        let c = &candles[0];
        assert_eq!(c.timestamp, Utc.with_ymd_and_hms(2026, 7, 1, 13, 30, 0).unwrap());
        assert_eq!((c.open, c.high, c.low, c.close, c.volume), (589.15, 589.3, 589.1, 589.2, 1118.0));
        assert_eq!(token.as_deref(), Some("abc"));
    }

    #[test]
    fn parses_last_page() {
        let (candles, token) = parse_bars_page(r#"{"bars":{},"next_page_token":null}"#, "SPY").unwrap();
        assert!(candles.is_empty());
        assert_eq!(token, None);
    }

    #[test]
    fn parses_calendar_with_early_close() {
        let days = parse_calendar(include_str!("fixtures/calendar.json")).unwrap();
        assert_eq!(days.len(), 1);
        assert_eq!(days[0].date, NaiveDate::from_ymd_opt(2026, 11, 27).unwrap());
        assert_eq!(days[0].open, Utc.with_ymd_and_hms(2026, 11, 27, 14, 30, 0).unwrap());
        assert_eq!(days[0].close, Utc.with_ymd_and_hms(2026, 11, 27, 18, 0, 0).unwrap());
    }

    #[test]
    fn timeframe_strings() {
        assert_eq!(alpaca_timeframe(TimeFrame::M1), "1Min");
        assert_eq!(alpaca_timeframe(TimeFrame::M5), "5Min");
        assert_eq!(alpaca_timeframe(TimeFrame::M15), "15Min");
        assert_eq!(alpaca_timeframe(TimeFrame::M30), "30Min");
        assert_eq!(alpaca_timeframe(TimeFrame::H1), "1Hour");
        assert_eq!(alpaca_timeframe(TimeFrame::D1), "1Day");
    }

    #[test]
    fn bars_query_pins_spec_values() {
        let start = Utc.with_ymd_and_hms(2026, 7, 1, 13, 30, 0).unwrap();
        let q = bars_query("SPY", TimeFrame::M30, start, Feed::Iex, None);
        for pair in [
            ("symbols", "SPY"),
            ("timeframe", "30Min"),
            ("start", "2026-07-01T13:30:00Z"),
            ("limit", "10000"),
            ("feed", "iex"),
            ("adjustment", "split"),
            ("sort", "asc"),
        ] {
            assert!(q.contains(&(pair.0, pair.1.to_string())), "missing {pair:?} in {q:?}");
        }
        assert!(!q.iter().any(|(k, _)| *k == "end"), "no end param: {q:?}");
        let paged = bars_query("SPY", TimeFrame::M30, start, Feed::Iex, Some("abc"));
        assert!(paged.contains(&("page_token", "abc".to_string())));
    }
}
