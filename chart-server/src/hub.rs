//! The hub: one source of truth for SPY bars and feed status.
//!
//! Prior sessions come from REST history (`history_feed`). The latest session
//! lives in a [`MinuteStore`] fed by three sources: REST 1Min bars (up to what
//! the plan allows; 15 minutes old on Alpaca's free plan), the live stream,
//! and a gap filler that refetches minutes as they become available.

use chart_common::{Candle, ChartError, ChartResult, FeedLabel, FeedStatus, TimeFrame};
use chart_data::bars::aggregate;
use chart_data::live::{self, MinuteStore};
use chart_data::session::{sessions_needed, SessionCalendar};
use chart_data::{FeedRole, LiveEvent, MarketDataProvider};
use chrono::{DateTime, Days, Duration, Utc};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::sync::broadcast;

#[derive(Debug, Clone, PartialEq)]
pub enum HubUpdate {
    /// This minute of the latest session changed.
    Minute(DateTime<Utc>),
    Status(FeedStatus),
}

struct HubState {
    /// Replaced by [`Hub::refresh_calendar`]; take a clone before awaiting.
    calendar: Arc<SessionCalendar>,
    store: MinuteStore,
    /// Prior-session bars per timeframe, fetched on first request.
    cache: HashMap<TimeFrame, Vec<Candle>>,
    connected: bool,
    fatal: Option<String>,
    /// Minutes before this are final from REST; the gap filler asks from here.
    settled_until: DateTime<Utc>,
    last_status: Option<FeedStatus>,
}

pub struct Hub<P> {
    provider: P,
    symbol: String,
    label: FeedLabel,
    history_bars: usize,
    state: Mutex<HubState>,
    /// One prior-sessions fetch per timeframe at a time.
    history_gates: Mutex<HashMap<TimeFrame, Arc<tokio::sync::Mutex<()>>>>,
    updates: broadcast::Sender<HubUpdate>,
}

/// Without real-time history, Alpaca rejects requests that start within the
/// last 15 minutes. Near the open, ask from 16 minutes ago instead; the store
/// drops the pre-market minutes that come back.
fn old_enough(start: DateTime<Utc>, now: DateTime<Utc>) -> DateTime<Utc> {
    start.min(now - Duration::minutes(16))
}

/// Five years back (enough sessions for 1000 daily bars) and 30 days ahead.
async fn load_calendar<P: MarketDataProvider>(provider: &P, now: DateTime<Utc>) -> ChartResult<SessionCalendar> {
    let today = now.date_naive();
    let days = provider
        .calendar(today - Days::new(5 * 366), today + Days::new(30))
        .await?;
    Ok(SessionCalendar::new(days))
}

/// REST bar size used to build `tf`: 1h/4h/1d come from 30m bars, which
/// line up with the 9:30 open (Alpaca's own hourly bars are clock-aligned).
fn source_timeframe(tf: TimeFrame) -> TimeFrame {
    match tf {
        TimeFrame::M1 | TimeFrame::M5 | TimeFrame::M15 | TimeFrame::M30 => tf,
        TimeFrame::H1 | TimeFrame::H4 | TimeFrame::D1 | TimeFrame::W1 | TimeFrame::MN1 => TimeFrame::M30,
    }
}

impl<P: MarketDataProvider> Hub<P> {
    /// Loads the market calendar and seeds the latest session's minutes.
    pub async fn new(
        provider: P,
        symbol: String,
        label: FeedLabel,
        history_bars: usize,
        now: DateTime<Utc>,
    ) -> ChartResult<Arc<Self>> {
        let calendar = load_calendar(&provider, now).await?;
        let latest = calendar
            .latest_session(now)
            .cloned()
            .ok_or_else(|| ChartError::DataSource("the market calendar has no past trading days".into()))?;
        let mut store = MinuteStore::new(latest.clone());
        // A failed seed is not fatal (the calendar call already proved the
        // key works): the gap filler fetches these minutes later.
        if let Ok(bars) = provider
            .bars(&symbol, TimeFrame::M1, old_enough(latest.open, now), FeedRole::Live)
            .await
        {
            for bar in bars {
                store.upsert_minute(bar);
            }
        }
        let settled_until = store
            .bars()
            .last()
            .map(|c| c.timestamp + Duration::minutes(1))
            .unwrap_or(latest.open);
        let (updates, _) = broadcast::channel(4096);
        Ok(Arc::new(Self {
            provider,
            symbol,
            label,
            history_bars,
            state: Mutex::new(HubState {
                calendar: Arc::new(calendar),
                store,
                cache: HashMap::new(),
                connected: false,
                fatal: None,
                settled_until,
                last_status: None,
            }),
            history_gates: Mutex::new(HashMap::new()),
            updates,
        }))
    }

    #[cfg(test)]
    pub fn provider(&self) -> &P {
        &self.provider
    }

    fn lock(&self) -> MutexGuard<'_, HubState> {
        self.state.lock().expect("hub state lock poisoned")
    }

    /// History for `tf`: prior sessions plus the latest session so far.
    pub async fn history(&self, tf: TimeFrame) -> ChartResult<Vec<Candle>> {
        // A second tab asking for the same timeframe waits for the first
        // fetch, then finds the cache filled instead of asking Alpaca again.
        let gate = self
            .history_gates
            .lock()
            .expect("history gates lock poisoned")
            .entry(tf)
            .or_default()
            .clone();
        let _fetching = gate.lock().await;
        let (cached, latest, calendar) = {
            let st = self.lock();
            (st.cache.get(&tf).cloned(), st.store.session().clone(), st.calendar.clone())
        };
        let mut bars = match cached {
            Some(bars) => bars,
            None => {
                let first = calendar.days_before(&latest, sessions_needed(tf, self.history_bars));
                let raw: Vec<Candle> = self
                    .provider
                    .bars(&self.symbol, source_timeframe(tf), first.open, FeedRole::History)
                    .await?
                    .into_iter()
                    .filter(|c| c.timestamp < latest.open)
                    .collect();
                let prior = aggregate(&raw, tf, &calendar);
                let mut st = self.lock();
                if st.store.session() == &latest {
                    st.cache.entry(tf).or_insert_with(|| prior.clone());
                }
                prior
            }
        };
        let st = self.lock();
        bars.extend(aggregate(&st.store.bars(), tf, &calendar));
        Ok(bars)
    }

    /// The current `tf` bar containing `minute`.
    pub fn bucket_bar(&self, tf: TimeFrame, minute: DateTime<Utc>) -> Option<Candle> {
        let st = self.lock();
        live::bucket_bar(&st.store, &st.calendar, tf, minute)
    }

    fn status_of(&self, st: &HubState, now: DateTime<Utc>) -> FeedStatus {
        if let Some(message) = &st.fatal {
            FeedStatus::Error {
                message: message.clone(),
            }
        } else if !st.connected {
            FeedStatus::Reconnecting
        } else if st.calendar.day_containing(now).is_none() {
            FeedStatus::MarketClosed {
                next_open: st.calendar.next_open(now).unwrap_or(now),
            }
        } else {
            FeedStatus::Live { feed: self.label }
        }
    }

    pub fn status(&self, now: DateTime<Utc>) -> FeedStatus {
        self.status_of(&self.lock(), now)
    }

    pub fn subscribe_updates(&self) -> broadcast::Receiver<HubUpdate> {
        self.updates.subscribe()
    }

    fn broadcast_status_if_changed(&self, st: &mut HubState, now: DateTime<Utc>) {
        let status = self.status_of(st, now);
        if st.last_status.as_ref() != Some(&status) {
            st.last_status = Some(status.clone());
            let _ = self.updates.send(HubUpdate::Status(status));
        }
    }

    pub fn on_live_event(&self, event: LiveEvent) {
        self.on_live_event_at(event, Utc::now());
    }

    /// Applies a live event; `now` decides market-open vs closed status.
    pub fn on_live_event_at(&self, event: LiveEvent, now: DateTime<Utc>) {
        let mut st = self.lock();
        match event {
            LiveEvent::Trade { ts, price, size } => {
                if let Some(minute) = st.store.on_trade(ts, price, size) {
                    let _ = self.updates.send(HubUpdate::Minute(minute));
                }
            }
            LiveEvent::MinuteBar(bar) => {
                let minute = bar.timestamp;
                if st.store.upsert_minute(bar) {
                    let _ = self.updates.send(HubUpdate::Minute(minute));
                }
            }
            LiveEvent::Connected => {
                st.connected = true;
                self.broadcast_status_if_changed(&mut st, now);
            }
            LiveEvent::Disconnected => {
                st.connected = false;
                self.broadcast_status_if_changed(&mut st, now);
            }
            LiveEvent::Fatal(message) => {
                st.fatal = Some(message);
                self.broadcast_status_if_changed(&mut st, now);
            }
        }
    }

    /// Fetches latest-session minutes from `settled_until` as the plan allows
    /// and upserts them. The still-forming current minute is left to the
    /// stream. Errors are ignored; the next call retries.
    pub async fn fill_gaps(&self) {
        let (from, session) = {
            let st = self.lock();
            (st.settled_until, st.store.session().clone())
        };
        let Ok(bars) = self
            .provider
            .bars(&self.symbol, TimeFrame::M1, old_enough(from, Utc::now()), FeedRole::Live)
            .await
        else {
            return;
        };
        let forming_cutoff = Utc::now() - Duration::minutes(1);
        let mut st = self.lock();
        if st.store.session() != &session {
            return; // rolled to a new session meanwhile
        }
        let mut last = None;
        for bar in bars
            .into_iter()
            .filter(|b| b.timestamp >= from && b.timestamp <= forming_cutoff)
        {
            let minute = bar.timestamp;
            if st.store.upsert_minute(bar) {
                let _ = self.updates.send(HubUpdate::Minute(minute));
            }
            last = Some(minute);
        }
        if let Some(minute) = last {
            st.settled_until = st.settled_until.max(minute + Duration::minutes(1));
        }
    }

    /// Fetches the calendar again when it covers fewer than 10 more days, so
    /// a helper left running past the first month still finds sessions. A
    /// failed or empty result keeps the current calendar. Call hourly.
    pub async fn refresh_calendar(&self, now: DateTime<Utc>) {
        let last_day = self.lock().calendar.days().last().map(|d| d.date);
        if last_day.is_some_and(|last| last >= now.date_naive() + Days::new(10)) {
            return;
        }
        let Ok(calendar) = load_calendar(&self.provider, now).await else {
            return;
        };
        if calendar.latest_session(now).is_some() {
            self.lock().calendar = Arc::new(calendar);
        }
    }

    /// Rolls to a new session at its open and broadcasts status changes
    /// (for example at the close). Call every few seconds.
    pub fn tick(&self, now: DateTime<Utc>) {
        let mut st = self.lock();
        let calendar = st.calendar.clone();
        if let Some(latest) = calendar.latest_session(now) {
            if latest.date != st.store.session().date {
                let finished = st.store.bars();
                for (tf, bars) in st.cache.iter_mut() {
                    bars.extend(aggregate(&finished, *tf, &calendar));
                }
                st.store = MinuteStore::new(latest.clone());
                st.settled_until = latest.open;
            }
        }
        self.broadcast_status_if_changed(&mut st, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{provider_on_july_1, run, summer_days, trading_day, utc, FakeProvider};
    use chart_common::{FeedLabel, FeedStatus, TimeFrame};
    use chart_data::{FeedRole, LiveEvent};
    use std::collections::HashMap;
    use std::sync::Mutex;
    use tokio::sync::broadcast::error::TryRecvError;

    async fn hub(provider: FakeProvider, now: chrono::DateTime<chrono::Utc>) -> std::sync::Arc<Hub<FakeProvider>> {
        Hub::new(provider, "SPY".into(), FeedLabel::Iex, 1000, now).await.unwrap()
    }

    #[tokio::test]
    async fn history_combines_prior_sessions_and_store() {
        let hub = hub(provider_on_july_1(), utc(2026, 7, 1, 15, 0)).await;
        let bars = hub.history(TimeFrame::H1).await.unwrap();
        assert_eq!(bars.len(), 16, "{:?}", bars.iter().map(|c| c.timestamp).collect::<Vec<_>>());
        assert_eq!(bars.last().unwrap().timestamp, utc(2026, 7, 1, 14, 30));
    }

    #[tokio::test]
    async fn history_requests_use_source_timeframes() {
        let hub = hub(provider_on_july_1(), utc(2026, 7, 1, 15, 0)).await;
        hub.history(TimeFrame::M5).await.unwrap();
        hub.history(TimeFrame::H1).await.unwrap();
        let calls = hub.provider().calls.lock().unwrap().clone();
        let shapes: Vec<_> = calls.iter().map(|(tf, _, role)| (*tf, *role)).collect();
        assert_eq!(
            shapes,
            vec![
                (TimeFrame::M1, FeedRole::Live),
                (TimeFrame::M5, FeedRole::History),
                (TimeFrame::M30, FeedRole::History)
            ]
        );
        assert_eq!(calls[0].1, utc(2026, 7, 1, 13, 30));
    }

    #[tokio::test]
    async fn calendar_refresh_reaches_past_the_first_month() {
        let mut days = summer_days();
        days.push(trading_day(2026, 8, 10));
        let provider = FakeProvider {
            days,
            ..Default::default()
        };
        let hub = hub(provider, utc(2026, 7, 1, 15, 0)).await;
        let saturday = utc(2026, 8, 8, 15, 0);
        hub.on_live_event_at(LiveEvent::Connected, saturday);
        // Loaded on 07-01, the calendar only reaches 07-31.
        assert_eq!(hub.status(saturday), FeedStatus::MarketClosed { next_open: saturday });
        hub.refresh_calendar(utc(2026, 8, 7, 15, 0)).await;
        assert_eq!(
            hub.status(saturday),
            FeedStatus::MarketClosed {
                next_open: trading_day(2026, 8, 10).open
            }
        );
    }

    #[tokio::test]
    async fn concurrent_history_requests_fetch_once() {
        let hub = hub(provider_on_july_1(), utc(2026, 7, 1, 15, 0)).await;
        let (a, b) = tokio::join!(hub.history(TimeFrame::H1), hub.history(TimeFrame::H1));
        assert_eq!(a.unwrap(), b.unwrap());
        let history_calls = hub
            .provider()
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, _, role)| *role == FeedRole::History)
            .count();
        assert_eq!(history_calls, 1, "two tabs on one timeframe should share one fetch");
    }

    #[tokio::test]
    async fn market_closed_on_weekend() {
        let saturday = utc(2026, 7, 4, 15, 0);
        let provider = FakeProvider {
            days: summer_days(),
            ..Default::default()
        };
        let hub = hub(provider, saturday).await;
        hub.on_live_event_at(LiveEvent::Connected, saturday);
        assert_eq!(
            hub.status(saturday),
            FeedStatus::MarketClosed {
                next_open: utc(2026, 7, 6, 13, 30)
            }
        );
        assert!(hub.history(TimeFrame::M5).await.is_ok());
    }

    #[tokio::test]
    async fn seed_near_the_open_asks_for_old_enough_data() {
        let now = utc(2026, 7, 1, 13, 35); // five minutes after the open
        let provider = FakeProvider {
            days: summer_days(),
            live_rejects_start_after: Some(now - chrono::Duration::minutes(15)),
            ..Default::default()
        };
        let hub = Hub::new(provider, "SPY".into(), FeedLabel::Iex, 1000, now).await;
        assert!(hub.is_ok(), "the helper must start near the open");
        let seed = hub.unwrap().provider().calls.lock().unwrap()[0];
        assert!(seed.1 <= now - chrono::Duration::minutes(15), "seed start {}", seed.1);
    }

    #[tokio::test]
    async fn seed_failure_is_not_fatal() {
        let now = utc(2026, 7, 1, 15, 0);
        let provider = FakeProvider {
            days: summer_days(),
            // Every Live request fails.
            live_rejects_start_after: Some(utc(2000, 1, 1, 0, 0)),
            ..Default::default()
        };
        let hub = Hub::new(provider, "SPY".into(), FeedLabel::Iex, 1000, now).await.unwrap();
        assert!(hub.history(TimeFrame::M1).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn status_follows_connection_events() {
        let now = utc(2026, 7, 1, 15, 0);
        let hub = hub(provider_on_july_1(), now).await;
        assert_eq!(hub.status(now), FeedStatus::Reconnecting);
        hub.on_live_event_at(LiveEvent::Connected, now);
        assert_eq!(hub.status(now), FeedStatus::Live { feed: FeedLabel::Iex });
        hub.on_live_event_at(LiveEvent::Disconnected, now);
        assert_eq!(hub.status(now), FeedStatus::Reconnecting);
        hub.on_live_event_at(LiveEvent::Fatal("auth failed".into()), now);
        let error = FeedStatus::Error {
            message: "auth failed".into(),
        };
        assert_eq!(hub.status(now), error);
        hub.on_live_event_at(LiveEvent::Connected, now);
        assert_eq!(hub.status(now), error, "a fatal error sticks");
    }

    #[tokio::test]
    async fn trade_broadcasts_changed_minute() {
        let now = utc(2026, 7, 1, 14, 45);
        let hub = hub(provider_on_july_1(), now).await;
        let mut rx = hub.subscribe_updates();
        let trade_at = utc(2026, 7, 1, 14, 45) + chrono::Duration::seconds(10);
        hub.on_live_event_at(
            LiveEvent::Trade {
                ts: trade_at,
                price: 101.0,
                size: 5.0,
            },
            now,
        );
        assert_eq!(rx.try_recv().unwrap(), HubUpdate::Minute(utc(2026, 7, 1, 14, 45)));
        let bar = hub.bucket_bar(TimeFrame::H1, utc(2026, 7, 1, 14, 45)).unwrap();
        assert_eq!(bar.timestamp, utc(2026, 7, 1, 14, 30));
    }

    #[tokio::test]
    async fn fill_gaps_upserts_and_is_idempotent() {
        let provider = FakeProvider {
            days: summer_days(),
            live_minutes: Mutex::new(run(utc(2026, 7, 1, 13, 30), 1, 60)),
            ..Default::default()
        };
        let hub = hub(provider, utc(2026, 7, 1, 14, 45)).await;
        assert_eq!(hub.history(TimeFrame::M1).await.unwrap().len(), 60);
        hub.provider()
            .live_minutes
            .lock()
            .unwrap()
            .extend(run(utc(2026, 7, 1, 14, 30), 1, 15));
        let mut rx = hub.subscribe_updates();

        hub.fill_gaps().await;
        let mut minutes = 0;
        while let Ok(HubUpdate::Minute(_)) = rx.try_recv() {
            minutes += 1;
        }
        assert_eq!(minutes, 15);
        assert_eq!(hub.history(TimeFrame::M1).await.unwrap().len(), 75);

        hub.fill_gaps().await;
        let last_call = *hub.provider().calls.lock().unwrap().last().unwrap();
        assert_eq!(last_call, (TimeFrame::M1, utc(2026, 7, 1, 14, 45), FeedRole::Live));
        assert_eq!(hub.history(TimeFrame::M1).await.unwrap().len(), 75);
    }

    #[tokio::test]
    async fn tick_rolls_to_new_session_at_open() {
        let mut thirty = run(utc(2026, 6, 29, 13, 30), 30, 13);
        thirty.extend(run(utc(2026, 6, 30, 13, 30), 30, 13));
        thirty.extend(run(utc(2026, 7, 1, 13, 30), 30, 13));
        let provider = FakeProvider {
            days: summer_days(),
            history: HashMap::from([(TimeFrame::M30, thirty)]),
            live_minutes: Mutex::new(run(utc(2026, 7, 2, 13, 30), 1, 390)),
            ..Default::default()
        };
        let hub = hub(provider, utc(2026, 7, 2, 21, 0)).await;
        hub.history(TimeFrame::H1).await.unwrap();

        hub.tick(utc(2026, 7, 6, 13, 31));
        let bars = hub.history(TimeFrame::H1).await.unwrap();
        assert_eq!(bars.last().unwrap().timestamp, utc(2026, 7, 2, 19, 30));

        hub.fill_gaps().await;
        let last_call = *hub.provider().calls.lock().unwrap().last().unwrap();
        assert_eq!(last_call, (TimeFrame::M1, utc(2026, 7, 6, 13, 30), FeedRole::Live));
    }

    #[tokio::test]
    async fn tick_broadcasts_status_change_at_close() {
        let hub = hub(provider_on_july_1(), utc(2026, 7, 1, 19, 58)).await;
        let mut rx = hub.subscribe_updates();
        hub.on_live_event_at(LiveEvent::Connected, utc(2026, 7, 1, 19, 58));
        while rx.try_recv().is_ok() {}

        hub.tick(utc(2026, 7, 1, 19, 59));
        assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));

        hub.tick(utc(2026, 7, 1, 20, 0));
        assert_eq!(
            rx.try_recv().unwrap(),
            HubUpdate::Status(FeedStatus::MarketClosed {
                next_open: utc(2026, 7, 2, 13, 30)
            })
        );
    }
}
