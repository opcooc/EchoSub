#!/usr/bin/env bash
# 按 models/runtime.json 拉取 llama.cpp 动态库（llama.dll / ggml*.dll / libomp.dll）到 runtime/（Bash）
#
# 功能：
#   - 读取 models/runtime.json（默认条目 llamacpp-win-vulkan-x64-min，b11985 win-vulkan-x64-min.zip）；
#   - 下载 zip、校验 SHA-256（清单 sha256 非空时）、解压并把 *.dll 平铺复制到 runtime/；
#   - 检查关键文件（llama.dll / ggml.dll / ggml-vulkan.dll / libomp.dll）是否齐全。
#
# 重要：
#   清单中的 URL 是占位符（urlsArePlaceholders: true）。脚本不会猜测 URL：必须先确认官方
#   release 资产名，再用 --url 或环境变量 LLAMACPP_RUNTIME_URL 传入真实地址，否则退出码为 2
#   并打印指引。也可以自行编译 llama.cpp（-DGGML_VULKAN=ON）后把 DLL 放入 runtime/。
#
# 用法：
#   ./scripts/fetch-runtime.sh [选项]
#
# 选项：
#   --id <id>           runtime.json 中的条目 id（默认取第一个 defaultActive 条目）
#   --url <url>         覆盖下载地址（优先于 $LLAMACPP_RUNTIME_URL）
#   --manifest <path>   runtime.json 路径（默认 <repo>/models/runtime.json）
#   --destination <dir> 解压目标目录（默认 <repo>/runtime）
#   --force             即使关键文件已存在也重新下载覆盖
#   --skip-verify       跳过 SHA-256 校验（不推荐）
#   --dry-run           只打印下载计划，不发起网络请求
#   -h, --help          显示帮助
#
# 对应脚本：scripts/fetch-runtime.ps1

set -u

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
MANIFEST="$REPO_ROOT/models/runtime.json"
DESTINATION="$REPO_ROOT/runtime"
RUNTIME_ID=""
URL_ARG=""
FORCE=0
SKIP_VERIFY=0
DRY_RUN=0

usage() { sed -n '2,27p' "$0" | sed 's/^# \{0,1\}//'; }

while [ $# -gt 0 ]; do
  case "$1" in
    --id) [ $# -ge 2 ] || { echo "--id 需要参数" >&2; exit 2; }; RUNTIME_ID="$2"; shift 2 ;;
    --id=*) RUNTIME_ID="${1#*=}"; shift ;;
    --url) [ $# -ge 2 ] || { echo "--url 需要参数" >&2; exit 2; }; URL_ARG="$2"; shift 2 ;;
    --url=*) URL_ARG="${1#*=}"; shift ;;
    --manifest) [ $# -ge 2 ] || { echo "--manifest 需要参数" >&2; exit 2; }; MANIFEST="$2"; shift 2 ;;
    --manifest=*) MANIFEST="${1#*=}"; shift ;;
    --destination) [ $# -ge 2 ] || { echo "--destination 需要参数" >&2; exit 2; }; DESTINATION="$2"; shift 2 ;;
    --destination=*) DESTINATION="${1#*=}"; shift ;;
    --force) FORCE=1; shift ;;
    --skip-verify) SKIP_VERIFY=1; shift ;;
    --dry-run) DRY_RUN=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "未知参数: $1（使用 --help 查看用法）" >&2; exit 2 ;;
  esac
done

[ -f "$MANIFEST" ] || { echo "找不到运行时清单：$MANIFEST" >&2; exit 2; }
command -v node >/dev/null 2>&1 || { echo "需要 Node.js 来解析 JSON 清单（node 不在 PATH 中）。" >&2; exit 2; }

if [ "$DRY_RUN" -eq 0 ]; then
  command -v curl >/dev/null 2>&1 || { echo "需要 curl 来下载运行时归档。" >&2; exit 2; }
fi

# ---------------------------------------------------------------------------
# Read manifest through node -> single US-separated (0x1f) record
# Fields: id, version, name, fileName, sizeBytes, sha256, requiredFiles(,), recommendedFiles(,), urls(|), entryPlaceholder, manifestPlaceholder
# ---------------------------------------------------------------------------
RECORD="$(
  RUNTIME_ID="$RUNTIME_ID" node -e '
    const fs = require("fs");
    const manifest = JSON.parse(fs.readFileSync(process.argv[1], "utf8"));
    const runtimes = Array.isArray(manifest.runtimes) ? manifest.runtimes : [];
    if (!runtimes.length) { console.error("运行时清单为空或格式不正确（缺少 runtimes 数组）。"); process.exit(2); }
    const wanted = (process.env.RUNTIME_ID || "").trim().toLowerCase();
    let entry = null;
    if (wanted) {
      entry = runtimes.find((r) => String(r.id).toLowerCase() === wanted) || null;
      if (!entry) { console.error(`runtime.json 中没有 id = "${process.env.RUNTIME_ID}" 的条目。`); process.exit(2); }
    } else {
      entry = runtimes.find((r) => r.defaultActive) || runtimes[0];
    }
    const fields = [
      String(entry.id ?? ""),
      String(entry.version ?? ""),
      String(entry.name ?? ""),
      String(entry.fileName ?? "llama-runtime.zip"),
      String(entry.sizeBytes ?? 0),
      String(entry.sha256 ?? "").trim().toLowerCase(),
      (Array.isArray(entry.requiredFiles) ? entry.requiredFiles : []).join(","),
      (Array.isArray(entry.recommendedFiles) ? entry.recommendedFiles : []).join(","),
      (Array.isArray(entry.urls) ? entry.urls : []).join("|"),
      entry.urlPlaceholder ? "1" : "0",
      manifest.urlsArePlaceholders ? "1" : "0",
    ].map((v) => String(v).replace(/[\x00-\x1f]/g, " "));
    process.stdout.write(fields.join("\x1f"));
  ' "$MANIFEST"
)" || { echo "解析运行时清单失败：$MANIFEST" >&2; exit 2; }

IFS=$'\x1f' read -r ID VERSION NAME FILE_NAME SIZE_BYTES SHA REQUIRED RECOMMENDED URLS ENTRY_PH MANIFEST_PH <<< "$RECORD"

IS_PLACEHOLDER=0
if [ "$ENTRY_PH" = "1" ] || [ "$MANIFEST_PH" = "1" ]; then IS_PLACEHOLDER=1; fi

OVERRIDE="${URL_ARG:-${LLAMACPP_RUNTIME_URL:-}}"
USING_OVERRIDE=0
DOWNLOAD_URL=""
if [ -n "$OVERRIDE" ]; then
  DOWNLOAD_URL="$OVERRIDE"
  USING_OVERRIDE=1
elif [ "$IS_PLACEHOLDER" = "1" ]; then
  echo "EchoSub fetch-runtime · $ID"
  echo "清单中的下载地址是占位符（urlsArePlaceholders=true），脚本不会猜测 URL。"
  echo "请按以下步骤操作："
  echo "  1) 打开 llama.cpp 官方 Releases 页面，确认版本 $VERSION 的 Windows Vulkan x64 动态库 zip 资产名："
  [ -n "$URLS" ] && echo "       参考占位地址: ${URLS//|/ }"
  echo "  2) 用 --url 或环境变量 LLAMACPP_RUNTIME_URL 传入真实地址后重跑，例如："
  echo "       LLAMACPP_RUNTIME_URL='<官方 zip 直链>' ./scripts/fetch-runtime.sh"
  echo "  3) 或自行编译 llama.cpp（-DGGML_VULKAN=ON）并把 llama.dll / ggml*.dll / libomp.dll 放入 runtime/。"
  echo "  4) 下载后请把官方提供的 sha256 与精确字节数填入 models/runtime.json。"
  exit 2
else
  DOWNLOAD_URL="${URLS%%|*}"
fi

if [ -z "$DOWNLOAD_URL" ]; then
  echo "没有可用的下载地址（请用 --url 或 LLAMACPP_RUNTIME_URL 指定）。" >&2
  exit 2
fi

IFS=',' read -r -a REQ_FILES <<< "$REQUIRED"
IFS=',' read -r -a REC_FILES <<< "$RECOMMENDED"

# Existing required files
MISSING_EXISTING=()
for f in "${REQ_FILES[@]:-}"; do
  [ -n "$f" ] || continue
  [ -f "$DESTINATION/$f" ] || MISSING_EXISTING+=("$f")
done

echo "EchoSub fetch-runtime · $ID"
if [ "$USING_OVERRIDE" -eq 1 ]; then
  echo "  下载地址 : $DOWNLOAD_URL  (来自 --url / LLAMACPP_RUNTIME_URL)"
else
  echo "  下载地址 : $DOWNLOAD_URL"
fi
echo "  目标目录 : $DESTINATION"
if [ "${SIZE_BYTES:-0}" -gt 0 ] 2>/dev/null; then echo "  归档文件 : $FILE_NAME  ($SIZE_BYTES B)"; else echo "  归档文件 : $FILE_NAME  (大小未在清单中固定)"; fi
if [ -n "$SHA" ]; then echo "  SHA-256  : $SHA"; else echo "  SHA-256  : 清单为空 -> 下载后跳过校验（仅告警）"; fi
echo "  关键文件 : ${REQUIRED:-（未列出）}"

if [ "$DRY_RUN" -eq 1 ]; then
  echo "DryRun：未发起网络请求。"
  if [ "${#MISSING_EXISTING[@]}" -eq 0 ] && [ "$FORCE" -eq 0 ]; then
    echo "状态：runtime/ 中关键文件已齐全（不加 --force 时会跳过下载）。"
  else
    if [ "${#MISSING_EXISTING[@]}" -gt 0 ]; then
      echo "状态：将下载并解压（缺少: ${MISSING_EXISTING[*]}）"
    else
      echo "状态：将下载并解压（关键文件已存在，但指定了 --force）"
    fi
  fi
  exit 0
fi

if [ "${#MISSING_EXISTING[@]}" -eq 0 ] && [ "$FORCE" -eq 0 ]; then
  echo "[SKIP] runtime 关键文件已存在且齐全（${REQUIRED}）；使用 --force 可重新下载覆盖。"
  exit 0
fi

sha256_file() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum -- "$1" | awk '{print tolower($1)}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 -- "$1" | awk '{print tolower($1)}'
  elif command -v openssl >/dev/null 2>&1; then
    openssl dgst -sha256 -- "$1" | awk '{print tolower($NF)}'
  else
    return 1
  fi
}

WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/echosub-runtime-XXXXXX")" || { echo "无法创建临时目录。" >&2; exit 1; }
cleanup() { rm -rf "$WORK_DIR" 2>/dev/null || true; }
trap cleanup EXIT

ARCHIVE="$WORK_DIR/$FILE_NAME"
EXTRACT_DIR="$WORK_DIR/extract"
mkdir -p "$EXTRACT_DIR"

echo "[GET ] $DOWNLOAD_URL"
CURL_ARGS=(-fL --retry 3 --retry-delay 2 --connect-timeout 20 -o "$ARCHIVE")
if [ -t 2 ]; then CURL_ARGS+=(--progress-bar); else CURL_ARGS+=(-sS --progress-bar); fi
if ! curl "${CURL_ARGS[@]}" "$DOWNLOAD_URL"; then
  echo "[FAIL] 下载失败：$DOWNLOAD_URL" >&2
  exit 1
fi
ARCHIVE_SIZE="$(wc -c < "$ARCHIVE" | tr -d '[:space:]')"
echo "    已下载 $ARCHIVE_SIZE B"

if [ -n "$SHA" ]; then
  if [ "$SKIP_VERIFY" -eq 1 ]; then
    echo "    [WARN] 已用 --skip-verify 跳过 SHA-256 校验。"
  else
    ACTUAL_SHA="$(sha256_file "$ARCHIVE" 2>/dev/null || true)"
    if [ -z "$ACTUAL_SHA" ]; then
      echo "    [WARN] 未找到 sha256sum / shasum / openssl，无法校验；请手动核对。" >&2
    elif [ "$ACTUAL_SHA" != "$SHA" ]; then
      echo "    [FAIL] sha256 不一致。期望: $SHA / 实际: $ACTUAL_SHA" >&2
      exit 1
    else
      echo "    [OK] sha256 校验通过。"
    fi
  fi
else
  echo "警告：runtime.json 中 sha256 为空 —— 跳过校验。请从官方 release 填充精确 sha256 与 sizeBytes。" >&2
  echo "    本机计算值：sizeBytes=$ARCHIVE_SIZE  sha256=$(sha256_file "$ARCHIVE" 2>/dev/null || echo '无法计算')"
fi

echo "    解压归档…"
if command -v unzip >/dev/null 2>&1; then
  unzip -q -o "$ARCHIVE" -d "$EXTRACT_DIR" || { echo "[FAIL] 解压失败（unzip）。" >&2; exit 1; }
elif command -v python3 >/dev/null 2>&1; then
  python3 -m zipfile -e "$ARCHIVE" "$EXTRACT_DIR" || { echo "[FAIL] 解压失败（python3 zipfile）。" >&2; exit 1; }
elif command -v python >/dev/null 2>&1; then
  python -m zipfile -e "$ARCHIVE" "$EXTRACT_DIR" || { echo "[FAIL] 解压失败（python zipfile）。" >&2; exit 1; }
else
  echo "[FAIL] 找不到解压工具（unzip / python3 / python 均不可用）。可手动解压 $FILE_NAME 并把 *.dll 复制到 $DESTINATION。" >&2
  exit 1
fi

mkdir -p "$DESTINATION" || { echo "无法创建目标目录：$DESTINATION" >&2; exit 1; }

DLL_LIST="$(find "$EXTRACT_DIR" -type f -iname '*.dll' 2>/dev/null || true)"
if [ -z "$DLL_LIST" ]; then
  echo "[FAIL] 归档中没有找到 .dll 文件；请确认下载的是 llama.cpp 动态库 zip。" >&2
  exit 1
fi
while IFS= read -r F; do
  [ -n "$F" ] || continue
  BN="$(basename "$F")"
  cp -f "$F" "$DESTINATION/$BN"
  echo "    复制 $BN"
done <<< "$DLL_LIST"

# Post-check
STILL_MISSING=()
for f in "${REQ_FILES[@]:-}"; do
  [ -n "$f" ] || continue
  [ -f "$DESTINATION/$f" ] || STILL_MISSING+=("$f")
done
MISSING_REC=()
for f in "${REC_FILES[@]:-}"; do
  [ -n "$f" ] || continue
  [ -f "$DESTINATION/$f" ] || MISSING_REC+=("$f")
done
if [ "${#STILL_MISSING[@]}" -gt 0 ]; then
  echo "[FAIL] 解压后仍缺少关键文件: ${STILL_MISSING[*]}" >&2
  echo "       请确认 zip 内容，或手动把 llama.dll / ggml*.dll / ggml-vulkan.dll / libomp.dll 放到 runtime/。" >&2
  exit 1
fi
if [ "${#MISSING_REC[@]}" -gt 0 ]; then
  echo "警告：建议文件未出现（可能因版本打包差异）：${MISSING_REC[*]}" >&2
fi
echo "[OK] runtime 已就绪：$DESTINATION"
exit 0
