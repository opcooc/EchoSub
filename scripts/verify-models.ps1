#Requires -Version 5.1
<#
.SYNOPSIS
    按 models/models.json 校验已下载模型文件的大小与 SHA-256（PowerShell 5.1+ / 7+）。

.DESCRIPTION
    对清单中的每个模型（或 -Models / -Kind 选中的子集）检查目标目录下的文件：
      - 文件缺失            -> [MISSING]（默认计为 FAIL；-SkipMissing 时跳过）
      - 大小 / 哈希一致      -> [OK]
      - sha256 非空且不一致  -> [FAIL]（文件损坏或被篡改）
      - sha256 为空          -> 仅校验大小；大小一致 -> [OK]（注明未校验哈希）
                                大小不一致或无 sizeBytes -> [FAIL]/[WARN]
    本脚本绝不伪造校验和：清单中 sha256 为空时只会告警并提示如何填写。

.PARAMETER Models
    只校验指定 id（可多个，逗号或空格分隔）。默认校验清单中全部条目。

.PARAMETER Kind
    只校验某一类：mt | asr | langpack | langid。

.PARAMETER SkipMissing
    本地不存在的文件记为 SKIP，不计入失败。

.PARAMETER NoHash
    跳过 SHA-256 计算（只需快速校验大小的场景，大文件省时）。

.PARAMETER Manifest
    models.json 路径，默认 <repo>/models/models.json。

.PARAMETER Destination
    模型文件目录，默认 <repo>/models/files。

.EXAMPLE
    pwsh -NoProfile -File scripts/verify-models.ps1

.EXAMPLE
    pwsh -NoProfile -File scripts/verify-models.ps1 -Kind mt -SkipMissing

.NOTES
    对应脚本：scripts/verify-models.sh
#>
[CmdletBinding()]
param(
    [string[]]$Models = @(),
    [ValidateSet('mt', 'asr', 'langpack')]
    [string]$Kind,
    [switch]$SkipMissing,
    [switch]$NoHash,
    [string]$Manifest,
    [string]$Destination
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
if (-not $Manifest) { $Manifest = Join-Path (Join-Path $repoRoot 'models') 'models.json' }
if (-not $Destination) { $Destination = Join-Path (Join-Path $repoRoot 'models') 'files' }

if (-not (Test-Path -LiteralPath $Manifest)) {
    [Console]::Error.WriteLine("找不到模型清单：$Manifest")
    exit 2
}

$manifestObj = Get-Content -LiteralPath $Manifest -Raw -Encoding UTF8 | ConvertFrom-Json
if ($null -eq $manifestObj.models) {
    [Console]::Error.WriteLine("模型清单格式不正确（缺少 models 数组）：$Manifest")
    exit 2
}

# Resolve -Models filter (also accept comma separated single string).
$filterIds = @()
foreach ($entry in $Models) {
    foreach ($part in ($entry -split ',')) {
        $trimmed = $part.Trim()
        if ($trimmed -ne '') { $filterIds += $trimmed.ToLowerInvariant() }
    }
}

$targets = @()
foreach ($m in $manifestObj.models) {
    if ($filterIds.Count -gt 0 -and ($filterIds -notcontains ([string]$m.id).ToLowerInvariant())) { continue }
    if ($Kind -and ([string]$m.kind) -ne $Kind) { continue }
    $targets += $m
}

if ($filterIds.Count -gt 0) {
    $known = @($manifestObj.models | ForEach-Object { ([string]$_.id).ToLowerInvariant() })
    foreach ($id in $filterIds) {
        if ($known -notcontains $id) { Write-Warning "清单中没有 id = '$id' 的模型，已忽略。" }
    }
}

if ($targets.Count -eq 0) {
    Write-Host '没有匹配的模型条目。'
    exit 0
}

Write-Host ("EchoSub model verify · manifest: {0}" -f $Manifest)
Write-Host ("目标目录: {0}" -f $Destination)
Write-Host ('-' * 72)

$okCount = 0
$failCount = 0
$missingCount = 0
$skipCount = 0
$warnCount = 0

foreach ($m in $targets) {
    $id = [string]$m.id
    $fileName = [string]$m.fileName
    $sizeBytes = [long]$m.sizeBytes
    $sha = if ($null -ne $m.sha256) { ([string]$m.sha256).Trim().ToLowerInvariant() } else { '' }
    $path = Join-Path $Destination $fileName

    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        if ($SkipMissing) {
            $skipCount++
            Write-Host ("[SKIP]    {0}  (未下载: {1})" -f $id, $fileName)
        } else {
            $missingCount++
            $failCount++
            Write-Host ("[MISSING] {0}  (期望文件: {1})" -f $id, $path)
        }
        continue
    }

    $actualSize = (Get-Item -LiteralPath $path).Length
    $sizeKnown = $sizeBytes -gt 0
    $sizeMatch = ($actualSize -eq $sizeBytes)

    if (-not $NoHash -and $sha -ne '') {
        $actualHash = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($actualHash -eq $sha) {
            $okCount++
            if ($sizeKnown -and -not $sizeMatch) {
                $warnCount++
                Write-Host ("[OK]      {0}  sha256 校验通过 (大小与清单不一致: 清单 {1} B / 实际 {2} B，请更新 sizeBytes)" -f $id, $sizeBytes, $actualSize)
            } else {
                Write-Host ("[OK]      {0}  sha256 校验通过 ({1} B)" -f $id, $actualSize)
            }
        } else {
            $failCount++
            Write-Host ("[FAIL]    {0}  sha256 不一致" -f $id)
            Write-Host ("          期望: {0}" -f $sha)
            Write-Host ("          实际: {0}" -f $actualHash)
        }
        continue
    }

    # sha256 empty (or -NoHash): fall back to size-only verification.
    if ($NoHash -and $sha -ne '') {
        if ($sizeKnown -and $sizeMatch) {
            $okCount++
            Write-Host ("[OK]      {0}  size 校验通过 ({1} B；已用 -NoHash 跳过 SHA-256)" -f $id, $actualSize)
        } elseif (-not $sizeKnown) {
            $warnCount++
            Write-Host ("[WARN]    {0}  已跳过哈希且清单无 sizeBytes，无法校验" -f $id)
        } else {
            $failCount++
            Write-Host ("[FAIL]    {0}  大小不一致: 清单 {1} B / 实际 {2} B（已用 -NoHash 跳过 SHA-256）" -f $id, $sizeBytes, $actualSize)
        }
        continue
    }

    # Manifest has no sha256 for this entry.
    if (-not $sizeKnown) {
        $warnCount++
        Write-Host ("[WARN]    {0}  文件存在 ({1} B)，但清单未填写 sizeBytes / sha256，无法校验" -f $id, $actualSize)
    } elseif ($sizeMatch) {
        $okCount++
        Write-Host ("[OK]      {0}  size 校验通过 ({1} B)；⚠ 清单 sha256 为空，未做哈希校验（请从官方来源填入）" -f $id, $actualSize)
    } else {
        $failCount++
        Write-Host ("[FAIL]    {0}  大小不一致: 清单 {1} B / 实际 {2} B；且清单 sha256 为空，无法确认文件完整性" -f $id, $sizeBytes, $actualSize)
        Write-Host ("          如文件来自官方来源，请把 models.json 的 sizeBytes 更新为 {0} 并填入官方 sha256。" -f $actualSize)
    }
}

Write-Host ('-' * 72)
Write-Host ("Summary: {0} ok, {1} warn, {2} failed, {3} missing, {4} skipped" -f $okCount, $warnCount, $failCount, $missingCount, $skipCount)
if ($failCount -gt 0) {
    Write-Host '结果：校验未通过。'
    exit 1
}
Write-Host '结果：校验通过（⚠ 标记的条目仅做了大小校验，sha256 仍为空）。'
exit 0
