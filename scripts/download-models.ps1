<#
.SYNOPSIS
    按 models/models.json（schema v2）从远端下载 EchoSub 的模型 / TinyASR GGUF 语言包 / TinyLID（PowerShell 5.1+ / 7+）。

.DESCRIPTION
    - 安装包不包含任何模型；所有条目都需要联网远程下载。
    - 下载源区分国内 / 国外（-Region auto|cn|global，默认 auto 自动检测）：
        cn     : ModelScope 优先 → HF 镜像（hf-mirror.com）→ HuggingFace
        global : HuggingFace 优先 → ModelScope（若有）→ HF 镜像
    - HTTP Range 断点续传（<fileName>.part），完成后校验精确大小与 SHA-256。

.PARAMETER Models
    要下载的模型 id 列表（默认 defaultActive 条目）。

.PARAMETER Kind
    只下载某一类：mt | asr | langpack | langid。

.PARAMETER All
    下载清单中的全部条目。

.PARAMETER Region
    auto | cn | global（默认 $env:ECHOSUB_DOWNLOAD_REGION 或 auto）。

.PARAMETER Manifest
    models.json 路径，默认 <repo>/models/models.json。

.PARAMETER Destination
    下载目录，默认 <repo>/models/files。

.PARAMETER Mirror
    HF 镜像前缀（默认 https://hf-mirror.com 或 $env:ECHOSUB_HF_MIRROR）。

.PARAMETER Endpoint
    HF 兼容端点（默认 $env:HF_ENDPOINT，优先于默认镜像）。

.PARAMETER Force
    即使目标文件已存在也重新下载。

.PARAMETER NoVerify
    跳过 SHA-256 校验（不推荐）。

.PARAMETER DryRun
    只打印下载计划，不发起网络请求。

.EXAMPLE
    ./scripts/download-models.ps1 -Region cn
    ./scripts/download-models.ps1 -Models tinyasr-tinylid,tinyasr-lang-zh
    ./scripts/download-models.ps1 -All -DryRun
#>
[CmdletBinding()]
param(
    [string[]]$Models = @(),
    [string]$Kind = '',
    [switch]$All,
    [string]$Region = $(if ($env:ECHOSUB_DOWNLOAD_REGION) { $env:ECHOSUB_DOWNLOAD_REGION } else { 'auto' }),
    [string]$Manifest = '',
    [string]$Destination = '',
    [string]$Mirror = $env:ECHOSUB_HF_MIRROR,
    [string]$Endpoint = $env:HF_ENDPOINT,
    [switch]$Force,
    [switch]$NoVerify,
    [switch]$DryRun
)

$ErrorActionPreference = 'Stop'
if ($Kind -and $Kind -notin @('mt', 'asr', 'langpack', 'langid')) {
    Write-Error "-Kind 只支持 mt | asr | langpack | langid"
    exit 2
}
if ($Region -notin @('auto', 'cn', 'global')) {
    Write-Error "-Region 只支持 auto | cn | global"
    exit 2
}

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Split-Path -Parent $scriptDir
if (-not $Manifest) { $Manifest = Join-Path (Join-Path $repoRoot 'models') 'models.json' }
if (-not $Destination) { $Destination = Join-Path (Join-Path $repoRoot 'models') 'files' }
if (-not $Mirror -and $Endpoint) { $Mirror = $Endpoint }
if (-not $Mirror) { $Mirror = 'https://hf-mirror.com' }

function Resolve-Region([string]$Requested) {
    if ($Requested -and $Requested -ne 'auto') { return $Requested }
    $envRegion = $env:ECHOSUB_DOWNLOAD_REGION
    if ($envRegion -in @('cn', 'global')) { return $envRegion }
    $culture = ''
    try { $culture = (Get-Culture).Name } catch { }
    if ($culture -match '^zh-(CN|SG)|^zh-Hans') { return 'cn' }
    try {
        $off = (Get-TimeZone).BaseUtcOffset.TotalHours
        if ($off -ge 5 -and $off -le 9) { return 'cn' }
    } catch { }
    return 'global'
}

function Format-Size([long]$Bytes) {
    if ($Bytes -ge 1GB) { return ('{0:N2} GiB' -f ($Bytes / 1GB)) }
    if ($Bytes -ge 1MB) { return ('{0:N1} MiB' -f ($Bytes / 1MB)) }
    if ($Bytes -ge 1KB) { return ('{0:N0} KiB' -f ($Bytes / 1KB)) }
    return "$Bytes B"
}

function Get-CandidateUrls {
    param($Model, [string]$ResolvedRegion, [string]$MirrorBase)
    $hf = [string]$Model.sources.huggingface
    $ms = [string]$Model.sources.modelscope
    $mirror = ''
    if ($hf.StartsWith('https://huggingface.co/')) {
        $mirror = $MirrorBase.TrimEnd('/') + '/' + $hf.Substring('https://huggingface.co/'.Length)
    }
    $order = if ($ResolvedRegion -eq 'cn') { @($ms, $mirror, $hf) } else { @($hf, $ms, $mirror) }
    $seen = New-Object System.Collections.Generic.HashSet[string]
    $out = New-Object System.Collections.Generic.List[string]
    foreach ($u in $order) {
        if ($u -and $seen.Add($u)) { [void]$out.Add($u) }
    }
    return $out.ToArray()
}

if (-not (Test-Path -LiteralPath $Manifest)) {
    Write-Error "找不到模型清单：$Manifest"
    exit 2
}
$manifestObj = Get-Content -LiteralPath $Manifest -Raw -Encoding UTF8 | ConvertFrom-Json
$allModels = @($manifestObj.models)
if ($allModels.Count -eq 0) {
    Write-Error '模型清单为空或格式不正确（缺少 models 数组）。'
    exit 2
}

$filter = @($Models | ForEach-Object { $_.Split(',') } | ForEach-Object { $_.Trim().ToLowerInvariant() } | Where-Object { $_ })
if ($filter.Count -gt 0) {
    $known = @($allModels | ForEach-Object { ([string]$_.id).ToLowerInvariant() })
    foreach ($id in $filter) {
        if ($known -notcontains $id) { Write-Error "清单中没有 id = `"$id`" 的模型。"; exit 2 }
    }
}

$selected = @($allModels | Where-Object {
    $id = ([string]$_.id).ToLowerInvariant()
    if ($filter.Count -gt 0) {
        ($filter -contains $id) -and (-not $Kind -or [string]$_.kind -eq $Kind)
    } elseif ($Kind) {
        [string]$_.kind -eq $Kind
    } else {
        [bool]$All -or [bool]$_.defaultActive
    }
})
if ($selected.Count -eq 0) {
    Write-Host '没有匹配的模型条目（可加 -All 或检查 -Models / -Kind）。'
    exit 0
}

$resolvedRegion = Resolve-Region $Region
Write-Host "EchoSub download plan · manifest: $Manifest"
Write-Host "目标目录: $Destination"
Write-Host "下载区域: $resolvedRegion（-Region=$Region；cn=ModelScope优先，global=HuggingFace优先）"
Write-Host "HF 镜像: $Mirror"
Write-Host ('-' * 72)

if ($DryRun) {
    foreach ($m in $selected) {
        $final = Join-Path $Destination ([System.IO.Path]::GetFileName([string]$m.fileName))
        $state = '待下载'
        if (Test-Path -LiteralPath $final) { $state = '已存在（-Force 才会重下）' }
        elseif (Test-Path -LiteralPath ($final + '.part')) { $state = '有 .part，将续传' }
        Write-Host ("[{0}] {1}  ({2}, {3}, {4})  -> {5}" -f $m.kind, $m.id, $m.fileName, (Format-Size ([long]$m.sizeBytes)), $state, $final)
        Write-Host ("    校验: sha256 = {0}" -f $m.sha256)
        $urls = @(Get-CandidateUrls -Model $m -ResolvedRegion $resolvedRegion -MirrorBase $Mirror)
        if ($urls.Count -eq 0) { Write-Host '    ⚠ 清单中该条目没有可用下载地址' }
        foreach ($u in $urls) { Write-Host ("    <- {0}" -f $u) }
    }
    exit 0
}

New-Item -ItemType Directory -Force -Path $Destination | Out-Null
$curl = Get-Command curl.exe -ErrorAction SilentlyContinue
if (-not $curl) { $curl = Get-Command curl -ErrorAction SilentlyContinue }
if (-not $curl) { Write-Error '需要 curl（Windows 10+ 自带 curl.exe）。'; exit 2 }

$failed = 0
foreach ($m in $selected) {
    $id = [string]$m.id
    $kind = [string]$m.kind
    $fileName = [System.IO.Path]::GetFileName([string]$m.fileName)
    $sizeBytes = [long]$m.sizeBytes
    $sha = ([string]$m.sha256).Trim().ToLowerInvariant()
    $final = Join-Path $Destination $fileName
    $part = $final + '.part'

    if ($Force) { Remove-Item -LiteralPath $final, $part -Force -ErrorAction SilentlyContinue }

    if (Test-Path -LiteralPath $final) {
        $actualSize = (Get-Item -LiteralPath $final).Length
        if (($sizeBytes -eq 0 -or $actualSize -eq $sizeBytes)) {
            if ($NoVerify -or -not $sha) {
                Write-Host "[SKIP]    $id  已存在（$fileName, $(Format-Size $actualSize)）"
                continue
            }
            $actualSha = (Get-FileHash -Algorithm SHA256 -LiteralPath $final).Hash.ToLowerInvariant()
            if ($actualSha -eq $sha) {
                Write-Host "[SKIP]    $id  已存在且 sha256 校验通过（$fileName）"
                continue
            }
            Write-Host "[WARN]    $id  已存在但 sha256 不匹配，重新下载"
            Remove-Item -LiteralPath $final, $part -Force -ErrorAction SilentlyContinue
        } else {
            Write-Host "[WARN]    $id  已存在但大小不一致（$actualSize != $sizeBytes），重新下载"
            Remove-Item -LiteralPath $final, $part -Force -ErrorAction SilentlyContinue
        }
    }

    $urls = @(Get-CandidateUrls -Model $m -ResolvedRegion $resolvedRegion -MirrorBase $Mirror)
    if ($urls.Count -eq 0) {
        Write-Host "[FAIL]    $id  清单没有可用下载地址"
        $failed += 1
        continue
    }

    Write-Host "==> [$kind] $id  $($m.name)"
    Write-Host "    $fileName · 预期 $(Format-Size $sizeBytes) · 区域 $resolvedRegion"
    $ok = $false
    foreach ($url in $urls) {
        Write-Host "    <- $url"
        if (Test-Path -LiteralPath $part) {
            & $curl.Source -fL -C - --retry 3 --retry-delay 2 --connect-timeout 20 -o $part $url 2>$null
        } else {
            & $curl.Source -fL --retry 3 --retry-delay 2 --connect-timeout 20 -o $part $url 2>$null
        }
        if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $part)) {
            Write-Host '    ✗ 下载失败，尝试下一个下载源'
            continue
        }
        $actualSize = (Get-Item -LiteralPath $part).Length
        if ($sizeBytes -gt 0 -and $actualSize -ne $sizeBytes) {
            Write-Host "    ✗ 大小不符（$actualSize != $sizeBytes），尝试下一个下载源"
            continue
        }
        if (-not $NoVerify -and $sha) {
            $actualSha = (Get-FileHash -Algorithm SHA256 -LiteralPath $part).Hash.ToLowerInvariant()
            if ($actualSha -ne $sha) {
                Write-Host "    ✗ SHA256 校验失败（$actualSha != $sha），删除并尝试下一个下载源"
                Remove-Item -LiteralPath $part -Force -ErrorAction SilentlyContinue
                continue
            }
        }
        Move-Item -LiteralPath $part -Destination $final -Force
        Write-Host "    ✓ 下载完成并校验通过：$final"
        $ok = $true
        break
    }
    if (-not $ok) {
        Write-Host "[FAIL]    $id  所有下载源均失败"
        $failed += 1
    }
}

Write-Host ('-' * 72)
if ($failed -gt 0) {
    Write-Error "完成，但有 $failed 个模型下载失败。"
    exit 1
}
Write-Host "全部模型下载完成（$Destination）。"
