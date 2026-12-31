//! Windows WASAPI capture: system-output loopback + microphone.
//!
//! Shared-mode capture at the endpoint mix format (commonly 48 kHz stereo
//! float), converted to 16 kHz mono f32 with [`LinearResampler`] and pushed on
//! an mpsc channel. Loopback produces no packets while the endpoint is silent,
//! so we emit 20 ms silence chunks to keep VAD timing and audio levels alive.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use subtitle_protocol::ApiError;

use crate::resampler::LinearResampler;
use crate::{AudioChunk, AudioSourceKind};

/// Control block for a running capture thread.
pub struct WasapiControl {
    stop: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl WasapiControl {
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.running.store(false, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for WasapiControl {
    fn drop(&mut self) {
        self.stop();
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn err(context: &str, e: impl std::fmt::Display) -> ApiError {
    ApiError::Engine(format!("WASAPI {context} 失败：{e}"))
}

/// Start a WASAPI capture thread. Returns once the device is initialized and
/// streaming (or an actionable error has been received).
pub fn start_wasapi_capture(
    kind: AudioSourceKind,
    tx: Sender<AudioChunk>,
) -> Result<WasapiControl, ApiError> {
    let stop = Arc::new(AtomicBool::new(false));
    let running = Arc::new(AtomicBool::new(false));
    let (init_tx, init_rx) = mpsc::channel::<Result<(), ApiError>>();
    let stop_thread = stop.clone();
    let running_thread = running.clone();
    let thread = thread::Builder::new()
        .name(format!("echosub-wasapi-{}", kind.as_str()))
        .spawn(move || {
            capture_thread(kind, tx, stop_thread, running_thread, init_tx);
        })
        .map_err(|e| err("启动采集线程", e))?;

    match init_rx.recv_timeout(Duration::from_secs(10)) {
        Ok(Ok(())) => Ok(WasapiControl {
            stop,
            running,
            thread: Some(thread),
        }),
        Ok(Err(e)) => {
            stop.store(true, Ordering::SeqCst);
            let _ = thread.join();
            Err(e)
        }
        Err(_) => {
            stop.store(true, Ordering::SeqCst);
            let _ = thread.join();
            Err(ApiError::Engine(
                "WASAPI 音频设备初始化超时（请检查系统音频设备与权限）".to_string(),
            ))
        }
    }
}

#[cfg(windows)]
fn capture_thread(
    kind: AudioSourceKind,
    tx: Sender<AudioChunk>,
    stop: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    init_tx: Sender<Result<(), ApiError>>,
) {
    use windows::Win32::Media::Audio::{
        eCapture, eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator,
        MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_LOOPBACK,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED,
    };

    let setup = (|| -> Result<(), ApiError> {
        unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            if hr.is_err() {
                return Err(err("COM 初始化", hr));
            }
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| err("创建设备枚举器", e))?;
            let flow = if kind == AudioSourceKind::OutputAudio {
                eRender
            } else {
                eCapture
            };
            let device = enumerator.GetDefaultAudioEndpoint(flow, eConsole).map_err(|e| {
                ApiError::Engine(format!(
                    "未找到可用的{}设备：请确认系统音频设备已连接并在声音设置中启用（{e}）",
                    if kind == AudioSourceKind::OutputAudio {
                        "音频输出"
                    } else {
                        "麦克风"
                    }
                ))
            })?;
            let client: IAudioClient = device
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| err("激活音频客户端", e))?;
            let fmt_ptr = client
                .GetMixFormat()
                .map_err(|e| err("读取混音格式", e))?;
            let fmt = *fmt_ptr;
            let channels = fmt.nChannels;
            let rate = fmt.nSamplesPerSec;
            let bits = fmt.wBitsPerSample;
            let tag = fmt.wFormatTag;
            // Shared-mode mix format is IEEE float 32-bit (or PCM16 on some drivers).
            let is_float = tag == 3 || (tag == 0xFFFE && bits == 32);
            if !(is_float || bits == 16) {
                CoTaskMemFree(Some(fmt_ptr as *const core::ffi::c_void));
                return Err(ApiError::Engine(format!(
                    "不支持的 WASAPI 混音格式：tag={tag} bits={bits} channels={channels} rate={rate}"
                )));
            }
            let flags = if kind == AudioSourceKind::OutputAudio {
                AUDCLNT_STREAMFLAGS_LOOPBACK
            } else {
                0
            };
            if let Err(e) = client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                flags,
                1_000_000, // 100 ms shared buffer
                0,
                fmt_ptr,
                None,
            ) {
                CoTaskMemFree(Some(fmt_ptr as *const core::ffi::c_void));
                return Err(err("初始化音频流", e));
            }
            CoTaskMemFree(Some(fmt_ptr as *const core::ffi::c_void));
            let capture: IAudioCaptureClient = client
                .GetService()
                .map_err(|e| err("获取采集接口", e))?;
            client.Start().map_err(|e| err("启动音频流", e))?;

            let mut resampler = LinearResampler::to_16k(rate, channels)?;
            let _ = init_tx.send(Ok(()));
            running.store(true, Ordering::SeqCst);

            let mut last_packet = Instant::now();
            let mut last_silence = Instant::now();
            while !stop.load(Ordering::SeqCst) {
                let mut packet_frames = match capture.GetNextPacketSize() {
                    Ok(n) => n,
                    Err(e) => {
                        eprintln!("[subtitle-audio] GetNextPacketSize: {e}");
                        break;
                    }
                };
                if packet_frames == 0 {
                    if kind == AudioSourceKind::OutputAudio && last_silence.elapsed() >= Duration::from_millis(40) {
                        // Keep the pipeline heartbeat alive with 20 ms of silence.
                        let n = 320usize;
                        if tx.send(AudioChunk::new(vec![0.0; n], now_ms())).is_err() {
                            break;
                        }
                        last_silence = Instant::now();
                    }
                    if last_packet.elapsed() >= Duration::from_secs(3) && kind == AudioSourceKind::OutputAudio {
                        last_packet = Instant::now();
                    }
                    thread::sleep(Duration::from_millis(8));
                    continue;
                }
                while packet_frames > 0 {
                    let mut data: *mut u8 = std::ptr::null_mut();
                    let mut frames: u32 = 0;
                    let mut flags: u32 = 0;
                    if let Err(e) = capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None) {
                        eprintln!("[subtitle-audio] GetBuffer: {e}");
                        break;
                    }
                    let total = frames as usize * channels as usize;
                    let mut interleaved = Vec::with_capacity(total);
                    if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                        interleaved.resize(total, 0.0);
                    } else if is_float {
                        let slice = std::slice::from_raw_parts(data as *const f32, total);
                        interleaved.extend_from_slice(slice);
                    } else {
                        let slice = std::slice::from_raw_parts(data as *const i16, total);
                        interleaved.extend(slice.iter().map(|&s| s as f32 / 32768.0));
                    }
                    let _ = capture.ReleaseBuffer(frames);
                    last_packet = Instant::now();
                    last_silence = Instant::now();

                    let mono = resampler.process(&interleaved);
                    if !mono.is_empty() && tx.send(AudioChunk::new(mono, now_ms())).is_err() {
                        stop.store(true, Ordering::SeqCst);
                        break;
                    }
                    packet_frames = match capture.GetNextPacketSize() {
                        Ok(n) => n,
                        Err(e) => {
                            eprintln!("[subtitle-audio] GetNextPacketSize: {e}");
                            0
                        }
                    };
                }
            }
            let _ = client.Stop();
            running.store(false, Ordering::SeqCst);
            CoUninitialize();
            Ok(())
        }
    })();

    if let Err(e) = setup {
        let _ = init_tx.send(Err(e));
    }
}

#[cfg(not(windows))]
fn capture_thread(
    _kind: AudioSourceKind,
    _tx: Sender<AudioChunk>,
    _stop: Arc<AtomicBool>,
    _running: Arc<AtomicBool>,
    init_tx: Sender<Result<(), ApiError>>,
) {
    let _ = init_tx.send(Err(ApiError::Engine(
        "WASAPI capture is only available on Windows".to_string(),
    )));
}
