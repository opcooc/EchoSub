#Requires -Version 5.1
<#
.SYNOPSIS
    EchoSub 开发环境自检（跨平台 PowerShell 5.1+ / 7+）。

.DESCRIPTION
    检查构建 EchoSub 所需的工具链版本，并给出可执行的修复指引：
      - rustc / cargo  >= 1.94.0（tauri-plugin-sql 2.7 的 MSRV；仅 Tauri 基础则 1.77.2 即可）
      - node           >= 20.0.0（建议 22+，Vite 8 / HeroUI CLI / Expo 均要求 20+）
      - pnpm           >= 9.0.0
      - cmake          >= 3.20.0（自编译 llama.cpp / ggml-vulkan 时需要）
      - Windows 额外检查：Visual Studio Build Tools（C++ 工作负载）与 WebView2 Runtime
      - macOS 额外检查：xcode-select
    任一必需项 FAIL 时退出码为 1，否则为 0。

.PARAMETER Json
    以 JSON 输出结果（便于 CI 或诊断面板消费）。

.PARAMETER Quiet
    只输出 FAIL / WARN 行与汇总（仍会执行全部检查）。

.EXAMPLE
    pwsh -NoProfile -File scripts/check-env.ps1

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts/check-env.ps1 -Json

.NOTES
    对应脚本：scripts/check-env.sh（Git Bash / Linux / macOS）。
#>
[CmdletBinding()]
param(
    [switch]$Json,
    [switch]$Quiet
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Continue'

$script:Results = New-Object System.Collections.ArrayList

function Add-Result {
    param(
        [string]$Name,
        [string]$Status,      # ok | warn | fail | info
        [string]$Found = '',
        [string]$Required = '',
        [string]$Message = ''
    )
    $null = $script:Results.Add([pscustomobject]@{
        name     = $Name
        status   = $Status
        found    = $Found
        required = $Required
        message  = $Message
    })
}

function Get-SemVer {
    param([string]$Text)
    if ([string]::IsNullOrWhiteSpace($Text)) { return $null }
    $m = [regex]::Match($Text, '(\d+)\.(\d+)(?:\.(\d+))?')
    if (-not $m.Success) { return $null }
    $major = [int]$m.Groups[1].Value
    $minor = [int]$m.Groups[2].Value
    if ($m.Groups[3].Success) { $patch = [int]$m.Groups[3].Value } else { $patch = 0 }
    return [version]::new($major, $minor, $patch)
}

function Get-ToolOutput {
    param([string]$Name, [string]$VersionArg = '--version')
    $cmd = Get-Command -Name $Name -ErrorAction SilentlyContinue
    if ($null -eq $cmd) { return $null }
    try {
        $out = & $Name $VersionArg 2>&1 | Out-String
        if ([string]::IsNullOrWhiteSpace($out)) { return $null }
        return $out.Trim()
    } catch {
        return $null
    }
}

# ---------------------------------------------------------------------------
# 1. Toolchain version checks
# ---------------------------------------------------------------------------
$checks = @(
    @{ Name = 'rustc'; Args = '--version'; Regex = 'rustc\s+(\d+\.\d+(?:\.\d+)?)'; Min = '1.94.0'; WarnBelow = ''; Hint = '运行 `rustup update stable` 升级到 1.94+（tauri-plugin-sql 2.7 的 MSRV；仅 Tauri 基础需 >= 1.77.2）。' },
    @{ Name = 'cargo'; Args = '--version'; Regex = 'cargo\s+(\d+\.\d+(?:\.\d+)?)'; Min = '1.94.0'; WarnBelow = ''; Hint = '随 rustup 一起升级：`rustup update stable`。' },
    @{ Name = 'node';  Args = '--version'; Regex = 'v?(\d+\.\d+(?:\.\d+)?)';        Min = '20.0.0'; WarnBelow = '22.0.0'; Hint = '安装 Node.js 22 LTS 或更新版本：https://nodejs.org/' },
    @{ Name = 'pnpm';  Args = '--version'; Regex = '(\d+\.\d+(?:\.\d+)?)';           Min = '9.0.0';  WarnBelow = ''; Hint = '启用 Corepack：`corepack enable`，或 `npm i -g pnpm@latest`。' },
    @{ Name = 'cmake'; Args = '--version'; Regex = 'cmake version\s+(\d+\.\d+(?:\.\d+)?)'; Min = '3.20.0'; WarnBelow = ''; Hint = '安装 CMake 3.20+：https://cmake.org/download/（自编译 llama.cpp / ggml-vulkan 时需要）。' }
)

foreach ($c in $checks) {
    $out = Get-ToolOutput -Name $c.Name -VersionArg $c.Args
    if ($null -eq $out) {
        Add-Result -Name $c.Name -Status 'fail' -Required ("'{0}' >= {1}" -f $c.Name, $c.Min) -Message ("未找到 {0}。{1}" -f $c.Name, $c.Hint)
        continue
    }
    $m = [regex]::Match($out, $c.Regex)
    if (-not $m.Success) {
        Add-Result -Name $c.Name -Status 'warn' -Found ($out -replace '\s+', ' ') -Required ("'{0}' >= {1}" -f $c.Name, $c.Min) -Message '已找到命令，但无法解析版本号，请手动确认。'
        continue
    }
    $verText = $m.Groups[1].Value
    $ver = Get-SemVer -Text $verText
    $min = [version]$c.Min
    if ($ver -lt $min) {
        Add-Result -Name $c.Name -Status 'fail' -Found $verText -Required ("'{0}' >= {1}" -f $c.Name, $c.Min) -Message ("版本过低（当前 {0}，需要 >= {1}）。{2}" -f $verText, $c.Min, $c.Hint)
    } elseif ($c.WarnBelow -ne '' -and $ver -lt [version]$c.WarnBelow) {
        Add-Result -Name $c.Name -Status 'warn' -Found $verText -Required ("'{0}' >= {1}" -f $c.Name, $c.Min) -Message ("满足最低要求，但建议升级到 {0}+。" -f $c.WarnBelow)
    } else {
        Add-Result -Name $c.Name -Status 'ok' -Found $verText -Required ("'{0}' >= {1}" -f $c.Name, $c.Min) -Message ''
    }
}

# ---------------------------------------------------------------------------
# 2. Platform hints
# ---------------------------------------------------------------------------
$isWin = ([System.Environment]::OSVersion.Platform -eq [System.PlatformID]::Win32NT)
$isMac = ([System.Environment]::OSVersion.Platform -eq [System.PlatformID]::Unix)

if ($isWin) {
    # --- Visual Studio Build Tools (MSVC C++ toolchain) --------------------
    $vswhere = $null
    if (${env:ProgramFiles(x86)}) {
        $candidate = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
        if (Test-Path -LiteralPath $candidate) { $vswhere = $candidate }
    }
    $vsPath = $null
    if ($null -ne $vswhere) {
        try {
            $vsPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null | Select-Object -First 1
        } catch { $vsPath = $null }
    }
    if ($vsPath) {
        Add-Result -Name 'vs-build-tools' -Status 'ok' -Found ([string]$vsPath) -Required 'Visual Studio Build Tools（C++ 工作负载）' -Message ''
    } else {
        Add-Result -Name 'vs-build-tools' -Status 'fail' -Required 'Visual Studio Build Tools（C++ 工作负载）' -Message '未检测到 MSVC C++ 生成工具。安装 Visual Studio Build Tools 2022，勾选「使用 C++ 的桌面开发」。'
    }

    # --- WebView2 Runtime ---------------------------------------------------
    $wv2Keys = @(
        'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}',
        'HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}',
        'HKCU:\Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
    )
    $wv2Version = $null
    foreach ($key in $wv2Keys) {
        try {
            $prop = Get-ItemProperty -Path $key -Name 'pv' -ErrorAction SilentlyContinue
            if ($null -ne $prop -and $prop.pv -and $prop.pv -ne '0.0.0.0') { $wv2Version = [string]$prop.pv; break }
        } catch { }
    }
    if ($wv2Version) {
        Add-Result -Name 'webview2' -Status 'ok' -Found $wv2Version -Required 'WebView2 Runtime' -Message ''
    } else {
        Add-Result -Name 'webview2' -Status 'warn' -Required 'WebView2 Runtime' -Message '未检测到 WebView2 Runtime（Win10 1809+ 通常已内置）。可从 https://developer.microsoft.com/microsoft-edge/webview2/ 安装；Tauri 打包可用 webviewInstallMode 兜底。'
    }

    # --- Optional: Vulkan hint ---------------------------------------------
    $vulkan = $false
    try {
        $vk = Get-Command -Name 'vulkaninfo' -ErrorAction SilentlyContinue
        if ($null -ne $vk -or (Test-Path -LiteralPath (Join-Path $env:SystemRoot 'System32\vulkan-1.dll'))) { $vulkan = $true }
    } catch { }
    if ($vulkan) {
        Add-Result -Name 'vulkan' -Status 'info' -Found 'vulkan-1.dll / vulkaninfo' -Required '可选（GPU 推理后端）' -Message '检测到 Vulkan 运行时线索；实际后端可用性以 `scripts/fetch-runtime.*` 放入 runtime/ 后的应用自检为准，无 GPU 自动降级 CPU。'
    } else {
        Add-Result -Name 'vulkan' -Status 'info' -Required '可选（GPU 推理后端）' -Message '未检测到 Vulkan 运行时；llama.cpp 会自动降级到 CPU，延迟可能升高。'
    }
} elseif ($isMac) {
    $xcode = Get-ToolOutput -Name 'xcode-select' -VersionArg '-p'
    if ($null -ne $xcode) {
        Add-Result -Name 'xcode-clt' -Status 'ok' -Found $xcode -Required 'Xcode Command Line Tools' -Message ''
    } else {
        Add-Result -Name 'xcode-clt' -Status 'warn' -Required 'Xcode Command Line Tools' -Message '未检测到 Xcode Command Line Tools；如构建桌面端请运行 `xcode-select --install`。'
    }
    Add-Result -Name 'platform' -Status 'info' -Found 'macOS' -Required '' -Message 'GPU 推理使用 Metal（系统自带）；Android 构建需 Android Studio + NDK + JDK 17。'
} else {
    Add-Result -Name 'platform' -Status 'info' -Found 'Unix' -Required '' -Message '桌面端主目标为 Windows / macOS；Linux 可运行核心 crate 测试与脚本。'
}

# ---------------------------------------------------------------------------
# 3. Report
# ---------------------------------------------------------------------------
$okCount = 0; $warnCount = 0; $failCount = 0
foreach ($r in $script:Results) {
    if ($r.status -eq 'ok') { $okCount++ }
    elseif ($r.status -eq 'warn') { $warnCount++ }
    elseif ($r.status -eq 'fail') { $failCount++ }
}
$exitCode = 0
if ($failCount -gt 0) { $exitCode = 1 }

$platformName = 'unix'
if ($isWin) { $platformName = 'windows' } elseif ($isMac) { $platformName = 'macos' }

if ($Json) {
    $payload = [pscustomobject]@{
        platform  = $platformName
        ok        = ($failCount -eq 0)
        summary   = [pscustomobject]@{ ok = $okCount; warn = $warnCount; fail = $failCount }
        checks    = $script:Results
    }
    $payload | ConvertTo-Json -Depth 5
    exit $exitCode
}

$pwshVersion = $PSVersionTable.PSVersion.ToString()
Write-Host ''
Write-Host ("EchoSub environment check  (PowerShell {0}, {1})" -f $pwshVersion, $platformName)
Write-Host ('-' * 72)
foreach ($r in $script:Results) {
    if ($Quiet -and ($r.status -eq 'ok' -or $r.status -eq 'info')) { continue }
    $tag = switch ($r.status) {
        'ok'   { '[OK]  ' }
        'warn' { '[WARN]' }
        'fail' { '[FAIL]' }
        default { '[INFO]' }
    }
    $line = "  $tag $($r.name)"
    if ($r.found -ne '') { $line += "  $($r.found)" }
    if ($r.required -ne '') { $line += "  (需要: $($r.required))" }
    Write-Host $line
    if ($r.message -ne '') { Write-Host "         $($r.message)" }
}
Write-Host ('-' * 72)
$summaryLine = "Summary: {0} ok, {1} warn, {2} fail" -f $okCount, $warnCount, $failCount
Write-Host $summaryLine
if ($failCount -gt 0) {
    Write-Host '结果：未满足全部必需项，请按上面的指引修复后重试。'
} else {
    Write-Host '结果：环境满足 EchoSub 开发要求。'
}
exit $exitCode
