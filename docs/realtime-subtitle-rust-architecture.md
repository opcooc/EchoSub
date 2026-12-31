# 实时视频会议字幕翻译程序 — 跨平台技术方案（Rust）

> 版本：v1.1 · 日期：2026-12-31
> 目标：Windows + macOS + Android 三端，视频会议中实时把对方语音转写成字幕并翻译，**译文边听边出、随 ASR 修订自我回改**；本地离线推理，零 API Key。
> 依据：Hy-MT3-1.8B-StreamRevise-GGUF / LoRA 模型卡、llama.cpp b11985 Vulkan 预编译库、tinyasr（dkaraush/tinyasr）能力与基准、whisper.cpp 能力边界。
> v1.1 修订：ASR 默认引擎改为 tinyasr（见 §4.4）；新增 §10「GitHub 同类软件调研」。

---

## 1. 结论先行

1. **翻译层可确定**：`Hy-MT3-1.8B-StreamRevise-Q4_K_M.gguf`（1.13 GB）+ llama.cpp Vulkan 运行时（`min.zip` 即其库子集），上下文仅 `n_ctx=2048` 就够用，桌面端 VRAM 约 1.24 GiB。
2. **ASR 层使用双档位引擎**：该模型只做**文本→文本**翻译，**不含语音识别**。默认引擎选 **tinyasr**（~30–38 MiB INT4、75 语言、原生 Rust、内置 Silero VAD + 标点/时间戳、Apache-2.0、流式开放句 + 句末二遍修正），三端统一；桌面端另提供 `Qwen3-ASR 1.7B GGUF` 高精度档位。可选兜底：Android `SpeechRecognizer` / `whisper.cpp`。
3. **架构关键词**：**共享核心库 + 平台薄壳**。`subtitle-core`（纯 Rust、无 UI 依赖）承载 **Capturer → VAD → ASR → Segmenter → Translator → RevisionChain → Sink** 全流水线，桌面 UI 用 Tauri（Web 前端集中维护），Android 用 Tauri v2 移动端 + Kotlin 插件提供系统采集/悬浮窗；全链路 RPC/事件用统一 `Event` 结构。
4. **最关键的设计约束**（决定成败）：
   - **严格按 StreamRevise 提示词模板**（`【背景信息】/【待翻译文本】` + `进行中|本句结束`），偏差会破坏前缀稳定性与标点控制；
   - **贪心解码**（`temperature=0, top_k=1, repeat_penalty=1.0`），采样会导致字幕闪烁；
   - **`cache_prompt=true`** 复用前缀 KV（实测命中 ~60%），配合“上一句待翻译文本后缀 128 token 复用”可把单次延迟压到 ~85–97 ms（RTX 3080 桌面 Vulkan）；
   - **调用方维护状态机**（模型无状态）：句级 `previous_translation` + 最近 5 句纯原文 `history`。
5. **必须明示的可行性风险**：Android 无法“监听会议 App 的内部音频”（系统限制）。只能采 `VOICE_COMMUNICATION`/`MIC` 并**外放会议声音走麦克风回采**，或 Android 10+ `AudioPlaybackCapture`（需应用允许、仅部分 App/场景有效）。这一条要在产品上做降级说明。桌面端 Windows 用 WASAPI loopback 可达“只采会议窗口声音”。

---

## 2. 需求与约束拆解

| 维度 | 要求 | 设计含义 |
|---|---|---|
| 平台 | Windows / macOS / Android | Rust 核心多端复用；桌面一套 UI（Tauri），Android 一套薄壳 |
| 场景 | 视频会议实时字幕 | 低延迟（句内 <1 s 出首字）、可修订、不闪烁、悬浮显示 |
| 模型 | 指定 Hy-MT3 StreamRevise GGUF + llama.cpp Vulkan | 翻译引擎标准化为该栈；ASR 需另选并同样走 ggml/Vulkan |
| 推理 | 本地、离线、无 Key | 模型随包或首启下载；WebView2 / Safari / Android 均无需云服务 |
| 推流 | 不向会议 App 注入字幕 | 用**置顶悬浮窗**或独立副屏显示（不修改会议软件画面） |
| 延迟 | 字幕跟随说话 | 流式分段 + 增量翻译 + 修订链，而非整句等待 |

---

## 3. 总体架构

### 3.1 分层

```
┌──────────────────────────── 平台薄壳 (Shell) ────────────────────────────┐
│  Windows: Tauri v2 + WebView2  │ macOS: Tauri v2 + WKWebView │ Android: Tauri v2 + Kotlin 插件 │
│  录音: WASAPI loopback / 话筒   │  CoreAudio / 话筒              │  MIC / VOICE_COMMUNICATION / AudioPlaybackCapture │
│  显示: 置顶透明悬浮窗 + 主窗    │  悬浮窗 + 主窗                  │  系统悬浮窗 (SYSTEM_ALERT_WINDOW) + 通知栏       │
└───────────────────────────────────▲ 统一事件总线 (Event / JSON / FFI) ───────────────────────────────┘
┌───────────────────────────────────┴──────────────────────────── 共享核心 subtitle-core (Rust) ─────┐
│  AudioSource ─▶ Resampler(16k/mono) ─▶ VAD ─▶ ASR ─▶ Segmenter ─▶ Translator ─▶ RevisionChain ─▶ Sinks │
│    PCM tap       ring buffer          Silero    tinyasr/Qwen3   COM 语义断句  llama.cpp Vulkan  状态机    UI/文件/外部 │
│                                                                      ▲ PromptRenderer(严格模板)                │
└──────────────────────────────────────────────────────────────────────────────────────────────────────┘
                    ▲ 推理后端：llama.cpp (b11985) — llama / ggml / ggml-vulkan / libomp
```

### 3.2 数据流（一段话的生命周期）

1. **采集**：系统回环/麦克风 PCM → 16 kHz 单声道 f32。
2. **VAD**：Silero VAD（ONNX Runtime 或 `silero-rs`）判定语音区间，静音 500–800 ms 触发端点。
3. **ASR 流式**：滑动窗口 2–4 s 增量识别；每 200–400 ms 产出一次**当前未定稿草稿**（P-partial），VAD 端点或时间上限产出 **F-final**。
4. **分段器**：把 ASR 输出切成“句”，句标志 `is_final`；`partial` 允许被后续替代。
5. **翻译器**：对每个句事件调用 `translate(prompt)`，**同一句复用上一版译文**（`previous_translation`），历史取最近 5 句纯原文。
6. **修订链（状态机）**：`partial→partial` 合并、`partial→final` 收尾、ASR 纠错时允许整体重写；保障已显示前缀不被无谓改动（LCP 优先）。
7. **出口**：桌面悬浮窗 / Android 悬浮窗 / 字幕文件 / （可选）HTTP SSE。

---

## 4. 模块设计

### 4.1 共享核心 crate 划分工作区

```
realtime-subtitle/
├── Cargo.toml                # workspace
├── crates/
│   ├── subtitle-core/        # 编排、状态机、事件总线
│   ├── subtitle-audio/       # 重采样、环缓冲、VAD 适配
│   ├── subtitle-asr/         # Asr trait + tinyasr(默认) / Qwen3-ASR / whisper.cpp / 平台ASR 适配
│   ├── subtitle-mt/          # PromptRenderer + llama.cpp 绑定 + KV 复用策略
│   ├── subtitle-protocol/    # Event / Subtitle 结构（serde，跨端序列化）
│   └── subtitle-ffi/         # 可选：C ABI / UniFFI（给 Kotlin/ObjC 调）
├── apps/
│   ├── desktop/              # Tauri v2 壳（Win/macOS）
│   └── android/              # Tauri v2 移动端 + Kotlin 插件
├── ui/                       # 共享 Web 前端（Svelte/React 任选，纯静态）
├── runtime/                  # llama.cpp 动态库 + 模型清单 + 校验和
└── scripts/                  # 模型下载/校验/打包脚本
```

**关键 trait（核心抽象）**

```rust
pub trait AudioSource: Send {
    fn start(&mut self, tx: mpsc::Sender<AudioChunk>) -> Result<()>; // 输出 16k/mono/f32
    fn stop(&mut self);
}

pub trait AsrEngine: Send {
    /// 喂入 PCM，返回 0..N 个增量假设（partial / final）
    fn feed(&mut self, pcm: &[f32], now: Instant) -> Vec<AsrHypothesis>;
}

pub struct AsrHypothesis { pub text: String, pub is_final: bool, pub utterance_id: u64, pub start_ms: u32, pub end_ms: u32 }

pub trait Translator: Send {
    fn translate(&mut self, req: TranslateReq) -> Result<String>;
}
pub struct TranslateReq { pub source: String, pub is_final: bool, pub target: Lang, pub history: Vec<String>, pub previous_translation: Option<String> }
```

### 4.2 采集层（按平台）

| 平台 | 方案 | 说明 |
|---|---|---|
| Windows | **WASAPI loopback**（`windows` crate）+ 可选 `IAudioClient` 进程树回环 | 可只采“会议窗口/进程”声音（Win11 进程回环）；麦克风独立通道 |
| macOS | **CoreAudio**（`objc2` 绑定或 `cpal`）+ 可选 ScreenCaptureKit 系统音频 | 需“屏幕录制/麦克风”TCC 权限；系统音频用 SCK 需签名与 entitlement |
| Android | `AudioRecord`（`MIC` / `VOICE_COMMUNICATION`）+ `AudioPlaybackCapture`（Android 10+，需同应用组/可捕获策略） | 会议 App 内部音频通常**不可捕获**，需外放回采；需 `RECORD_AUDIO` 权限 |

实现上用统一 `AudioChunk { samples: Vec<f32>, ts_ms }`，由 `Resampler`（rubato / speexdsp-rs）统一到 16 kHz mono。

### 4.3 VAD
- `Silero VAD`（模型 `silero_vad_16k_op15.onnx` 1.29 MB，MIT）。
- 参数：阈值 0.5、min_silence 500 ms、speech_pad 200 ms、max_speech 8–12 s（强制切句）。
- 输出 `SpeechSegment { start_ms, end_ms, pcm }` 交 ASR；静音期不喂 ASR 节省算力。

### 4.4 ASR 层（选型与降级）

| 选项 | 权重/体积 | 特点 | 适用 |
|---|---|---|---|
**结论：ASR 采用双档位——`tinyasr` 为默认（三端统一），`Qwen3-ASR 1.7B` 为桌面可选高精度档。**,**tinyasr**（推荐默认）**：~30–38 MiB INT4、75 语言、原生 Rust 库（C API + WASM）、内置 Silero VAD + 标点/词级时间戳/句末检测 + `tinylid` 语种识别（78 语）、Apache-2.0；桌面 ~155× 实时、手机 ~48× 实时。**流式更新开放句 + 句末二遍修正**，与 StreamRevise 的 `进行中/本句结束` 语义天然契合。
| **Qwen3-ASR 1.7B GGUF**（桌面高配） | ~2.1 GB VRAM | 流式好、中英日强、与 llama.cpp 同栈 | Win/macOS 有 GPU、追求准确率 |
| whisper.cpp（`ggml-*-q5_0`） | tiny 75 MB ~ turbo q5 ~ 550 MB | 端到端、成熟；但为**窗口级非真流式**，延迟 1–2 s | 移动端兜底 / 无 Vulkan 设备 |
| 平台原生（Android `SpeechRecognizer`） | 0 | 系统级流式、低耗电；依赖 Google 服务/系统语言包 | Android 可选，隐私可控 |

**tinyasr 适配要点**：`cargo build --release --features c-api` 产 `libtinyasr.a`，头文件 `include/tinyasr.h` / `tinylid.h`；Rust 侧可直接依赖该 crate（多线程 Rust 库 + SIMD，x86 AVX2/AVX-512、ARM NEON/i8mm）；其内置 VAD 已覆盖 4.3 的 Silero VAD，**可省掉独立 VAD 依赖**（若用 tinyasr 则 4.3 的 VAD 环节由它承担）。需写 `tinyasr → AsrHypothesis` 适配层，把“开放句增量文本 + 句末 final”映射到 `utterance_id / is_final / start_ms / end_ms`。代价：小模型准确率低于大模型（FLEURS 英文 WER 7.8、中文 10.0），故保留 Qwen3-ASR 档位。

统一 `AsrEngine` trait；ASR 输出 `AsrHypothesis` 带 `utterance_id` 与 `is_final`。**必须支持**“同一句多次 partial”能力，否则改不了翻译流式特性。

### 4.5 翻译层（Hy-MT3 StreamRevise）

**提示词渲染（保真，逐字符对齐模型卡）**

```rust
const STREAM_INSTRUCTION: &str = "这是实时语音字幕翻译：结合上下文与上一版译文，尽量沿用仍然正确的前缀；进行中可输出半句且不猜后文，本句结束时补全结尾。";

pub fn render_streaming_prompt(target: Lang, current_source: &str, is_final: bool,
                               history: &[String], prev_tl: Option<&str>) -> String {
    let mut bg = vec![STREAM_INSTRUCTION.to_string()];
    let h: Vec<&str> = history.iter().rev().take(5).rev()
        .map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    if !h.is_empty() { bg.push(format!("前文上下文：\n{}", h.join("\n"))); }
    if let Some(p) = prev_tl.map(str::trim).filter(|p| !p.is_empty()) {
        bg.push(format!("上一版译文：\n{p}"));
    }
    bg.push(format!("状态：{}", if is_final { "本句结束" } else { "进行中" }));
    format!("【背景信息】\n{}\n\n请结合背景信息将以下文本翻译为{}，注意只需要输出翻译后的结果，不要额外解释。\n\n【待翻译文本】\n{}",
        bg.join("\n\n"), target.zh_name(), current_source)
}
```

**调用约束（硬性）**
- `temperature = 0`, `top_k = 1`, `repeat_penalty = 1.0`，`n_predict ≤ 160`；
- 原生 `llama_tokenize` + 对话模板 `<｜hy_begin▁of▁sentence｜><｜hy_User｜>{PROMPT}<｜hy_Assistant｜>`，遇 token `120020`（`<｜hy_place▁holder▁no▁2｜>`）终止；
- `cache_prompt = true`，把静态指令 + 历史放最前以复用前缀 KV；
- 可选**投机解码**：以上一版译文为 draft，零显存额外开销，实测可再降 ~35–82 ms（需 llama.cpp 支持 `--draft`/speculative API）。
- 目标语言用**中文名称**（`中文/英语/日语` 等，取 102 语言表的 zh 名称）。

**运行时加载（对应 `llama-b11985-bin-win-vulkan-x64-min.zip`）**
- 该 zip 是 llama.cpp b11985 的 **库子集**（`llama.dll`/`ggml*.dll`/`mtmd.dll`/`libomp`，无 exe）→ 适合作为 **FFI 动态库**而非启动 `llama-server` 子进程。
- Rust 侧二选一：
  1. **安全绑定**：`llama-cpp-2` crate（加载动态库 API `backend_dynamic`，显式 `load_backend` 把 `ggml-vulkan` 加载）；接口清晰、可增量。
  2. **薄 C ABI 封装**：直接链接 `llama.h`，封装 `llama_model_load_from_file` / `llama_init_from_model` / `llama_batch` / `llama_sampler` / `llama_decode`。控制力最强，便于复用 KV。
- macOS：CMake `-DGGML_METAL=ON` 静态/dylib；或 Homebrew `libllama`。Android：`cargo ndk` + CMake 交叉编译 Vulkan 后端，`min` 库或自编译 `.so` 进 `jniLibs/arm64-v8a`。
- 模型统一放 `%APPDATA%/<app>/models/`、`~/Library/Application Support/<app>/models/`、Android `filesDir/models/`；HF 直链 + 镜像回退 + SHA256 校验。

### 4.6 修订链状态机（调用方职责）

```text
Utterance(id) {
  source_partial, source_final,
  prev_translation: Option<String>,
  committed_history: VecDeque<String>(cap 5),
  state: Live | Finalized,
}

on ASR(partial, u)  -> req(prev_translation, is_final=false) -> 更新 prev_translation -> emit Subtitle{id, partial:true}
on ASR(final,  u)   -> req(prev_translation, is_final=true)  -> push source 入 history -> emit Subtitle{id, final:true}
                        清空 prev_translation，关闭该句，新句开启 id+1
```

- **防抖动**：对 partial 结果做 150–250 ms 防抖（合并相邻更新再调模型）；对视觉闪烁设“丢弃修订率 < 5%”。
- **句级修订**：只允许改当前句，不改历史已定稿句。
- **崩溃恢复**：每句完成落 `history`；异常时从最近 checkpoint 续跑。

### 4.7 输出/显示层

| 端 | 显示 |
|---|---|
| Windows | Tauri v2 窗口 + **置顶/透明/点击穿透**悬浮窗（`set_always_on_top` + `ignore_cursor_events`），支持主窗 + 悬浮双层 |
| macOS | 无边框 `NSPanel` 置顶悬浮窗（Tauri 配置 `alwaysOnTop` + 透明背景） |
| Android | `SYSTEM_ALERT_WINDOW` 悬浮窗（Kotlin `WindowManager`），或通知栏/画中画；前台服务保活 |

字体：内置 Noto Sans CJK（日文字形）避免缺字；日文可加 furigana（可选）。

---

## 5. 延迟预算与实测参考

| 阶段 | 目标延迟（桌面 Vulkan，RTX 3080 量级） |
|---|---|
| 采集 + VAD 端点 | 200–500 ms |
| ASR partial 出字 | 200–500 ms（滑动窗口） |
| MT 单次 partial | ~85 ms（p50） / ~97 ms（final） |
| 端到端首字显示 | **≤ 1.2–1.8 s** |
| 端到端 final 收尾 | **≤ 1.5–2.5 s** |

模型实测（GGUF 模型卡）：`pp128 ≈ 8379 tok/s`，`tg32 ≈ 318 tok/s`；单次流式更新 p50 85–97 ms；KV 前缀命中 ~60.3%；部分→final LCP 0.995、部分→部分 LCP 0.934、终句标点补全 90.55%。**这些数字以 RTX 3080 + Vulkan 为准**，低端 GPU/CPU-only 会显著劣化（需设 `n_tokens` 上限与降级策略）。

---

## 6. 平台适配要点

### 6.1 Windows（与 macOS/Android 同优先级兼容）

- **回环/采集**：WASAPI loopback（`IAudioClient` + `AUDCLNT_STREAMFLAGS_LOOPBACK`）；Win11 可用 **Process Loopback**（`ActivateAudioInterfaceAsync` + `AUDIOCLIENT_ACTIVATION_PARAMS`）只采会议进程树；麦克风走 `IMMDevice` Capture（对应“你说我翻译”）。
- **UI**：Tauri v2 + WebView2（Win10 1809+ 自带；安装包用 `webviewInstallMode` 兜底）。
- **桌面能力**：托盘（`TrayIconBuilder` + 多尺寸 `.ico`）、系统 Toast 通知（需 AppUserModelID = `com.echosub.app`）、全局热键（`tauri-plugin-global-shortcut`）、开机自启（`tauri-plugin-autostart` 写 HKCU Run）、单实例、深链 `echosub://`。
- **打包**：NSIS（推荐，带 WebView2 引导）或 MSI（WiX）；可带 VC++ 运行时（`bundleVCRuntime`，Tauri 2.12+）；`libomp.dll` / `llama.dll` / `ggml-vulkan.dll` 随包。
- **签名**：OV/EV 代码签名证书（`bundle.windows.certificateThumbprint` + `timestampUrl`）或 Azure Trusted Signing，减少 SmartScreen 警告。
- **权限**：麦克风由系统隐私设置控制（首次弹窗）；被拒 → 引导「设置 → 隐私 → 麦克风」。
- **路径**：配置 `%APPDATA%\EchoSub\`；缓存/模型 `%LOCALAPPDATA%\EchoSub\`（用 `app_data_dir()`，不硬编码）。
- **无需提权**：默认普通用户即可（自启写 HKCU，托盘/热键用户级）。
- **DPI/多屏**：Tauri v2 默认 per-monitor DPI；悬浮窗坐标按 `scale_factor` 换算后持久化。
- **详细组合技术**见 `design-ui.md` §14.9（Windows 原生集成）。

### 6.2 macOS
- 采集：CoreAudio 设备 + (可选) ScreenCaptureKit 系统音频；需 TCC 权限与 `com.apple.security.device.audio-input`、`com.apple.security.screen-capture`。
- 推理：Metal 优先（`-DGGML_METAL=ON`），无 Metal 才走 Vulkan/CPU。
- 打包：`cargo tauri build` + 公证（notarization）+ hardened runtime；签名 Entitlements 必不可少。
- 注意：Apple Silicon 上 1.8B Q4_K_M 内存 ~1.4 GB，加 ASR 共 ~3.5–4 GB 可控。

### 6.3 Android
- **UI**：Tauri v2 移动端 + Kotlin 插件（`tauri::plugin::Builder` + JNI）。
- **采集**：
  - 首选 `AudioRecord(VOICE_COMMUNICATION)`；若无法捕获会议 App 内声，则**外放 + MIC 回采**；
  - Android 10+ `AudioPlaybackCapture` 仅对 `USAGE_MEDIA/GAME` 且 `allowAudioPlaybackCapture=true` 的应用生效，会议 App 大多不开放 → **不要承诺“系统级采集任意 App”**。
- **ASR**：优先系统 `SpeechRecognizer`（0 体积），失败回退 whisper.cpp 量化（tiny/base，CPU/NEON）。
- **推理**：`cargo ndk` + CMake 交叉编译 Vulkan 后端（`arm64-v8a`，可选 `armeabi-v7a`）；**无 Vulkan 的设备自动降级 CPU**。
- **保活**：前台 Service + 通知；悬浮窗需用户授予 `SYSTEM_ALERT_WINDOW`。
- **电量/内存**：1.8B Q4 常驻 ~1.3 GB + ASR，建议设“仅会议中加载”，空闲卸载。
- 发布：AAB；NDK 最低 API 26 起、建议 29+ 以覆盖音频捕获 API。

### 6.4 能力矩阵（诚实版）

| 能力 | Win | macOS | Android |
|---|---|---|---|
| 系统会议声音采集 | ✅ WASAPI/进程回环 | ✅ CoreAudio/SCK(需授权) | ⚠️ 多数需外放回采；`AudioPlaybackCapture` 视 App 而定 |
| 本地 MT 推理 | ✅ Vulkan / CPU | ✅ Metal / CPU | ✅ Vulkan（部分设备）/ CPU |
| 本地 ASR | ✅ tinyasr（默认）/ Qwen3-ASR | ✅ tinyasr（默认）/ Qwen3-ASR | ✅ tinyasr 默认 / 系统 ASR 可选 |
| 置顶悬浮字幕 | ✅ | ✅ | ✅（需权限） |
| 完全离线 | ✅（首启下载模型后） | ✅ | ⚠️ 系统 ASR 可能联网 |

---

## 7. 关键代码骨架（伪 Rust）

```rust
// crates/subtitle-mt/src/lib.rs — llama.cpp 绑定要点
pub struct MtEngine {
    model: LlamaModel,          // LlamaModel::from_file(&path, params)
    ctx:   LlamaContext,        // n_ctx = 2048, n_threads = num_cpus-1
    backend: String,            // "vulkan" | "metal" | "cpu"
}

impl MtEngine {
    pub fn load(path: &Path) -> Result<Self> {
        // 1) 显式加载 GPU 后端，确保 ggml-vulkan 生效
        //    llama_cpp_2::llama_backend::init() + backend::load_all()
        // 2) LlamaModelParams::with_n_gpu_layers(999).with_use_mmap(true)
        // 3) LlamaContextParams::default().with_n_ctx(2048).with_n_threads(cpus)
        ...
    }

    pub fn translate_stream(&mut self, req: &TranslateReq) -> Result<String> {
        let prompt = render_streaming_prompt(req.target, &req.source, req.is_final,
                                             &req.history, req.previous_translation.as_deref());
        let full = format!("<｜hy_begin▁of▁sentence｜><｜hy_User｜>{prompt}<｜hy_Assistant｜>");
        // 贪心采样：temperature=0, top_k=1, repeat_penalty=1.0
        // cache_prompt=true：保留 history+指令 的前缀 KV，仅重算变化的 tail
        // 遇 token 120020 立即停止
        ...
    }
}
```

```rust
// crates/subtitle-core/src/lib.rs — 修订链
for hyp in asr_engine.feed(&pcm, now) {
    let id = current_utterance_id(&hyp);
    let prev = live_translations.get(&id).cloned();
    let out = mt.translate_stream(&TranslateReq {
        source: hyp.text.clone(), is_final: hyp.is_final,
        target: cfg.target, history: history.vec(), previous_translation: prev,
    })?;
    if !out.trim().is_empty() {
        live_translations.insert(id, out.clone());
        bus.emit(Subtitle { utterance_id: id, text: out, is_final: hyp.is_final, source: hyp.text });
    }
    if hyp.is_final { history.push(hyp.text); live_translations.remove(&id); }
}
```

---

## 8. 里程碑与验收

| 阶段 | 内容 | 验收标准 |
|---|---|---|
| M0 可行性验证（1 周） | Rust + llama.cpp 动态库加载 GGUF，跑通 StreamRevise 模板，录一组 3 段模拟 ASR 轨迹 | 输出与模型卡示例一致；单次延迟 < 300 ms（开发机） |
| M1 桌面单端 MVP（2–3 周） | 采集→VAD→ASR→MT→悬浮窗 | 会议中实时字幕可读，可回改，不闪烁 |
| M2 平台化（2 周） | macOS Metal/权限/公证；Windows 打包 | 双端安装包可独立运行 |
| M3 Android（3–4 周） | Kotlin 插件、前台服务、悬浮窗、系统 ASR/ whisper.cpp | 真机 60 分钟会议不崩、功耗可接受 |
| M4 打磨 | 多语言、术语表、导出、镜像下载、崩溃恢复、指标埋点 | 端到端 p50 ≤ 1.5 s；LCP ≥ 0.9 |

**里程碑风险排序**：Android 采集限制 > 移动端 Vulkan 兼容性 > macOS 公证/权限 > 低端 GPU 延迟。

---

## 9. 待确认决策（需你拍板）

1. **Android 会议声音来源**：接受“外放回采/系统 ASR”降级，还是只做“麦克风实时翻译（你说我译）”？
2. **ASR 引擎**：是否接受 tinyasr 为三端默认（体积/依赖优势大）并保留 Qwen3-ASR 1.7B GGUF 作桌面高配档？
3. **UI 技术栈**：Tauri 方案下前端偏好 Svelte / React / Vue（影响共享 UI 的维护成本）。
4. **是否要文本文档/术语表**（如公司名、产品名不译）与繁体中文目标。
5. **分发**：单文件可信安装包 vs 首启下载模型（体积 1.13 GB+ 的取舍）；
6. **tinyasr 适配层由谁实现**（自研 `AsrEngine` 适配，还是直接复用其 C API / 参考 Mimi 的 JNI 结构）。

---

## 10. GitHub 同类软件调研（2026-12-31 检索）

| 项目 | 语言 / 平台 | ASR / 翻译 | 许可 | 与本项目关系 |
|---|---|---|---|---|
| **yuxino/Mimi**（1.3k★） | Rust + Tauri · Win/macOS/Android/Linux | 云端 ASR（Groq/OpenAI/Gemini 等）+ LLM 翻译 | MIT | **架构最贴近**：`shared/mimi-core` Rust reducer + `mimi-android-jni`，Android `MediaProjection` 前台服务 + 悬浮窗；可借结构但无本地引擎 |
| **febilly/realtime-subtitle** | Python · Win/Linux | 本地 Qwen3-ASR + Hy-MT3（Vulkan 同栈），Soniox/Gemini 可选 | AGPL-3.0 | **StreamRevise 参考实现**（提示词/缓存/窗口回环），但仅桌面、Python、AGPL；只读参考 |
| ACAne0320/Tomoru（726★） | Go · Win/macOS/Linux | 本地/云端 | 开源 | 系统音双语字幕，参考 macOS 采集 |
| RikoDEV/uniCaptions | Rust 单二进制（egui）· 三桌面 | whisper.cpp + OPUS-MT(ONNX) | — | 无 Tauri 纯 Rust 桌面实现、Vulkan Whisper |
| ByGh00st/velox-overlay | Rust + Tauri v2 · Win | Whisper-Tiny + 本地 WASAPI Process Loopback | — | 参考 **Win11 按进程 WASAPI 回环** 与点击穿透浮层 |
| xkeyC/fl_caption | Flutter + Rust | Fun-ASR + **KV 复用翻译**（~0.1s/句） | — | 「边说边出字幕 + 翻译 KV 复用」思路最接近 |
| Leeon233/peeches | Rust + Tauri | whisper.cpp + OPUS-MT | — | 最小 Tauri 实现（仅英→中） |
| tranhoangtu-it/rt-translator-desktop | Tauri v2 + Rust | whisper.cpp + Ollama | — | Tauri 骨架参考 |
| TheDeathDragon/LiveTranslate（1k★） | Python · Win | Whisper/SenseVoice + LLM API | — | 系统音+麦克风采集参考 |

**差异化结论**：尚无项目同时具备 **本地 tinyasr + StreamRevise 流式翻译 + Android 端 + 三端统一 Rust 核心**。Mimi 覆盖 Android 但无本地引擎；realtime-subtitle 有本地模型但无移动端且 AGPL。本项目定位为该交叉空白，建议借 Mimi 的 Android 结构与 realtime-subtitle 的协议实现作参考（注意 AGPL 传染性，不可拷贝其代码，仅参考思路）。

---

*附：交互原型见同目录 `realtime-subtitle-design.html`（流式字幕与翻译回改的逐帧演示）。*
