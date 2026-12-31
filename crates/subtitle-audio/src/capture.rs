//! Platform capture backends (WASAPI / CoreAudio / Android) — **stubs**.
//!
//! The real OS integrations are intentionally not linked in this build so the
//! core crates stay pure Rust and cross-compile without platform SDKs. Every
//! `start()` currently returns [`ApiError::Engine`] with an explanatory
//! message; the Tauri shell can feature-detect the failure and fall back to
//! the demo/mock source.
//!
//! # TODOs
//!
//! ## Windows — WASAPI loopback (`WasapiLoopbackCapture`)
//! 1. Enumerate render endpoints with `IMMDeviceEnumerator::EnumAudioEndpoints`
//!    (`windows` crate: `Win32_Media_Audio`, `Win32_System_Com`).
//! 2. Activate `IAudioClient` on the default (or selected) render device and
//!    initialize with `AUDCLNT_STREAMFLAGS_LOOPBACK` in shared mode; read from
//!    the capture `IAudioCaptureClient` on a dedicated MTA thread.
//! 3. Win11 only: process-tree loopback via `ActivateAudioInterfaceAsync` +
//!    `AUDIOCLIENT_ACTIVATION_PARAMS` (`AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK`)
//!    to capture only a target app (e.g. `Zoom.exe`, `outputApp`).
//! 4. Convert the device mix format (often 48 kHz stereo float) to 16 kHz mono
//!    with [`crate::LinearResampler`] and push [`crate::AudioChunk`]s.
//! 5. Emit silence chunks when the loopback stream is idle (WASAPI loopback
//!    delivers no packets while nothing is playing).
//!
//! ## Windows — microphone (`WasapiMicCapture`)
//! Same as above without `AUDCLNT_STREAMFLAGS_LOOPBACK`; surface permission
//! errors as [`ApiError::Permission`].
//!
//! ## macOS — CoreAudio (`CoreAudioCapture`)
//! 1. Mic: `AudioUnit` / `AVAudioEngine` input tap (`objc2-core-audio` /
//!    `objc2-avf-audio`), requesting TCC microphone permission
//!    (`NSMicrophoneUsageDescription` + `com.apple.security.device.audio-input`).
//! 2. System output: ScreenCaptureKit audio capture (`SCStream` with
//!    `capturesAudio = true`) or an aggregate device; requires screen-recording
//!    TCC permission and the `com.apple.security.screen-capture` entitlement.
//! 3. Resample to 16 kHz mono with [`crate::LinearResampler`].
//!
//! ## Android — `AudioRecord` / `AudioPlaybackCapture` (`AndroidAudioCapture`)
//! 1. `AudioRecord(VOICE_COMMUNICATION)` / `MIC` with a foreground service and
//!    `RECORD_AUDIO` permission (Kotlin plugin pushes PCM over JNI / channel).
//! 2. Android 10+ `AudioPlaybackCapture` only works for apps with
//!    `USAGE_MEDIA`/`USAGE_GAME` that allow capture — most meeting apps do
//!    not. Product fallback: play the meeting audio through the speaker and
//!    re-capture it with the microphone.
//! 3. AudioRecord usually delivers 16 kHz mono PCM16 directly; convert to f32.

use std::sync::mpsc;

use subtitle_protocol::ApiError;

use crate::{AudioChunk, AudioSource, AudioSourceKind};

/// Contract for platform capture backends.
///
/// A thin marker extension over [`AudioSource`] carrying backend metadata for
/// diagnostics (`get_diagnostics`) and UI labels.
pub trait AudioCapture: AudioSource {
    /// Human readable backend name, e.g. `"WASAPI loopback"`.
    fn backend_name(&self) -> &'static str;

    /// Whether this backend can run on the compile-time target OS.
    fn supported_on_this_platform() -> bool
    where
        Self: Sized,
    {
        false
    }
}

/// Windows WASAPI loopback capture (system output / remote participants).
///
/// Supports selecting a render device and, on Windows 11, a target process
/// (`process`, e.g. `"Zoom.exe"`) for process-tree loopback.
/// See the module docs for the full WASAPI TODO list.
#[derive(Debug, Clone, Default)]
pub struct WasapiLoopbackCapture {
    /// Render device id or friendly name (`None` = default render device).
    pub device: Option<String>,
    /// Win11 process loopback target, e.g. `"Zoom.exe"`.
    pub process: Option<String>,
    running: bool,
}

impl WasapiLoopbackCapture {
    pub fn new(device: Option<String>, process: Option<String>) -> Self {
        Self {
            device,
            process,
            running: false,
        }
    }

    /// The error returned by [`AudioSource::start`] in this build.
    pub fn not_wired_error() -> ApiError {
        ApiError::Engine(
            "WASAPI loopback capture not wired in this build (TODO: link the `windows` crate, \
             IAudioClient + AUDCLNT_STREAMFLAGS_LOOPBACK / Win11 process loopback, resample to \
             16 kHz mono)"
                .to_string(),
        )
    }
}

impl AudioSource for WasapiLoopbackCapture {
    fn kind(&self) -> AudioSourceKind {
        AudioSourceKind::OutputAudio
    }

    fn start(&mut self, _tx: mpsc::Sender<AudioChunk>) -> Result<(), ApiError> {
        Err(Self::not_wired_error())
    }

    fn stop(&mut self) {
        self.running = false;
    }

    fn is_running(&self) -> bool {
        self.running
    }
}

impl AudioCapture for WasapiLoopbackCapture {
    fn backend_name(&self) -> &'static str {
        "WASAPI loopback"
    }

    fn supported_on_this_platform() -> bool {
        cfg!(target_os = "windows")
    }
}

/// Windows WASAPI microphone capture (local user / "mine" subtitles).
/// **TODO**: see the module docs; same WASAPI plumbing as loopback without
/// the loopback flag.
#[derive(Debug, Clone, Default)]
pub struct WasapiMicCapture {
    /// Capture device id or friendly name (`None` = default capture device).
    pub device: Option<String>,
    running: bool,
}

impl WasapiMicCapture {
    pub fn new(device: Option<String>) -> Self {
        Self {
            device,
            running: false,
        }
    }

    pub fn not_wired_error() -> ApiError {
        ApiError::Engine(
            "WASAPI microphone capture not wired in this build (TODO: link the `windows` crate \
             and IAudioClient capture, surface permission denial as ApiError::Permission)"
                .to_string(),
        )
    }
}

impl AudioSource for WasapiMicCapture {
    fn kind(&self) -> AudioSourceKind {
        AudioSourceKind::Microphone
    }

    fn start(&mut self, _tx: mpsc::Sender<AudioChunk>) -> Result<(), ApiError> {
        Err(Self::not_wired_error())
    }

    fn stop(&mut self) {
        self.running = false;
    }

    fn is_running(&self) -> bool {
        self.running
    }
}

impl AudioCapture for WasapiMicCapture {
    fn backend_name(&self) -> &'static str {
        "WASAPI microphone"
    }

    fn supported_on_this_platform() -> bool {
        cfg!(target_os = "windows")
    }
}

/// macOS CoreAudio capture (microphone) or ScreenCaptureKit system audio.
/// **TODO**: request TCC permission, attach an audio tap, resample to 16 kHz
/// mono. See the module docs.
#[derive(Debug, Clone)]
pub struct CoreAudioCapture {
    kind: AudioSourceKind,
    running: bool,
}

impl CoreAudioCapture {
    pub fn new(kind: AudioSourceKind) -> Self {
        Self {
            kind,
            running: false,
        }
    }

    pub fn not_wired_error() -> ApiError {
        ApiError::Engine(
            "CoreAudio capture not wired in this build (TODO: link objc2-core-audio / \
             ScreenCaptureKit, request microphone/screen-recording TCC permission, resample to \
             16 kHz mono)"
                .to_string(),
        )
    }
}

impl AudioSource for CoreAudioCapture {
    fn kind(&self) -> AudioSourceKind {
        self.kind
    }

    fn start(&mut self, _tx: mpsc::Sender<AudioChunk>) -> Result<(), ApiError> {
        Err(Self::not_wired_error())
    }

    fn stop(&mut self) {
        self.running = false;
    }

    fn is_running(&self) -> bool {
        self.running
    }
}

impl AudioCapture for CoreAudioCapture {
    fn backend_name(&self) -> &'static str {
        "CoreAudio"
    }

    fn supported_on_this_platform() -> bool {
        cfg!(target_os = "macos")
    }
}

/// Android `AudioRecord` / `AudioPlaybackCapture` capture stub.
/// **TODO**: implement in the Kotlin Tauri plugin; see the module docs.
#[derive(Debug, Clone)]
pub struct AndroidAudioCapture {
    kind: AudioSourceKind,
    running: bool,
}

impl AndroidAudioCapture {
    pub fn new(kind: AudioSourceKind) -> Self {
        Self {
            kind,
            running: false,
        }
    }

    pub fn not_wired_error() -> ApiError {
        ApiError::Engine(
            "Android AudioRecord capture not wired in this build (TODO: Kotlin plugin with \
             AudioRecord(USAGE_VOICE_COMMUNICATION/MIC) + AudioPlaybackCapture on Android 10+, \
             RECORD_AUDIO permission)"
                .to_string(),
        )
    }
}

impl AudioSource for AndroidAudioCapture {
    fn kind(&self) -> AudioSourceKind {
        self.kind
    }

    fn start(&mut self, _tx: mpsc::Sender<AudioChunk>) -> Result<(), ApiError> {
        Err(Self::not_wired_error())
    }

    fn stop(&mut self) {
        self.running = false;
    }

    fn is_running(&self) -> bool {
        self.running
    }
}

impl AudioCapture for AndroidAudioCapture {
    fn backend_name(&self) -> &'static str {
        "Android AudioRecord"
    }

    fn supported_on_this_platform() -> bool {
        cfg!(target_os = "android")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_stubs_return_engine_errors() {
        let (tx, _rx) = mpsc::channel();
        let mut loopback = WasapiLoopbackCapture::new(None, Some("Zoom.exe".into()));
        assert_eq!(loopback.kind(), AudioSourceKind::OutputAudio);
        assert_eq!(loopback.backend_name(), "WASAPI loopback");
        let err = loopback.start(tx.clone()).unwrap_err();
        assert!(matches!(err, ApiError::Engine(ref m) if m.contains("not wired")));
        assert!(!loopback.is_running());

        let mut mic = WasapiMicCapture::new(None);
        assert_eq!(mic.kind(), AudioSourceKind::Microphone);
        let err = mic.start(tx.clone()).unwrap_err();
        assert!(matches!(err, ApiError::Engine(ref m) if m.contains("not wired")));

        let mut core = CoreAudioCapture::new(AudioSourceKind::Microphone);
        let err = core.start(tx.clone()).unwrap_err();
        assert!(matches!(err, ApiError::Engine(_)));

        let mut android = AndroidAudioCapture::new(AudioSourceKind::OutputAudio);
        let err = android.start(tx.clone()).unwrap_err();
        assert!(matches!(err, ApiError::Engine(_)));
        android.stop();
        assert!(!android.is_running());
    }

    #[test]
    fn platform_support_flags_match_target_os() {
        assert_eq!(
            WasapiLoopbackCapture::supported_on_this_platform(),
            cfg!(target_os = "windows")
        );
        assert_eq!(
            CoreAudioCapture::supported_on_this_platform(),
            cfg!(target_os = "macos")
        );
        assert_eq!(
            AndroidAudioCapture::supported_on_this_platform(),
            cfg!(target_os = "android")
        );
    }
}
