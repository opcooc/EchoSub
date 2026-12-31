# assets/icons/ — 应用与托盘图标资源

本目录保存 EchoSub 的图标源文件与导出物（随包资源，设计清单见 `docs/design-ui.md` §16.6 / §16.9）。**当前状态：待补**——尚未生成正式图标（`docs/design-ui.md` §16.9 已列为待办：`icons/` 图标资源 → 未生成）。

## 期望文件

| 文件 | 用途 | 规格 |
|---|---|---|
| `icon.ico` | Windows 应用图标 / 安装包 / 托盘 | 多尺寸 ICO：16、24、32、48、64、128、256 |
| `icon.icns` | macOS 应用图标 | 含 16–1024 多尺寸 |
| `icon.png` | 通用源图 / Linux | 1024×1024 透明底 PNG |
| `32x32.png`、`128x128.png`、`128x128@2x.png` | Tauri `bundle.icon` 需要的 PNG 尺寸 | 透明底 |
| `tray.png` / `tray@2x.png`（或 `tray.ico`） | 系统托盘图标（`TrayIconBuilder`） | 16/32 px 单色或彩色；Windows 托盘优先 `.ico` |
| `android-icon-*.png` | Android 自适应图标前景/背景/单色（M3，`expo prebuild` 时由 `apps/mobile` 使用） | 1024×1024 + 安全区 |

## 生成与接入

- **Tauri 桌面**：准备一张 1024×1024 透明底 `icon.png` 后运行
  ```bash
  cd apps/desktop && pnpm tauri icon ../assets/icons/icon.png
  ```
  （`@tauri-apps/cli` 的 `icon` 子命令会生成 `src-tauri/icons/` 下的 `.ico` / `.icns` / PNG 多尺寸）。
  随后在 `tauri.conf.json` 的 `bundle.icon` 与托盘 `TrayIconBuilder` 中引用生成结果；Windows 安装包与 `AppUserModelID = com.echosub.app` 配合用于系统 Toast 通知（见架构文档 §6.1）。
- **Android / iOS**：把源图放到 `apps/mobile/assets/images/`，在 `app.json` 的 `expo.icon` / `android.adaptiveIcon` 中引用（当前 `app.json` 尚未设置图标，使用 Expo 默认占位）。
- **托盘图标**：建议提供亮/暗两套或在托盘渲染时自适应；与主图标保持同一视觉符号（例如字幕气泡 + 声波）。
- 图形建议：简洁几何标记，透明背景，避免细线条在 16 px 下糊掉；配色不要写死在代码里（图标资源本身不受 HeroUI 主题 token 约束，但 UI 内展示的 Logo 不应用作装饰性色块）。

## 说明

- 生成的图标二进制可提交到本目录（体积小），但请先确认来源为原创或已获授权（不要直接使用第三方商标）。
- 在正式图标就绪前，不要删除本 README；`docs/design-ui.md` §16.9 的待办项与 Tauri 打包配置都引用本目录。
