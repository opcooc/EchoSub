# 实时会议字幕翻译 · UI 设计草图与方案说明

> 版本：**v1.6** · 日期：2026-12-31
> 技术栈（**全部取 2026-12-31 最新稳定版**）：
> - **Tauri v2 2.13.1**（crate/cli 2.13.1，@tauri-apps/api 2.13.0；2026-12-12 最新）
> - **React 19.3.1** + TypeScript 5.x + **Vite 8.4.6**
> - **HeroUI 3.2.9**（`@heroui/react` + `@heroui/styles`，React Aria Components 1.23）
> - **Tailwind CSS 4.1.x** + `@tailwindcss/vite` + tailwind-variants 4.1
> - 路由 react-router 8.5.5（可选）· 状态 **zustand 5.1.1** · 图标 lucide-react · 动效 `motion` 15.x
> - 后端 Rust：llama.cpp b11985（Vulkan 动态库）、tinyasr（最新主分支，INT4）· 引擎 `llama-cpp-2`（最新）
> （**官方模板路线**，见 §10.0；v1.0 的 Svelte 5 + shadcn-svelte 方案已替换）
> 关联：`realtime-subtitle-rust-architecture.md`（架构方案 v1.1）
> 范围：桌面端（Windows / macOS）UI 全量 + Android 端差异；**精确到每个页面、每个按钮、每个页面元素**。
> 变更摘要：前端由 Svelte/shadcn-svelte 改为 **React + HeroUI**；组件映射、工程结构、样式体系、Tailwind v4 配置全部按 HeroUI 重写；v1.3 对齐最新版本号；v1.4 按权威桌面端设计原则重画全部草图；v1.5 新增 §14 工程设计与依赖设计（分层/异步/序列化/插件/托盘/三端原生/数据库访问层/依赖矩阵）并把 Tauri 基线升到 2.13.1；**v1.6 新增 §16 运行环境配置/依赖清单/内置功能/首次运行自检**。

---

## 0. 设计总则

> **本版（v1.4）重画了全部草图**，依据已安装的 UI 设计规范（`ui-design` / `ui-ux-design-expert` / `software-ui-design`）：单列焦点、8px 栅格、留白分组、五态完备、触控目标 ≥36px、强调色克制、禁 `AI 模板脸`（AIM-13/14/18/25）。

### 0.1 两条核心原则

| 原则 | 说明 |
|---|---|
| **两套界面，两种目的** | **主窗**（控制台）负责设置/音源/字幕历史/诊断，允许信息密度高；**悬浮字幕条**只做一件事——把字幕显示清楚，零干扰、可点击穿透、省电。 |
| **字幕是唯一主角** | 主窗所有元素围绕"让字幕更快、更准、更稳"；新增元素必须回答"它是否帮助用户看到更好的字幕"。 |

### 0.2 状态表达（必须能看出"这句子正在改"）

| 状态 | 视觉 | 含义 |
|---|---|---|
| `进行中 partial` | 译文末字后带闪烁光标 `▌`，新增片段用 HeroUI 主色（`color="primary"`，不写死色值） | ASR 还没说完，译文会被继续修订 |
| `已定稿 final` | 实心色，句末自动补标点 | 该句关闭，不再变动 |
| `修订中` | 已显示前缀保持普通色，仅新增部分高亮 | 模型沿用旧前缀，避免闪烁 |

### 0.3 设计语言（**直接使用 HeroUI 默认主题，严格禁止自定义样式**）

> ## ⛔ 硬性约定（必须遵守，违反即返工）
> 1. **不新增任何自定义颜色**：不写死 hex/rgb/oklch 色值，不改 `--heroui-*` 等主题变量，不定义 `--bg/--panel/--primary/--accent` 之类的自有 token。
> 2. **不新增任何自定义样式/design token**：不自定圆角、间距、字号 token；不写 `:root` 全局样式覆盖；不用自定义 CSS 类重写 HeroUI 组件外观。
> 3. **全部使用 HeroUI 原生组件与默认样式**（Web 用 `@heroui/react` + `@heroui/styles`；手机用 `heroui-native`）。需要语义色时只用组件的 `color` 属性（`primary / success / warning / danger / default`）与 `variant`，不传自定义颜色给 `className`/`style`。
> 4. **唯一例外**：字幕**字符外观**（§2.6，字体/字号/字重/字间距/行高/对齐/描边/阴影/背景/大小写/条数）是**用户设置项**，只作用于悬浮字幕文本的内联样式；它不是主题 token，也不得用于 UI 控件。
> 5. 代码评审 ESLint/规范检查项：禁止在 `src/` 出现 `#[0-9a-fA-F]{3,8}` 色值（字幕设置面板除外，且只能来自用户配置）、禁止新增 `--*` 变量定义、禁止自定义 `.css` 覆盖组件。

- **主题**：HeroUI 默认主题（`@heroui/styles` 的 OKLCH 变量）；明暗用内置 `data-theme` 切换；状态语义只用组件色。**任何页面/组件不得出现自定义颜色值、不得定义或覆盖 `--*` 变量。**
- **圆角与字号**：HeroUI 默认组件尺寸（`sm / md / lg`）；主窗正文用组件默认字号；字幕条 14–48px 属用户设置（除外项）。
- **字体**：UI 用系统默认字体，不改；字幕字符字体由用户设置驱动（默认 Noto Sans CJK）。
- **动效**：使用 HeroUI 默认动效；字幕更新 120–180ms 淡入/颜色过渡；**禁止**弹跳、闪烁、位移。HeroUI 动画基于 **motion**（15.x，即 Framer Motion 新包名 `motion/react`），悬浮字幕条**不要**给高频更新文本加 layout 动画（会掉帧）。
- **全部前端 UI 必须使用 HeroUI 原生组件**（`Button`/`Select`/`Switch`/`Checkbox`/`Slider`/`Tabs`/`Modal`/`Drawer`/`Card`/`Chip`/`Tooltip`/`Toast`/`Progress`/`Input`/`Textarea`/`Divider`/`Accordion`/`Table` 等），不得用裸 `div` 拼装控件。图标统一用 **lucide-react**。
- **写法示例**：✅ `<Button color="primary" variant="solid">开始</Button>`；❌ `<Button style={{background:'#5c8cff'}}>`；✅ `<Chip color="success">运行中</Chip>`；❌ `<Chip className="bg-green-500">`。

**HeroUI v3 形态确认（最新 v3.2.9）**：
- 依赖为 **`@heroui/react@latest` + `@heroui/styles@latest`**（v3 起拆成这两个包；需搭配 `react-aria-components@^1.23.0` / `react-aria@^3.54.0`，用 `overrides` 固定匹配版本）；
- 必须包裹 `HeroUIProvider`（见 §10.0）；
- 主题直接使用 HeroUI 默认 OKLCH 主题变量，**不新增自定义 token**；需要局部差异时用组件 `className`/`classNames` 插槽，不改全局色板；暗色/亮色按内置 `data-theme` 切换；
- v3 破坏性变更：`Text` 已改名 `Typography`（v3.0.5）；`Radio/Checkbox/Switch` 采用 `*.Content` 组合写法（v3.1.0）；`Toast` 为栈式折叠 hover 展开（v3.2.5）；新增 `Sheet`（v3.2.7）、`Tabs` 对齐变体（v3.2.5）；
- pnpm 需在 `.npmrc` 加 `public-hoist-pattern[]=*@heroui/*`；Tailwind v4 用 `@tailwindcss/vite` + CSS-first（`@theme`）配置；
- 若需回退 v2，需降级到旧 `@heroui/react` 单体包 + Tailwind 插件 `heroui()`；本文按最新 v3 写。

### 0.4 产品前提（本版修订，贯穿所有页面）

| 前提 | 设计落点 |
|---|---|
| **双音源**：输出音频（电脑/手机正在播放的会议声音）+ **麦克风**（说话人自己的声音） | §1.2 音源条显示两路 + 各自音量；§1.4 音源对话框双区块（输出音频 / 麦克风）；§2.4 默认音源含麦克风**（已恢复）**；§8 Android 支持两路 |
| **“你说我翻译”**：我方说话 → 实时出**我方字幕**（英文原文 → 中文译文示例） | §1.2 新增「🎤 我说」开关与 `我方` 字幕标签；§1.4 勾选麦克风即启用；§3 历史记录按 `对方 / 我方` 区分 |
| **字幕显示到屏幕且字符可自定义** | §2.6 外观 13 个字符属性（字体/字号/字重/字间距/行高/对齐/描边/阴影/背景/大小写/全半角/工具条/实时预览）；§4.2 悬浮窗即时应用 |
| **自动识别语种（tinyasr/tinylid）** | §1.2 源语言默认 `自动检测`；§2.3.4 自动下载语言包 + `detected_lang` 事件；字幕区显示语种徽标 |
| **本地 GGUF / 云端 API 双引擎 + 多模型下载运行** | §2.3 引擎选择区（本地/云端切换）；§2.3.2 模型库 Dialog（多模型列表：下载/暂停/删除/设为当前/导入本地）；§2.3.5 内置模型清单；§10 invoke 命令（list/activate/import/download/delete/providers/test_connection）；云端 Key 走系统钥匙串 |

### 0.5 全局信息架构（主窗）

```
主窗（Window: settings / 控制台）
├── 侧边栏 Sidebar（240px，可折叠）
│   ├── 顶：应用 Logo + 名称
│   ├── 分组「工作」
│   │   ├── 🎧 实时字幕      ← 主页面（Home）
│   │   ├── 🗂 字幕记录      ← 历史
│   │   └── ⚙ 设置
│   └── 底：引擎状态徽标（GPU/CPU · 内存 · 版本）
├── 顶部栏 Topbar（面包屑 + 全局：目标语言 / 源语言 / 状态灯 / 悬浮窗开关）
└── 内容区 Content（当前页面）
```

**全局快捷键**：`Ctrl+,` 打开设置 · `Ctrl+Shift+L` 显示/隐藏悬浮窗 · `Ctrl+Shift+T` 开始/停止字幕 · `Ctrl+1/2/3` 切页。

---

## 1. 页面 A：实时字幕（Home）

### 1.1 整窗草图（Linear / Arc 式三区骨架）

设计取向：**内容优先、单一焦点**——左侧窄导航常驻，顶部一个状态标题，中间是唯一主角（字幕），底部一条固定控制条。
硬性规避：**不做卡片盒子嵌套**（AIM-18 卡片汤）、**不万物居中**（AIM-14）、**不 hover-only**（AIM-6）、**每种交互补齐五态**（default / hover / focus-visible / active / disabled，AIM-25）。
栅格：侧栏 216px 固定 + 内容 `1fr`；内边距 24px；竖排节奏 8·16·24 递减；**分组靠留白与 1px 描边，不靠阴影**。

```
┌──────────────────────┬────────────────────────────────────────────────────────┐
│  ◈  Subtitle         │  实时字幕                                会议中 ●      │
│                      │  ────────────────────────────────────────────────────  │
│  ●  实时字幕         │                                                        │
│     字幕记录         │   对方 · 早晨的火车因大雨晚点十分钟                    │
│     设置             │   The morning train was delayed by ten minutes      │
│                      │   because of the heavy rain  ▌                        │
│                      │                                                        │
│                      │   我方 · 我这边先同步一下进度                          │
│                      │   I'll sync you on where things stand.                │
│                      │                                                        │
│                      │   对方 · 今天开会先对齐三个点                          │
│                      │   Let's align on three points first.                  │
│                      │                                                        │
│                      │                              ↓ 回到最新字幕           │
│  ──────────────────  │                                                        │
│  Vulkan · 1.24 GiB   │  ┌──────────────────────────────────────────────────┐  │
│                      │  │ 输出: Zoom 窗口 ▁▂▃▄▅   │  🎤 麦克风 ▁▂▃▄   [更换] │  │
│                      │  └──────────────────────────────────────────────────┘  │
│                      │  [ ■ 停止 ] [ ⏸ 暂停 ] [ 🎤 我说: 开 ]        [ ⛶ 置顶 ] │
└──────────────────────┴────────────────────────────────────────────────────────┘
```

**为什么是这样（权威桌面端依据）**

| 区域 | 依据 | 做法 |
|---|---|---|
| 左导航 | Linear / Raycast / Arc 的窄边栏 + 单层分组 | 仅 3 项、无二级菜单；当前项用**左侧 3px 指示条 + 背景填充**双信号（不只靠颜色，AIM-4） |
| 顶部标题 | 标题即状态，不设满屏工具栏 | 左上「实时字幕」+ 右上状态点（`会议中 ●` / `待机 ○` / `暂停中 ⏸`）；**语言切换就近放在标题右侧** |
| 字幕列表 | 阅读优先：行长 ≤ 65ch、正文行高 1.5 | 每条 = 小号说话人标签 + 原文（灰）+ 译文（主层级）；**组间距 32px、行内 6px**；不画分割线，靠留白分组 |
| 状态指示 | 状态不能只靠颜色（AIM-4） | `会议中 ●` 文字+圆点；`进行中` 用光标 `▌` + 已出部分高亮，**不做闪烁/弹跳** |
| 底部控制条 | Fitts 定律：锚底、就近、大目标 | 左→右：主操作 `停止`（danger）· `暂停` · 隔开的 `🎤 我说` · 右侧 `置顶`；**按钮高度 ≥ 36px** |
| 音源条 | 状态行，贴控制条上方 | 两路并列：`标签 + 迷你电平 + 设备名`；静音显示 `无输入`（文字，不只变灰）；`更换` 是唯一入口 |
| 底部状态区 | 量化指标放最低视觉权重 | `Vulkan · 1.24 GiB` 与延迟用灰色小字，**不抢字幕**；数字用 `tabular-nums` 防跳动 |

### 1.2 元素逐项说明（页面 A）

> **所有元素一律使用 HeroUI 原生组件与默认样式**（§0.3 硬性约定）；下表「组件」列为对应 HeroUI 组件，**禁止**为这些控件写自定义 class 或色值。

| 元素 | 组件 | 行为 / 说明 | 状态与反馈 |
|---|---|---|---|
| 侧边栏 Logo | 静态文本 + `lucide-react` 图标 | 点击回到 Home | — |
| 侧边栏导航项 | `Listbox`/`Link` 型导航 | 3 项：实时字幕 / 字幕记录 / 设置；当前项左侧指示条 + 填充 | **default / hover / focus-visible / active / disabled** 五态齐全 |
| 字幕标签 `对方` / `我方` | `Chip`（`size=sm`） | `对方`=输出音频；`我方`=麦克风（你说我翻译）；用组件语义色（`primary` / `success`），**不写色值** | 始终有文字标签，不只靠颜色（AIM-4） |
| **🎤 我说** | `Switch`（或 `Button` toggle） | 启用/关闭“你说我翻译”：麦克风→ASR→翻译出 `我方` 字幕；关闭=静音但保留设备 | 开=选中态；无权限先引导授权；**有 aria-checked** |
| 顶部状态点 | `Chip` + 圆点 | 显示 `会议中` / `待机` / `暂停中` / `错误` | 文字+图标双编码，Tooltip 补充（AIM-4 / AIM-25） |
| 引擎状态徽标 | `Chip` + `Tooltip` | 显示 `Vulkan` / `CPU` / `Metal`；悬停显示内存、模型名、加载耗时 | 加载中→`加载中…`（带 `Spinner`）；失败→`danger` 可点看原因 |
| **目标语言 `Select`** | `Select` | 选项取 102 语言表；**改语言立即作用于下一句**；当前句为 partial 时提示"下一句生效" | 改语言时 Toast，**不阻塞字幕流** |
| **源语言 `Select`** | `Select` | 默认 `自动检测（tinylid 识别）`；可手动指定。自动时字幕前显示语种徽标（如 `JA`） | 检测到新语种且缺语言包 → 内联提示条（不弹窗打断）+ 一键下载 |
| 主字幕区 | 滚动容器（`ScrollShadow`） | 每条 = 说话人标签 + 原文（小号）+ 译文（主层级）；**自动滚到底**；用户上滚时暂停自动滚动并浮出「回到最新字幕」 | 空状态 `还没开始监听` + 主按钮；错误态内联错误条 + 重试 |
| 字数上限 | 逻辑 | 只保留最近 200 条（可配置）；滚动容器固定高度，**不因新内容撑高窗口**（AIM-22） | — |
| 音源条 | 行内组合 + `Progress`（电平） | 两路并列：`输出: <设备> + 电平`、`🎤 麦克风 + 电平`；未启用显示 `未启用` 文本 | 静音 → 电平归零并显示 `无输入`；断连 → `设备已断开` + `更换` |
| **更换音源** | `Button`（`variant=bordered`） | 打开 Modal「选择音源」（见 1.4） | 权限不足 → 引导 |
| **■ 停止** | `Button`（`color=danger`） | 停止字幕，**卸载模型**（释放显存） | 需二次确认（`Modal`，不用 `confirm()`，AIM-31）；完成后变 `▶ 开始` |
| **⏸ 暂停** | `Button`（`variant=bordered`） | 暂停但不卸载，保留上下文 | 变为 `▶ 继续`；字幕条显示 `已暂停` |
| **👁 显示悬浮窗** | `Button`（`variant=light`, `isIconOnly` + Tooltip） | 显示/隐藏 Overlay（独立窗口） | 显示时 `aria-pressed=true` |
| **⛶ 置顶** | `Button`（`variant=light`, `isIconOnly` + Tooltip） | 主窗置顶 | `aria-pressed`；悬浮窗另有自身置顶 |
| 延迟/命中率 | 文本（`tabular-nums`） | `延迟 p50 86ms · 前缀命中 60%`；**固定宽度防跳动** | 每 2s 刷新；无数据时 `—` |


### 1.3 字幕条目状态机

```
[ASR partial] ──▶ Subtitle{partial:true} ──▶ 译文尾显示 ▌，新增段高亮
      │
      ▼ 150–250ms 防抖（合并相邻增量）
[ASR final]  ──▶ Subtitle{final:true}   ──▶ 译文实心，句末补标点，关闭该句
```

- **防抖动**：连续 partial 合并 150–250ms 再调模型，避免闪烁。
- **前缀保留**：新译文与上一版比较，只有**新增/改动**部分高亮（LCP 优先），已显示前缀不重排。
- **LCP 指标**：内部记录前缀保留率，用于调优（目标 ≥ 0.9）。

### 1.4 Dialog：选择音源（双区块：输出音频 / 麦克风）

> **定位：同时支持两路**——**输出音频**（对方/系统播放的声音）与**麦克风**（我方说话）。两路可单开或同时开。

```
┌ 选择音源 ─────────────────────────────────────────────────┐
│  输出音频（对方 / 系统播放）                               │
│    [ 桌面 ] [ 手机 ]                                     │
│    ◉ 指定应用          [ Zoom.exe          ▾ ]           │
│    ○ 全部系统声音      [ 默认输出设备      ▾ ]           │
│  ──────────────────────────────────────────────────────  │
│  麦克风（我说 → 你说我翻译）                              │
│    ☑ 采集麦克风        [ 默认麦克风        ▾ ]           │
│       [ 测试电平 ▁▂▃▄ ]  我的语言 [ 自动 ▾ ] → [ 中文 ▾ ]│
│    ☑ 我方字幕显示原文 / 译文                              │
│  ──────────────────────────────────────────────────────  │
│  两路可同时开启，字幕按「对方 / 我方」分开显示。   了解    │
│                                       [ 取消 ] [ 确认并开始 ] │
└──────────────────────────────────────────────────────────┘
```

> 对话框纪律：**`Modal` 默认宽度 512px、内容单列**；底部操作区固定右侧 `取消 → 确认`（确认是主按钮）；`测试电平` 小按钮放麦克风行内，不单独占一行；**说明文字用 `FormHelperText`/柔和小字**，不塞弹窗正文。

| 元素 | 行为 |
|---|---|
| 分段 `[桌面]/[手机]` | 按当前平台显示对应区块；跨平台置灰另一块 |
| 桌面·`指定应用` | Win11 进程回环，只采某个会议进程的声音（Zoom/Teams/浏览器标签进程） |
| 桌面·`全部系统声音` | 采整个输出设备 |
| 手机·`系统播放捕获` | Android 10+ `AudioPlaybackCapture`；标注：会议 App 多数不开放 |
| 手机·`外放回采` | 降级：手机外放 + 麦克风回采；提示"需音量足够大" |
| **`采集麦克风` 勾选** | **启用“你说我翻译”**：我方说话 → 实时 ASR → 翻译 → `我方` 字幕 |
| 麦克风设备 `Select` | 枚举输入设备（WASAPI/CoreAudio/AudioRecord） |
| `测试电平` 按钮 | 显示实时 VU，确认麦克风有输入 |
| `我的语言` Select | 我方说话语言（自动 / 指定） |
| `我的字幕显示原文/译文` | 我方字幕是否双语显示 |
| `了解` 链接 | 帮助锚点（输出音频原理 + 麦克风权限说明） |
| `取消` / `确认并开始` | 关闭 / 应用并启动 `AudioSource`（1–2 路） |
| 权限弹窗 | macOS：录屏权限（输出音频）+ 麦克风权限（TCC）；Android：`RECORD_AUDIO`（回采/麦克风）或 App 级捕获；拒绝后引导 |

**双路字幕语义**：
- `对方` 字幕 = 输出音频翻译（现有逻辑）。
- `我方` 字幕 = 麦克风采集 → ASR → 翻译（**“你说我翻译”**，默认目标语言=对方语言/系统语言，可独立配置）。
- 两路**共用同一个 StreamRevise 翻译引擎**（各自维护 `previous_translation` 与 history 链）；主字幕区与悬浮窗按标签 `对方/我方` 混排或分栏（外观可设）。

---

## 2. 页面 B：设置（Settings）

### 2.1 整窗草图（设置页：左导航 + 右单列表单）

**权威桌面端依据**（Raycast / Linear / macOS 系统设置）：
- **左导航 + 右内容**两栏，不做顶部横向 Tab 堆叠（横向 Tab 超过 5 个就拥挤）；
- **每个分组是一个 `Card`，组内 `label 左 / 控件右`（单列、不并排挤作一团）**，组间距 24px；
- **改动即时生效 + 可撤销提示**，不用"保存"大按钮（或改为右下角 `保存` 仅当有改动时出现）；
- 危险操作（恢复默认/清空）**单独放组尾并二次确认**。

```
┌───────────────────────────┬──────────────────────────────────────────────────┐
│  设置                     │  模型与引擎                                      │
│                           │  ──────────────────────────────────────────────  │
│  ● 常规                   │  ┌ Card ─ 翻译引擎 ───────────────────────────┐  │
│    模型与引擎             │  │ 引擎类型      ◉ 本地 GGUF    ○ 云端 API     │  │
│    音源与字幕             │  │ 当前模型      [ Hy-MT3-Q4_K_M  ▾ ]  ● 已加载 │  │
│    外观                   │  │ 模型来源                     模型库管理 →   │  │
│    关于                   │  │ 上下文        [ 2048 ▾ ]    GPU 层数 [ -1 ]  │  │
│                           │  └───────────────────────────────────────────┘  │
│                           │  ┌ Card ─ 语音识别（ASR）───────────────────┐  │
│                           │  │ 引擎          ◉ tinyasr  ○ Qwen3-ASR …      │  │
│                           │  │ 源语言        [ 自动检测 ▾ ]                │  │
│                           │  │ 语言包        英语 ●   [ 下载/更新 ]        │  │
│                           │  └───────────────────────────────────────────┘  │
│                           │  ┌ Card ─ 字幕字符预览 ─────────────────────┐  │
│                           │  │ 字体 [Noto Sans CJK ▾]  字号 [ 28 ]         │  │
│                           │  │ 早晨的火车因大雨晚点十分钟。                │  │
│                           │  └───────────────────────────────────────────┘  │
│                           │                                    [ 恢复默认 ]  │
└───────────────────────────┴──────────────────────────────────────────────────┘
```

**为什么是这样**
| 决策 | 依据 |
|---|---|
| 左导航而非顶部 Tab | 5 个分组在横向 Tab 上挤满一行，且在窄窗口会折行；左栏在窄窗可折叠为图标 |
| 单列 `label + 控件` | 双列并排（label 与控件错位）在 800px 窗口下必然错行；单列对齐最稳（AIM-16 层级） |
| 分组用 `Card`，组内不用 Card | 只有一级容器；组内用 `Divider` 分隔行，**不做卡片套卡片**（AIM-18） |
| 即时生效 | 设置项无需"保存"确认；`保存` 仅在批量修改时出现（避免忘存） |
| 恢复默认单独组尾 | 破坏性操作与正常设置视觉分离 + 二次确认 |


> 注：音频采集为**双音源**——输出音频（对方/系统播放）+ 麦克风（我说→你说我翻译），详见 §1.4 与 §2.4。

### 2.2 Tab 1 · 常规

| 元素 | 控件 | 行为 |
|---|---|---|
| 开机启动 | Switch | 写入系统自启（Tauri plugin / 注册表 / LaunchAgent） |
| 启动时自动开始字幕 | Switch | 启动后自动恢复上次音源 |
| 最小化到托盘 | Switch | 关窗不退出，驻留托盘 |
| 界面语言 | Select | 简体中文 / English / 日本語（共享 i18n 表） |
| 检查更新 | Button | 触发更新检查（显示当前版本/最新版本） |
| 遥测上报 | Switch（默认关） | 本地埋点，不上传 |

### 2.3 Tab 2 · 模型与引擎（本地 GGUF / 云端 API · 多模型）

> **架构**：引擎分两类——**本地推理**（llama.cpp 加载 GGUF，离线、零费用）与**云端 API**（OpenAI 兼容/中转，免本地算力）。二者统一包装为 `TranslationEngine` 实现，可随时切换；**一个会话同一时刻只激活一个引擎**，但可预置多个模型/提供商供切换。

#### 2.3.1 引擎选择区

```
┌ 翻译引擎 ─────────────────────────────────────────────────────────┐
│ 引擎类型  ◉ 本地 GGUF（离线）   ○ 云端 API（在线）                  │
│                                                                   │
│ [本地模式]                                                         │
│  当前模型  [Hy-MT3-1.8B-StreamRevise-Q4_K_M ▾]  ● 已加载   [切换]  │
│  模型来源  [模型库管理 →]                                          │
│                                                                   │
│ [云端模式]                                                         │
│  提供商    [OpenAI 兼容 ▾]  Base URL [https://…/v1]              │
│  模型      [gpt-4o-mini ▾]   API Key [••••••••] [👁][测试连接]     │
│                                                                   │
│  ▸ 模型以「当前句」为输入；流式模式流式返回、非流式整句返回         │
└───────────────────────────────────────────────────────────────────┘
```

| 元素 | 控件 | 行为 / 默认值 |
|---|---|---|
| 引擎类型 | Radio | `本地 GGUF`（默认）/ `云端 API`；切换后立即切换 `TranslationEngine` 实现 |
| 当前模型 `Select` | Select | 列出**本地已下载的 GGUF 模型**；选后按需切换（见 2.3.2 模型库） |
| 状态徽标 | Badge | `已加载` / `加载中` / `未找到` / `校验失败` |
| `切换` | Button | 卸载当前 → 加载所选；显示进度与耗时 |
| `模型库管理 →` | Button | 打开 Dialog「模型库」（见 2.3.2） |
| 提供商 `Select` | Select | 云端 API 预设：`OpenAI 兼容` / `OpenRouter` / `SiliconFlow` / `DeepSeek` / `自定义` |
| `Base URL` | Input | 默认填写所选提供商地址；`自定义` 可改（须 http(s)://） |
| 云端 `模型` `Select` | Select | 该提供商可用模型列表（拉取 `/models`；可手动输入模型 ID） |
| `API Key` | Input(password) + 👁 | 默认打码；本地加密存储（keyring），不写明文 |
| `测试连接` | Button | 发一条最小请求验证 Key/网络/模型可用，显示 RTT |

#### 2.3.2 模型库管理（Dialog「模型库」）

> 支持**多个模型**下载、查看、切换；本地 GGUF 与云端 API 模型统一列在一张表。

```
┌ 模型库 ─────────────────────────────────────────────────────────────┐
│  [ 本地 GGUF ] [ 云端 API ]     [ 🔍 模型名…    ]  [ 刷新目录 ]        │
│ ─────────────────────────────────────────────────────────────────── │
│  名称                            大小    状态          操作           │
│  ─────────────────────────────────────────────────────────────────  │
│  Hy-MT3-StreamRevise Q4_K_M   1.13 GB  ● 已下载      设为当前 删     │
│  Hy-MT3-StreamRevise Q8_0      2.2 GB  ▓▓▓▓▓░ 62%    暂停          │
│  Qwen3-ASR 0.6B                0.6 GB  ○ 未下载      下载           │
│  Qwen3-ASR 1.7B                1.3 GB  ○ 未下载      下载           │
│  whisper-large-v3-turbo         0.6 GB  ○ 未下载      下载           │
│  tinyasr 语言包 · 英语           35 MiB  ● 已下载      删             │
│  ─────────────────────────────────────────────────────────────────  │
│  ⬆ 拖拽 .gguf 到此处，或 [ 导入本地文件 ]                            │
│  ─────────────────────────────────────────────────────────────────  │
│  磁盘占用 3.6 GiB / 可用 40 GiB            [ 清理未使用 ] [ 全部暂停 ] │
└──────────────────────────────────────────────────────────────────────┘
```

> 视觉纪律：**表格只为「可扫读」服务**——列宽固定、数值右对齐并用 `tabular-nums`；状态用 `Chip` 语义色 + 文字；**行内只放 1–2 个主操作**，低频操作（删）收进 `Dropdown`（不铺一排小按钮，AIM-25 状态集与"按钮墙"问题）；下载进度用 `Progress` 而不只是百分比数字。

| 元素 | 类型 | 行为 |
|---|---|---|
| 页签 `[本地 GGUF]/[云端 API]` | Tabs | 本地=可下载的 GGUF 模型表；云端=各提供商的模型/Key 管理 |
| 搜索框 | Input | 按模型名过滤（防抖 150ms） |
| `刷新目录` | Button | 拉取 `models.json`（内置清单 + HF 仓库），更新可下载列表 |
| `导入本地文件` | Button | 文件选择器选 `.gguf` → 校验魔数/大小/SHA → 加入本地表 |
| 模型行 · 复选框 | Checkbox | 多选（用于批量操作：删除/暂停/更新） |
| 模型行 · 名称/大小 | 文本 | 名称 + 量化档 + 体积 |
| 模型行 · 状态 | Badge/Progress | `已下载` / `下载中 xx%` / `未下载` / `校验失败` |
| `设为当前` | Button | 切换当前引擎模型（等价 2.3.1 的 `切换`） |
| `下载` / `暂停` / `继续` | Button | 断点续传（HTTP Range）；显示速度/剩余时间；走 HF 直链 + 镜像回退 |
| `删除` | Button（危险） | 二次确认 → 删除模型文件；若为当前模型则先卸载 |
| `测试连接`（云端 Tab） | Button | 同上 2.3.1 |
| 拖拽区 | Drop zone | 拖 `.gguf` 进来自动导入并校验 |
| 磁盘占用条 | Progress | 已用 / 可用；`清理未使用` 删除非当前模型的缓存文件 |

#### 2.3.3 本地 GGUF 推理参数（启用本地引擎时）

| 元素 | 控件 | 行为 / 默认值 |
|---|---|---|
| `n_ctx` | Select | 2048 默认；1024/2048/4096（越大越吃显存） |
| GPU 层数 | Input number | `-1` = 全部上 GPU；CPU-only 填 `0` |
| 解码模式 | Radio | **贪心（推荐）** / 采样（不推荐，会闪烁，标明风险） |
| `repeat_penalty` | Input | 1.0（模型要求） |
| `n_predict` | Input | 160 上限 |
| `cache_prompt` | Switch 默认开 | 复用前缀 KV |
| 投机解码 | Switch 默认关 | 以"上一版译文"为 draft；需 llama.cpp 支持 |
| 推理后端 | Radio | Vulkan / Metal / CPU；显示后端检测结果（无 GPU 自动灰掉并提示） |
| `重新加载` | Button | 卸载并重新加载模型；**会短暂中断**，显示加载进度 |

#### 2.3.4 ASR 引擎（同样支持本地/云端）

| 元素 | 控件 | 行为 / 默认值 |
|---|---|---|
| ASR 引擎 | Radio | `tinyasr`（默认）/ `Qwen3-ASR 1.7B` / `Qwen3-ASR 0.6B` / `whisper.cpp` / `系统 ASR` / `云端 ASR API` |
| **源语言** | Select | `自动检测（tinyasr/tinylid）`（默认）/ 手动指定（中/英/日/…）。**自动**时由 `tinylid` 在 VAD 检出的语音段上实时判定语种 |
| **语言包** | 标签组 + `下载/更新语言包` | 主语言包 + 备选语言包列表；`自动` 模式下按 `tinylid` 结果**自动选取并提示下载缺失语言包**（弹窗/Toast："检测到日语语音，是否下载日语包 35.5 MiB？"） |
| **自动下载语言包** | Switch 默认开 | 检测到未知语种时自动下载对应语言包；关闭则弹出提示由用户确认 |
| **语种切换提示** | Toast/Badge | `tinylid` 判定语种变化时：字幕区显示 `语言: 日语` 徽标；语言包缺失则提示下载 |
| **语种显示** | Badge | 字幕条/主窗显示当前识别语种（`JA`/`EN`/`ZH`…）；`自动` 时随语音实时变化 |
| VAD 阈值 / 静音端点 / 最长句 | Slider / Input | 0.5 / 500ms / 12s（tinyasr 内置，若用 Qwen3 则由独立 Silero 承担） |
| 云端 ASR | 分组输入 | `Base URL` / `API Key` / `模型`（OpenAI 兼容 `/audio/transcriptions` 或 Realtime） |
| 显存占用条 | Progress | 实时读取 `nvidia-smi` / 系统 API，估算剩余可用 |
| `恢复默认` / `保存` | Button | 恢复出厂设置 / 持久化到 `settings.json` |

> **自动识别流程（tinylid）**：VAD 检出语音段 → `tinylid` 识别语种（78 语）→ 若与当前语言包匹配则继续；不匹配且「自动下载语言包」开 → 后台下载并热切换 → 若下载失败/被拒 → Toast 提示并回退到默认语言包（该句标记 `语言未定`）。
> 注意：`tinylid` 只对 VAD 找到的**语音**生效，音乐/噪声/静音不参与判定（内置 `tinylid_set_vad` 已过滤）。

#### 2.3.5 多模型的"引擎矩阵"（推荐内置清单，可在线更新）

| 类别 | 模型 | 体积 | 说明 |
|---|---|---|---|
| 翻译·主推 | Hy-MT3-1.8B-StreamRevise Q4_K_M | 1.13 GB | 流式修订，默认当前模型 |
| 翻译·备选 | Hy-MT3-1.8B-StreamRevise Q8_0 | 2.2 GB | 更高精度，显存足够时用 |
| 翻译·通用 | Qwen3-1.7B / Qwen2.5-1.5B GGUF | 1.0–1.2 GB | 通用翻译/润色备选 |
| ASR·默认 | tinyasr 语言包 | 30–38 MiB/语 | 三端统一 |
| ASR·高配 | Qwen3-ASR-1.7B / 0.6B GGUF | 0.6–1.3 GB | 桌面高准确率 |
| ASR·兜底 | whisper.cpp tiny/base/turbo | 75–550 MB | 无 Vulkan 设备 |
| 云端 | OpenAI 兼容（OpenRouter/SiliconFlow/DeepSeek…） | — | 无需 GPU，按量计费 |

> **切换规则**：下载完成 → `设为当前` 即生效；引擎切换短暂中断当前句（新句起生效）。云端与本地可同时预置，按网络/算力一键切换。

### 2.4 Tab 3 · 音源与字幕

| 元素 | 控件 | 行为 |
|---|---|---|
| 默认音源 | Select | 指定应用 / 全部系统声音（桌面） / 手机外放回采（记住上次）；**含麦克风选项** |
| **麦克风 / 我说我翻译** | 区块 | `采集麦克风` 开关 + 设备选择 + 我的语言（自动/指定）+ 我的目标语言 + 显示原文/译文 |
| 进程回环 | Switch（Win11 only） | 允许按进程/窗口采集（仅输出音频） |
| 采集模式 | Checkbox ×2 | ☑ 输出音频  ☑ 麦克风（可同时开，对应“对方/我方”两路字幕） |
| 字幕显示内容 | Radio | 双语 / 仅译文 / 仅原文 |
| 原文显示 | Switch | 原文小号灰字 |
| 保留条数 | Input | 主窗保留最近 N 条（默认 200） |
| 防抖时间 | Slider | 150–250ms |
| 字幕文件导出 | Select + `选择目录` | 关闭 / 自动导 TXT / Markdown / SRT |
| 术语表 | Button（打开 Dialog） | 见 2.5 |
| 标点后处理 | Switch | 句子结束时补全标点（模型已做，此为兜底规则） |

### 2.5 Dialog：术语表（可选）

```
┌ 术语表 ───────────────────────────────────────────┐
│ 原文 → 译文（每行一条，不区分大小写）               │
│ ┌───────────────────────────────────────────────┐ │
│ │ OpenRouter → OpenRouter                        │ │
│ │ 公司名 → XX科技                                  │ │
│ └───────────────────────────────────────────────┘ │
│ [导入 CSV]  [导出]            [取消]  [保存]        │
└───────────────────────────────────────────────────┘
```

| 元素 | 行为 |
|---|---|
| 文本域 | 逐行 `原文 → 译文`；解析失败行标红 |
| `导入 CSV` | 从 CSV 读取（两列） |
| `导出` | 导出当前表 |
| `取消` / `保存` | 关闭 / 写入 `terms.json`，提示"下次新句生效" |

### 2.6 Tab 4 · 外观

| 元素 | 控件 | 行为 |
|---|---|---|
| 主题 | Radio | 系统 / 深色 / 浅色 |
| 字幕条字号 | Slider | 14–48px（实时预览） |
| 字幕条透明度 | Slider | 20%–100% |
| 字幕条位置 | 九宫格按钮 | 锚定位置（并可在悬浮窗直接拖拽） |
| 原文/译文颜色 | Color Picker | 2 个色板 |
| 背景模糊 | Switch | WebView backdrop-filter（性能提示） |
| 点击穿透 | Switch | 悬浮窗鼠标穿透（穿透后通过托盘/热键解锁） |
| 显示最近条数 | Slider | 悬浮窗只显示最近 1–3 条 |
| 字体 | Select + `导入字体…` | 系统 / Noto Sans CJK / 用户导入的本地字体文件（ttf/otf，复制进 `fonts/`） |
| **字号** | Slider | 12–64px（主窗/悬浮窗共用，悬浮窗可用 A± 快调） |
| **字重** | Select | 400 常规 / 500 中黑 / 700 粗体 |
| **字间距** | Slider | -1 ~ +2 px（中文常用 0） |
| **行高** | Slider | 1.0–2.2 |
| **大小写/全半角** | Switch ×2 | 英文转大写 / 全角半角规范化（按语言可选） |
| **文本对齐** | Segmented | 左 / 中 / 右（悬浮窗默认居中） |
| **描边** | Slider + Color | 字描边宽度 0–4px + 颜色（保证亮画面可读） |
| **阴影** | Switch + Slider | 文本阴影开关 + 模糊/偏移 |
| **背景** | Color + Slider | 字幕底背景色 + 圆角 |
| 右上角工具条 | Switch | 是否显示 hover 工具条（默认显示） |
| 实时预览 | 预览框 | 右侧显示 `示例：早晨的火车因大雨晚点十分钟。` 随参数即时变化 |

### 2.7 Tab 5 · 关于

| 元素 | 行为 |
|---|---|
| 版本号 + 构建号 | 只读文本 |
| 开源许可 | 展开列出 llama.cpp (MIT)、tinyasr (Apache-2.0)、Hy-MT3 (Apache-2.0)、模型清单 |
| 模型来源说明 | 显示 HF 仓库与镜像地址 |
| 诊断包 | `导出诊断` 按钮：生成日志+指标 zip |

---

## 3. 页面 C：字幕记录（History）

**布局原则**：工具条只放"筛选三件套 + 一个导出"，**不堆按钮**；列表是主角，每行只用**两行文本 + 行尾操作**；筛选态与数据态分层（筛选在上、结果在下，间距 16px）。空状态、无结果、加载中、错误四态必须有（AIM-10 完美数据盲视）。

```
┌────────────────────────────────────────────────────────────────────────────┐
│  字幕记录                                              [ 导出 ▾ ]          │
│  ─────────────────────────────────────────────────────────────────────────  │
│  [ 🔍 搜索原文或译文…        ]  [ 今天 ▾ ]  ☐ 仅已定稿                      │
│                                                                            │
│  14:02:11  ·  对方                                                        │
│  早晨的火车因大雨晚点十分钟。                                             │
│  The morning train was delayed by ten minutes.                            │
│  …                                                              [ 删除 ]   │
│  ────────────────────────────────────────────────────────────────────────  │
│  14:02:05  ·  对方                                                        │
│  今天开会先对齐三个点。                                                   │
│  Let's align on three points first.                                      │
│  …                                                              [ 删除 ]   │
└────────────────────────────────────────────────────────────────────────────┘
```

| 元素 | 组件 | 行为 |
|---|---|---|
| 搜索框 | `Input`（`startContent` 放 `Search` 图标） | 按原文/译文/说话人过滤（防抖 200ms）；**有 label 或 aria-label**（AIM-9） |
| 日期范围 | `Select` | 今天 / 近 7 天 / 自定义 |
| `仅已定稿` | `Checkbox` | 隐藏 partial 残句 |
| `导出 ▾` | `Dropdown` | 导出 TXT / Markdown / SRT / JSON |
| 时间戳 | 文本（`tabular-nums`） | 等宽；点击定位当时会话 |
| 说话人标签 | `Chip` | `对方` / `我方` |
| 句子行 | `Card`/行容器 | 点击展开显示原文 + 译文 + LCP/延迟指标（调试） |
| 行尾 `删除` | `Button`（`variant=light`, `isIconOnly`） | 移动端为滑动手势；桌面为行尾图标 + Tooltip（**不只 hover 才出现**，AIM-6） |
| `清空` | `Button`（`color=danger`） | 二次确认（`Modal`）；清空后 `VACUUM` |
| 空状态 | 组件空态 | `还没有字幕记录` + 提示；无结果：`没有匹配的记录` + `清空搜索` |
| 加载/错误 | `Spinner` / 错误条 | 读取 DB 失败 → 内联错误 + `重试`；**不静默** |

---


## 4. 悬浮字幕条（Overlay Window）—— 重点

### 4.1 整窗草图（独立无边框窗口）

**原则**：字幕窗只承载字幕——**没有标题栏、没有菜单**；控制条**悬停时才出现**（悬浮窗可穿透后仍可用全局热键解锁，避免 hover-only 不可达）。
视觉策略：字幕默认居左/居中由设置决定；**用文字描边/阴影保证可读**（不是加不透明底板）；背景透明度可调；没有新字幕时不闪烁、不呼吸。

```
┌──────────────────────────────────────────────────────────────┐
│                                                              │
│  早晨的火车因大雨晚点十分钟，所以我们决定步行到…▌            │
│  ───────────────────────────────────────────────             │
│  The morning train was delayed by ten minutes…               │
│                                                              │
└──────────────────────────────────────────────────────────────┘
     悬停时右上出现微型工具条（无边框、图标+Tooltip）：
     ┌────┬────┬────┬────┬────┬────┐
     │ A− │ A+ │置顶│穿透│设置│ ✕  │
     └────┴────┴────┴────┴────┴────┘
```

**为什么是这样**
| 决策 | 依据 |
|---|---|
| 无标题栏/无菜单 | 悬浮窗是"环境 UI"，任何 chrome 都是干扰；只留 hover 工具条 |
| 字幕字重/描边/阴影 | 视频底图不可控 → 必须**保证任何背景上的可读性**（WCAG 对比；描边 0–4px 可调） |
| 悬停工具条 | 出现即可见、可键盘聚焦（`focus-visible` 可见，AIM-1/6）；穿透模式下通过**全局热键**可达，不是唯一路径 |
| 不闪烁/不弹跳 | 高频更新文本禁止 layout 动画（会掉帧）；只用 opacity/color 过渡 ≤180ms |
| 置顶/穿透/字号三键 | 最高频操作，放最左；`设置`/`✕` 放最右（距离产生分组） |


### 4.2 元素逐项说明（Overlay）

| 元素 | 类型 | 行为 / 说明 |
|---|---|---|
| 字幕行（译文） | 文本 | 大字号（默认 28px 可调）；partial 末字后 `▌` 光标；新增/改动段用主色高亮 |
| 原文行（小号灰） | 文本 | 可配置隐藏（设置→字幕显示内容） |
| 字幕背景 | 容器 | 圆角+半透明背景（可调 20–100%）；文字描边阴影保证可读 |
| `A−` / `A+` | 按钮 | 字号减小/增大（每档 2px） |
| `置顶` | 按钮（toggle） | 始终置顶（默认开） |
| `穿透` | 按钮（toggle） | 鼠标穿透（点击穿透到下方会议软件）；开启后需通过托盘/热键解锁 |
| `设置` | 按钮 | 打开主窗设置（并聚焦"外观"Tab） |
| `✕` | 按钮 | 隐藏悬浮窗（主窗仍运行） |
| 窗口拖动 | 交互 | 悬浮窗可拖拽移动；位置记入 `settings.json` |
| 空闲置灰 | 状态 | 超过 N 秒无新句时字幕降至 40% 透明（可关） |

**智能行为**：
- 全局热键 `Ctrl+Shift+L` 显示/隐藏；`Ctrl+Shift+T` 开始/停止。
- 悬浮窗与主窗**共享同一 `Subtitle` 事件流**，改语言/改样式即时反映。
- 多条字幕时只保留最近 1–3 条（设置可调），保持可读性。
- **字幕字符渲染参数全部可自定义**（见 §2.6 外观）：字体、字号、字重、字间距、行高、对齐、描边、阴影、背景、大小写/全半角；修改后 100ms 内应用到悬浮窗。

**"字幕渲染"数据流**：`subtitle-core emit(Subtitle) → 前端 store(subtitles) → OverlayBar 组件渲染 → CSS 变量绑定外观设置（hover 工具条改字号时直接写 store + 持久化）`。

---

## 5. 托盘与通知（桌面）

| 元素 | 行为 |
|---|---|
| 托盘图标 | 左键切换主窗显示；右键菜单 |
| 右键菜单项 | `开始/停止字幕`、`显示悬浮窗`、`暂停`、`设置`、`退出` |
| 系统通知 | 关键事件：模型加载失败、权限被拒、会议中段错误（可关闭） |
| 托盘角标 | 运行中显示绿点（可选） |

---

## 6. 首次启动引导（Onboarding）

```
┌ 欢迎使用 ─────────────────────────────────────────────────┐
│  让你听懂每一句                                           │
│                                                           │
│  1  目标语言   [ 中文 ▾ ]                                 │
│  2  下载模型   □ 翻译模型 1.13 GB    [ 下载 ]             │
│                □ 语言包 35 MiB       [ 下载 ]             │
│  3  音源       [ 系统输出音频 ▾ ]                         │
│  ─────────────────────────────────────────────────────── │
│                                  [ 跳过 ]  [ 完成并开始 ]  │
└───────────────────────────────────────────────────────────┘
```

> 引导纪律：**三步、一屏、不翻页**（能一屏展示就不要多步向导）；每步一个动作 + 一个控件；`完成并开始` 是唯一主按钮；**每步都有说明性的 helper 文案**（如"约 1.13 GB，下载后离线可用"）；`跳过` 永远可用，缺模型时在主窗内联提示，不卡死。

| 元素 | 行为 |
|---|---|
| 目标语言 | 写入 settings |
| 模型下载 | Progress + 速度/剩余时间；支持 HF 直链 + 镜像回退；完成校验 SHA256 |
| 语言包下载 | tinyasr 按需包 |
| 音源 | 快速选择 |
| `跳过引导` | 进入系统，缺模型时主窗提示引导下载 |
| `完成并开始` | 关闭引导、启动字幕 |

---

## 7. 全局组件与状态规范

### 7.1 按钮（HeroUI `Button` 变体）

HeroUI 的 `Button` 用 `color`（`default/primary/secondary/success/warning/danger`）+ `variant`（`solid/bordered/light/flat/faded/ghost/shadow`）+ `size`（`sm/md/lg`）+ `isIconOnly`。

| 语义 | HeroUI 写法 | 使用处 |
|---|---|---|
| 主按钮 | `color="primary" variant="solid"` | 开始、保存、确认（每屏至多 1 个） |
| 次要 | `color="default" variant="bordered"` | 次要动作、对话框取消、工具栏 |
| 图标按钮 | `variant="light" isIconOnly` | 悬浮工具栏（A−/A+/置顶/穿透/设置/✕） |
| 危险 | `color="danger" variant="flat"` | 停止、清空、删除（需二次确认） |
| 尺寸 | `size="sm"/"md"/"lg"` | 悬浮条全部 `isIconOnly` |

> 对照：shadcn 的 `default/secondary/outline/ghost/destructive` → HeroUI 的 `primary solid / default bordered / bordered / light / danger flat`。

### 7.2 状态徽标（HeroUI `Chip` 语义色）

| 状态 | HeroUI `Chip color` | 文案 |
|---|---|---|
| 运行中 | `success` | `运行中` |
| 加载中 | `primary` | `加载中…` |
| 暂停 | `warning` | `已暂停` |
| 停止 | `default` | `待机` |
| 错误 | `danger` | `错误` + Tooltip 说明 |

### 7.3 Toast / 错误处理

- 成功：`目标语言已切换`、`模型已加载`、`术语表已保存`。
- 警告：`detected GPU but fallback to CPU`、`静音端点较长`。
- 错误：`模型校验失败（SHA256 不匹配）`、`输出音频权限被拒（macOS 需录屏权限）`、`Vulkan 后端不可用，已降级 CPU`——均带「重试 / 打开设置 / 查看日志」。

### 7.4 空状态

| 场景 | 空状态文案 | 行动 |
|---|---|---|
| 无字幕 | `还没开始监听，点击开始显示实时字幕` | 主按钮 `开始` |
| 无历史 | `字幕记录会出现在这里` | — |
| 无模型 | `尚未下载翻译模型（1.13 GB）` | `去下载` |
| 未配云端 | `未配置云端 API（或使用本地 GGUF）` | `去设置` |
| 无语言包 | `未下载 tinyasr 语言包` | `选择语言并下载` |

### 7.5 无障碍与键盘

| 快捷键 | 动作 |
|---|---|
| `Ctrl+Shift+T` | 开始/停止字幕 |
| `Ctrl+Shift+L` | 显示/隐藏悬浮窗 |
| `Ctrl+Shift+P` | 暂停/继续 |
| `Ctrl+,` | 打开设置 |
| `Ctrl+1/2/3` | 切页 |
| `Esc` | 关闭 Dialog / 取消编辑 |
| `Tab` / `Shift+Tab` | 焦点循环；所有控件有可见焦点环 |

---

## 8. Android 端差异

| 项 | Android 方案 |
|---|---|
| 主窗 | Tauri v2 移动端（同一 React 前端，响应式布局 → 单列 + 底部导航） |
| 导航 | 底部 Tab：`实时` / `记录` / `设置` |
| 悬浮窗 | 系统悬浮窗（`SYSTEM_ALERT_WINDOW` 授权），简化为单条字幕 + 拖动 + 关闭 |
| 采集 | **两路**：输出音频（`AudioPlaybackCapture`，不可用时降级外放回采）+ **麦克风**（`AudioRecord`，用于“你说我翻译”我方字幕），可同时开启 |
| 权限引导 | 首次进入显示权限清单（录音/悬浮窗/通知），逐项引导授权 |
| 保活 | 前台服务 + 常驻通知（通知内可 `停止` / `暂停`） |
| 记忆 | 电量/内存提示：仅会议中加载模型，空闲卸载 |
| 降级提示 | 若设备无 Vulkan → 自动 CPU；若系统 ASR 被拒 → tinyasr 兜底 |

---

## 9. 视觉规范（**不自定义 token，使用 HeroUI 默认主题**）

**不做自定义色板/圆角/字体 token**。全部使用 HeroUI 默认主题（`@heroui/styles` 的 OKLCH 变量 + 组件默认尺寸）：

| 用途 | 取值方式 |
|---|---|
| 背景 / 面板 / 描边 | HeroUI 默认表面色（`background` / `content1~4` / `divider`），不覆盖 |
| 主色 / 成功 / 警告 / 错误 | HeroUI 语义色（`primary` / `success` / `warning` / `danger`），直接用组件 `color` 属性 |
| 圆角 | HeroUI 组件默认 `radius`（`sm/md/lg`），不自定 |
| 字体（UI） | 系统默认无衬线，不改 |
| 字体（字幕字符） | **用户设置项**（§2.6，默认 `Noto Sans CJK`），仅作用于字幕文本 |
| 动效时长 | HeroUI 默认；字幕更新淡入 120–180ms |

**允许的局部覆盖（仅限字幕字符外观）**：字体 / 字号 / 字重 / 字间距 / 行高 / 对齐 / 描边 / 阴影 / 背景 / 大小写全半角 / 显示条数 —— 通过**内联样式**实现，集中在 `SubtitleCharStyle`；不写进全局 `:root`，不新增全局 token，不得用于 UI 控件。

> ⛔ 再强调：除上述字幕字符外观外，**禁止任何自定义样式/颜色/token**；所有 UI 一律 HeroUI 原生组件的默认样式（详见 §0.3 硬性约定）。

---

## 10. Tauri v2 + React + HeroUI 工程结构

### 10.0 官方模板路线（先按此起项目，**全部最新版本**）

1. **HeroUI 官方模板（Vite）**：`npx heroui-cli init -t vite`（或 `heroui init` → 选 Vite）→ 生成 **Vite + React + TS + HeroUI v3.2.9 + Tailwind v4.1**。官方 CLI 模板列表含 `Vite / React Router / App / Pages`，选 `Vite`。
2. **挂 Tauri v2**：`npm create tauri-app@latest` → 选 **use existing frontend** 指向该 Vite 项目（或在现有 Vite 项目里 `npx tauri init`）。`create-tauri-app` 官方模板含 React/Vue/Svelte/Solid/Angular/Preact/Yew/Leptos/Sycamore，**不含 HeroUI**（HeroUI 是前端库，叠加在框架之上）。
3. **pnpm 用户**：`.npmrc` 加 `public-hoist-pattern[]=*@heroui/*` 再 `pnpm install`。
4. 开发/构建：`npm run tauri dev` / `npm run tauri build`。
5. 社区现成参考（可选，非官方，**版本偏旧需升级**）：`hairyf/starter-tauri`（Vite + React + HeroUI v2 + Tauri v2 预配置）。

**版本基线（2026-12-31 最新稳定，详见下方 `package.json` 依赖表）**：Tauri 2.12.x、React 19.3.x、Vite 8.4.x、HeroUI 3.2.9、Tailwind 4.1.x、zustand 5.1.x、lucide-react 最新、`motion` 15.x（替代旧 framer-motion）。

**v3 关键配置**（Tailwind v4 + Vite 8）：

```ts
// vite.config.ts —— 用 @tailwindcss/vite 插件
import tailwindcss from "@tailwindcss/vite";
export default defineConfig({ plugins: [react(), tailwindcss()] });
```

```css
/* app.css */
@import "tailwindcss";
@import "@heroui/styles";   /* HeroUI v3 样式/OKLCH 主题变量 */
```

```tsx
// main.tsx —— 必须包 Provider
import { HeroUIProvider } from "@heroui/react";
createRoot(el).render(
  <HeroUIProvider>
    <App />
  </HeroUIProvider>
);
```

**package.json（关键依赖，全部 latest）**：

| 类别 | 包 | 版本 |
|---|---|---|
| UI | `@heroui/react` · `@heroui/styles` | 3.2.9 |
| 框架 | `react` · `react-dom` | 19.3.1 |
| 构建 | `vite` · `@vitejs/plugin-react` | 8.4.6 / 最新 |
| 样式 | `tailwindcss` · `@tailwindcss/vite` · `tailwind-variants` | 4.1.x / 最新 / 4.1 |
| 状态 | `zustand` | 5.1.1 |
| 图标 | `lucide-react` | 最新 |
| 动效 | `motion` | 15.x |
| 路由(可选) | `react-router` | 8.5.5 |
| 类型 | `typescript` · `@types/react` | 5.x · 19.3.4 |
| Tauri | `@tauri-apps/api` · `@tauri-apps/cli` | 2.12.x |
| Rust | `tauri` / `tauri-build` | 2.12.5 / 最新 |

> 若为 HeroUI **v2**（旧版单体包 + Tailwind 插件），需降级并改为 `heroui()` 插件 + `tailwind.config.js` `content: ["./node_modules/@heroui/theme/dist/**/*.{js,ts,jsx,tsx}"]`；本文与最新 CLI 默认按 **v3.2.9**。

### 10.1 工程目录

```
apps/desktop/
├── src-tauri/                    # Rust 壳
│   ├── src/
│   │   ├── main.rs
│   │   └── commands.rs           # #[tauri::command] 暴露给前端的命令
│   ├── tauri.conf.json           # 两个窗口：main + overlay
│   └── capabilities/             # 权限（core:window, event, shell）
├── src/                          # React + TS 前端
│   ├── pages/
│   │   ├── Live.tsx              # 实时字幕（页面 A）
│   │   ├── History.tsx           # 字幕记录（页面 C）
│   │   └── Settings.tsx          # 设置（页面 B）
│   ├── components/
│   │   ├── ui/                   # HeroUI 封装（Button/Select/Modal/Table... 按需包装）
│   │   ├── subtitle/             # SubtitleLine / OverlayBar / SourceBar / ModelTable
│   │   └── layout/               # Sidebar / Topbar / StatusChip
│   ├── stores/                   # Zustand / Redux Toolkit / Context：engine、subtitles、settings
│   ├── ipc.ts                    # invoke 封装 + listen("subtitle") 事件桥
│   ├── providers.tsx             # HeroUIProvider + 全局 Toast
│   └── i18n/                     # 文案表
└── package.json                  # react 19.3 / @heroui/react + @heroui/styles 3.2.9 / tailwindcss 4.1 / vite 8.4
```

**关键版本对齐提醒**：
- `@heroui/react` / `@heroui/styles` 必须同版本；`react-aria-components` 与 `react-aria` 用 `overrides` 固定到 HeroUI 要求的匹配版本（v3.2.9 → `react-aria-components@1.23.0`、`react-aria@3.54.0`）；
- `react` 与 `react-dom` 同版本；`@types/react`/`@types/react-dom` 与 React 大版本一致；
- Tailwind 用 v4 + `@tailwindcss/vite`（不要用旧 `tailwind.config.js` postcss 方式）；
- 所有包安装时用 `latest` 后，**统一跑 `npm outdated` / `pnpm outdated` 复核**，锁定到 lockfile。

> 状态管理建议：**Zustand**（轻、无样板，适合 `subtitles` 高频追加）；事件层用 `ipc.ts` 单点封装 `invoke` + `listen`，React 侧订阅后写入 store。
> 注意：**悬浮字幕条（OverlayBar）不要用重型 HeroUI 组件树**——高频更新文本用纯 `div` + CSS 变量（字体/字号/描边/阴影），HeroUI 仅用于交互控件（按钮/Tooltip）。

**前端 → Rust**（`invoke` 命令清单）：

| 命令 | 说明 |
|---|---|
| `start_capture(cfg)` / `stop_capture()` | 启动/停止采集与流水线 |
| `pause()` / `resume()` | 暂停/继续 |
| `set_target_lang(lang)` / `set_source_lang(lang)` | 切换语言 |
| `get_detected_lang()` / `ensure_lang_pack(lang)` | 读取 tinylid 识别到的语种 / 自动下载缺失语言包 |
| `load_model(path)` / `unload_model()` | 模型加载/卸载 |
| `list_models()` / `activate_model(id)` | 列出模型库 / 切换当前模型（本地或云端） |
| `import_model(path)` | 导入本地 .gguf（校验魔数/SHA） |
| `download_model(kind, id)` / `pause_download(id)` | 下载模型/语言包（断点续传、进度事件） |
| `delete_model(id)` | 删除本地模型缓存 |
| `get_providers()` / `save_provider(cfg)` | 云端 API 提供商配置（Base URL/Key/模型） |
| `test_connection(provider)` | 测试云端连通性（最小请求 + RTT） |
| `get_metrics()` | 延迟、LCP、命中率、显存 |
| `export_subtitles(format)` | 导出 |
| `get_settings()` / `save_settings(cfg)` | 读取/保存配置 |
| `show_overlay()` / `hide_overlay()` / `set_click_through(b)` | 悬浮窗控制 |

**Rust → 前端**（事件频道）：

| 事件 | payload |
|---|---|
| `subtitle` | `{utterance_id, source, text, is_final, speaker, lcp}` |
| `engine_status` | `{state, backend, vram_mb}` |
| `audio_level` | `{level: 0..1}` |
| `model_progress` | `{kind, id, progress, speed}` |
| `provider_status` | `{provider, state, rtt_ms}` |
| `detected_lang` | `{lang, confidence, pack_available}` |
| `toast` | `{level, title, message}` |

**两窗口配置要点（`tauri.conf.json`）**：
- `main`：常规窗口，默认 1200×800，可最小化到托盘。
- `overlay`：`"transparent": true, "decorations": false, "alwaysOnTop": true, "skipTaskbar": true, "width": 900, "height": 140`；点击穿透用 `set_ignore_cursor_events(true)`；位置持久化。

---

## 11. 组件清单（HeroUI 映射）

| 场景 | HeroUI 组件 |
|---|---|
| 按钮/图标按钮 | `Button`（`color` + `variant` + `size` + `isIconOnly`，见 §7.1） |
| 下拉 | `Select` / `Dropdown`（`DropdownMenu`） |
| 开关/多选 | `Switch` / `Checkbox`（模型库多选、采集模式） |
| 模型库表格 | `Table`（`TableHeader/TableBody/TableRow/TableCell`：状态 Chip + Progress + 行操作；**仅用组件默认样式**） |
| 文件拖拽 | 用 HeroUI `Card`/`Surface` 包裹的浏览器原生 drop 事件（无内置 Dropzone）；不使用自定样式 |
| 滑块 | `Slider` |
| 页签 | `Tabs` |
| 弹窗/抽屉 | `Modal` / `Drawer` |
| 卡片/分组 | `Card` / `Divider` |
| 徽标/标签 | `Chip`（语义色见 §7.2） |
| 提示 | `Tooltip` / `Toast`（HeroUI v3 `toast` 或 Sonner） |
| 进度 | `Progress` |
| 输入 | `Input` / `Textarea` |
| 折叠 | `Accordion`（Collapsible） |
| 快捷键 | `Kbd`（HeroUI 无内置，用纯语义标签渲染，不加自定义样式） |
| 图标 | `lucide-react` |

---

## 12. 后端数据层（本地数据库设计，参考 Orca 选型）

> 参考 **Orca（yuxino/Mimi、stablyai/orca）** 的做法：本地优先（local-first），**SQLite 作为唯一的本地数据库**，不引入独立数据库服务；前端只通过 Rust 命令/事件读写，**不直连数据库**。Orca 在 Electron 主进程里用 **`node:sqlite`（`DatabaseSync`）** 同步接口 + 语句缓存；Rust 侧对应方案按下表选型。

### 12.1 选型

| 方案 | 说明 | 结论 |
|---|---|---|
| **`rusqlite`（推荐）** | 同步、贴近 SQLite C API、生态最成熟；适合本地单进程、数据量小（字幕日志/设置/模型清单） | ✅ **默认选此** |
| `tauri-plugin-sql` | Tauri 官方插件，前端 `Database.load("sqlite:app.db")` 直接 SQL | ⚠️ 可做但会绕过 Rust 业务层；本项目核心在 Rust → **不推荐**（除非纯前端读写） |
| `sqlx` | 异步、编译期校验、支持多数据库 | 可选（需要 async + 连接池时） |
| `diesel` | ORM、迁移能力强 | 偏重；本地小库没必要 |
| **SQLite 文件** | 单文件 `%APPDATA%/<app>/data/app.db`（Win）/ `~/Library/Application Support/<app>/data/`（mac）/ `filesDir/data/`（Android） | ✅ 三端统一 |
| 加密 | 敏感列（API Key）用 **系统钥匙串 `keyring`**（Win Credential / macOS Keychain / Android Keystore），**不写明文进 DB**；可选 SQLCipher | ✅ 钥匙串 |
| 向量/全文检索 | 字幕历史搜索用 SQLite **FTS5**（内置）；不需要向量库 | ✅ FTS5 |

**为什么不用 MySQL/PostgreSQL/云数据库**：这是本地桌面/手机工具，单用户、数据量小（一天约几千~几万句字幕，SQLite 轻松承载）、需离线可用、零运维——SQLite 单文件最合适；不引入服务器。

### 12.2 表结构（最小可用集）

```sql
-- 会话（一次会议/一次监听）
CREATE TABLE sessions (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  started_at    INTEGER NOT NULL,          -- unix ms
  ended_at      INTEGER,
  title         TEXT,                      -- 自动: "Zoom 会议 2026-12-31 14:00"
  engine        TEXT,                      -- 'local:hy-mt3-q4' | 'cloud:openai'
  model_id      TEXT,
  target_lang   TEXT NOT NULL,
  audio_source  TEXT                       -- 'output:zoom' | 'mic' | 'capture'
);

-- 字幕记录（核心表）
CREATE TABLE subtitles (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  session_id    INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  utterance_id  INTEGER NOT NULL,          -- 句级 ID（修订链）
  speaker       TEXT NOT NULL,             -- 'their' | 'mine'
  source_text   TEXT,                      -- ASR 原文
  translated_text TEXT NOT NULL,           -- 译文（最终版）
  is_final      INTEGER NOT NULL DEFAULT 0,-- 0=进行中 1=已定稿
  lang          TEXT,                      -- tinylid 识别语种
  lcp           REAL,                      -- 前缀保留率（调优指标）
  latency_ms    INTEGER,                   -- 单次翻译耗时
  created_at    INTEGER NOT NULL
);
CREATE INDEX idx_subtitles_session ON subtitles(session_id, utterance_id);
CREATE INDEX idx_subtitles_time ON subtitles(created_at);

-- 设置（单行或 key-value）
CREATE TABLE settings (
  key TEXT PRIMARY KEY, value TEXT NOT NULL, updated_at INTEGER
);

-- 模型库（本地已下载的模型/语言包）
CREATE TABLE models (
  id            TEXT PRIMARY KEY,          -- 'hy-mt3-streamrevise-q4_k_m'
  kind          TEXT NOT NULL,             -- 'mt' | 'asr' | 'langpack'
  path          TEXT NOT NULL,             -- 本地文件路径
  size_bytes    INTEGER,
  sha256        TEXT,
  downloaded_at INTEGER,
  is_active     INTEGER DEFAULT 0          -- 当前激活
);

-- 云端提供商（Key 不入库，只存引用）
CREATE TABLE providers (
  id          TEXT PRIMARY KEY,            -- 'openai' | 'openrouter' | 'siliconflow'
  base_url    TEXT NOT NULL,
  model       TEXT,
  key_ref     TEXT NOT NULL,               -- keyring 里的条目名（非 Key 本身）
  is_active   INTEGER DEFAULT 0
);

-- 术语表（可选）
CREATE TABLE terms ( id INTEGER PRIMARY KEY, src TEXT NOT NULL, dst TEXT NOT NULL );

-- 全文检索
CREATE VIRTUAL TABLE subtitles_fts USING fts5(
  source_text, translated_text, content='subtitles', content_rowid='id'
);
```

### 12.3 读写路径与并发

```
UI  (React/zustand)
   │ invoke() / listen("subtitle")
   ▼
Rust commands (src-tauri/src/commands.rs)
   ▼
subtitle-core ──(写入缓冲, 批量 200ms/50 条)──► rusqlite (WAL 模式)
                                   ▲
                    写入队列线程（单写者） + 读取用连接
```

- **SQLite 模式**：`PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;`（并发读 + 单写者，足够）。
- **写入异步**：字幕粒度高（每秒几次），由 `subtitle-core` 的事件循环**批量落库**（如每 200ms 或 50 条 flush 一次），不阻塞 UI/翻译热路径。
- **进行中/已定稿**：`is_final=0` 的行会被同 `utterance_id` 的后续更新 **UPDATE 覆盖**；`is_final=1` 后不再改。
- **清理**：`sessions.ended_at` 后按策略保留 N 天；`清空` 对应 `DELETE` + `VACUUM`；字号/颜色等**用户设置**也落 `settings` 表（而非自定 token——样式是用户数据不是设计系统）。
- **崩溃恢复**：WAL + 事务；启动时把未 `ended_at` 的 session 归为"上次异常"（Orca 也做**重启降级/状态未确认**的同类处理）。
- **迁移**：`rusqlite` migrations（`PRAGMA user_version` 或 `refinery`）；版本升级自动执行。

### 12.4 与 Orca 的对照

| Orca 做法 | 本项目对应 |
|---|---|
| Electron 主进程 `node:sqlite (DatabaseSync)` 同步接口 + 语句缓存（`src/main/sqlite/sync-database.ts`） | `src-tauri` 用 **`rusqlite`** + 语句缓存；逻辑同构 |
| SQLite 存会话/记录/设置 | 同上（见 §12.2） |
| 重启后落盘历史**降级为"未确认"**，等活体事件确认 | 启动时收尾上次 `session`，未完成句标 `is_final=0` 被丢弃/归档 |
| 去群聊化的状态机 + 邮箱协议 | 本项目用 `subtitle-core` 的 `RevisionChain` 状态机（§4.6 架构文档） |
| 凭据不写明文（由 Host 侧管理） | 云端 `API Key` 走系统钥匙串，`providers.key_ref` 只存条目名 |
| 原生 WebView 不直连数据库 | 前端只 `invoke()`，DB 访问全部在 Rust |

> **结论**：数据库 = **SQLite（`rusqlite`，WAL）** 单文件，**本地优先**；`settings` 表存用户偏好（含字幕字符外观），`keyring` 存 Key；查询用 FTS5；不需要任何云数据库。若未来做"多设备同步/团队共享"再考虑远端同步层（本地仍是 SQLite 主库，远端做增量同步）——不在本期范围。

---

## 14. 工程设计与依赖设计（Tauri v2 组合技术全览，2026-12-31 最新版）

> 本章 = 搭建 EchoSub 时的**技术拼图清单**：架构分层、状态与数据流、异步模型、序列化、插件选型、托盘、**Windows / macOS / Android 三端原生集成**、数据库与数据访问层、交互/快捷键、依赖矩阵与版本锁定。**版本号取 2026-12-31 最新稳定**（Tauri 已到 **2.13.1**）。

### 14.1 版本基线（已核实的官方最新，2026-12-31）

| 包 | 最新版 | 说明 |
|---|---|---|
| `tauri` | **2.13.1**（Dec 12, 2026） | 核心运行时 |
| `tauri-cli` / `@tauri-apps/cli` | **2.13.1** | 脚手架/构建 |
| `@tauri-apps/api` | **2.13.0** | JS API |
| `tauri-runtime-wry` | **2.14.0** | WebView 运行时 |
| `wry` / `tao` | 0.58.2 / 0.38.0 | WebView / 窗口 |
| `tauri-bundler` / `tauri-build` | 2.11.1 / 2.8.1 | 打包 / 构建脚本 |
| `tauri-plugin-sql` | **2.7.0**（Nov 30, 2026；升级 sqlx 0.9，修 CVE-2026-119375；MSRV 1.94） | 官方 SQL 插件（可选） |
| `tauri-plugin-single-instance` | **2.4.3** | 单实例（Win/macOS/Android） |
| `tauri-plugin-global-shortcut` | 2.4.1 | 全局热键（桌面） |
| `tauri-plugin-autostart` | 2.7.0 | 开机自启 |
| `tauri-plugin-deep-link` | 2.6.3 | 自定义 URL scheme |
| `tauri-plugin-dialog` / `fs` | 2.9.0 / 2.8.0 | 原生文件对话框 / 文件系统 |
| `tauri-plugin-clipboard-manager` | 2.5.0 | 剪贴板 |
| `tauri-plugin-notification` | 最新 2.x | 系统通知 |
| `tauri-plugin-http` | 最新 2.x | Rust 侧 HTTP（云端 API 用） |
| `tauri-plugin-mcp-bridge`（社区） | 0.9.x | 开发期 AI 自动化桥（见 §14.9） |
| `tauri-plugin-log` | 最新 2.x | 日志（Windows/macOS 落盘，配合崩溃诊断） |
| 打包：NSIS / MSI（WiX） / WebView2 引导 | Tauri bundler 2.11.1 | Windows 安装包形态（NSIS 带 webview2 引导） |
| Rust 工具链 | **≥ 1.94**（受 tauri-plugin-sql 2.7 MSRV 约束） | `rustup update` 对齐 |

> ⚠️ 注意：**Tauri 核心已升到 2.13.x** —— 文档前几章写的 2.12.x 属上一轮基线，**以本节为准**；`tauri-plugin-sql` 要求 Rust **1.94+**。

### 14.2 架构分层（Rust 侧 + 前端）

```
┌──────────────────────────── 前端（React 19 + HeroUI v3）────────────────────────────┐
│  pages/{Live,History,Settings}  ─  components/{subtitle,layout}                     │
│  stores/（zustand 5）  ─  lib/ipc.ts（invoke + listen）  ─  i18n/                   │
└───────────────▲───────────────────────────────────┬────────────────────────────────┘
       事件（Rust→前端）                      命令（前端→Rust）
                │                                   ▼
┌──────────────────────────── Tauri 壳（src-tauri）───────────────────────────────────┐
│  lib.rs（builder：plugins / manage(AppState) / invoke_handler / 窗口事件）           │
│  commands.rs（#[tauri::command] async）  ─  events.rs（emit/Channel）               │
│  state.rs（AppState：Arc<Runtime> + DB + 配置）                                     │
└───────────────▲───────────────────────────────────┬────────────────────────────────┘
                │ 需要“让前端看进度/流式回传”时用 Channel<T>
┌──────────────────────────── 业务核心（crates/，与 Tauri 无关）──────────────────────┐
│ subtitle-core（编排 + 修订链状态机）                                                 │
│ subtitle-audio（采集/重采样/VAD）  subtitle-asr（tinyasr/Qwen3）                       │
│ subtitle-mt（llama.cpp / 云端 API）  subtitle-protocol（serde 事件模型）              │
│ db（rusqlite 访问层）  config（settings 读写）                                         │
└─────────────────────────────────────────────────────────────────────────────────────┘
```

**单向依赖铁律**：`前端 → 命令 → core →（无反向）`；**core 不依赖 Tauri**（可被 Android/CLI/测试复用）；**前端不直连 DB**（DB 访问只在 Rust 的 `db` 模块）。

### 14.3 状态管理（Rust 侧）

| 对象 | 类型 | 用法 |
|---|---|---|
| `AppState` | `tauri::State<Arc<AppState>>`，用 `app.manage()` 注册 | 持有 `Runtime`、`Db`、`Config`、`metrics` |
| 运行时句柄 | `Arc<tokio::sync::RwLock<Option<RuntimeHandle>>>` | 启停字幕时替换；读写用 `RwLock`（读多写少） |
| 事件总线 | `tokio::sync::broadcast::Sender<AppEvent>` | 内部通知；到前端再 `app.emit("subtitle", ..)` |
| 指标 | `AtomicU32` / `Arc<RwLock<Metrics>>` | 延迟、LCP、命中率，避免锁竞争用原子 |
| 取消令牌 | `tokio_util::sync::CancellationToken` | 停止字幕时优雅取消流水线任务 |

**命令写法规范**：`#[tauri::command] async fn cmd(state: tauri::State<'_, Arc<AppState>>, payload: Cmd) -> Result<Reply, String>` ——
- 状态用 `State<Arc<AppState>>`（**不要**在命令里 `Mutex` 长时间持锁）；
- 返回 `Result<T, E>`，`E` 用 `serde` 可序列化的错误枚举（`ApiError`）；
- 长任务：命令立即返回 `task_id`，进度用 `Channel<Progress>` 返回（见 §14.5）。

### 14.4 交互方式（前端 ↔ Rust）

| 方式 | 何时用 | 说明 |
|---|---|---|
| **`invoke` 命令**（请求/响应） | 一次性操作：开始/停止、切换语言、读设置 | 返回 `Promise`；错误走 `Result` 的 `Err` |
| **`emit` 事件**（Rust → 前端，全局） | 广播：`subtitle`、`engine_status`、`audio_level`、`toast` | 前端 `listen("subtitle", cb)`；高频注意节流 |
| **`Channel<T>`**（有序、带背压的流） | 单次任务进度：模型下载、加载 | `invoke("download_model", { channel })`，Rust 端 `channel.send(x)?`；比事件更省心且天然有序 |
| **`webview.eval()`** | 紧急/兜底（不推荐） | 仅用于调试 |

> 结论：**命令/事件为主 + Channel 做进度流**。不要用 `eval` 驱动业务逻辑。

### 14.5 异步模型（tokio + Tauri 运行时）

```
主事件循环：Tauri builder 起 runtime
   ├─ 采集线程（阻塞/OS 线程）──mpsc<T>──▶ async 管道任务（tokio::spawn）
   │                                          ├─ VAD/ASR（CPU 密集 ⇒ spawn_blocking）
   │                                          ├─ 翻译（llama.cpp 阻塞调用 ⇒ spawn_blocking）
   │                                          └─ 事件发射（emit / Channel.send）
   └─ 落库任务（批量 flush：200ms 或 50 条）→ rusqlite（专用线程/单写连接）
```

| 原则 | 做法 |
|---|---|
| 不阻塞主线程 | CPU 密集（ASR/翻译）用 `tokio::task::spawn_blocking`；不要直接在 async 里跑 llama.cpp |
| 采集与处理解耦 | OS 回调线程 → `mpsc`（bounded，满了就丢旧帧防积压）→ 异步任务 |
| 背压 | 用 bounded channel；字幕高频更新做 150–250ms 防抖后再发事件 |
| 取消 | `CancellationToken`：停止时 cancel → 各任务检查 → 释放模型 |
| 超时 | 云端 API 请求 `tokio::time::timeout`（建议 10s）；失败重试 1 次 |
| 阻塞 IO | 所有文件/网络/DB 操作都放进 `spawn_blocking` 或专用线程 |

### 14.6 序列化约定（serde）

- **前后端统一用 camelCase**：`#[serde(rename_all = "camelCase")]`；Rust 结构体字段 `snake_case`，TS 侧 `camelCase`。
- **契约集中在 `subtitle-protocol`**：`Subtitle { utterance_id, source, text, is_final, speaker, lcp }` 等 struct；前端用 `types.ts` 镜像（可加 `ts-rs`/`specta` 自动生成）。
- 时间：统一 **unix ms (`i64`)**；`Option<T>` 的字段可缺省，TS 侧标 `?`。
- 错误：`#[derive(Serialize)] enum ApiError { NotFound, Permission(String), Io(String) }` → 前端拿到的就是可判别的对象。
- 事件 payload 只传必要字段（`subtitle` 不含整段历史），避免大 JSON 序列化开销。
- 可选自动类型生成：**`specta` + `tauri-specta`**（生成 TS 类型与 invoke 封装）或 `ts-rs`。

### 14.7 插件选型（Tauri v2，全部 2.x 最新）

| 能力 | 插件 | 用在哪 | 备注 |
|---|---|---|---|
| **托盘** | `tauri-plugin-tray`（或内置 `tray-icon` feature） | 桌面：托盘图标、右键菜单、点击切主窗 | 需图标资源；菜单项见 §5 |
| **单实例** | `tauri-plugin-single-instance` 2.4.3 | 三端：重复启动聚焦已有窗口 | 回调里 `app.get_webview_window("main").set_focus()` |
| **全局热键** | `tauri-plugin-global-shortcut` 2.4.1 | `Ctrl/Cmd+Shift+L` 显示悬浮窗等 | 悬浮窗穿透时唯一可达路径 |
| **开机自启** | `tauri-plugin-autostart` 2.7.0 | 桌面 | 设置页「开机启动」 |
| **深链/唤起** | `tauri-plugin-deep-link` 2.6.3 | 从浏览器/通知唤起 + 带参数 | `echosub://...` |
| **文件对话框** | `tauri-plugin-dialog` 2.9.0 | 导入 `.gguf`、选择导出目录 | 前端 `@tauri-apps/plugin-dialog` |
| **文件系统** | `tauri-plugin-fs` 2.8.0 | 读写模型文件、导出字幕 | 权限 scope 要收紧 |
| **通知** | `tauri-plugin-notification` | 模型加载失败/权限被拒 | 桌面 + Android |
| **剪贴板** | `tauri-plugin-clipboard-manager` 2.5.0 | 复制选中字幕 | — |
| **HTTP** | `tauri-plugin-http` | 云端 API（Rust 侧） | 也可用 `reqwest`；走插件便于统一 scope/超时 |
| **SQL（可选）** | `tauri-plugin-sql` 2.7.0（feature `sqlite`） | 若要从**前端**直接查库 | 本项目建议 **Rust `rusqlite`**（§12）；此插件作为备选 |
| **MCP 调试** | 社区 `tauri-plugin-mcp-bridge` 0.9.x | 开发期让 AI 操作运行中应用 | 仅 `#[cfg(debug_assertions)]` 注册 |
| **日志** | `tauri-plugin-log`（最新 2.x） | 三端日志落盘/滚动 | Windows `%LOCALAPPDATA%\EchoSub\logs` |
| **窗口状态** | `tauri-plugin-window-state`（最新） | 记住主窗/悬浮窗位置尺寸 | 多屏切换要换 `scale_factor` |

**权限（capabilities）**：每个插件都要在 `src-tauri/capabilities/default.json` 里授权（如 `core:window:default`、`global-shortcut:allow-register`、`dialog:allow-open`）；**最小权限原则**，生产包不要开 dev 能力。

### 14.8 托盘（Tray）细节

| 项 | 做法 |
|---|---|
| 图标 | `TrayIconBuilder::with_id("tray").icon(app.default_window_icon())`；macOS 用模板图标（template image） |
| 菜单 | `MenuBuilder`：`开始/停止字幕` · `显示悬浮窗` · `暂停` · `分隔` · `设置` · `退出` |
| 事件 | `on_menu_event` 按 `event.id()` 分发；`on_tray_icon_event` 左键切主窗 |
| 生命周期 | 关窗不退出：`main` 窗口 `on_window_event` 的 `CloseRequested` 里 `api.prevent_close()` 改为 `hide()` |
| 状态同步 | 托盘菜单项用 `CheckMenuItem` 反映「字幕运行中」勾选态；状态变更时 `item.set_checked(...)` |

### 14.9 Windows 原生集成

| 能力 | 做法 |
|---|---|
| **运行时** | WebView2（Win10 1809+ / Win11 自带；安装包可用 Tauri bundler 的 `webviewInstallMode` 兜底：`embedBootstrapper` 或 `offlineInstaller`） |
| **托盘** | `TrayIconBuilder`（Windows 支持左键点击事件、右键菜单）；`on_tray_icon_event` 处理左键切主窗；菜单含 `开始/停止字幕`、`显示悬浮窗`、`暂停`、`设置`、`退出`；任务栏/托盘图标用 `.ico`（多尺寸 16/24/32/48/256） |
| **通知** | `tauri-plugin-notification`（走 Windows Toast，需要 AppUserModelID；bundle 标识符即 `com.echosub.app`，安装后 toast 才能正常弹出）|
| **全局热键** | `tauri-plugin-global-shortcut`：`Ctrl+Shift+L`（悬浮窗）、`Ctrl+Shift+T`（启停）。注意避开系统保留键 |
| **开机自启** | `tauri-plugin-autostart`（写注册表 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`）；设置页开关对应 §2.2 |
| **单实例** | `tauri-plugin-single-instance`（Windows 走命名互斥/窗口消息）；重复启动时聚焦主窗 |
| **深链** | `tauri-plugin-deep-link` 注册 `echosub://`（写 `HKCU\Software\Classes\echosub`） |
| **采集** | **WASAPI loopback**（`windows` crate：`IAudioClient` + `AUDCLNT_STREAMFLAGS_LOOPBACK`）+ Win11 **进程回环**（`ActivateAudioInterfaceAsync` + `AUDIOCLIENT_ACTIVATION_PARAMS`，只采会议进程树）；麦克风走 `IMMDevice` Capture |
| **音频权限** | 麦克风由系统隐私设置控制；**打包/清单**里声明 `Windows.Media.Capture`（winrt 能力）或由用户第一次弹窗授权；被拒时引导到「设置 → 隐私 → 麦克风」 |
| **文件对话框** | `tauri-plugin-dialog`（原生 `IFileOpenDialog`） |
| **文件路径** | `%APPDATA%\EchoSub\`（配置）、`%LOCALAPPDATA%\EchoSub\`（缓存/模型）；用 `tauri::path::app_data_dir()` 取，不要硬编码 |
| **窗口行为** | 关窗→隐藏到托盘（`prevent_close` + `hide`）；最小化到托盘；主窗/悬浮窗双窗口（悬浮窗 `decorations:false, transparent:true, always_on_top:true, skip_taskbar:true`） |
| **DPI / 多屏** | Tauri v2 默认 per-monitor DPI 感知；悬浮窗位置持久化用物理坐标并做 `scale_factor` 换算 |
| **打包** | Tauri bundler：**NSIS**（推荐，带 `webview2` 引导）或 **MSI**（WiX）；也可两者都出 |
| **签名** | 代码签名证书（OV/EV）：`bundle.windows.certificateThumbprint` + `timestampUrl`（或 Azure Trusted Signing）—— **`tauri.conf.json > bundle.windows`**；签名可减少 SmartScreen 警告 |
| **运行库** | 安装包可带 `bundleVCRuntime`（2.12+：自动拷贝 VC++ 运行时）；llama 的 `libomp.dll` / `llama.dll` / `ggml-vulkan.dll` 随包放 |
| **崩溃/日志** | 日志走 `tauri-plugin-log`（最新 2.x）落到 `%LOCALAPPDATA%\EchoSub\logs\`；崩溃包 `导出诊断` |
| **提权** | 默认**不需要管理员**（自启写 HKCU、托盘/热键用户级）；进程回环也不需要 |

### 14.10 macOS 原生集成

| 能力 | 方案 |
|---|---|
| 菜单栏 | `MenuBuilder`（`Submenu`）：Preferences(`Cmd+,`)、Hide(`Cmd+H`)、Quit(`Cmd+Q`) |
| 菜单栏托盘 | `TrayIcon` + 模板图（`icon_as_template(true)`），跟随系统浅深色 |
| 权限（TCC） | 麦克风：`NSMicrophoneUsageDescription`；系统音频：`NSScreenCaptureUsageDescription`（ScreenCaptureKit）— 都写进 `Info.plist`（`tauri.conf.json > bundle.macOS.infoPlist` 或 entitlement） |
| 应用图标 | `icons/icon.icns` |
| 签名 | `APPLE_SIGNING_IDENTITY` + `entitlements.plist`（hardened runtime） |
| 公证 | `APPLE_ID` / `APPLE_PASSWORD` / `APPLE_TEAM_ID`（Tauri 内置 notarize） |
| 自启 | `tauri-plugin-autostart`（LaunchAgent 或 `SMAppService`） |
| 后台 | 可设 `LSUIElement=true` 隐藏 Dock 图标（仅托盘） |
| Metal 推理 | llama.cpp `-DGGML_METAL=ON`（§6.2） |

### 14.11 Android 集成

| 能力 | 做法 |
|---|---|
| 入口 | Tauri v2 移动端（`lib.rs` 的 `#[cfg_attr(mobile, tauri::mobile_entry_point)]`）+ **Kotlin 插件** |
| 前台服务 | Kotlin `Service` + 通知（`FOREGROUND_SERVICE`、`POST_NOTIFICATIONS`），保活采集与悬浮窗 |
| 悬浮窗 | `SYSTEM_ALERT_WINDOW` 授权 + `WindowManager` 浮动 View |
| 采集 | `AudioRecord`（麦克风）/ `AudioPlaybackCapture`（Android 10+，需 App 允许）—— JNI 传给 Rust |
| 权限 | `RECORD_AUDIO`、`FOREGROUND_SERVICE`、`POST_NOTIFICATIONS`、`SYSTEM_ALERT_WINDOW`；运行时逐个申请 |
| 通知 | `tauri-plugin-notification` 或 Kotlin 原生通知（含 停止/暂停 动作） |
| deep-link | `tauri-plugin-deep-link` 支持 Android intent filter |
| 桌面能力 | **不适用**：托盘/全局快捷键/自启/菜单栏 → 用底部导航 + 通知栏替代（§8） |
| 构建 | `cargo tauri android init` / `cargo tauri android dev`；NDK（arm64-v8a） |
| Rust 版本 | **≥ 1.94**（tauri-plugin-sql 2.7 MSRV；或干脆不用 SQL 插件则按 Tauri 自身 MSRV） |

### 14.12 数据库与数据访问层（对应 §12）

- **库**：`rusqlite`（`bundled` feature，自带 SQLite，三端一致）+ `refinery` 或 `PRAGMA user_version` 迁移。
- **访问层**：`crates/db`（或 `src-tauri/src/db/`）暴露 repository 风格 API：
  ```rust
  pub struct Db(Pool<SqliteConnectionManager>); // r2d2 或单个 Mutex<Connection>（单写者）
  impl Db {
    pub fn insert_subtitle(&self, s: &SubtitleRow) -> Result<i64>;
    pub fn finish_utterance(&self, id: u64, text: &str) -> Result<()>;
    pub fn list_session(&self, session_id: i64, limit: u32) -> Result<Vec<SubtitleRow>>;
    pub fn search(&self, q: &str) -> Result<Vec<SubtitleRow>>;   // FTS5
  }
  ```
- **连接策略**：**单写连接（`Mutex<Connection>`）+ 读连接（`Mutex<Connection>`）**，`PRAGMA journal_mode=WAL; synchronous=NORMAL;`；写入经**批量 flush 任务**（200ms/50 条）避免每句都落盘。
- **事务**：批量插入用 `tx = conn.transaction()`；迁移失败回滚并报错。
- **可选插件**：若前端需要直接读库（例如历史页分页查询），再启用 `tauri-plugin-sql` 2.7（`sqlite` feature，`Database.load("sqlite:echosub.db")` + migrations），但**默认不启用**（保持 DB 访问在 Rust 侧）。

### 14.13 交互规范（命令/事件/输入约定）

| 约定 | 说明 |
|---|---|
| 命令命名 | `snake_case`；参数用**单个 payload struct**（便于演进）`{ cfg }` |
| 事件命名 | `snake_case` 频道：`subtitle`、`engine_status`、`audio_level`、`model_progress`、`detected_lang`、`provider_status`、`toast` |
| 键盘 | `Ctrl/Cmd+Shift+L` 悬浮窗、`Ctrl/Cmd+Shift+T` 启停、`Ctrl/Cmd+,` 设置；用 `tauri-plugin-global-shortcut` 注册 |
| 拖拽 | 文件用 `tauri-plugin-dialog` 原生对话框 + 拖拽区（HTML5 drag / `drag-drop` 事件） |
| 右键菜单 | 自定义（非 Web 默认菜单），或在托盘/字幕条目上提供 |
| 关闭行为 | 桌面：关窗→隐藏到托盘；退出只在托盘菜单/`Cmd+Q` |
| 窗口状态 | 记住位置/尺寸（`tauri-plugin-window-state`，最新 2.x） |

### 14.14 依赖矩阵（桌面 workspace `Cargo.toml` 目标形态）

```toml
# apps/desktop/src-tauri/Cargo.toml（节选，版本为 2026-12-31 最新）
[dependencies]
tauri = { version = "2.13", features = ["tray-icon", "image-png"] }
tauri-plugin-tray = "2"                     # 托盘（若用内置 tray-icon 则可省）
tauri-plugin-single-instance = "2.4"
tauri-plugin-global-shortcut = "2.4"
tauri-plugin-autostart = "2.7"
tauri-plugin-deep-link = "2.6"
tauri-plugin-dialog = "2.9"
tauri-plugin-fs = "2.8"
tauri-plugin-notification = "2"
tauri-plugin-clipboard-manager = "2.5"
tauri-plugin-http = "2"
tauri-plugin-window-state = "2"
# 可选: tauri-plugin-sql = { version = "2.7", features = ["sqlite"] }
# 开发期: tauri-plugin-mcp-bridge = "0.9"  （仅 debug 注册）
rusqlite = { version = "0.3x", features = ["bundled"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
tokio = { version = "1", features = ["rt-multi-thread", "sync", "time", "macros"] }
tokio-util = { version = "0.7", features = ["sync"] }
thiserror = "2"
anyhow = "1"
keyring = "3"                               # 云端 API Key 存系统钥匙串
reqwest = { version = "0.12", features = ["json", "stream"] }  # 云端 API（若不用 http 插件）
```

> 版本以 `cargo add` 拉到的为准；**锁定 `Cargo.lock` / `pnpm-lock.yaml`** 后提交。

### 14.15 注意事项（容易踩坑）

| 坑 | 规避 |
|---|---|
| `tauri-plugin-sql` 2.7 要求 **Rust ≥ 1.94** | 要么升 rustup 工具链，要么不用该插件（用 rusqlite） |
| 全局热键/托盘/菜单栏是**桌面专属** | Android 用 `#[cfg(desktop)]` 分支，别在移动端注册 |
| 托盘/通知需要**图标资源**存在 | 提前放 `icons/`（icns/ico/png） |
| 事件高频（`audio_level` ~20Hz） | 前端用节流/降采样（100ms 一次），避免 IPC 洪泛 |
| `spawn_blocking` 里跑 llama.cpp | 必须，否则阻塞 tokio worker |
| 插件权限遗漏 | 每加一个插件就更新 `capabilities/*.json` 并 `cargo tauri dev` 验证 |
| Android 权限只在 runtime 申请 | 首次进入引导页逐个 `requestPermission` 并给失败分支 |
| Windows 托盘/通知需要**.ico 多尺寸图标**与 AppUserModelID | 打包标识符固定 `com.echosub.app`；toast 才能显示；否则静默失败 |
| Windows 全局热键被占用（如 `Ctrl+Shift+T`） | `register` 返回错误要提示用户换键，不要静默忽略 |

---

## 16. 运行环境配置、依赖清单与内置功能

> 本章 = **“新机器从零到跑起来”** 的完整清单：开发环境怎么配、要额外装哪些系统依赖、项目会依赖哪些 crate/npm 包、以及**产品要内置哪些能力**（随包/首启即可用）。

### 16.1 本机现状（2026-12-31 实测）

| 工具 | 当前 | 要求 | 结论 |
|---|---|---|---|
| rustc / cargo | **1.101.0**（2026-12-22 升级完成） | Tauri 2.13 需 ≥1.77.2；`tauri-plugin-sql` 2.7 需 ≥**1.94** | ✅ **已升级并满足** |
| Node.js | v22.23.4 | ≥ 20（Vite 8 / HeroUI CLI 建议 22+） | ✅ 满足 |
| pnpm | 10.32.1 | ≥ 9 | ✅ 满足 |
| npm | 10.9.9 | — | ✅ 满足 |
| CMake | 3.24.2 | ≥ 3.20 | ✅ 满足 |

> ✅ 已于 2026-12-31 执行 `rustup update stable`：**rustc 1.101.0**（rustup 1.28.2）；`cargo check` 5 个核心 crate 通过（仅一条 `serde_json` 未使用告警，可后续接线上用到）。

### 16.2 开发环境前置（按平台）

**通用（三端都要）**
- Rust（rustup）+ `cargo`；**MSRV 1.94**（若启用 tauri-plugin-sql）或 1.77.2（基础）
- Node.js ≥ 20 + pnpm
- CMake ≥ 3.20（构建 llama.cpp / ggml-vulkan 动态库时）
- Tauri CLI：`npm i -D @tauri-apps/cli@^2.13`

**Windows**
- Visual Studio Build Tools（含 C++ 构建工具）+ Windows SDK（Tauri 需要）
- **WebView2 Runtime**（Win10 1809+ 可能已装；打包用 `webviewInstallMode` 兜底）
- （可选）Vulkan SDK（若自编译 llama.cpp Vulkan 后端）

**macOS**
- Xcode Command Line Tools（`xcode-select --install`）
- Cocoa / WebKit（系统自带）
- （可选）Metal 由系统提供；`APPLE_SIGNING_IDENTITY` 等公证环境变量见 §14.10

**Android**
- Android Studio + SDK（Platform 34+）、**NDK**
- JDK 17
- `rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android i686-linux-android`
- `cargo install cargo-ndk`、`cargo tauri android init`
- （可选）Android SDK 的 emulator / 真机 USB 调试

### 16.3 推理运行环境（本项目特有的“系统依赖”）

| 依赖 | Windows | macOS | Android | 说明 |
|---|---|---|---|---|
| **llama.cpp 动态库**（`llama.dll`/`ggml*.dll`/`libomp`） | 随包 `runtime/` | Metal 编译版 | `.so` in `jniLibs` | 来自 `min.zip`（b11985）或自编译 |
| **Vulkan 运行时** | 显卡驱动自带（Vulkan ICD） | Metal 不需要 | 部分设备无 Vulkan → **降级 CPU** | `ggml-vulkan.dll` 随包 |
| **tinyasr** | Rust crate / C API（静态链接或随包） | 同左 | 同左（NEON/i8mm） | 内含 Silero VAD，无需再装 |
| **模型文件**（GGUF + 语言包） | `%LOCALAPPDATA%\EchoSub\models`（或首启下载） | `~/Library/Application Support/EchoSub/models` | `filesDir/models` | 1.13 GB + 30–38 MiB/语种 |
| **VC++ 运行时** | 安装包带 `bundleVCRuntime` | — | — | 避免缺 `vcruntime140.dll` |
| **OpenMP** | `libomp.dll` 随包 | 系统 libomp | NDK 自带 | llama.cpp 需要 |
| **网络** | 首启下载模型需联网；之后可离线 | 同左 | 同左 | 云端 API 需联网 |

### 16.4 Rust 依赖清单（按用途分组）

| 用途 | crate | 备注 |
|---|---|---|
| 序列化 | `serde`（derive）、`serde_json` | 前后端契约 |
| 异步/并发 | `tokio`（rt-multi-thread/sync/time/macros）、`tokio-util`（CancellationToken） | 流水线 |
| 错误 | `thiserror` + `anyhow` | 库/应用分工 |
| 日志 | `tracing` + `tracing-subscriber`（或 `tauri-plugin-log`） | 结构化日志 |
| 数据库 | `rusqlite`（`bundled`）+ 迁移（`refinery` 或 `PRAGMA user_version`） | §12 |
| 加密/凭据 | `keyring`（系统钥匙串） | 云端 API Key |
| HTTP | `reqwest`（json/stream）或 `tauri-plugin-http` | 云端 API、模型下载 |
| 文件哈希 | `sha2` | 模型 SHA256 校验 |
| 下载 | `reqwest` + Range 断点续传 | 模型下载 |
| 推理 | `llama-cpp-2`（动态后端）或自写 FFI | llama.cpp 绑定 |
| ASR | tinyasr（crate 或 C API 绑定） | 默认引擎 |
| 音频 | `cpal` / `windows` crate（WASAPI）/ `objc2-core-audio`（macOS）| 采集 |
| 重采样 | `rubato` / `speexdsp-rs` | 16k mono |
| 路径 | `dirs`（或 Tauri `app_data_dir`） | 跨平台目录 |
| 版本比较 | `semver` | 更新检查 |
| 时间 | `time` / `chrono` | unix ms |
| CLI/解析 | `clap`（可选，CLI 子命令） | — |

### 16.5 前端 npm 依赖清单（桌面）

| 用途 | 包 | 版本 |
|---|---|---|
| UI | `@heroui/react` + `@heroui/styles` | 3.2.9 |
| 框架 | `react` / `react-dom` | 19.3.1 |
| 构建 | `vite` / `@vitejs/plugin-react` / `typescript` | 8.4.6 / latest / 5.x |
| 样式 | `tailwindcss` / `@tailwindcss/vite` / `tailwind-variants` | 4.1.x |
| 状态 | `zustand` | 5.1.1 |
| 图标 | `lucide-react` | 最新 |
| 动效 | `motion` | 15.x |
| 路由（可选） | `react-router` | 8.5.5 |
| Tauri | `@tauri-apps/api` / `@tauri-apps/cli` + 所需插件包 | 2.13.x |
| 类型 | `@types/react` / `@types/react-dom` | 19.3.4 |

**移动端 npm**：`expo`（SDK 54+）、`expo-router`、`heroui-native`（1.0.11）、`react-native`（0.88+）、`react-native-reanimated`（4.x）、`react-native-gesture-handler`、`react-native-worklets`、`react-native-safe-area-context`、`react-native-svg`、`tailwind-variants`、`tailwind-merge`、`uniwind`（1.13）。

### 16.6 需要“内置”的功能（随包/首启即可用，不靠用户折腾）

> “内置”= 用户装完就能用，不需要自己编译或手动配置。分三类：**随包内置**、**首启下载（可离线后）**、**运行期自动**。

| 内置项 | 形态 | 说明 |
|---|---|---|
| **llama.cpp 运行时**（llama/ggml/ggml-vulkan/libomp） | 随包 `runtime/` | Windows `.dll`、macOS dylib/Metal、Android `.so` |
| **tinyasr 引擎 + 语言包** | 引擎随包；语言包按需 | 默认英语/中文包可随包，其余首启按语种下载（30–38 MiB） |
| **Silero VAD** | 随 tinyasr 内置 | 无需单独文件（若 Qwen3 档位才需 ONNX） |
| **模型清单 `models.json`** | 随包（可在线刷新） | 下载地址、SHA256、体积、量化档 |
| **Noto Sans CJK 字体** | 随包 `assets/fonts` | 字幕中日文不缺字 |
| **图标资源** | 随包 `icons/` | `.ico` 多尺寸 / `.icns` / png（托盘+安装包+应用图标） |
| **翻译模型 GGUF** | **首启下载**（1.13 GB） | 也可做「离线安装包」版本内置；默认下载，HF 直链+镜像+断点续传+SHA256 |
| **ASR 高配模型**（Qwen3-ASR 0.6B/1.7B） | 首启/按需下载 | 可选档位 |
| **默认配置**（settings 默认值） | 随包 | 目标语言=中文、ASR=tinyasr、引擎=本地、防抖 200ms 等 |
| **数据库 schema + 迁移** | 随包 | 启动时自动建表/迁移（§12） |
| **i18n 文案表** | 随包 | 中/英/日 |
| **托盘菜单/全局热键** | 随包 | 启动即注册 |
| **自启注册** | 首次勾选时写 | 用户可关 |
| **单实例互斥** | 随包 | 重复启动聚焦主窗 |
| **权限引导流程** | 随包 | 首次进入逐项申请（麦克风/录屏/通知/悬浮窗） |
| **日志与诊断** | 运行期 | 写 `logs/`；「导出诊断」打包日志+指标 |
| **崩溃恢复** | 运行期 | WAL + session 收尾（§12.3） |
| **模型校验** | 运行期 | 魔数 + SHA256，失败给重试/删除 |
| **热更新检查** | 运行期 | `tauri-plugin-updater`（可选） |

### 16.7 运行环境自检（首次启动 / 设置页「诊断」）

应用启动时跑一遍自检，结果展示在「设置 → 关于/诊断」，缺项给**可执行修复指引**：

```
✓ Rust 运行时（打包内置）        ✓ WebView2 1xx（Win）/ WKWebView（mac）
✓ GPU 后端：Vulkan（RTX 3060）   ⚠ 未检测到 Vulkan → 已降级 CPU，延迟可能升高
✓ 模型文件 1.13 GB  SHA256 校验通过
○ 语言包：英语已装 / 日语未装（[下载 35.5 MiB]）
✓ 输出音频权限（macOS 录屏已授权）
✓ 麦克风权限
✓ 全局热键注册成功（Ctrl+Shift+L / T）
✓ 磁盘可用 40 GiB（模型目录 3.6 GiB）
✓ 数据库可写（WAL）
```

| 检查项 | 平台 | 修复指引 |
|---|---|---|
| WebView2 存在 | Win | 安装 WebView2 Runtime（或安装包自带引导） |
| 权限（麦克风/录屏/通知/悬浮窗） | 三端 | 打开系统设置对应页面 / 重新授权 |
| GPU 后端可用 | 三端 | 装显卡驱动；或在设置里切 CPU |
| 模型/语言包完整 | 三端 | 重新下载并校验 |
| 磁盘空间 | 三端 | 清理「模型库 → 清理未使用」 |
| 全局热键未被占用 | 桌面 | 换快捷键 |
| 数据库可写 | 三端 | 检查目录权限 |

### 16.8 首次运行一次性操作（实操清单）

1. **升级工具链**：`rustup update stable`（到 1.94+）、`node -v`（≥22）。
2. **装 Tauri CLI + 依赖**：在 `EchoSub/apps/desktop` → `pnpm install`（**注意**：遵守“不要跑前端产物构建”的约束——只装依赖，不执行 `pnpm build`）。
3. **拉模型（可选离线构建时）**：`scripts/download_models.sh` 下载 `Hy-MT3-1.8B-StreamRevise-Q4_K_M.gguf` + tinyasr 语言包到 `models/` 并校验 SHA256。
4. **Vulkan 后端**（桌面）：放 `runtime/` 下 `llama.dll`/`ggml*.dll`/`libomp.dll`（来自 `min.zip`）；无 GPU 自动降级 CPU。
5. **Android**：`cargo tauri android init` → `cargo tauri android dev`（需 NDK + 设备）。
6. **首次启动**：走 Onboarding（§6）→ 下载模型/语言包 → 授权 → 开始字幕。

### 16.9 本机待办（当前状态）

| 项 | 状态 |
|---|---|
| Rust 1.88 → **1.101.0** | ✅ **已完成**（rustup update stable，2026-12-31）；rustup 1.28.2；核心 crates 编译通过 |
| VS Build Tools 2022（MSVC 14.44）+ WebView2（151.x） | ✅ 已装 |
| CMake 3.24.2 / Node 22.23.4 / pnpm 10.32.1 | ✅ 满足 |
| Node 22.23 / pnpm 10.32 / CMake 3.24 | ✅ 满足 |
| `pnpm install`（apps/desktop） | 未执行（待你确认后装，不构建） |
| 模型下载 | 未执行（待下载脚本） |
| `runtime/` 动态库 | 未放入（待 `min.zip` 解压或自编译） |
| `icons/` 图标资源 | 未生成（待补：ico/icns/png） |

---

## 17. 待确认（与架构文档 §9 对齐）

0. **引擎策略**：默认走本地 GGUF，还是可一键切云端 API？云端默认列哪几家提供商（OpenAI 兼容/OpenRouter/SiliconFlow/DeepSeek）？需不需要**多模型并行**（同会话同时跑两份翻译）？
1. Android 会议音频采集采用"外放回采/系统 ASR"降级是否接受？
2. tinyasr 作为三端默认 + Qwen3-ASR 为桌面高配档是否确认？
3. 术语表/繁体中文目标是否需要（UI 已预留入口）？
4. 分发方式（安装包内置模型 vs 首启下载）？
5. 云端 API Key 的存储方式：系统钥匙串（keyring）还是应用内加密文件？
6. 数据库是否按 §12 用 **SQLite（rusqlite）**？字幕记录保留天数（默认 30 天？）、是否开启 FTS5 搜索？
7. 是否接入 §14.7 的插件组合（托盘/单实例/全局热键/自启/深链/通知/剪贴板）？Rust 工具链是否升到 **1.94+**（tauri-plugin-sql 2.7 要求）？

---

*附：交互原型见 `realtime-subtitle-design.html`；架构方案见 `realtime-subtitle-rust-architecture.md`。*
