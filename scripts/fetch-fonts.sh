#!/usr/bin/env bash
# 下载 Noto Sans CJK 字幕字体（简中 + 日文 Regular）到 assets/fonts/（Bash）
#
# 字幕默认字体为 "Noto Sans CJK"，需要同时覆盖中文与日文字形以免缺字。本脚本下载：
#   - NotoSansCJKsc-Regular.otf（简体中文）
#   - NotoSansCJKjp-Regular.otf（日文）
# 到 assets/fonts/（不提交到仓库；字体每个约 16 MB）。
#
# 许可证：Noto Sans CJK 采用 SIL Open Font License 1.1（OFL-1.1），随应用分发时需附带
# OFL 文本（详见 assets/fonts/README.md）。
#
# 地址覆盖（优先级从高到低）：
#   - 环境变量 ECHOSUB_FONT_SC_URL / ECHOSUB_FONT_JP_URL（单文件完整 URL）
#   - --base-url / 环境变量 ECHOSUB_FONT_BASE_URL（Sans/OTF 目录的 base URL）
#   - 内置默认：https://raw.githubusercontent.com/notofonts/noto-cjk/main/Sans/OTF
#
# 用法：
#   ./scripts/fetch-fonts.sh [选项]
#
# 选项：
#   --base-url <url>     Sans/OTF 目录的 base URL
#   --destination <dir>  输出目录（默认 <repo>/assets/fonts）
#   --force              即使目标文件已存在（>= 1 MB）也重新下载
#   --dry-run            只打印下载计划，不发起网络请求
#   -h, --help           显示帮助
#
# 对应脚本：scripts/fetch-fonts.ps1

set -u

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
DESTINATION="$REPO_ROOT/assets/fonts"
BASE_URL_ARG=""
FORCE=0
DRY_RUN=0

usage() { sed -n '2,28p' "$0" | sed 's/^# \{0,1\}//'; }

while [ $# -gt 0 ]; do
  case "$1" in
    --base-url) [ $# -ge 2 ] || { echo "--base-url 需要参数" >&2; exit 2; }; BASE_URL_ARG="$2"; shift 2 ;;
    --base-url=*) BASE_URL_ARG="${1#*=}"; shift ;;
    --destination) [ $# -ge 2 ] || { echo "--destination 需要参数" >&2; exit 2; }; DESTINATION="$2"; shift 2 ;;
    --destination=*) DESTINATION="${1#*=}"; shift ;;
    --force) FORCE=1; shift ;;
    --dry-run) DRY_RUN=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "未知参数: $1（使用 --help 查看用法）" >&2; exit 2 ;;
  esac
done

DEFAULT_BASE="https://raw.githubusercontent.com/notofonts/noto-cjk/main/Sans/OTF"
if [ -n "$BASE_URL_ARG" ]; then
  BASE_URL="$BASE_URL_ARG"
elif [ -n "${ECHOSUB_FONT_BASE_URL:-}" ]; then
  BASE_URL="$ECHOSUB_FONT_BASE_URL"
else
  BASE_URL="$DEFAULT_BASE"
fi
BASE_URL="${BASE_URL%/}"

# file|lang|relpath|envvar
FONTS=(
  "NotoSansCJKsc-Regular.otf|简体中文|SimplifiedChinese/NotoSansCJKsc-Regular.otf|ECHOSUB_FONT_SC_URL"
  "NotoSansCJKjp-Regular.otf|日文|Japanese/NotoSansCJKjp-Regular.otf|ECHOSUB_FONT_JP_URL"
)

MIN_FONT_BYTES=1048576

human_size() {
  awk -v b="$1" 'BEGIN { b = b + 0; if (b >= 1048576) printf "%.1f MiB", b / 1048576; else if (b >= 1024) printf "%.0f KiB", b / 1024; else printf "%d B", b }'
}

font_url() {
  # font_url <relpath> <envvar>
  local rel="$1" envvar="$2"
  local override="${!envvar:-}"
  if [ -n "$override" ]; then
    printf '%s' "$override"
  else
    printf '%s/%s' "$BASE_URL" "$rel"
  fi
}

if [ "$DRY_RUN" -eq 0 ]; then
  command -v curl >/dev/null 2>&1 || { echo "需要 curl 来下载字体。" >&2; exit 2; }
fi

echo "EchoSub fetch-fonts · Noto Sans CJK (OFL-1.1)"
echo "  目标目录 : $DESTINATION"
echo "  基础地址 : $BASE_URL"

if [ "$DRY_RUN" -eq 1 ]; then
  echo "DryRun：未发起网络请求。"
  for SPEC in "${FONTS[@]}"; do
    IFS='|' read -r FILE LANG RELPATH ENVVAR <<< "$SPEC"
    URL="$(font_url "$RELPATH" "$ENVVAR")"
    PATH_FILE="$DESTINATION/$FILE"
    STATE="待下载"
    if [ -f "$PATH_FILE" ]; then
      LEN="$(wc -c < "$PATH_FILE" | tr -d '[:space:]')"
      if [ "$LEN" -ge "$MIN_FONT_BYTES" ]; then STATE="已存在 ($(human_size "$LEN")，加 --force 可重下)"; else STATE="已存在但过小，将重新下载"; fi
    fi
    echo "  [$LANG] $FILE  <- $URL  ($STATE)"
  done
  echo "许可证：SIL Open Font License 1.1 —— 分发时请随附 OFL 文本（见 assets/fonts/README.md）。"
  exit 0
fi

mkdir -p "$DESTINATION" || { echo "无法创建目录：$DESTINATION" >&2; exit 2; }

OK_COUNT=0; SKIP_COUNT=0; FAIL_COUNT=0

for SPEC in "${FONTS[@]}"; do
  IFS='|' read -r FILE LANG RELPATH ENVVAR <<< "$SPEC"
  URL="$(font_url "$RELPATH" "$ENVVAR")"
  PATH_FILE="$DESTINATION/$FILE"
  PART_FILE="$PATH_FILE.part"

  if [ -f "$PATH_FILE" ]; then
    LEN="$(wc -c < "$PATH_FILE" | tr -d '[:space:]')"
    if [ "$LEN" -ge "$MIN_FONT_BYTES" ] && [ "$FORCE" -eq 0 ]; then
      echo "[SKIP] $FILE 已存在 ($(human_size "$LEN"))；加 --force 可重新下载。"
      SKIP_COUNT=$((SKIP_COUNT + 1))
      continue
    fi
    if [ "$FORCE" -eq 1 ]; then rm -f "$PATH_FILE"; fi
  fi

  echo "[GET ] $FILE  <- $URL"
  rm -f "$PART_FILE"
  CURL_ARGS=(-fL --retry 3 --retry-delay 2 --connect-timeout 20 -o "$PART_FILE")
  if [ -t 2 ]; then CURL_ARGS+=(--progress-bar); else CURL_ARGS+=(-sS --progress-bar); fi
  if ! curl "${CURL_ARGS[@]}" "$URL"; then
    echo "    [FAIL] 下载失败：$URL" >&2
    rm -f "$PART_FILE"
    FAIL_COUNT=$((FAIL_COUNT + 1))
    continue
  fi

  ACTUAL_SIZE="$(wc -c < "$PART_FILE" | tr -d '[:space:]')"
  if [ "$ACTUAL_SIZE" -lt "$MIN_FONT_BYTES" ]; then
    echo "    [FAIL] 文件过小 ($ACTUAL_SIZE B)，可能下载到了错误页面；已删除。可用 --base-url 或 ECHOSUB_FONT_*_URL 覆盖地址。" >&2
    rm -f "$PART_FILE"
    FAIL_COUNT=$((FAIL_COUNT + 1))
    continue
  fi
  mv -f "$PART_FILE" "$PATH_FILE"
  SHA=""
  if command -v sha256sum >/dev/null 2>&1; then
    SHA="$(sha256sum -- "$PATH_FILE" | awk '{print $1}')"
  elif command -v shasum >/dev/null 2>&1; then
    SHA="$(shasum -a 256 -- "$PATH_FILE" | awk '{print $1}')"
  fi
  if [ -n "$SHA" ]; then
    echo "    [OK] $FILE  $(human_size "$ACTUAL_SIZE")  sha256=$SHA"
  else
    echo "    [OK] $FILE  $(human_size "$ACTUAL_SIZE")"
  fi
  OK_COUNT=$((OK_COUNT + 1))
done

echo "------------------------------------------------------------------------"
echo "Summary: $OK_COUNT ok, $SKIP_COUNT skipped, $FAIL_COUNT failed"
echo "提示：Noto Sans CJK 采用 SIL OFL 1.1；随应用分发时请附带 OFL 许可证文本（见 assets/fonts/README.md）。"
if [ "$FAIL_COUNT" -gt 0 ]; then
  echo "结果：部分字体下载失败。"
  exit 1
fi
echo "结果：完成。"
exit 0
