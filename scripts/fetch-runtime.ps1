#Requires -Version 5.1
<#
.SYNOPSIS
    按 models/runtime.json 拉取 llama.cpp 动态库（llama.dll / ggml*.dll / libomp.dll）到 runtime/。

.DESCRIPTION
    读取 models/runtime.json（默认条目 llamacpp-win-vulkan-x64-min，llama.cpp b11985
    win-vulkan-x64-min.zip），下载 zip、校验 SHA-256（清单 sha256 非空时）、解压并把
    *.dll 平铺复制到 runtime/，最后检查关键文件是否齐全。

    清单中的 URL 是占位符（urlsArePlaceholders: true）：必须先确认官方 release 资产名，
    然后通过 -Url 参数或环境变量 LLAMACPP_RUNTIME_URL 指定真实下载地址（脚本会给出指引并退出 2）。

    也可以放入自行编译的 DLL 到 runtime/ 后跳过本脚本（应用会自动探测）。

.PARAMETER Id
    runtime.json 中的条目 id；默认取第一个 defaultActive 条目。

.PARAMETER Url
    覆盖下载地址（优先级最高）；未传时读取 $env:LLAMACPP_RUNTIME_URL。

.PARAMETER Manifest
    runtime.json 路径，默认 <repo>/models/runtime.json。

.PARAMETER Destination
    解压目标目录，默认 <repo>/runtime（.dll/.dylib/.so 已被 .gitignore 忽略）。

.PARAMETER Force
    即使关键文件已存在也重新下载并覆盖。

.PARAMETER SkipVerify
    跳过 SHA-256 校验（不推荐）。

.PARAMETER DryRun
    只打印下载计划与校验信息，不发起网络请求，不修改磁盘。

.EXAMPLE
    pwsh -NoProfile -File scripts/fetch-runtime.ps1 -DryRun

.EXAMPLE
    $env:LLAMACPP_RUNTIME_URL = 'https://github.com/ggml-org/llama.cpp/releases/download/b11985/llama-b11985-bin-win-vulkan-x64-min.zip'
    pwsh -NoProfile -File scripts/fetch-runtime.ps1

.NOTES
    对应脚本：scripts/fetch-runtime.sh。
#>
[CmdletBinding(SupportsShouldProcess = $true)]
param(
    [string]$Id = '',
    [string]$Url = '',
    [string]$Manifest,
    [string]$Destination,
    [switch]$Force,
    [switch]$SkipVerify,
    [switch]$DryRun
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
if (-not $Manifest) { $Manifest = Join-Path (Join-Path $repoRoot 'models') 'runtime.json' }
if (-not $Destination) { $Destination = Join-Path $repoRoot 'runtime' }

if (-not (Test-Path -LiteralPath $Manifest)) {
    [Console]::Error.WriteLine("找不到运行时清单：$Manifest")
    exit 2
}

function Get-JsonProp {
    param($Obj, [string]$Name, $Default = $null)
    if ($null -ne $Obj -and $null -ne $Obj.PSObject.Properties[$Name] -and $null -ne $Obj.$Name) {
        return $Obj.$Name
    }
    return $Default
}

$manifestObj = Get-Content -LiteralPath $Manifest -Raw -Encoding UTF8 | ConvertFrom-Json
$runtimes = @(Get-JsonProp -Obj $manifestObj -Name 'runtimes' -Default @())
if ($runtimes.Count -eq 0) {
    [Console]::Error.WriteLine("运行时清单为空或格式不正确（缺少 runtimes 数组）：$Manifest")
    exit 2
}

$entry = $null
if ($Id) {
    foreach ($r in $runtimes) {
        if (([string]$r.id).ToLowerInvariant() -eq $Id.ToLowerInvariant()) { $entry = $r; break }
    }
    if ($null -eq $entry) { [Console]::Error.WriteLine("runtime.json 中没有 id = '$Id' 的条目。"); exit 2 }
} else {
    foreach ($r in $runtimes) {
        if ([bool](Get-JsonProp -Obj $r -Name 'defaultActive' -Default $false)) { $entry = $r; break }
    }
    if ($null -eq $entry) { $entry = $runtimes[0] }
}

$runtimeId = [string]$entry.id
$fileName = [string](Get-JsonProp -Obj $entry -Name 'fileName' -Default 'llama-runtime.zip')
$sizeBytes = [long](Get-JsonProp -Obj $entry -Name 'sizeBytes' -Default 0)
$sha = ([string](Get-JsonProp -Obj $entry -Name 'sha256' -Default '')).Trim().ToLowerInvariant()
$requiredFiles = @(Get-JsonProp -Obj $entry -Name 'requiredFiles' -Default @())
$recommendedFiles = @(Get-JsonProp -Obj $entry -Name 'recommendedFiles' -Default @())
$manifestUrls = @(Get-JsonProp -Obj $entry -Name 'urls' -Default @())
$manifestIsPlaceholder = [bool](Get-JsonProp -Obj $manifestObj -Name 'urlsArePlaceholders' -Default $false)
$entryIsPlaceholder = [bool](Get-JsonProp -Obj $entry -Name 'urlPlaceholder' -Default $false)
$isPlaceholder = $manifestIsPlaceholder -or $entryIsPlaceholder

$overrideUrl = $Url
if (-not $overrideUrl) { $overrideUrl = $env:LLAMACPP_RUNTIME_URL }
if (-not $overrideUrl) { $overrideUrl = '' }

$downloadUrl = ''
$usingOverride = $false
if ($overrideUrl) {
    $downloadUrl = $overrideUrl
    $usingOverride = $true
} elseif ($isPlaceholder) {
    Write-Host ("EchoSub fetch-runtime · {0}" -f $runtimeId)
    Write-Host '清单中的下载地址是占位符（urlsArePlaceholders=true），脚本不会猜测 URL。' -ForegroundColor Yellow
    Write-Host '请按以下步骤操作：'
    Write-Host '  1) 打开 llama.cpp 官方 Releases 页面，确认对应版本（当前清单 version 见 runtime.json）的 Windows Vulkan x64 动态库 zip 资产名：'
    foreach ($u in $manifestUrls) { Write-Host ("       参考占位地址: {0}" -f $u) }
    Write-Host '  2) 用 -Url 或环境变量 LLAMACPP_RUNTIME_URL 传入真实地址后重跑本脚本，例如：'
    Write-Host "       `$env:LLAMACPP_RUNTIME_URL = '<官方 zip 直链>'; pwsh -File scripts/fetch-runtime.ps1"
    Write-Host '       bash: LLAMACPP_RUNTIME_URL=<官方 zip 直链> ./scripts/fetch-runtime.sh'
    Write-Host '  3) 或自行编译 llama.cpp（-DGGML_VULKAN=ON）并把 llama.dll / ggml*.dll / libomp.dll 放入 runtime/。'
    Write-Host '  4) 下载后请把官方提供的 sha256 与精确字节数填入 models/runtime.json。'
    exit 2
} else {
    $downloadUrl = [string]($manifestUrls | Select-Object -First 1)
}

if (-not $downloadUrl) {
    [Console]::Error.WriteLine("没有可用的下载地址（请用 -Url 或 LLAMACPP_RUNTIME_URL 指定）。")
    exit 2
}

$missingExisting = @()
foreach ($f in $requiredFiles) {
    if (-not (Test-Path -LiteralPath (Join-Path $Destination $f) -PathType Leaf)) { $missingExisting += $f }
}

Write-Host ("EchoSub fetch-runtime · {0}" -f $runtimeId)
Write-Host ("  下载地址 : {0}{1}" -f $downloadUrl, $(if ($usingOverride) { '  (来自 -Url / LLAMACPP_RUNTIME_URL)' } else { '' }))
Write-Host ("  目标目录 : {0}" -f $Destination)
Write-Host ("  归档文件 : {0}  ({1})" -f $fileName, $(if ($sizeBytes -gt 0) { "$sizeBytes B" } else { '大小未在清单中固定' }))
if ($sha) { Write-Host ("  SHA-256  : {0}" -f $sha) } else { Write-Host '  SHA-256  : 清单为空 -> 下载后跳过校验（仅告警）' }
Write-Host ("  关键文件 : {0}" -f ($requiredFiles -join ', '))

if ($DryRun) {
    Write-Host 'DryRun：未发起网络请求。'
    if ($missingExisting.Count -eq 0 -and -not $Force) {
        Write-Host '状态：runtime/ 中关键文件已齐全（不加 -Force 时会跳过下载）。'
    } else {
        Write-Host ("状态：将下载并解压（缺少: {0}）" -f ($(if ($missingExisting.Count -gt 0) { $missingExisting -join ', ' } else { '无，但指定了 -Force' })))
    }
    exit 0
}

if ($missingExisting.Count -eq 0 -and -not $Force) {
    Write-Host ("[SKIP] runtime 关键文件已存在且齐全（{0}）；使用 -Force 可重新下载覆盖。" -f ($requiredFiles -join ', '))
    exit 0
}

if (-not $PSCmdlet.ShouldProcess($Destination, ("下载并解压 llama.cpp 运行时 <- {0}" -f $downloadUrl))) {
    exit 0
}

function Get-Sha256Hex {
    param([string]$Path)
    if (Get-Command -Name 'Get-FileHash' -ErrorAction SilentlyContinue) {
        return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
    }
    $out = & certutil.exe -hashfile $Path SHA256 2>$null | Out-String
    $hex = ($out -split "`r?`n" | Where-Object { $_ -match '^[0-9a-fA-F]{64}$' } | Select-Object -First 1)
    if (-not $hex) { throw '无法计算 SHA-256（Get-FileHash 与 certutil 均不可用）' }
    return $hex.Trim().ToLowerInvariant()
}

$workDir = Join-Path ([System.IO.Path]::GetTempPath()) ("echosub-runtime-" + [Guid]::NewGuid().ToString('N'))
$archivePath = Join-Path $workDir $fileName
$extractDir = Join-Path $workDir 'extract'

try {
    $null = New-Item -ItemType Directory -Path $workDir -Force
    $null = New-Item -ItemType Directory -Path $extractDir -Force

    Write-Host ("[GET ] {0}" -f $downloadUrl)
    try {
        $ProgressPreference = 'SilentlyContinue'
        Invoke-WebRequest -Uri $downloadUrl -OutFile $archivePath -UseBasicParsing
    } catch {
        [Console]::Error.WriteLine(("下载失败：{0} — {1}" -f $downloadUrl, $_.Exception.Message))
        exit 1
    }
    $archiveSize = (Get-Item -LiteralPath $archivePath).Length
    Write-Host ("    已下载 {0} B -> {1}" -f $archiveSize, $archivePath)

    if ($sha) {
        if ($SkipVerify) {
            Write-Host '    [WARN] 已用 -SkipVerify 跳过 SHA-256 校验。'
        } else {
            $actual = Get-Sha256Hex -Path $archivePath
            if ($actual -ne $sha) {
                Write-Host ("    [FAIL] sha256 不一致。期望: {0} / 实际: {1}" -f $sha, $actual)
                exit 1
            }
            Write-Host '    [OK] sha256 校验通过。'
        }
    } else {
        Write-Warning 'runtime.json 中 sha256 为空 —— 跳过校验。请从官方 release 填充精确 sha256 与 sizeBytes。'
        Write-Host ("    本机计算值：sizeBytes={0}  sha256={1}" -f $archiveSize, (Get-Sha256Hex -Path $archivePath))
    }

    Write-Host '    解压归档…'
    Expand-Archive -LiteralPath $archivePath -DestinationPath $extractDir -Force

    if (-not (Test-Path -LiteralPath $Destination)) {
        $null = New-Item -ItemType Directory -Path $Destination -Force
    }

    $dllFiles = @(Get-ChildItem -LiteralPath $extractDir -Recurse -File -ErrorAction SilentlyContinue | Where-Object { $_.Extension -ieq '.dll' })
    if ($dllFiles.Count -eq 0) {
        Write-Host '    [FAIL] 归档中没有找到 .dll 文件；请确认下载的是 llama.cpp 动态库 zip。'
        exit 1
    }
    foreach ($f in $dllFiles) {
        Copy-Item -LiteralPath $f.FullName -Destination (Join-Path $Destination $f.Name) -Force
        Write-Host ("    复制 {0}" -f $f.Name)
    }

    # Post-check
    $stillMissing = @()
    foreach ($f in $requiredFiles) {
        if (-not (Test-Path -LiteralPath (Join-Path $Destination $f) -PathType Leaf)) { $stillMissing += $f }
    }
    $missingRecommended = @()
    foreach ($f in $recommendedFiles) {
        if (-not (Test-Path -LiteralPath (Join-Path $Destination $f) -PathType Leaf)) { $missingRecommended += $f }
    }
    if ($stillMissing.Count -gt 0) {
        Write-Host ("    [FAIL] 解压后仍缺少关键文件: {0}" -f ($stillMissing -join ', '))
        Write-Host '           请确认 zip 内容，或手动把 llama.dll / ggml*.dll / ggml-vulkan.dll / libomp.dll 放到 runtime/。'
        exit 1
    }
    if ($missingRecommended.Count -gt 0) {
        Write-Warning ("建议文件未出现（可能因版本打包差异）：{0}" -f ($missingRecommended -join ', '))
    }
    Write-Host ("[OK] runtime 已就绪：{0}" -f $Destination)
    exit 0
} finally {
    if (Test-Path -LiteralPath $workDir) {
        Remove-Item -LiteralPath $workDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
