//! Messages between chart-server (the local helper) and chart-web (the browser).

use crate::time::NEW_YORK;
use crate::{Candle, TimeFrame};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Browser → helper.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    Subscribe { symbol: String, timeframe: TimeFrame },
}

/// Helper → browser. `Bar` is an upsert keyed by `candle.timestamp`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    History { timeframe: TimeFrame, candles: Vec<Candle> },
    Bar { timeframe: TimeFrame, candle: Candle },
    Status { status: FeedStatus },
}

impl ServerMessage {
    /// The timeframe a data message belongs to; `None` for status messages.
    pub fn timeframe(&self) -> Option<TimeFrame> {
        match self {
            ServerMessage::History { timeframe, .. } | ServerMessage::Bar { timeframe, .. } => {
                Some(*timeframe)
            }
            ServerMessage::Status { .. } => None,
        }
    }
}

/// Which live feed is in use, for the status line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedLabel {
    Iex,
    Sip,
    Test,
}

/// Connection state shown to the user at all times.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum FeedStatus {
    Live { feed: FeedLabel },
    Reconnecting,
    MarketClosed { next_open: DateTime<Utc> },
    Error { message: String },
}

impl FeedStatus {
    /// The exact status-line copy from the design.
    pub fn text(&self) -> String {
        match self {
            FeedStatus::Live { feed: FeedLabel::Iex } => "Live (IEX feed)".to_string(),
            FeedStatus::Live { feed: FeedLabel::Sip } => "Live (SIP)".to_string(),
            FeedStatus::Live { feed: FeedLabel::Test } => "Live (TEST stream)".to_string(),
            FeedStatus::Reconnecting => "Reconnecting…".to_string(),
            FeedStatus::MarketClosed { next_open } => format!(
                "Market closed — opens {} ET",
                next_open.with_timezone(&NEW_YORK).format("%a %-H:%M")
            ),
            FeedStatus::Error { message } => format!("Error: {message}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Candle, TimeFrame};
    use chrono::{TimeZone, Utc};

    fn candle() -> Candle {
        Candle {
            timestamp: Utc.with_ymd_and_hms(2026, 7, 1, 13, 30, 0).unwrap(),
            open: 589.15,
            high: 589.3,
            low: 589.1,
            close: 589.2,
            volume: 1118.0,
        }
    }

    #[test]
    fn client_subscribe_json_shape() {
        let msg = ClientMessage::Subscribe {
            symbol: "SPY".into(),
            timeframe: TimeFrame::M5,
        };
        assert_eq!(
            serde_json::to_string(&msg).unwrap(),
            r#"{"type":"subscribe","symbol":"SPY","timeframe":"M5"}"#
        );
    }

    #[test]
    fn server_messages_round_trip() {
        let msgs = vec![
            ServerMessage::History {
                timeframe: TimeFrame::M1,
                candles: vec![candle()],
            },
            ServerMessage::Bar {
                timeframe: TimeFrame::H1,
                candle: candle(),
            },
            ServerMessage::Status {
                status: FeedStatus::Live { feed: FeedLabel::Iex },
            },
            ServerMessage::Status {
                status: FeedStatus::Reconnecting,
            },
            ServerMessage::Status {
                status: FeedStatus::MarketClosed {
                    next_open: Utc.with_ymd_and_hms(2026, 11, 30, 14, 30, 0).unwrap(),
                },
            },
            ServerMessage::Status {
                status: FeedStatus::Error {
                    message: "auth failed".into(),
                },
            },
        ];
        for msg in msgs {
            let json = serde_json::to_string(&msg).unwrap();
            let back: ServerMessage = serde_json::from_str(&json).unwrap();
            assert_eq!(back, msg);
        }
    }

    #[test]
    fn status_text_matches_spec_copy() {
        assert_eq!(FeedStatus::Live { feed: FeedLabel::Iex }.text(), "Live (IEX feed)");
        assert_eq!(FeedStatus::Live { feed: FeedLabel::Sip }.text(), "Live (SIP)");
        assert_eq!(FeedStatus::Live { feed: FeedLabel::Test }.text(), "Live (TEST stream)");
        assert_eq!(FeedStatus::Reconnecting.text(), "Reconnecting…");
        assert_eq!(
            FeedStatus::MarketClosed {
                next_open: Utc.with_ymd_and_hms(2026, 11, 30, 14, 30, 0).unwrap()
            }
            .text(),
            "Market closed — opens Mon 9:30 ET"
        );
        assert_eq!(
            FeedStatus::Error {
                message: "auth failed".into()
            }
            .text(),
            "Error: auth failed"
        );
    }

    #[test]
    fn timeframe_of_message() {
        let history = ServerMessage::History {
            timeframe: TimeFrame::M5,
            candles: vec![],
        };
        assert_eq!(history.timeframe(), Some(TimeFrame::M5));
        let status = ServerMessage::Status {
            status: FeedStatus::Reconnecting,
        };
        assert_eq!(status.timeframe(), None);
    }
}
