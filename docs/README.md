# EchoSub 文档索引

本目录存放 EchoSub 的设计与技术文档。三份文档分别回答「长什么样」「怎么造」「接口怎么约定」，修改任何一份时请同步 `crates/subtitle-protocol`、`apps/desktop`、`packages/ui`。

| 文档 | 一句话说明 |
|---|---|
| [`ipc-contract.md`](ipc-contract.md) | **IPC 与数据契约 v1（唯一事实来源）**：核心类型 `Subtitle` / `EngineStatus` / `ModelInfo` / `AppSettings` 等、7 个事件通道、全部 Tauri 命令、前端目录约定（`crates/subtitle-protocol` 与前端类型镜像的对照基准）。 |
| [`realtime-subtitle-rust-architecture.md`](realtime-subtitle-rust-architecture.md) | **跨平台 Rust 技术方案**：共享核心 crate 划分与关键 trait、采集/VAD/ASR（tinyasr 默认）/翻译（Hy-MT3 StreamRevise 提示词与约束）/修订链状态机、延迟预算、Windows/macOS/Android 平台适配与能力矩阵、里程碑 M0–M4、GitHub 同类调研。 |
| [`design-ui.md`](design-ui.md) | **UI 设计草图与方案说明**：设计总则（HeroUI 默认主题硬性约定、状态表达、双音源 / 「你说我翻译」/ 自动识别语种 / 多模型库前提）、页面 A 实时字幕 / 页面 B 设置 / 页面 C 字幕记录 / 悬浮字幕条 / 首启引导的草图与元素表、Android 端差异（§8）、Tauri + React + HeroUI 工程结构（§10）、版本基线与依赖设计（§14）、运行环境与内置功能清单（§16）。 |

## 推荐阅读顺序

1. **`ipc-contract.md`** — 先看数据长什么样：`Subtitle`（`source` / `text` / `isFinal` / `speaker` / `lcp` / `lang` / `latencyMs`）、事件通道（`subtitle`、`engine_status`、`audio_level`、`model_progress`、`provider_status`、`detected_lang`、`toast`）与命令清单，这是 Rust、桌面端、移动端、共享包之间的共同语言。
2. **`realtime-subtitle-rust-architecture.md`** — 再看系统怎么跑：分层与数据流、`AudioSource` / `AsrEngine` / `Translator` trait、StreamRevise 流式修订与提示词渲染、修订链状态机、各平台采集限制（§6.3 / §6.4）、里程碑（§8）。
3. **`design-ui.md`** — 最后看界面与工程落地：先读 §0（设计总则与硬性约定）与 §9（视觉规范），再按需读页面草图（§1–§4）、Android 差异（§8）、工程结构与依赖（§10、§14）、运行环境与内置功能（§16）。

## 按角色速查

| 角色 / 任务 | 优先阅读 |
|---|---|
| 写 Rust 核心 / 新增命令 | `ipc-contract.md` §1–§2 → `realtime-subtitle-rust-architecture.md` §4 → `design-ui.md` §14.13、§16.4 |
| 写桌面端 UI | `design-ui.md` §0、§1–§7、§9、§10 → `ipc-contract.md` §2–§4 → `AGENTS.md`（HeroUI v3 规范） |
| 写移动端 | `design-ui.md` §0、§8、§14.11 → `realtime-subtitle-rust-architecture.md` §6.3 / §6.4 → `apps/mobile/README.md` |
| 准备模型 / 运行时 / 环境 | `design-ui.md` §16 → `models/README.md` → `runtime/README.md` → `assets/fonts/README.md` |
| 了解项目全貌 | 根目录 `README.md` → 本页推荐顺序 |

## 相关入口（仓库其他位置）

- 根目录 `README.md`：产品简介、架构图、版本基线、快速开始、脚本用法、当前状态与里程碑。
- `models/README.md`：内置模型清单字段、上游来源、如何填写 `sha256`、镜像环境变量与落盘路径。
- `apps/mobile/README.md`：移动端版本说明（Expo SDK 58 / heroui-native 1.0.11）、Android 权限、采集限制与 TODO。
- `packages/ui/README.md`：`@echosub/ui` 共享类型与语言表说明。
- `runtime/README.md`、`assets/fonts/README.md`、`assets/icons/README.md`：二进制资源目录约定。
- `AGENTS.md`、`DESIGN.md`：HeroUI v3 组件文档索引与设计决策约定。
