<#
.SYNOPSIS
    EchoSub 跨平台基础环境初始化（Windows PowerShell 5.1+ / 7+ / macOS / Linux 的 PowerShell）。

.DESCRIPTION
    依次执行：
      1. 工具链自检（scripts/check-env.ps1）
      2. 前端依赖安装（apps/desktop：pnpm install；-Mobile 同时安装 apps/mobile）
      3. Rust 依赖拉取（cargo fetch：核心 workspace + Tauri 壳）
      4. 推理运行时动态库（scripts/fetch-runtime.ps1，可 -SkipRuntime）
      5. 字幕字体（scripts/fetch-fonts.ps1，可 -SkipFonts）
      6. 远端模型下载（scripts/download-models.ps1，默认下载 defaultActive 必需模型到
         应用模型目录，应用启动后可自动识别并使用；可 -SkipModels）

.PARAMETER Region
    模型下载区域：auto | cn | global（默认 auto：中国 ModelScope / 国外 HuggingFace）。

.PARAMETER ModelsDir
    模型下载目录（默认：当前平台应用模型目录，应用启动时自动识别）。

.PARAMETER Mirror
    HF 镜像前缀（默认 https://hf-mirror.com）。

.PARAMETER SkipModels
    跳过模型下载。

.PARAMETER SkipRuntime
    跳过 llama.cpp 运行时下载。

.PARAMETER SkipFonts
    跳过字体下载。

.PARAMETER Mobile
    同时安装 apps/mobile 依赖（Expo）。

.EXAMPLE
    pwsh -File scripts/bootstrap.ps1 -Region cn
    pwsh -File scripts/bootstrap.ps1 -SkipRuntime -SkipFonts
#>
[CmdletBinding()]
param(
    [ValidateSet('auto', 'cn', 'global')]
    [string]$Region = $(if ($env:ECHOSUB_DOWNLOAD_REGION) { $env:ECHOSUB_DOWNLOAD_REGION } else { 'auto' }),
    [string]$ModelsDir = '',
    [string]$Mirror = $env:ECHOSUB_HF_MIRROR,
    [switch]$SkipModels,
    [switch]$SkipRuntime,
    [switch]$SkipFonts,
    [switch]$Mobile
)

$ErrorActionPreference = 'Stop'
$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Split-Path -Parent $scriptDir
Set-Location -LiteralPath $repoRoot

if (-not $ModelsDir) {
    if ($IsWindows -or $env:OS -eq 'Windows_NT' -or $env:LOCALAPPDATA) {
        $base = if ($env:LOCALAPPDATA) { $env:LOCALAPPDATA } else { Join-Path $HOME 'AppData/Local' }
        $ModelsDir = Join-Path $base 'com.echosub.app\models'
    } elseif ($IsMacOS -or (Test-Path '/Applications')) {
        $ModelsDir = Join-Path $HOME 'Library/Application Support/com.echosub.app/models'
    } else {
        $xdg = if ($env:XDG_DATA_HOME) { $env:XDG_DATA_HOME } else { Join-Path $HOME '.local/share' }
        $ModelsDir = Join-Path $xdg 'com.echosub.app/models'
    }
}

$platform = if ($IsWindows -or $env:OS -eq 'Windows_NT') { 'windows' } elseif ($IsMacOS) { 'macos' } else { 'linux' }
Write-Host "EchoSub bootstrap · platform: $platform · models: $ModelsDir · region: $Region"
Write-Host ('=' * 72)

Write-Host '[1/6] 工具链自检'
& (Join-Path $scriptDir 'check-env.ps1')

Write-Host '[2/6] 安装桌面端前端依赖（apps/desktop）'
Push-Location (Join-Path $repoRoot 'apps/desktop')
try { pnpm install --frozen-lockfile } finally { Pop-Location }

if ($Mobile) {
    Write-Host '[2b] 安装移动端依赖（apps/mobile）'
    Push-Location (Join-Path $repoRoot 'apps/mobile')
    try { pnpm install --frozen-lockfile } finally { Pop-Location }
}

Write-Host '[3/6] 拉取 Rust 依赖（核心 workspace + Tauri 壳）'
cargo fetch --manifest-path (Join-Path $repoRoot 'Cargo.toml')
cargo fetch --manifest-path (Join-Path $repoRoot 'apps/desktop/src-tauri/Cargo.toml')

Write-Host '[4/6] 获取 llama.cpp 运行时动态库'
if ($SkipRuntime) {
    Write-Host '  (跳过)'
} else {
    try { & (Join-Path $scriptDir 'fetch-runtime.ps1') }
    catch { Write-Warning "运行时动态库获取失败/需要自备：$($_.Exception.Message)" }
}

Write-Host '[5/6] 获取字幕字体'
if ($SkipFonts) {
    Write-Host '  (跳过)'
} else {
    try { & (Join-Path $scriptDir 'fetch-fonts.ps1') }
    catch { Write-Warning "字体获取失败，可稍后重试 scripts/fetch-fonts.ps1：$($_.Exception.Message)" }
}

Write-Host '[6/6] 远端下载模型（安装包不含模型）'
if ($SkipModels) {
    Write-Host '  (跳过；稍后可运行 scripts/download-models.ps1，或在应用首次引导中下载)'
} else {
    $dlParams = @{ Region = $Region; Destination = $ModelsDir }
    if ($Mirror) { $dlParams.Mirror = $Mirror }
    & (Join-Path $scriptDir 'download-models.ps1') @dlParams
    Write-Host "  ✓ 模型已下载到应用模型目录：$ModelsDir（应用启动时自动识别；激活/加载时校验 SHA256）"
}

Write-Host ('=' * 72)
Write-Host '基础环境就绪。下一步：'
Write-Host '  开发运行：cd apps/desktop; pnpm tauri dev'
Write-Host '  构建安装包：cd apps/desktop; pnpm tauri build'
Write-Host '  核心测试：cargo test --workspace'
Write-Host "  若使用脚本离线预置模型：确保文件位于 $ModelsDir（文件名与 models/models.json 的 fileName 一致）"
