# Orca UI 风格对齐参考（stablyai/orca）

> 目标：去除“AI 味”（蓝色主色、胶囊按钮、超圆角卡片、发虚的边框、低对比控件），对齐 Orca 的中性极简桌面风格。
> Orca 源码：`https://github.com/stablyai/orca`（renderer：`src/renderer/src/components/ui/*`、`src/renderer/src/assets/main.css`、`src/shared/styles/scrollbar-sleek.css`）。
> 已下载的关键源码在 `%TEMP%/orca-src/`（button.tsx / radio-group.tsx / checkbox.tsx / switch.tsx / tabs.tsx / badge.tsx / card.tsx / main.css 等）。

## 1. 颜色（shadcn/zinc 中性色，仅状态用彩色）

统一在 `apps/desktop/src/styles/app.css` 通过**覆盖 HeroUI 主题变量**实现（unlayered CSS 会覆盖 `@layer base` 的默认主题）：

| 变量 | 浅色 | 深色 |
|---|---|---|
| `--background` | `#ffffff` | `#0a0a0a` |
| `--foreground` | `#0a0a0a` | `#f0f0f0` |
| `--surface` | `#ffffff` | `#171717` |
| `--surface-secondary` | `#fafafa` | `#171717` |
| `--surface-tertiary` | `#f5f5f5` | `#262626` |
| `--overlay` | `#ffffff` | `#171717` |
| `--muted` | `#696969` | `#acacac` |
| `--border` / `--separator` | `#e5e5e5` | `rgba(255,255,255,0.07)` |
| `--default` / `--default-foreground` | `#f5f5f5` / `#171717` | `#262626` / `#f0f0f0` |
| `--field-background` | `#ffffff` | `#171717` |
| `--field-foreground` | `#0a0a0a` | `#f0f0f0` |
| `--field-border` | `#8a8a8a`（强边：≥3:1 可见） | `rgba(255,255,255,0.35)` |
| `--field-border-width` | `1px`（修复单选/复选/输入框无边框不可见） | `1px` |
| `--accent` / `--accent-foreground` | `#171717` / `#fafafa`（主按钮黑底白字） | `#e5e5e5` / `#171717`（主按钮白底黑字） |
| `--focus` | `#a1a1a1` | `#737373` |
| `--link` | `#171717` | `#f0f0f0` |
| `--success` / `--success-foreground` | `#147638` / `#ffffff` | `#86efac` / `#0a0a0a` |
| `--warning` / `--warning-foreground` | `#ca8a04` / `#171717` | `#eab308` / `#0a0a0a` |
| `--danger` / `--danger-foreground` | `#e40014` / `#ffffff` | `#ff6568` / `#0a0a0a` |
| `--radius` | `0.625rem` | 同 |
| `--field-radius` | `0.5rem` | 同 |

- 页面/组件中**禁止写死颜色**（`app.css` 主题变量块与字幕外观例外除外）；只用 HeroUI 语义色（`primary/success/warning/danger/default`）与语义 Tailwind 类（`bg-background`、`text-foreground`、`text-muted`、`bg-surface`、`border-separator`、`bg-default`、`text-accent` 等）。
- 主按钮：黑底白字（深色反之）——不再是 HeroUI 默认蓝色 `accent`；`variant="primary"` 自动继承。

## 2. 圆角（对标 Orca）

| 元素 | Orca | 落地 |
|---|---|---|
| 按钮 | `rounded-md` ≈ 8px | `.button { border-radius: 0.5rem; }`（覆盖 HeroUI `rounded-3xl` 胶囊） |
| 输入框/Select | 8px | `.input`/`.select__trigger`/`.textarea` `border-radius: 0.5rem` |
| 卡片 | `rounded-xl` ≈ 12–14px | `.card { border-radius: 0.75rem; }` |
| Modal | ~12px | `.modal__dialog { border-radius: 0.75rem; }` |
| Radio | 圆形 16px | `.radio__control { border-radius: 9999px; border-width: 1px; }` |
| Checkbox | 4px 圆角 | `.checkbox__control { border-radius: 4px; border-width: 1px; }` |
| Tabs 轨道 | ~8px | `.tabs__list-container { border-radius: 0.5rem; }` |
| Chip/Badge | 胶囊 `rounded-full` | 保持 HeroUI 默认（已是胶囊） |

## 3. 控件与选中态

- **Radio**：未选中 = 16px 圆形 + 1px 强边框（`--field-border`），悬停边框加深；选中 = 黑/白实心（`--accent`）+ 前景色圆点，整体高对比。
- **Checkbox**：未选中 16px 4px 圆角 1px 强边框；选中 = `--accent` 实心 + 对勾。
- **Switch**：选中轨道 = `foreground` 色（黑/白），未选 = 灰色半透明；滑块 = `background` 色并带轻微阴影。
- **导航选中**：左侧 3px 指示条 + 中性灰填充（`variant="secondary"`），不要蓝色。
- **按钮**：primary = 中性黑/白；secondary = `--default` 浅灰填充；bordered/outline = 1px `--border`；ghost = 透明，hover 灰色；danger = 红。图标统一 lucide `size-3.5`/`size-4`，按钮为图标时 `isIconOnly` + `aria-label` + Tooltip。
- **焦点环**：HeroUI 默认 `focus-visible` ring（颜色已改为 `--focus` 灰），不要去掉。

## 4. 字体与排版（对标 Orca）

- 字体：**Geist**（`@fontsource-variable/geist`，`font-family: "Geist Variable", "Geist", -apple-system, "Segoe UI", sans-serif`）；等宽 `"SF Mono", "Cascadia Mono", ui-monospace, ...`。
- 字距 `0.01em`，`antialiased`；正文 13px，次要说明 12px（0.75rem），设置组说明 15px / 详情 12.5px；标题 `tracking-[-0.01em]`。
- 数字统一 `tabular-nums`。
- 字重克制：标题 semibold(600)，正文 regular/medium(500)。

## 5. 滚动条（照搬 Orca `scrollbar-sleek`）

```css
* { scrollbar-width: thin; scrollbar-color: color-mix(in srgb, var(--muted) 34%, transparent) transparent; }
*::-webkit-scrollbar { width: 12px; height: 12px; }
*::-webkit-scrollbar-track { background: transparent; }
*::-webkit-scrollbar-thumb {
  background: color-mix(in srgb, var(--muted) 28%, transparent);
  border: 3px solid transparent; background-clip: padding-box; border-radius: 0; min-height: 28px;
}
*::-webkit-scrollbar-thumb:hover { background-color: color-mix(in srgb, var(--muted) 48%, transparent); }
*::-webkit-scrollbar-thumb:active { background-color: color-mix(in srgb, var(--foreground) 36%, transparent); }
```
（深色自动随 `--muted`/`--foreground` 变化。）

## 6. 布局密度（Orca 规范）

- 侧边栏 240px，分组标题 11px 大写 `tracking-[0.05em] text-muted`，导航行高 32px，选中左 3px 指示条 + 灰底。
- 顶栏 48px；页面内容 24px gutter；设置内容区居中 `max-w-[784px]`、组间距 40px、底部 96px。
- 行高：设置行 `py-3`，列表行紧凑；卡片内分隔用 `Separator` 细线（`border-separator`）。
- 留白分组优先，少阴影；阴影仅浮层（弹窗/下拉/悬浮条）。
- 去掉“AI 味”：不要花哨渐变、发光、彩色大图标、过大的圆角卡片/胶囊主按钮、蓝色主色；空状态简洁、左对齐或居中但不过度装饰。

## 7. 逐页检查清单

- **全局 / 侧栏 / 顶栏**：字体 Geist、主题变量、滚动条、按钮圆角/颜色、导航选中态、图标尺寸。
- **实时字幕**：空状态、状态 Chip、语言 Select、字幕行层级、音源条、底部控制条、错误 Alert、对话框（音源/确认）。
- **字幕记录**：工具栏、筛选控件、记录卡片圆角/边框、展开详情、空/无结果状态、导出 Dropdown、清空确认。
- **设置**（5 个 Tab）：导航选中态、分组卡片、SettingRow 排版、Radio/Checkbox/Switch/Slider/Select/Input 对比度与尺寸、模型库/术语表 Dialog。
- **悬浮字幕条 / 首次引导**：工具条按钮、引导弹窗排版与下载状态 Chip、对比度。
