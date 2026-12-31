//! Event bus: the union of everything the core emits to the shell/UI.
//!
//! Mirrors the event channels in `subtitle_protocol::events` — each
//! [`AppEvent`] variant maps to exactly one channel via
//! [`AppEvent::channel`], and [`AppEvent::payload`] returns the serialized
//! payload for `app.emit(channel, payload)`.

use serde::Serialize;
use subtitle_protocol::events as ch;
use subtitle_protocol::{
    AudioLevelEvent, DetectedLang, EngineStatus, ModelProgressEvent, ProviderStatusEvent, Subtitle,
    ToastEvent,
};
use tokio::sync::broadcast;

/// Default broadcast channel capacity (slow consumers drop oldest events
/// instead of blocking the pipeline, which is the right trade-off for UI
/// subtitles).
pub const DEFAULT_BUS_CAPACITY: usize = 1024;

/// Every event the core can publish.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "event", content = "payload", rename_all = "snake_case")]
pub enum AppEvent {
    Subtitle(Subtitle),
    EngineStatus(EngineStatus),
    AudioLevel(AudioLevelEvent),
    ModelProgress(ModelProgressEvent),
    ProviderStatus(ProviderStatusEvent),
    DetectedLang(DetectedLang),
    Toast(ToastEvent),
}

impl AppEvent {
    /// The Tauri / IPC event channel name (`"subtitle"`, `"engine_status"`, ...).
    pub fn channel(&self) -> &'static str {
        match self {
            AppEvent::Subtitle(_) => ch::SUBTITLE,
            AppEvent::EngineStatus(_) => ch::ENGINE_STATUS,
            AppEvent::AudioLevel(_) => ch::AUDIO_LEVEL,
            AppEvent::ModelProgress(_) => ch::MODEL_PROGRESS,
            AppEvent::ProviderStatus(_) => ch::PROVIDER_STATUS,
            AppEvent::DetectedLang(_) => ch::DETECTED_LANG,
            AppEvent::Toast(_) => ch::TOAST,
        }
    }

    /// The payload serialized as JSON (camelCase, ready for `app.emit`).
    pub fn payload(&self) -> serde_json::Value {
        let res = match self {
            AppEvent::Subtitle(e) => serde_json::to_value(e),
            AppEvent::EngineStatus(e) => serde_json::to_value(e),
            AppEvent::AudioLevel(e) => serde_json::to_value(e),
            AppEvent::ModelProgress(e) => serde_json::to_value(e),
            AppEvent::ProviderStatus(e) => serde_json::to_value(e),
            AppEvent::DetectedLang(e) => serde_json::to_value(e),
            AppEvent::Toast(e) => serde_json::to_value(e),
        };
        res.unwrap_or(serde_json::Value::Null)
    }
}

/// Thin wrapper around `tokio::sync::broadcast` used as the core's event bus.
#[derive(Clone)]
pub struct EventBus {
    tx: broadcast::Sender<AppEvent>,
}

impl EventBus {
    /// Create a bus with at least 16 slots (`capacity` is clamped).
    pub fn new(capacity: usize) -> Self {
        let (tx, _) = broadcast::channel(capacity.max(16));
        Self { tx }
    }

    /// Subscribe a new receiver. Subscribe **before** starting the runtime.
    pub fn subscribe(&self) -> broadcast::Receiver<AppEvent> {
        self.tx.subscribe()
    }

    /// Publish an event. Returns the number of receivers that got it (`0` if
    /// nobody is listening — never an error).
    pub fn emit(&self, event: AppEvent) -> usize {
        self.tx.send(event).unwrap_or(0)
    }

    /// Clone the underlying broadcast sender.
    pub fn sender(&self) -> broadcast::Sender<AppEvent> {
        self.tx.clone()
    }

    pub fn receiver_count(&self) -> usize {
        self.tx.receiver_count()
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new(DEFAULT_BUS_CAPACITY)
    }
}

impl std::fmt::Debug for EventBus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EventBus")
            .field("receivers", &self.tx.receiver_count())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use subtitle_protocol::{EngineState, Speaker};

    #[test]
    fn channel_names_match_contract() {
        let toast = AppEvent::Toast(ToastEvent {
            level: "info".into(),
            title: "hi".into(),
            message: None,
        });
        assert_eq!(toast.channel(), "toast");
        assert_eq!(toast.payload()["title"], serde_json::json!("hi"));

        let sub = AppEvent::Subtitle(Subtitle {
            utterance_id: 1,
            source: "a".into(),
            text: "b".into(),
            is_final: false,
            speaker: Speaker::Their,
            lcp: 0.0,
            lang: None,
            latency_ms: None,
        });
        assert_eq!(sub.channel(), "subtitle");
        assert_eq!(sub.payload()["utteranceId"], serde_json::json!(1));
        assert_eq!(sub.payload()["speaker"], serde_json::json!("their"));

        let status = AppEvent::EngineStatus(EngineStatus::new(EngineState::Running));
        assert_eq!(status.channel(), "engine_status");
        assert_eq!(status.payload()["state"], serde_json::json!("running"));

        let level = AppEvent::AudioLevel(AudioLevelEvent {
            source: "output".into(),
            level: 0.5,
        });
        assert_eq!(level.channel(), "audio_level");

        let lang = AppEvent::DetectedLang(DetectedLang {
            lang: "en".into(),
            confidence: 0.9,
            pack_available: true,
        });
        assert_eq!(lang.channel(), "detected_lang");
        assert_eq!(lang.payload()["packAvailable"], serde_json::json!(true));
    }

    #[test]
    fn bus_broadcasts_and_reports_receivers() {
        let bus = EventBus::default();
        assert_eq!(
            bus.emit(AppEvent::EngineStatus(EngineStatus::new(EngineState::Idle))),
            0
        );
        let mut rx = bus.subscribe();
        assert_eq!(bus.receiver_count(), 1);
        assert_eq!(
            bus.emit(AppEvent::EngineStatus(EngineStatus::new(EngineState::Idle))),
            1
        );
        let ev = rx.try_recv().expect("event delivered");
        assert_eq!(ev.channel(), "engine_status");
        assert!(rx.try_recv().is_err());

        // capacity is clamped to >= 16
        let small = EventBus::new(0);
        let mut r = small.subscribe();
        for i in 0..16u64 {
            small.emit(AppEvent::Subtitle(Subtitle {
                utterance_id: i,
                source: String::new(),
                text: String::new(),
                is_final: false,
                speaker: Speaker::Their,
                lcp: 0.0,
                lang: None,
                latency_ms: None,
            }));
        }
        // Oldest events were dropped once the channel was full; newest arrive.
        let mut last = 0;
        while let Ok(ev) = r.try_recv() {
            if let AppEvent::Subtitle(s) = ev {
                last = s.utterance_id;
            }
        }
        assert_eq!(last, 15);
    }

    #[test]
    fn app_event_serializes_with_event_tag() {
        let ev = AppEvent::EngineStatus(EngineStatus::new(EngineState::Paused));
        let v = serde_json::to_value(&ev).unwrap();
        assert_eq!(v["event"], serde_json::json!("engine_status"));
        assert_eq!(v["payload"]["state"], serde_json::json!("paused"));
    }
}
