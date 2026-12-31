#Requires -Version 5.1
<#
.SYNOPSIS
    下载 Noto Sans CJK 字幕字体（简中 + 日文 Regular）到 assets/fonts/（PowerShell 5.1+ / 7+）。

.DESCRIPTION
    字幕默认字体为 "Noto Sans CJK"，需要同时覆盖中文与日文字形以免缺字。本脚本把
    NotoSansCJKsc-Regular.otf（简体中文）与 NotoSansCJKjp-Regular.otf（日文）下载到
    assets/fonts/（默认地址来自官方 notofonts/noto-cjk 仓库，可用 -BaseUrl 或环境变量覆盖）。

    许可证：Noto Sans CJK 采用 SIL Open Font License 1.1（OFL-1.1），随应用分发时需附带
    OFL 文本（详见 assets/fonts/README.md）。字体文件较大（每个约 16 MB），不提交到仓库。

    地址覆盖（优先级从高到低）：
      - 环境变量 ECHOSUB_FONT_SC_URL / ECHOSUB_FONT_JP_URL（单文件完整 URL）
      - 参数 -BaseUrl / 环境变量 ECHOSUB_FONT_BASE_URL（Sans/OTF 目录的 base URL）
      - 内置默认：https://raw.githubusercontent.com/notofonts/noto-cjk/main/Sans/OTF

.PARAMETER BaseUrl
    Sans/OTF 目录的 base URL；覆盖 ECHOSUB_FONT_BASE_URL 与内置默认值。

.PARAMETER Destination
    输出目录，默认 <repo>/assets/fonts。

.PARAMETER Force
    即使目标文件已存在（>= 1 MB）也重新下载。

.PARAMETER DryRun
    只打印下载计划，不发起网络请求。

.EXAMPLE
    pwsh -NoProfile -File scripts/fetch-fonts.ps1 -DryRun

.EXAMPLE
    pwsh -NoProfile -File scripts/fetch-fonts.ps1

.NOTES
    对应脚本：scripts/fetch-fonts.sh。
#>
[CmdletBinding(SupportsShouldProcess = $true)]
param(
    [string]$BaseUrl = '',
    [string]$Destination,
    [switch]$Force,
    [switch]$DryRun
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
if (-not $Destination) { $Destination = Join-Path (Join-Path $repoRoot 'assets') 'fonts' }

$defaultBase = 'https://raw.githubusercontent.com/notofonts/noto-cjk/main/Sans/OTF'
if (-not $BaseUrl) {
    if ($env:ECHOSUB_FONT_BASE_URL) { $BaseUrl = $env:ECHOSUB_FONT_BASE_URL } else { $BaseUrl = $defaultBase }
}
$BaseUrl = $BaseUrl.TrimEnd('/')

$fonts = @(
    @{ File = 'NotoSansCJKsc-Regular.otf'; Lang = '简体中文'; RelPath = 'SimplifiedChinese/NotoSansCJKsc-Regular.otf'; EnvUrl = 'ECHOSUB_FONT_SC_URL' },
    @{ File = 'NotoSansCJKjp-Regular.otf'; Lang = '日文';     RelPath = 'Japanese/NotoSansCJKjp-Regular.otf';        EnvUrl = 'ECHOSUB_FONT_JP_URL' }
)

function Get-FontUrl {
    param($Font)
    $override = [System.Environment]::GetEnvironmentVariable($Font.EnvUrl)
    if ($override) { return $override }
    return ($BaseUrl + '/' + $Font.RelPath)
}

function Get-Sha256Hex {
    param([string]$Path)
    if (Get-Command -Name 'Get-FileHash' -ErrorAction SilentlyContinue) {
        return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
    }
    return ''
}

$minFontBytes = 1MB

Write-Host 'EchoSub fetch-fonts · Noto Sans CJK (OFL-1.1)'
Write-Host ("  目标目录 : {0}" -f $Destination)
Write-Host ("  基础地址 : {0}" -f $BaseUrl)
if ($DryRun) {
    Write-Host 'DryRun：未发起网络请求。'
    foreach ($f in $fonts) {
        $url = Get-FontUrl -Font $f
        $path = Join-Path $Destination $f.File
        $state = '待下载'
        if (Test-Path -LiteralPath $path) {
            $len = (Get-Item -LiteralPath $path).Length
            if ($len -ge $minFontBytes) { $state = ("已存在 ({0:N1} MiB，加 -Force 可重下)" -f ($len / 1MB)) } else { $state = '已存在但过小，将重新下载' }
        }
        Write-Host ("  [{0}] {1}  <- {2}  ({3})" -f $f.Lang, $f.File, $url, $state)
    }
    Write-Host '许可证：SIL Open Font License 1.1 —— 分发时请随附 OFL 文本（见 assets/fonts/README.md）。'
    exit 0
}

if (-not (Test-Path -LiteralPath $Destination)) {
    $null = New-Item -ItemType Directory -Path $Destination -Force
}

$okCount = 0
$skipCount = 0
$failCount = 0

foreach ($f in $fonts) {
    $url = Get-FontUrl -Font $f
    $path = Join-Path $Destination $f.File
    $partPath = $path + '.part'

    if (Test-Path -LiteralPath $path) {
        $len = (Get-Item -LiteralPath $path).Length
        if ($len -ge $minFontBytes -and -not $Force) {
            Write-Host ("[SKIP] {0} 已存在 ({1:N1} MiB)；加 -Force 可重新下载。" -f $f.File, ($len / 1MB))
            $skipCount++
            continue
        }
        if ($Force) { Remove-Item -LiteralPath $path -Force }
    }

    if (-not $PSCmdlet.ShouldProcess($path, ("下载字体 {0} <- {1}" -f $f.File, $url))) {
        break
    }

    Write-Host ("[GET ] {0}  <- {1}" -f $f.File, $url)
    try {
        $ProgressPreference = 'SilentlyContinue'
        if (Test-Path -LiteralPath $partPath) { Remove-Item -LiteralPath $partPath -Force }
        Invoke-WebRequest -Uri $url -OutFile $partPath -UseBasicParsing
    } catch {
        Write-Host ("    [FAIL] 下载失败：{0}" -f $_.Exception.Message)
        if (Test-Path -LiteralPath $partPath) { Remove-Item -LiteralPath $partPath -Force -ErrorAction SilentlyContinue }
        $failCount++
        continue
    }

    $actualSize = (Get-Item -LiteralPath $partPath).Length
    if ($actualSize -lt $minFontBytes) {
        Write-Host ("    [FAIL] 文件过小 ({0} B)，可能下载到了错误页面；已删除。可用 -BaseUrl 或 ECHOSUB_FONT_*_URL 覆盖地址。" -f $actualSize)
        Remove-Item -LiteralPath $partPath -Force -ErrorAction SilentlyContinue
        $failCount++
        continue
    }
    if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
    Move-Item -LiteralPath $partPath -Destination $path -Force
    $sha = Get-Sha256Hex -Path $path
    if ($sha) {
        Write-Host ("    [OK] {0}  {1:N1} MiB  sha256={2}" -f $f.File, ($actualSize / 1MB), $sha)
    } else {
        Write-Host ("    [OK] {0}  {1:N1} MiB" -f $f.File, ($actualSize / 1MB))
    }
    $okCount++
}

Write-Host ('-' * 72)
Write-Host ("Summary: {0} ok, {1} skipped, {2} failed" -f $okCount, $skipCount, $failCount)
Write-Host '提示：Noto Sans CJK 采用 SIL OFL 1.1；随应用分发时请附带 OFL 许可证文本（见 assets/fonts/README.md）。'
if ($failCount -gt 0) {
    Write-Host '结果：部分字体下载失败。'
    exit 1
}
Write-Host '结果：完成。'
exit 0
