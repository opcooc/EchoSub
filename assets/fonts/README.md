# assets/fonts/ — 字幕字体（Noto Sans CJK）

悬浮字幕条与主窗字幕文本默认使用 **Noto Sans CJK**（`AppSettings.fontFamily` 默认值），需要同时覆盖 **中文与日文字形** 以避免缺字（设计见 `docs/design-ui.md` §9、§16.6；架构文档 §4.7）。UI 控件仍使用系统默认字体，不加载这里的字体。

> 字体文件约 16 MB/个，**不提交到仓库**；请用 `scripts/fetch-fonts.*` 下载到本目录后再打包（Tauri resources / Android assets）。

## 期望文件

| 文件 | 语言 | 默认来源（Sans/OTF 目录下） |
|---|---|---|
| `NotoSansCJKsc-Regular.otf` | 简体中文 | `SimplifiedChinese/NotoSansCJKsc-Regular.otf` |
| `NotoSansCJKjp-Regular.otf` | 日文 | `Japanese/NotoSansCJKjp-Regular.otf` |

默认 base URL：`https://raw.githubusercontent.com/notofonts/noto-cjk/main/Sans/OTF`。

## 下载

```powershell
pwsh -File scripts/fetch-fonts.ps1 -DryRun
pwsh -File scripts/fetch-fonts.ps1
```

```bash
./scripts/fetch-fonts.sh --dry-run
./scripts/fetch-fonts.sh
```

地址可覆盖（优先级从高到低）：

| 环境变量 / 参数 | 作用 |
|---|---|
| `ECHOSUB_FONT_SC_URL` / `ECHOSUB_FONT_JP_URL` | 单文件完整下载地址 |
| `ECHOSUB_FONT_BASE_URL` / `-BaseUrl` / `--base-url` | Sans/OTF 目录的 base URL（可换成镜像或内网地址） |

脚本对已存在且 ≥ 1 MB 的文件默认跳过（`-Force` / `--force` 重下），下载后做大小合理性检查并打印 SHA-256；不会伪造校验和。

## 许可证（SIL Open Font License 1.1）

Noto Sans CJK 采用 **SIL Open Font License 1.1（OFL-1.1）**：

- 允许免费使用、修改、再分发（包括随商业软件捆绑），但**分发时必须附带 OFL 许可证文本**（`OFL.txt`，可从 `notofonts/noto-cjk` 仓库获取）与版权声明；
- 字体自身不得单独出售；不得使用保留字体名（Reserved Font Name）；
- 若修改了字体文件，需按 OFL 要求重命名，不能继续使用 "Noto" 名称。

请在安装包/应用的「关于 → 开源许可」中加入 OFL 文本，并在发布目录（Tauri `bundle.resources`）附带字体文件。
