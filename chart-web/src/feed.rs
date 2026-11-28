//! WebSocket connection to chart-server's `/ws` on the page's own host.

use chart_common::{ClientMessage, ServerMessage, TimeFrame};
use ewebsock::{WsEvent, WsMessage, WsReceiver, WsSender};

pub struct LiveFeed {
    sender: WsSender,
    receiver: WsReceiver,
    open: bool,
    /// Re-sent on every (re)open so the helper always knows what to stream.
    timeframe: Option<TimeFrame>,
}

/// `ws://<host>/ws` (or `wss://` on https), so the same build works when
/// served by chart-server and behind the `trunk serve` proxy.
fn ws_url() -> Option<String> {
    let location = web_sys::window()?.location();
    let scheme = if location.protocol().ok()? == "https:" { "wss" } else { "ws" };
    Some(format!("{scheme}://{}/ws", location.host().ok()?))
}

impl LiveFeed {
    pub fn connect(ctx: &egui::Context) -> Option<LiveFeed> {
        let url = ws_url()?;
        let ctx = ctx.clone();
        let (sender, receiver) =
            ewebsock::connect_with_wakeup(url, ewebsock::Options::default(), move || ctx.request_repaint())
                .ok()?;
        Some(LiveFeed {
            sender,
            receiver,
            open: false,
            timeframe: None,
        })
    }

    pub fn subscribe(&mut self, tf: TimeFrame) {
        self.timeframe = Some(tf);
        if self.open {
            self.send_subscribe();
        }
    }

    fn send_subscribe(&mut self) {
        let Some(timeframe) = self.timeframe else {
            return;
        };
        let msg = ClientMessage::Subscribe {
            symbol: "SPY".to_string(),
            timeframe,
        };
        if let Ok(text) = serde_json::to_string(&msg) {
            self.sender.send(WsMessage::Text(text));
        }
    }

    /// Drains pending events; returns the server messages and whether the
    /// connection closed (the caller reconnects).
    pub fn poll(&mut self) -> (Vec<ServerMessage>, bool) {
        let mut messages = Vec::new();
        let mut closed = false;
        while let Some(event) = self.receiver.try_recv() {
            match event {
                WsEvent::Opened => {
                    self.open = true;
                    self.send_subscribe();
                }
                WsEvent::Message(WsMessage::Text(text)) => {
                    if let Ok(msg) = serde_json::from_str(&text) {
                        messages.push(msg);
                    }
                }
                WsEvent::Message(_) => {}
                WsEvent::Error(_) | WsEvent::Closed => closed = true,
            }
        }
        (messages, closed)
    }
}
