# @echosub/ui

EchoSub 的**共享纯 TypeScript 契约包**：只包含 IPC 类型镜像与语言表，不依赖 React、React Native、HeroUI 或任何运行时库，因此桌面端（Tauri + React + HeroUI v3）与移动端（Expo + heroui-native）都可以直接复用。

## 内容

| 文件 | 说明 |
|---|---|
| `src/types.ts` | `docs/ipc-contract.md` §1 的 TypeScript 镜像：`Subtitle`、`EngineStatus`、`CaptureConfig`、`ModelInfo`、`LanguageOption`、`AppSettings`、`HistoryPage`、`DiagnosticsReport`、`ApiError`、事件通道常量 `EVENT_CHANNELS`、`EventMap`、`CommandMap` 等。字段全部 camelCase，时间戳为 unix 毫秒。 |
| `src/languages.ts` | `COMMON_LANGUAGES: LanguageOption[]`（`code` / `zhName` / `enName`），与 Rust 侧 `crates/subtitle-mt/src/languages.rs` 的 `LANGUAGES` 表（40 项，前 25 项为常用语言）及 `crates/subtitle-protocol` 的 `LanguageOption` / `get_languages` 命令逐项对齐；附 `findLanguage` / `languageName` / `isKnownLanguage` 辅助函数。`zhName` 同时是传给 Hy-MT3 StreamRevise 提示词的目标语言名称。 |
| `src/index.ts` | 统一出口，`export * from "./types"` + `export * from "./languages"`。 |

## 约定

- **唯一事实来源**是 `docs/ipc-contract.md` 与 `crates/subtitle-protocol`。修改字段时三处（Rust `subtitle-protocol`、桌面端 `apps/desktop/src/lib/types.ts`、本包）需同步；移动端脚手架当前在 `apps/mobile/src/lib/ipc.ts` 内保留了一份镜像，接入 monorepo workspace 后可直接改为依赖 `@echosub/ui`。
- 本包**不引入任何依赖**，也不做构建：`main`/`types` 直接指向 `src/index.ts`，由使用方的打包器（Vite / Metro / tsc）编译。
- 源码使用无扩展名相对导入（`export * from "./types"`），兼容桌面端（Vite / `moduleResolution: "bundler"`）与移动端（Metro / Expo）两套 tsconfig；`main`/`types` 直接指向 `src/index.ts`。
- 语言表与 Rust 侧 `crates/subtitle-mt/src/languages.rs` 保持同序同值（`zh`、`en`、`ja` 与 `models/models.json` 的 tinyasr 语言包对齐）。新增语言时同步 `languages.rs`、`models/models.json` 与本文件；代码查找对大小写与 `_`/`-` 不敏感（与 Rust `normalize_code` 一致）。
- 不要在这里放 UI 组件或样式；桌面端 UI 在 `apps/desktop/src/components`，移动端 UI 在 `apps/mobile/src/components`。

## 使用示例

```ts
import {
  COMMON_LANGUAGES,
  languageName,
  type Subtitle,
  type AppSettings,
  EVENT_CHANNELS,
} from "@echosub/ui";

const label = languageName("ja"); // "日语"
```

当前仓库尚未建立根 `pnpm-workspace.yaml`，所以各 app 暂时不能直接 `"@echosub/ui": "workspace:*"`；可在桌面端 `vite.config.ts` / 移动端 `tsconfig.json` 中添加路径别名，或在根目录补 workspace 配置后直接引用。
