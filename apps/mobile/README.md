# EchoSub Mobile（Android / iOS）

EchoSub 的**移动端配套脚手架**：Expo + expo-router + **heroui-native 1.0.11** + Uniwind。  
> 桌面端（Windows / macOS，`apps/desktop/`，Tauri v2 + React 19 + HeroUI v3）是 **主目标**；移动端按 `docs/design-ui.md` §8 做简化：底部 Tab（实时 / 记录 / 设置）、单条悬浮字幕、权限引导。当前阶段（M3 之前）只跑通 UI 与 IPC 桩，**尚未接入 Tauri 移动端壳与原生采集**。

## 技术栈与版本

| 包 | 版本 | 说明 |
|---|---|---|
| `expo` | `~58.1.5` | SDK 58（见下方版本说明） |
| `expo-router` | `~58.1.2` | 文件路由，入口 `expo-router/entry` |
| `heroui-native` | `1.0.11` | HeroUI Native（默认主题，不自定义颜色/token） |
| `react` / `react-native` | `19.3.1` / `0.88.2` | 与 Expo SDK 58 的 bundledNativeModules 对齐 |
| `react-native-reanimated` / `worklets` | `4.7.1` / `0.13.3` | heroui-native 动画依赖 |
| `react-native-gesture-handler` | `~3.3.0` | 手势（≥ 2.28 或 3.x，heroui-native peer 允许） |
| `react-native-safe-area-context` / `screens` / `svg` | `~5.11.1` / `~4.31.0` / `15.16.0` | 导航与图标依赖 |
| `uniwind` | `1.13.0` | Tailwind CSS v4 → React Native 样式绑定 |
| `tailwindcss` / `tailwind-variants` / `tailwind-merge` | `^4.3.2` / `^3.3.1` / `^3.7.3` | 样式与变体合并 |

**关于 Expo SDK 54 与 RN 0.88+ 的说明**：设计文档 §16.5 写的是 `expo（SDK 54+）` 与 `react-native（0.88+）`。Expo SDK 54 的 `bundledNativeModules.json` 固定 `react-native@0.81.5`，无法满足 `react-native 0.88+`；同时 heroui-native 1.0.11 官方示例也使用 Expo 58 + RN 0.88。因此本项目采用 **Expo SDK 58（首个内置 RN 0.88 的版本）**，同时满足「SDK ≥ 54」与「RN ≥ 0.88」。如果必须降回 SDK 54，请把 `expo`/`expo-router`/`react-native` 等一并改为 SDK 54 对应的 `~54` / `~6.0` / `0.81.5` 组合。

## 目录结构

```
apps/mobile/
├── app/
│   ├── _layout.tsx           # 根布局：GestureHandlerRootView + HeroUINativeProvider + Stack
│   └── (tabs)/
│       ├── _layout.tsx       # 底部 Tab：实时 / 记录 / 设置
│       ├── index.tsx         # 实时：字幕列表（partial/final）+ 麦克风开关 + 开始/停止 + 悬浮条预览
│       ├── history.tsx       # 记录：搜索 + 历史字幕列表
│       └── settings.tsx      # 设置：语言、主题、模型信息、权限与诊断
├── src/
│   ├── components/OverlayBar.tsx   # 单条悬浮字幕条（应用内预览；真机悬浮窗由原生层实现）
│   └── lib/
│       ├── ipc.ts            # Tauri 移动端桥接桩（类型镜像 docs/ipc-contract.md；无后端时返回空数据/未接入错误）
│       └── i18n.ts           # 最小中文文案
├── global.css                # @import tailwindcss / uniwind / heroui-native/styles
├── metro.config.js           # withUniwindConfig({ cssEntryFile, dtsFile })
├── babel.config.js           # babel-preset-expo（已内置 reanimated 4 worklets 插件）
├── app.json                  # 应用名 EchoSub / scheme echosub / Android 权限 / expo-router 插件
├── tsconfig.json
├── uniwind-env.d.ts          # uniwind className 类型 + light/dark 主题声明
└── expo-env.d.ts
```

## 快速开始

前置：Node ≥ 20（建议 22+）、pnpm ≥ 9；Android 需 Android Studio + SDK（Platform 34+）+ NDK + JDK 17（或真机 USB 调试）；iOS 需 macOS + Xcode。

```bash
cd apps/mobile
pnpm install          # 已在开发机验证通过（pnpm 10.32.1，约 6 分钟）
pnpm start            # 启动 Metro / Expo Dev Server
pnpm android          # expo start --android（需模拟器或真机）
pnpm ios              # expo start --ios（仅 macOS）
pnpm typecheck        # tsc --noEmit（当前 0 错误）
```

> 首次运行 Metro 时 Uniwind 会生成 `src/uniwind-types.d.ts`（已列入 `tsconfig.json` 的 include，不必提交）。  
> 若需要原生工程：`pnpm exec expo prebuild` 会生成 `android/` 与 `ios/`（根 `.gitignore` 已忽略）。

## Android 权限（`app.json` → `android.permissions`）

| 权限 | 用途 | 申请时机 |
|---|---|---|
| `RECORD_AUDIO` | 麦克风采集（`AudioRecord(VOICE_COMMUNICATION)`），用于「你说我翻译」我方字幕 | 运行时申请（M3 Kotlin 插件） |
| `FOREGROUND_SERVICE` | 前台服务保活，会议期间持续采集/推理/悬浮窗 | 随前台服务声明 |
| `FOREGROUND_SERVICE_MICROPHONE` | Android 14+ 麦克风类型前台服务必需 | 随前台服务声明 |
| `POST_NOTIFICATIONS` | Android 13+ 常驻通知（停止 / 暂停 操作） | 运行时申请 |
| `SYSTEM_ALERT_WINDOW` | 系统悬浮字幕窗（`WindowManager` 浮动 View） | 跳转系统设置页由用户手动授予 |

设置页「权限与诊断」列出了以上清单；正式接入原生层后需逐项引导授权（`tauri-plugin-notification` 或 Kotlin 原生通知；悬浮窗需用户手动开启）。

## 采集限制（重要，见架构文档 §6.3 / §6.4）

- **输出声音（对方）**：
  - Android 10+ 的 `AudioPlaybackCapture` **只对声明 `allowAudioPlaybackCapture=true` 且 `USAGE_MEDIA/GAME` 的 App 生效**；绝大多数会议 App（Zoom / Teams / 腾讯会议等）默认不开放 → **不要承诺「系统级采集任意 App」**。
  - 不可用时的现实降级：**外放 + 麦克风回采**（把会议声音从扬声器放出，由本机麦克风采集，音质受环境噪声影响），或让用户改用麦克风路径 / 系统 ASR。
  - Android 10 以下、或 App 拒绝捕获时，只能走外放回采。`app.json` 已声明所需权限，但实际 `AudioPlaybackCapture` 需在 Kotlin 侧用 `MediaProjection` + `AudioRecord`（`AudioPlaybackCaptureConfiguration`）实现，并与 Rust 核心通过 JNI 传递 PCM。
- **麦克风（我方）**：`AudioRecord(VOICE_COMMUNICATION)` 可直接使用，用于「我说」实时字幕；这是移动端最可靠的一路。
- **ASR 降级**：优先系统 `SpeechRecognizer`（0 体积，但部分设备依赖 Google 服务/联网），失败回退 whisper.cpp 量化模型（tiny/base，CPU/NEON）或 tinyasr；默认三端统一 tinyasr（语言包按需下载 30–38 MiB）。
- **推理与降级**：llama.cpp Vulkan 后端在部分设备不可用 → 自动降级 CPU；1.8B Q4 常驻约 1.3 GB 内存，建议「仅会议中加载，空闲卸载」。
- **能力矩阵（诚实版）**：Win/macOS 可完整采集系统会议声音；Android「系统会议声音」多数场景需外放回采（`AudioPlaybackCapture` 视 App 而定）。

## 当前实现状态与 TODO

- [x] 底部 Tab 导航（实时 / 记录 / 设置）、HeroUI Native 默认主题（`HeroUINativeProvider`，无自定义颜色/token）。
- [x] `src/lib/ipc.ts`：按 `docs/ipc-contract.md` 镜像类型；检测 `window.__TAURI_INTERNALS__.invoke` 走 Tauri 命令，无后端时返回空历史/空模型与明确未接入错误（不生成演示数据）。
- [x] 设置页：目标/源语言、主题（`Uniwind.setTheme('system' | 'light' | 'dark')`）、模型列表与「设为当前」、权限清单、诊断、保存。
- [x] `OverlayBar`：单条悬浮字幕条**应用内预览**（源文 + 译文 + 关闭）。
- [ ] **M3**：接入 Tauri v2 移动端壳（`#[cfg_attr(mobile, tauri::mobile_entry_point)]` + Kotlin 插件），接入真实的 `invoke` / `listen`（`subtitle`、`engine_status`、`audio_level`、`model_progress`、`detected_lang`、`toast`）。
- [ ] **M3**：Kotlin 前台服务 + 常驻通知（停止 / 暂停）、`AudioRecord` / `AudioPlaybackCapture` → JNI → Rust 核心、`SYSTEM_ALERT_WINDOW` 原生悬浮窗（单条字幕 + 拖动 + 关闭）、运行时权限逐项引导。
- [ ] **M3**：tinyasr / whisper.cpp / llama.cpp 的 Android `.so`（`jniLibs/arm64-v8a`，`cargo ndk` + CMake Vulkan 可选）。
- [ ] 完整 i18n（当前仅 `src/lib/i18n.ts` 最小中文文案）、模型下载管理页（下载/暂停/校验/删除）、与 `@echosub/ui` 共享类型（待根 workspace 配置）。

## heroui-native 使用约定（已核对 1.0.11 包内文档）

- 根布局包裹 **`HeroUINativeProvider`**（`config={{ devInfo: { stylingPrinciples: false }, textProps: { maxFontSizeMultiplier: 2 } }}`）；v3 的 Web 端 `HeroUIProvider` 不适用于 heroui-native。
- 样式入口：`global.css` 依次 `@import 'tailwindcss'; @import 'uniwind'; @import 'heroui-native/styles';`，再加 `@source './node_modules/heroui-native/lib';`；**不引入 `heroui-native/styles/vibrant`**（保持默认主题）。
- 主题切换用 Uniwind：`Uniwind.setTheme('system' | 'light' | 'dark')`。
- 组件用法（`heroui-native@1.0.11` 实际导出）：`Button`（`variant="primary" | "secondary" | "tertiary" | "outline" | "ghost" | "danger" | "danger-soft"`，`Button.Label`，`onPress`）、`Card`、`Chip`（`Chip.Label`，`color="accent" | "default" | "success" | "warning" | "danger"`，`variant="soft"`）、`Switch`（`isSelected` / `onSelectedChange`）、`Typography`（`Typography.Heading`，`type="body" | "body-sm" | "body-xs" | "h3"`，`color="muted"`）、`Input`、`Separator`、`useThemeColor('accent' | 'muted' | 'background' | 'separator')`。
- 图标：`@expo/vector-icons/Ionicons`（Expo 自带）。
- 颜色只用语义 token（`bg-background`、`text-muted`、`border-separator` 或 `useThemeColor`），不写死色值（`docs/design-ui.md` §0.3 / §9）。
