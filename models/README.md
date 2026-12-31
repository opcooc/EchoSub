# models/ — 远端模型清单（安装包不含模型）

本目录只保存 **模型清单**：`models.json`（schema v2）、推理运行时清单 `runtime.json`，以及开发期下载目标 `files/`（已被 `.gitignore` 忽略）。**安装包 / 仓库不包含任何模型权重**，所有模型、语言包、TinyLID 都在首次使用时从远端下载（应用内「首次引导 / 模型库」或 `scripts/download-models.*`）。

## 下载区域与源（中国 / 国外两条路径）

每个条目在 `sources` 中给出真实上游地址：

```json
"sources": {
  "huggingface": "https://huggingface.co/<repo>/resolve/main/<file>",
  "modelscope":  "https://modelscope.cn/models/<repo>/resolve/master/<file>"
}
```

`modelscope` 为可选字段（上游未镜像到 ModelScope 时省略，如 Hy-MT3-StreamRevise、whisper.cpp、TinyASR-GGUF）。下载顺序由 **区域** 决定：

| 区域 | 顺序 | 说明 |
|---|---|---|
| `global`（国外） | HuggingFace → ModelScope（若有）→ hf-mirror | 海外直连 HuggingFace |
| `cn`（中国） | ModelScope（若有）→ hf-mirror → HuggingFace | 国内优先 ModelScope；无 ModelScope 镜像的条目自动回退到 **hf-mirror.com**（由 HuggingFace URL 推导） |
| `auto`（默认） | 按系统语言/时区判定：`zh-CN/zh-Hans` 或 UTC+5..+9 → `cn`，否则 `global` | 可用环境变量 `ECHOSUB_DOWNLOAD_REGION=cn|global` 覆盖 |

应用内设置：**设置 → 模型与引擎 → 模型下载源**（`downloadRegion`，默认 `auto`）。脚本：`--region auto|cn|global` / `-Region`。

## 清单字段（schema v2）

| 字段 | 说明 |
|---|---|
| `id` | 稳定 ID，与 `AppSettings.localModelId`、`download_model(kind, id)` 对齐 |
| `kind` | `mt`（翻译 GGUF）/ `asr`（ASR GGUF）/ `langpack`（TinyASR GGUF 语言包）/ `langid`（TinyLID 语种识别） |
| `name` / `description` | 展示名与说明 |
| `sizeBytes` | **精确**字节数（上游 LFS 元数据） |
| `quantization` | 量化档（`Q4_K_M` / `Q8_0` / `Q4_0` / `INT4` / `F16` / `Q5_0`） |
| `fileName` | 下载后的本地文件名 |
| `sha256` | 上游 LFS SHA256；下载完成后校验，不匹配即删除并换源重试 |
| `runtime` | `llama.cpp` / `tinyasr` / `whisper.cpp` |
| `license` | 上游许可证 |
| `defaultActive` | 首次引导默认选中的条目（**仍需远程下载**） |
| `sources.huggingface` / `sources.modelscope` | 国外 / 国内下载地址 |

## 模型条目

| id | kind | 文件 | 大小 | 来源 |
|---|---|---|---|---|
| `hy-mt3-streamrevise-q4_k_m` | mt | `Hy-MT3-1.8B-StreamRevise-Q4_K_M.gguf` | 1,133,080,672 B | `febilly/Hy-MT3-1.8B-StreamRevise-GGUF`（HF；中国区走 hf-mirror） |
| `qwen3-1.7b-q4_k_m` | mt | `Qwen3-1.7B-Q4_K_M.gguf` | 1,107,409,472 B | `unsloth/Qwen3-1.7B-GGUF`（HF + ModelScope） |
| `qwen2.5-1.5b-q4_k_m` | mt | `qwen2.5-1.5b-instruct-q4_k_m.gguf` | 1,117,320,736 B | `Qwen/Qwen2.5-1.5B-Instruct-GGUF`（HF + ModelScope） |
| `tinyasr-lang-en` | langpack | `tinyasr-en-ru-uk-q4_0.gguf` | 42,735,040 B | **`amx-community/TinyASR-GGUF`**（TinyASR GGUF 版，含 Silero VAD 权重；中国区走 hf-mirror） |
| `tinyasr-lang-zh` | langpack | `tinyasr-zh-q4_0.gguf` | 54,968,032 B | **`amx-community/TinyASR-GGUF`**（同上） |
| `tinyasr-tinylid` | langid | `tinylid.bin.gz` | 3,877,996 B | `TelegramMessenger/TinyASR`（HF + ModelScope） |
| `qwen3-asr-0.6b-q8_0` | asr | `Qwen3-ASR-0.6B-Q8_0.gguf` | 804,749,536 B | `ggml-org/Qwen3-ASR-0.6B-GGUF`（HF + ModelScope） |
| `qwen3-asr-1.7b-q8_0` | asr | `Qwen3-ASR-1.7B-Q8_0.gguf` | 2,165,035,232 B | `ggml-org/Qwen3-ASR-1.7B-GGUF`（HF + ModelScope） |
| `whisper-tiny` | asr | `ggml-tiny.bin` | 77,691,713 B | `ggerganov/whisper.cpp`（HF；中国区走 hf-mirror） |
| `whisper-base` | asr | `ggml-base.bin` | 147,951,465 B | `ggerganov/whisper.cpp`（同上） |
| `whisper-large-v3-turbo-q5_0` | asr | `ggml-large-v3-turbo-q5_0.bin` | 574,041,195 B | `ggerganov/whisper.cpp`（同上） |

## TinyASR + TinyLID 说明

- **TinyASR 使用 GGUF 版本**：语言包来自 `amx-community/TinyASR-GGUF`（Q4_0，含 Silero VAD 权重，`q4_0` 每包 41–55 MiB；当前提供中文 `tinyasr-zh-q4_0.gguf` 与英语 `tinyasr-en-ru-uk-q4_0.gguf`）。原 `TelegramMessenger/TinyASR` 的 `.tzf.gz` 语言包不再作为下载目标（仅保留通过其 `models/tinylid.bin.gz` 下载 TinyLID）。
- **TinyLID（语种自动识别）**：`tinyasr` 库自带 `tinylid`（78 种语言，4-bit Whisper-tiny 编码器，~4 MiB），有独立 C API `include/tinylid.h`；**只监听 Silero VAD 检出的语音段**（`tinylid_set_vad` / `tinylid_speech`），音乐、噪音、静音被排除。其权重 `models/tinylid.bin.gz`（3.7 MiB，`tinyasr-tinylid`）同样**必须远程下载**，是首次引导的必需项之一；Rust 侧适配与 VAD 门控状态机见 `crates/subtitle-asr/src/tinylid.rs`（原生 FFI 目前为桩，待链接 `libtinyasr`）。
- **必需模型**：安装包不含任何模型，首次启动必须完成远程下载（翻译模型 + TinyASR GGUF 语言包 + TinyLID）才能开始采集字幕；未下载时前端引导弹窗与 Rust `start_capture` 都会拒绝启动。

## 卸载 / 清理

应用内「模型库 → 删除」会删除模型文件与 `.part`；脚本下载目录 `models/files/` 可直接删除。`models/runtime.json` 描述 llama.cpp 动态库（`scripts/fetch-runtime.*` 下载到 `runtime/`），与模型分开。
