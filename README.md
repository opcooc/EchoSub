# EchoSub · 实时会议字幕翻译

> 本地优先的实时会议字幕 / 翻译桌面应用：**双音源（对方输出音频 + 我方麦克风）· 本地 GGUF 或云端 API 双引擎 · 置顶透明悬浮字幕条 · 三端共享 Rust 核心**。  
> 技术栈：**Tauri v2 + React 19 + HeroUI v3 + Rust**（桌面端为主目标；Android/iOS 为配套简化版）。

---

## 1. 产品简介

EchoSub 在会议进行时采集**对方声音**（系统输出回环 / 外放回采）与**我方声音**（麦克风），实时完成：

```
采集 → 重采样(16 kHz mono) → VAD → ASR → 语义断句 → 翻译(StreamRevise 流式修订) → 修订链 → 字幕展示(主窗 / 悬浮条 / 历史)
```

- **字幕是唯一主角**：主窗（控制台）负责音源、模型、设置与历史；悬浮字幕条只做一件事——把字幕显示清楚，零干扰、可点击穿透。
- **能看出「这句子正在改」**：进行中 partial 译文带闪烁光标 `▌`，仅新增片段高亮；定稿 final 实心并自动补标点；修订链按最长公共前缀（LCP）保留已显示前缀，避免闪烁。
- **双音源**：`对方`（输出音频：WASAPI loopback / CoreAudio / AudioPlaybackCapture 或外放回采）+ `我方`（麦克风，「你说我翻译」）。
- **本地 / 云端双引擎**：本地 `llama.cpp`（Vulkan / Metal / CPU）加载 GGUF；云端任意 OpenAI 兼容 API（OpenRouter / SiliconFlow / DeepSeek / 自定义），API Key 走系统钥匙串。
- **自动识别语种（TinyLID）**：`tinyasr` 内置 `tinylid`（78 种语言，4-bit Whisper-tiny 编码器，~4 MiB，C API `include/tinylid.h`）在 Silero VAD 检出的语音段上判定语种（`tinylid_set_vad` / `tinylid_speech`，音乐/噪音/静音被排除）；语音识别使用 **TinyASR GGUF** 语言包。
- **多模型库（全部远程下载，安装包不含模型）**：Hy-MT3-1.8B-StreamRevise Q4_K_M（`febilly/Hy-MT3-1.8B-StreamRevise-GGUF`）、Qwen3-1.7B / Qwen2.5-1.5B、Qwen3-ASR 0.6B/1.7B Q8_0、whisper.cpp tiny/base/turbo、TinyASR GGUF 语言包（`amx-community/TinyASR-GGUF`）与 TinyLID（`TelegramMessenger/TinyASR`）。下载源区分区域：**国内优先 ModelScope（+ hf-mirror 回退），国外优先 HuggingFace（+ ModelScope 回退）**；支持断点续传、真实 SHA-256 校验。首次安装必须通过引导下载必需模型后才能使用。
- **可定制的字幕字符外观**：字体 / 字号 / 字重 / 字间距 / 行高 / 对齐 / 描边 / 阴影 / 背景 / 大小写 / 显示条数（唯一允许的「样式」例外，仅作用于字幕文本）。

## 2. 总体架构

```
┌──────────────────────────── 平台薄壳 (Shell) ─────────────────────────────┐
│ Windows: Tauri v2 + WebView2      │ macOS: Tauri v2 + WKWebView            │
│ Android: Tauri v2 + Kotlin 插件（M3）│ iOS: 配套简化版（Expo + heroui-native）│
│ 采集: WASAPI loopback / 麦克风      │ CoreAudio / SCK / 麦克风                │
│ 显示: 置顶透明悬浮窗 + 主窗          │ 系统悬浮窗 (SYSTEM_ALERT_WINDOW)        │
└───────────────────────────────────▲ 统一事件总线 (Tauri invoke / event / JSON) ─┐
┌───────────────────────────────────┴──────────────── 共享核心 subtitle-core (Rust) ─┐
│ AudioSource → Resampler(16k/mono) → VAD → ASR → Segmenter → Translator → RevisionChain → Sinks │
│   PCM            ring buffer       Silero  tinyasr/Qwen3   COM   llama.cpp Vulkan  修订状态机   UI/历史 │
│                                             (内置)         断句   | 云端 OpenAI 兼容              │
└──────────────────────────────────────────────────────────────────────────────────────────────────────┘
          ▲ 推理后端：llama.cpp (b11985) — llama / ggml / ggml-vulkan / libomp
          ▲ 本地存储：SQLite (rusqlite, WAL) 保存历史字幕 / 设置 / 术语表
```

**数据流（一段话的生命周期）**：采集 PCM → 16 kHz 单声道 → VAD 断句（阈值 0.5 / 静音 500 ms / 最长 12 s）→ ASR 每 200–400 ms 产出未定稿草稿，端点产出 final → 翻译器以「当前句 + 最近 5 句上下文 + 上一版译文」调用 StreamRevise 模板（贪心解码，`n_predict ≤ 160`，KV 前缀复用）→ 修订链合并/收尾/纠错 → 通过 `subtitle` 等事件推送到主窗、悬浮条与历史库。详见 `docs/realtime-subtitle-rust-architecture.md`。

## 3. 目录结构

```
EchoSub/
├── apps/
│   ├── desktop/                  # 桌面主目标：Tauri v2 壳 (src-tauri/) + React 19 + HeroUI v3 + Vite 8
│   │   ├── src/                  # pages/(Live|History|Settings)、components/、stores/、lib/、i18n/
│   │   └── src-tauri/            # Rust 命令/事件/托盘/窗口（独立于根 workspace 单独构建）
│   └── mobile/                   # 移动端配套：Expo SDK 58 + expo-router + heroui-native 1.0.11 + Uniwind
├── crates/                       # 共享 Rust 核心（根 Cargo workspace）
│   ├── subtitle-protocol/        # IPC 契约类型 / 事件通道常量（serde camelCase）
│   ├── subtitle-audio/           # 采集抽象、重采样、环形缓冲、VAD 适配
│   ├── subtitle-asr/             # AsrEngine trait + tinyasr / Qwen3-ASR / whisper.cpp / mock
│   ├── subtitle-mt/              # PromptRenderer(StreamRevise)、llama.cpp 绑定桩、云端引擎、语言表
│   ├── subtitle-core/            # 流水线编排、修订链状态机、防抖、指标、事件总线
│   └── subtitle-storage/         # SQLite 历史/设置/术语表、导出（txt/md/srt/json）
├── packages/
│   └── ui/                       # @echosub/ui：共享纯 TS 契约（IPC 类型镜像 + 语言表，无依赖）
├── models/                       # 远端模型清单 models.json（不含模型文件）、运行时清单 runtime.json、下载目标 files/（gitignored）
├── scripts/                      # 跨平台 PowerShell + Bash 脚本：环境自检 / 模型下载校验 / 运行时 / 字体
├── runtime/                      # llama.cpp 动态库放置目录（README；二进制被 gitignore）
├── assets/
│   ├── fonts/                    # Noto Sans CJK 字幕字体放置目录（README + 下载脚本）
│   └── icons/                    # 应用/托盘图标资源（README；当前待补）
├── docs/
│   ├── design-ui.md              # UI 设计草图与方案说明（页面、组件、工程结构、依赖、运行环境）
│   ├── realtime-subtitle-rust-architecture.md  # 跨平台技术方案（模块、平台适配、里程碑、调研）
│   ├── ipc-contract.md           # IPC 与数据契约 v1（唯一事实来源）
│   └── README.md                 # 文档索引与阅读顺序
├── Cargo.toml                    # 根 workspace（6 个核心 crate；apps/desktop/src-tauri 除外）
├── LICENSE                       # MIT
└── README.md
```

## 4. 技术栈与版本基线（2026-12-31 最新稳定）

| 层 | 组件 | 版本 |
|---|---|---|
| 桌面壳 | `tauri` / `@tauri-apps/cli` / `@tauri-apps/api` | 2.13.1 / 2.13.1 / 2.13.0 |
| Tauri 插件 | single-instance · deep-link · dialog · fs · notification · clipboard-manager · http · log | 2.5 / 2.6 / 2.9 / 2.8 / 2.8 / 2.5 / 2.10 / 2.10 |
| 前端框架 | `react` / `react-dom` | 19.3.1 |
| 桌面 UI | `@heroui/react` + `@heroui/styles` | 3.2.9（+ `react-aria@3.54.0`、`react-aria-components@1.23.0` 固定版本） |
| 构建 | `vite` / `@vitejs/plugin-react` / `typescript` | 8.4.6 / 6.4.0 / 5.9.3 |
| 样式 | `tailwindcss` / `@tailwindcss/vite` | 4.1.18 / 4.3.5（Tailwind v4 CSS-first） |
| 状态 / 图标 / 动效 | `zustand` / `lucide-react` / `motion` | 5.1.1 / 1.98.0 / 15.0.4 |
| Rust 工具链 | `rustc` / `cargo` | ≥ 1.94（本机实测 1.101.0；`tauri-plugin-sql` 2.7 MSRV） |
| 移动端 | `expo` / `expo-router` / `react-native` / `react` | SDK 58（~58.1.5 / ~58.1.2 / 0.88.2 / 19.3.1） |
| 移动端 UI | `heroui-native` / `uniwind` / `react-native-reanimated` / `worklets` | 1.0.11 / 1.13.0 / 4.7.1 / 0.13.3 |
| 移动端其他 | `gesture-handler` / `safe-area-context` / `screens` / `svg` / `tailwindcss` | ~3.3.0 / ~5.11.1 / ~4.31.0 / 15.16.0 / ^4.3.2 |
| 推理运行时 | `llama.cpp`（win-vulkan-x64-min） | b11985 |
| 默认 ASR | `tinyasr` GGUF（`amx-community/TinyASR-GGUF`，Q4_0，~41–55 MiB/包）+ TinyLID 语种识别（`TelegramMessenger/TinyASR`，~3.7 MiB） | 远端下载（引擎绑定待接入） |
| 默认翻译模型 | Hy-MT3-1.8B-StreamRevise | Q4_K_M（`febilly/Hy-MT3-1.8B-StreamRevise-GGUF`，1.06 GiB，默认） |

> 说明：设计文档 §16.5 写的是 `expo（SDK 54+）` 与 `react-native（0.88+）`。Expo SDK 54 只内置 RN 0.81.5，因此移动端采用首个内置 RN 0.88 的 **Expo SDK 58**；细节见 `apps/mobile/README.md`。

## 5. 快速开始

### 5.1 环境前置

- **通用**：Rust ≥ 1.94（rustup）、Node.js ≥ 20（建议 22+）、pnpm ≥ 9、CMake ≥ 3.20、Git。
- **Windows**：Visual Studio Build Tools 2022（C++ 工作负载 + Windows SDK）、WebView2 Runtime（Win10 1809+ 通常已带）。
- **macOS**：Xcode Command Line Tools（`xcode-select --install`）。
- **Android（M3）**：Android Studio + SDK（Platform 34+）+ NDK、JDK 17、`rustup target add aarch64-linux-android …`、`cargo install cargo-ndk`。
- 可选：Vulkan SDK（仅在自编译 llama.cpp Vulkan 后端时需要）。

```powershell
# 一键自检（PowerShell 5.1+ / 7+）
pwsh -File scripts/check-env.ps1
# 或 Git Bash / macOS / Linux
./scripts/check-env.sh
```

自检会输出版本对照并以退出码 1 标记不满足项（rustc ≥ 1.94、node ≥ 20、pnpm ≥ 9、cmake ≥ 3.20；Windows 额外检查 VS Build Tools 与 WebView2）。

### 5.2 一键初始化基础环境（跨平台）

安装/克隆后先跑一键 bootstrap：它会完成工具链自检、前端依赖、Rust 依赖、运行时/字体（尽力）以及**必需模型的远端下载**（默认落到当前平台的应用模型目录，应用启动后自动识别；激活/加载时校验 SHA256）。Windows Git Bash / macOS / Linux 用 `.sh`，Windows PowerShell 5.1+/7+ 或跨平台 PowerShell 用 `.ps1`：

```bash
# Git Bash / macOS / Linux
./scripts/bootstrap.sh --region cn        # 国内：ModelScope → hf-mirror
./scripts/bootstrap.sh                    # auto：按系统语言/时区自动选择区域
./scripts/bootstrap.sh --skip-models      # 只初始化工具链与依赖，模型留给应用首次引导下载
```

```powershell
# Windows / macOS / Linux 的 PowerShell
pwsh -File scripts/bootstrap.ps1 -Region cn
pwsh -File scripts/bootstrap.ps1 -SkipRuntime -SkipFonts
pwsh -File scripts/bootstrap.ps1 -Mobile   # 同时安装 Expo 移动端依赖
```

应用模型目录：Windows `%LOCALAPPDATA%\com.echosub.app\models` · macOS `~/Library/Application Support/com.echosub.app/models` · Linux `~/.local/share/com.echosub.app/models`。把模型文件放到该目录（文件名与清单 `fileName` 一致）即可被应用自动采纳；也可以完全交给应用内「首次引导 / 模型库」下载。

### 5.3 桌面端开发与构建

```bash
cd apps/desktop
pnpm install          # 安装前端依赖（.npmrc 已配置 public-hoist-pattern[]=*@heroui/*）
pnpm tauri dev        # 启动 Vite + Tauri 桌面应用（主窗 + 悬浮窗）
pnpm typecheck        # 前端类型检查（tsc --noEmit）
pnpm tauri build      # 打包安装包（NSIS / MSI；产物在 src-tauri/target/release/bundle）
```

> 根 Cargo workspace **不包含** `apps/desktop/src-tauri`，以便核心 crate 独立、快速地测试。
> 安装包不包含任何模型；首次启动会强制引导下载必需模型（翻译模型 + TinyASR GGUF 语言包 + TinyLID），下载完成前无法开始采集字幕（前端引导弹窗 + Rust `start_capture` 双重校验）。下载/激活/加载都会做大小与 SHA256 校验，校验通过后即可在「模型与引擎」中切换使用。

### 5.4 核心 crate 测试

```bash
cargo test --workspace      # 6 个核心 crate 的单元/契约测试（protocol / audio / asr / mt / core / storage）
cargo check --workspace
```

### 5.5 模型、运行时与字体（脚本）

二进制资产**不随仓库或安装包分发**：模型由应用内下载（或脚本下载到应用模型目录 / `models/files/`），运行时 → `runtime/`，字体 → `assets/fonts/`。全部条目带真实上游大小与 SHA256，下载后强制校验。

```bash
./scripts/download-models.sh --dry-run               # 查看默认计划（defaultActive 条目：翻译模型 + TinyASR GGUF 英语/中文语言包 + TinyLID）
./scripts/download-models.sh --region cn             # 国内源：ModelScope → hf-mirror → HuggingFace
./scripts/download-models.sh --region global         # 国外源：HuggingFace → ModelScope → hf-mirror
./scripts/download-models.sh --kind langpack         # 只下 tinyasr 语言包
ECHOSUB_HF_MIRROR=https://hf-mirror.com ./scripts/download-models.sh --all
./scripts/verify-models.sh                            # 校验大小 / sha256
LLAMACPP_RUNTIME_URL='<官方 zip 直链>' ./scripts/fetch-runtime.sh
./scripts/fetch-fonts.sh
```

```powershell
# PowerShell 等价脚本（均支持 -DryRun；下载脚本支持 -WhatIf）
pwsh -File scripts/download-models.ps1 -DryRun
pwsh -File scripts/download-models.ps1 -Models hy-mt3-streamrevise-q4_k_m,tinyasr-lang-en -Mirror https://hf-mirror.com
pwsh -File scripts/verify-models.ps1
$env:LLAMACPP_RUNTIME_URL = '<官方 zip 直链>'; pwsh -File scripts/fetch-runtime.ps1
pwsh -File scripts/fetch-fonts.ps1
```

**清单约定（schema v2）**：`models/models.json` 的全部条目均为 **remote-only**（安装包不内置模型），每条带真实上游精确 `sizeBytes` 与 LFS `sha256`，并分别给出 `sources.huggingface` 与（可选的）`sources.modelscope`。下载区域由设置 `downloadRegion`（`auto | cn | global`）或脚本 `--region / --Region` 决定：`cn` = ModelScope → hf-mirror → HuggingFace；`global` = HuggingFace → ModelScope → hf-mirror。`auto` 依据系统语言/时区自动判定。运行时清单 `models/runtime.json` 仍按官方 Releases 下载。

| 脚本 | PowerShell | Bash | 作用 |
|---|---|---|---|
| 一键初始化 | `bootstrap.ps1` | `bootstrap.sh` | 工具链自检 + pnpm/cargo 依赖 + 运行时/字体 + 模型远端下载（跨平台） |
| 环境自检 | `check-env.ps1` | `check-env.sh` | 工具链版本、VS Build Tools、WebView2、Vulkan 线索 |
| 模型下载 | `download-models.ps1` | `download-models.sh` | 按 `models.json` 下载：Range 续传（`.part`）、进度、镜像回退、SHA-256 校验 |
| 模型校验 | `verify-models.ps1` | `verify-models.sh` | 校验本地文件大小与 SHA-256 |
| 运行时拉取 | `fetch-runtime.ps1` | `fetch-runtime.sh` | 按 `runtime.json` 拉取 llama.cpp 动态库 zip → 解压 `*.dll` 到 `runtime/`（占位 URL 需 `LLAMACPP_RUNTIME_URL` 覆盖） |
| 字体下载 | `fetch-fonts.ps1` | `fetch-fonts.sh` | 下载 Noto Sans CJK（简中 / 日文 Regular）到 `assets/fonts/` |

### 5.6 移动端（配套）

```bash
cd apps/mobile
pnpm install && pnpm start      # expo start；pnpm android / pnpm ios；pnpm typecheck
```

移动端按 `docs/design-ui.md` §8 简化：底部 Tab（实时 / 记录 / 设置）、单条悬浮字幕条、权限引导；当前 `src/lib/ipc.ts` 在无 Tauri 移动端壳时返回空数据/明确未接入错误（不生成演示数据），**Tauri 移动端壳与原生采集属于 M3**。Android 的 `AudioPlaybackCapture` 对多数会议 App 不可用，现实降级是「外放 + 麦克风回采」或只用麦克风路径 —— 详见 `apps/mobile/README.md`。

### 5.7 自动发布管道（GitHub Actions）

- `.github/workflows/ci.yml`：push / PR 时运行核心 Rust 测试、桌面/移动端类型检查，并做一次 Android Expo bundle 校验。
- `.github/workflows/release.yml`：推送 `v*` 标签（或手动 `workflow_dispatch` 指定 tag）自动发布：
  - 先从 tag 同步版本号到桌面 `package.json` / `tauri.conf.json` / `src-tauri/Cargo.toml` 与移动端清单；
  - **Windows x64**：NSIS（`.exe`）+ MSI（`.msi`）；
  - **macOS Universal**（Apple Silicon + Intel）：`--target universal-apple-darwin --bundles app,dmg`，产出 `.dmg` 与保留符号链接的 `.app.zip`（用 `ditto` 打包）；最低系统 10.15；已配置 `Info.plist`（麦克风/屏幕录制用途说明）与 `Entitlements.plist`（audio-input、allow-jit、disable-library-validation 以加载 llama.cpp dylib）；
  - **Linux x64**：AppImage + `.deb`（CI 自动安装 webkit2gtk-4.1/libsoup-3 等依赖）；
  - **Android**：`apps/mobile` 经 `expo prebuild` + Gradle 构建 debug APK（原生桥接为 M3，允许失败不阻塞桌面发布）；
  - 汇总所有产物并创建 **Draft Release**（确认后手动发布）。
- **签名策略（免费/公有方案）**：不购买商业证书也可以分发——macOS 使用 ad-hoc 签名（`APPLE_SIGNING_IDENTITY=-`，免 Apple Developer 账号；首次打开需右键→打开或 `xattr -dr com.apple.quarantine /Applications/EchoSub.app`）；Windows 不签名，SmartScreen 提示时点「更多信息→仍要运行」；Linux 无需签名，Release 附带 `SHA256SUMS`；Android 使用公有 debug keystore（可安装，仅测试）。想要“双击即装、无警告”的正式签名需自备证书（Apple Developer $99/年、Windows OV/EV 证书或 SignPath 等开源资助），配置到下方 Secrets 即自动启用。
- macOS 签名/公证为可选 Secrets：`APPLE_CERTIFICATE`、`APPLE_CERTIFICATE_PASSWORD`、`APPLE_SIGNING_IDENTITY`、`APPLE_ID`、`APPLE_PASSWORD`、`APPLE_TEAM_ID`。未配置时使用 ad-hoc 签名（`APPLE_SIGNING_IDENTITY=-`），首次打开需在「系统设置 → 隐私与安全性」放行。

### 5.8 原生推理引擎（Windows 已接入，其他平台待接入）

实时字幕真实链路（Windows）：

- **音频采集**：`crates/subtitle-audio/src/wasapi.rs` — WASAPI 共享模式系统回环（`AUDCLNT_STREAMFLAGS_LOOPBACK`）与默认麦克风采集，混音格式（48 kHz 立体声 float 或 PCM16）经 `LinearResampler` 转为 16 kHz 单声道 f32。
- **TinyLID 语种识别**：`crates/subtitle-asr/src/native.rs` 使用 `tinyasr` crate 的 `lid` 模块加载 `tinylid.bin.gz`（gzip 解压后 TLID v1），只对 VAD 切出的语音片段做语种判定，再匹配对应的 TinyASR 语言包。
- **TinyASR GGUF 识别**：调用 `runtime/audiocpp/audiocpp_cli.exe`（audio.cpp v0.9.10-preview，`--task asr --family tinyasr --model <pack>`，含内置 Silero VAD），按 2 s 间隔输出进行中部分结果、静音 700 ms 端点输出最终结果。
- **Hy-MT3 翻译**：`crates/subtitle-mt/src/llama.rs` 启动常驻 `runtime/llama/llama-server.exe`（llama.cpp b13854 CPU），通过本地 HTTP `/completion` 使用精确 StreamRevise prompt + Hy-MT3 chat template、贪心解码与 stop token 120020，单句翻译约 0.4–1 s。

运行时目录（已加入 `.gitignore`，脚本/手动安装）：

| 目录 | 内容 | 来源 |
|---|---|---|
| `runtime/llama/` | `llama-server.exe`、`llama.dll`、`ggml*.dll`、`libomp.dll` 等 | `ggml-org/llama.cpp` release `b13854` 的 `llama-b13854-bin-win-cpu-x64.zip`（27,841,308 B，SHA256 `f544e3e2…29628`） |
| `runtime/audiocpp/` | `audiocpp_cli.exe`、VC 运行库 DLL、`model_specs/` | `0xShug0/audio.cpp` release `v0.9.10-preview` 的 `audio-v0.9.10-preview-bin-windows-x64-cpu.zip`（41,114,352 B，SHA256 `77d6a943…f8d94`） |

- 应用按顺序在这些位置查找运行时：`ECHOSUB_RUNTIME_DIR` → 当前目录/可执行文件各级父目录下的 `runtime/` → `%LOCALAPPDATA%\com.echosub.app\runtime`。
- 模型位于 `%LOCALAPPDATA%\com.echosub.app\models`：Hy-MT3 GGUF、`tinyasr-*.gguf` 语言包（en/ru/uk、zh）、`tinylid.bin.gz`。
- **无音频端点环境的验证模式**：设置 `ECHOSUB_AUDIO_FILE=<16 kHz 单声道 WAV>` 时，输出音轨改为按实时节奏回放该 WAV，仍走完整 VAD → TinyLID → TinyASR → Hy-MT3 → 字幕/历史链路（用于 CI/无声卡机器验证）。
- 已知限制：Windows 11 进程级回环（指定单个应用）暂未实现，`指定应用` 目前退回整机系统回环；macOS CoreAudio / Android 采集仍为桩实现。

## 6. HeroUI 默认主题约束（硬性）

- **只使用 HeroUI 默认主题**（`@heroui/styles` 的 OKLCH 变量 / heroui-native 默认主题）；**禁止**写死 hex/rgb/oklch 色值、**禁止**新增 `--*` 自定义 token、**禁止**用自定义 CSS 覆盖组件外观。
- 组件只通过 `color`（`primary / success / warning / danger / default`）与 `variant` 表达语义；Tailwind 只用语义 token（`bg-background`、`text-foreground`、`text-muted`、`border-separator` 等）。
- 桌面端入口：`main.tsx` 包裹 `HeroUIProvider`；`app.css` 为 `@import "tailwindcss"; @import "@heroui/styles";`；pnpm 需 `.npmrc` 的 `public-hoist-pattern[]=*@heroui/*`；按钮用 `onPress`；图标用 `lucide-react`。
- 移动端入口：`HeroUINativeProvider` + `global.css`（`@import 'tailwindcss'; @import 'uniwind'; @import 'heroui-native/styles';`），主题切换用 `Uniwind.setTheme`。
- **唯一例外**：字幕字符外观（字体/字号/描边/阴影/背景等）是用户设置项，只能以内联样式作用于字幕文本，不得用于 UI 控件。
- 完整规范见 `docs/design-ui.md` §0.3 / §9 与 `AGENTS.md`。

## 7. 文档

| 文档 | 内容 |
|---|---|
| [`docs/README.md`](docs/README.md) | 文档索引与推荐阅读顺序 |
| [`docs/design-ui.md`](docs/design-ui.md) | UI 设计总则、页面草图（实时/设置/历史/悬浮条/引导）、HeroUI 工程结构、依赖与运行环境清单 |
| [`docs/realtime-subtitle-rust-architecture.md`](docs/realtime-subtitle-rust-architecture.md) | 跨平台 Rust 架构：模块设计、StreamRevise 提示词、延迟预算、平台适配与能力矩阵、里程碑、同类调研 |
| [`docs/ipc-contract.md`](docs/ipc-contract.md) | IPC 与数据契约 v1：核心类型、事件通道、Tauri 命令、`AppSettings`、前端结构（唯一事实来源） |
| [`models/README.md`](models/README.md) | 模型清单字段、上游来源与许可证、如何填写 sha256、镜像变量、落盘路径 |
| [`apps/mobile/README.md`](apps/mobile/README.md) | 移动端版本说明、运行方式、Android 权限、采集限制与 TODO |
| [`packages/ui/README.md`](packages/ui/README.md) | `@echosub/ui` 共享契约包说明 |
| [`runtime/README.md`](runtime/README.md) · [`assets/fonts/README.md`](assets/fonts/README.md) · [`assets/icons/README.md`](assets/icons/README.md) | 运行时动态库、字幕字体（OFL）、图标资源目录说明 |

## 8. 当前状态与里程碑

**仓库现状（2026-12-31）**

- ✅ 6 个核心 Rust crate（契约 / 音频 / ASR / 翻译 / 编排 / 存储）与单元测试（测试专用的 mock 引擎仅在 `cfg(test)` / `test-support` 下编译，不进入生产二进制）；`cargo test --workspace` 可运行。
- ✅ 桌面端 Tauri v2 壳（命令、事件、托盘、主窗 + 悬浮窗、能力声明）与 React 19 + HeroUI v3 前端（实时 / 历史 / 设置、i18n zh/en/ja；必须通过 Tauri 运行，浏览器直接打开会提示需要桌面端环境）。
- ✅ 模型清单 `models/models.json`、运行时清单 `models/runtime.json`、跨平台下载/校验/自检脚本。
- ✅ 移动端脚手架 `apps/mobile/`（Expo SDK 58 + expo-router + heroui-native 1.0.11 + Uniwind；`pnpm typecheck` 通过）。
- ⚠️ **原生音频采集 / llama.cpp / tinyasr 绑定目前尚未接入**：项目不生成任何演示字幕；`start_capture` 会明确返回「实时字幕引擎尚未接入」错误，`load_model` 在文件校验通过后返回「本地推理引擎尚未接入」。真实 FFI（WASAPI/CoreAudio 采集、`llama-cpp-2` 动态后端或薄 C ABI、`include/tinylid.h`）待 M0/M1 接入。
- ⚠️ **运行时 / 模型 / 字体二进制不随仓库或安装包分发**：应用内「模型库 / 首次引导」与 `scripts/` 均按 `models/models.json` 从远端下载（国内优先 ModelScope / hf-mirror，国外优先 HuggingFace）；下载完成前无法开始采集字幕；`assets/icons/` 正式图标待补。
- ⚠️ 移动端尚未接入 Tauri 移动端壳与 Kotlin 采集插件（M3）；当前无后端时只返回空数据与明确未接入错误，不含演示字幕/示例历史。

**里程碑（架构文档 §8）**

| 阶段 | 内容 | 验收标准 | 当前状态 |
|---|---|---|---|
| **M0** 可行性验证（1 周） | Rust + llama.cpp 动态库加载 GGUF，跑通 StreamRevise 模板，模拟 ASR 轨迹 | 输出与模型卡示例一致；单次延迟 < 300 ms（开发机） | 部分：提示词/解码/修订链/协议已就绪；原生 llama.cpp 绑定未接入，不提供演示字幕输出 |
| **M1** 桌面单端 MVP（2–3 周） | 采集 → VAD → ASR → MT → 悬浮窗 | 会议中实时字幕可读、可回改、不闪烁 | 骨架完成：核心流水线/修订链/存储/桌面 UI/悬浮窗已具备；系统采集与真实推理待接入 |
| **M2** 平台化（2 周） | macOS Metal / 权限 / 公证；Windows 打包 | 双端安装包可独立运行 | 未开始（打包配置与图标占位已备） |
| **M3** Android（3–4 周） | Kotlin 插件、前台服务、悬浮窗、系统 ASR / whisper.cpp | 真机 60 分钟会议不崩、功耗可接受 | 进行中：移动端 UI 脚手架完成，原生壳/采集插件待做 |
| **M4** 打磨 | 多语言、术语表、导出、镜像下载、崩溃恢复、指标埋点 | 端到端 p50 ≤ 1.5 s；LCP ≥ 0.9 | 部分：模型清单与下载/校验脚本、指标结构、导出口径已定义 |

**里程碑风险排序**：Android 采集限制 > 移动端 Vulkan 兼容性 > macOS 公证/权限 > 低端 GPU 延迟。

## 9. 许可证与第三方声明

- **EchoSub 本体**：**MITNC-1.0 — MIT + NO CLAUDE License**（SPDX：`LicenseRef-MITNC-1.0`，全文见 `LICENSE`；采用 The Shop MITNC-1.0 标准文本，版权方改为 EchoSub contributors）。
- **第三方组件许可（摘要）**：

| 组件 | 许可证 |
|---|---|
| `llama.cpp`（动态库，含 `libomp.dll` 来自 LLVM） | MIT / Apache-2.0 with LLVM-exception |
| `tinyasr` 模型 / TinyLID（`TelegramMessenger/TinyASR`，模型远端下载） | Apache-2.0 |
| `tinyasr` Rust crate（TinyLID 推理，`dkaraush/tinyasr`） | GPL-3.0-or-later |
| `audio.cpp`（TinyASR-GGUF 推理运行时） | Apache-2.0 |
| TinyASR-GGUF 语言包（`amx-community/TinyASR-GGUF`，远端下载） | GPL-3.0 |
| `Hy-MT3-1.8B-StreamRevise`、Qwen3 / Qwen2.5、Qwen3-ASR 权重 | Apache-2.0 |
| `whisper.cpp`（代码与 ggml 权重） | MIT |
| `Noto Sans CJK` 字体 | SIL Open Font License 1.1（分发须附带 OFL 文本） |
| HeroUI React（`@heroui/react` / `@heroui/styles`） | MIT |
| `heroui-native` | Apache-2.0 |
| Tauri · React · Vite · Tailwind CSS · zustand · Expo · Uniwind | MIT / Apache-2.0（各项目 LICENSE） |

> 同类开源项目调研（见架构文档 §10）仅作思路与协议参考；其中 AGPL-3.0 项目（如 febilly/realtime-subtitle）的**代码未被拷贝**进本仓库。模型权重与字体不随仓库分发，下载后请遵守各自许可证（详见 `models/README.md`、`assets/fonts/README.md`）。
