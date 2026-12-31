#!/usr/bin/env bash
# 按 models/models.json（schema v2）从远端下载 EchoSub 的模型 / TinyASR GGUF 语言包 / TinyLID（Bash：Git Bash / Linux / macOS）
#
# 说明：
#   - 安装包不包含任何模型；全部条目都需要联网远程下载。
#   - 下载源区分国内 / 国外（--region auto|cn|global，默认 auto 自动检测）：
#       cn     : ModelScope 优先 → HF 镜像（hf-mirror.com）→ HuggingFace
#       global : HuggingFace 优先 → ModelScope（若有）→ HF 镜像
#     清单条目的 sources.huggingface / sources.modelscope 为真实上游地址。
#   - HTTP Range 断点续传：未完成的下载保存在 <fileName>.part，下次自动续传。
#   - 下载完成后校验精确大小与 SHA-256（清单已带真实上游校验和）。
#
# 用法：
#   ./scripts/download-models.sh [选项]
#
# 选项：
#   --models <id[,id...]>       要下载的模型 id（可重复传入；默认 defaultActive 条目）
#   --kind <mt|asr|langpack|langid> 只下载某一类
#   --all                       下载清单中的全部条目
#   --region <auto|cn|global>   下载区域（默认 $ECHOSUB_DOWNLOAD_REGION 或 auto）
#   --manifest <path>           models.json 路径（默认 <repo>/models/models.json）
#   --destination <dir>         下载目录（默认 <repo>/models/files，已被 git 忽略）
#   --mirror <url>              HF 镜像前缀（默认 https://hf-mirror.com，或 $ECHOSUB_HF_MIRROR）
#   --endpoint <url>            HF 兼容端点（默认 $HF_ENDPOINT；优先于默认镜像）
#   --force                     即使目标文件已存在也重新下载
#   --no-verify                 跳过 SHA-256 校验（不推荐）
#   --dry-run                   只打印下载计划，不发起网络请求
#   -h, --help                  显示帮助
#
# 对应脚本：scripts/download-models.ps1

set -u

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
MANIFEST="$REPO_ROOT/models/models.json"
DESTINATION="$REPO_ROOT/models/files"
FILTER_IDS=""
KIND=""
ALL=0
FORCE=0
NO_VERIFY=0
DRY_RUN=0
REGION="${ECHOSUB_DOWNLOAD_REGION:-auto}"
MIRROR="${ECHOSUB_HF_MIRROR:-}"
ENDPOINT="${HF_ENDPOINT:-}"

usage() { sed -n '2,30p' "$0" | sed 's/^# \{0,1\}//'; }

while [ $# -gt 0 ]; do
  case "$1" in
    --models) [ $# -ge 2 ] || { echo "--models 需要参数" >&2; exit 2; }; FILTER_IDS="$FILTER_IDS,$2"; shift 2 ;;
    --models=*) FILTER_IDS="$FILTER_IDS,${1#*=}"; shift ;;
    --kind) [ $# -ge 2 ] || { echo "--kind 需要参数" >&2; exit 2; }; KIND="$2"; shift 2 ;;
    --kind=*) KIND="${1#*=}"; shift ;;
    --all) ALL=1; shift ;;
    --region) [ $# -ge 2 ] || { echo "--region 需要参数" >&2; exit 2; }; REGION="$2"; shift 2 ;;
    --region=*) REGION="${1#*=}"; shift ;;
    --manifest) [ $# -ge 2 ] || { echo "--manifest 需要参数" >&2; exit 2; }; MANIFEST="$2"; shift 2 ;;
    --manifest=*) MANIFEST="${1#*=}"; shift ;;
    --destination) [ $# -ge 2 ] || { echo "--destination 需要参数" >&2; exit 2; }; DESTINATION="$2"; shift 2 ;;
    --destination=*) DESTINATION="${1#*=}"; shift ;;
    --mirror) [ $# -ge 2 ] || { echo "--mirror 需要参数" >&2; exit 2; }; MIRROR="$2"; shift 2 ;;
    --mirror=*) MIRROR="${1#*=}"; shift ;;
    --endpoint) [ $# -ge 2 ] || { echo "--endpoint 需要参数" >&2; exit 2; }; ENDPOINT="$2"; shift 2 ;;
    --endpoint=*) ENDPOINT="${1#*=}"; shift ;;
    --force) FORCE=1; shift ;;
    --no-verify) NO_VERIFY=1; shift ;;
    --dry-run) DRY_RUN=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "未知参数: $1（使用 --help 查看用法）" >&2; exit 2 ;;
  esac
done

case "$KIND" in
  ''|mt|asr|langpack|langid) ;;
  *) echo "--kind 只支持 mt | asr | langpack | langid" >&2; exit 2 ;;
esac
case "$REGION" in
  auto|cn|global) ;;
  *) echo "--region 只支持 auto | cn | global" >&2; exit 2 ;;
esac

# HF mirror base: explicit --mirror / ECHOSUB_HF_MIRROR, else --endpoint / HF_ENDPOINT, else hf-mirror.com.
HF_MIRROR="${MIRROR:-${ENDPOINT:-https://hf-mirror.com}}"

detect_region() {
  if [ "$REGION" != "auto" ]; then echo "$REGION"; return; fi
  local loc="${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}"
  case "$loc" in
    zh_CN*|zh-CN*|zh_SG*|zh-Hans*) echo cn; return ;;
  esac
  local off="+0000"
  off="$(date +%z 2>/dev/null || echo +0000)"
  local sign="${off:0:1}" hh="${off:1:2}"
  hh=$((10#${hh:-0}))
  if [ "$sign" = "+" ] && [ "$hh" -ge 5 ] && [ "$hh" -le 9 ]; then echo cn; else echo global; fi
}
RESOLVED_REGION="$(detect_region)"

[ -f "$MANIFEST" ] || { echo "找不到模型清单：$MANIFEST" >&2; exit 2; }
command -v node >/dev/null 2>&1 || { echo "需要 Node.js 来解析 JSON 清单（node 不在 PATH 中）。" >&2; exit 2; }
if [ "$DRY_RUN" -eq 0 ] && ! command -v curl >/dev/null 2>&1; then
  echo "需要 curl（Windows 10+ 自带 curl.exe，Git Bash / macOS / Linux 一般已安装）。" >&2
  exit 2
fi

format_bytes() {
  awk -v b="$1" 'BEGIN {
    b = b + 0;
    if (b >= 1073741824) printf "%.2f GiB", b / 1073741824;
    else if (b >= 1048576) printf "%.1f MiB", b / 1048576;
    else if (b >= 1024) printf "%.0f KiB", b / 1024;
    else printf "%d B", b;
  }'
}
file_size() { wc -c < "$1" | tr -d '[:space:]'; }
sha256_file() {
  # Read from stdin so coreutils never escapes a Windows backslash path with a leading "\\".
  if command -v sha256sum >/dev/null 2>&1; then sha256sum < "$1" | awk '{print tolower($1)}';
  elif command -v shasum >/dev/null 2>&1; then shasum -a 256 < "$1" | awk '{print tolower($1)}';
  elif command -v openssl >/dev/null 2>&1; then openssl dgst -sha256 < "$1" | awk '{print tolower($NF)}';
  else return 1; fi
}

# build_candidates <hf_url> <ms_url> <region> <hf_mirror_base> -> candidate URLs, one per line
build_candidates() {
  local hf="$1" ms="$2" region="$3" mirror_base="$4"
  local mirror=""
  case "$hf" in
    https://huggingface.co/*) mirror="${mirror_base%/}/${hf#https://huggingface.co/}" ;;
  esac
  local -a order=()
  if [ "$region" = "cn" ]; then order=("$ms" "$mirror" "$hf"); else order=("$hf" "$ms" "$mirror"); fi
  local -a seen=()
  local u dup s
  for u in "${order[@]}"; do
    [ -n "$u" ] || continue
    dup=0
    for s in "${seen[@]:-}"; do [ "$s" = "$u" ] && dup=1 && break; done
    if [ "$dup" -eq 0 ]; then seen+=("$u"); printf '%s\n' "$u"; fi
  done
}

# Fields: id \t kind \t name \t fileName \t sizeBytes \t sha256 \t defaultActive \t hfUrl \t msUrl
RECORDS="$(
  FILTER_IDS="$FILTER_IDS" KIND="$KIND" ALL="$ALL" node -e '
    const fs = require("fs");
    const manifest = JSON.parse(fs.readFileSync(process.argv[1], "utf8"));
    const models = Array.isArray(manifest.models) ? manifest.models : [];
    const filter = (process.env.FILTER_IDS || "").split(",").map((s) => s.trim().toLowerCase()).filter(Boolean);
    const kind = (process.env.KIND || "").trim();
    const all = process.env.ALL === "1";
    if (!models.length) { console.error("模型清单为空或格式不正确（缺少 models 数组）。"); process.exit(2); }
    if (filter.length) {
      const known = new Set(models.map((m) => String(m.id).toLowerCase()));
      for (const id of filter) if (!known.has(id)) { console.error(`清单中没有 id = "${id}" 的模型。`); process.exit(2); }
    }
    for (const m of models) {
      const id = String(m.id);
      if (filter.length) {
        if (!filter.includes(id.toLowerCase())) continue;
        if (kind && String(m.kind) !== kind) continue;
      } else if (kind) {
        if (String(m.kind) !== kind) continue;
      } else if (!all && !m.defaultActive) continue;
      const src = m.sources || {};
      const fields = [
        id, String(m.kind ?? ""), String(m.name ?? ""), String(m.fileName ?? ""),
        String(m.sizeBytes ?? 0), String(m.sha256 ?? "").trim().toLowerCase(),
        m.defaultActive ? "1" : "0", String(src.huggingface ?? ""), String(src.modelscope ?? ""),
      ].map((v) => String(v).replace(/[\x00-\x1f]/g, " "));
      process.stdout.write(fields.join("\x1f") + "\n");
    }
  ' "$MANIFEST"
)" || { echo "解析模型清单失败：$MANIFEST" >&2; exit 2; }

if [ -z "$RECORDS" ]; then
  echo "没有匹配的模型条目（可加 --all 或检查 --models / --kind）。"
  exit 0
fi

if [ "$DRY_RUN" -eq 1 ]; then
  echo "EchoSub download plan · manifest: $MANIFEST"
  echo "目标目录: $DESTINATION"
  echo "下载区域: $RESOLVED_REGION（--region=$REGION；cn=ModelScope优先，global=HuggingFace优先）"
  echo "HF 镜像: $HF_MIRROR"
  echo "------------------------------------------------------------------------"
  while IFS=$'\x1f' read -r ID KINDV NAME FILE_NAME SIZE_BYTES SHA DEF_ACTIVE HF_URL MS_URL; do
    [ -n "$ID" ] || continue
    FINAL_PATH="$DESTINATION/$FILE_NAME"
    STATE="待下载"
    if [ -f "$FINAL_PATH" ]; then STATE="已存在（--force 才会重下）"; elif [ -f "$FINAL_PATH.part" ]; then STATE="有 .part，将续传"; fi
    echo "[$KINDV] $ID  ($FILE_NAME, $(format_bytes "$SIZE_BYTES"), $STATE)  -> $FINAL_PATH"
    echo "    校验: sha256 = $SHA"
    CANDIDATES="$(build_candidates "$HF_URL" "$MS_URL" "$RESOLVED_REGION" "$HF_MIRROR")"
    if [ -z "$CANDIDATES" ]; then echo "    ⚠ 清单中该条目没有可用下载地址"; else
      while IFS= read -r CAND; do [ -n "$CAND" ] && echo "    <- $CAND"; done <<< "$CANDIDATES"
    fi
  done <<< "$RECORDS"
  exit 0
fi

mkdir -p "$DESTINATION" || { echo "无法创建下载目录：$DESTINATION" >&2; exit 2; }

echo "EchoSub 模型下载 · 区域: $RESOLVED_REGION · 目录: $DESTINATION"
echo "------------------------------------------------------------------------"

FAILED=0
while IFS=$'\x1f' read -r ID KINDV NAME FILE_NAME SIZE_BYTES SHA DEF_ACTIVE HF_URL MS_URL; do
  [ -n "$ID" ] || continue
  FILE_NAME="$(basename "$FILE_NAME")"
  FINAL_PATH="$DESTINATION/$FILE_NAME"
  PART_PATH="$FINAL_PATH.part"

  if [ "$FORCE" -eq 1 ]; then rm -f "$FINAL_PATH" "$PART_PATH"; fi

  if [ -f "$FINAL_PATH" ]; then
    ACTUAL_SIZE="$(file_size "$FINAL_PATH")"
    if [ "$ACTUAL_SIZE" = "$SIZE_BYTES" ] || [ -z "$SIZE_BYTES" ]; then
      if [ "$NO_VERIFY" -eq 1 ] || [ -z "$SHA" ]; then
        echo "[SKIP]    $ID  已存在（$FILE_NAME, $(format_bytes "$ACTUAL_SIZE")）"
        continue
      fi
      ACTUAL_SHA="$(sha256_file "$FINAL_PATH" | tr 'A-F' 'a-f')"
      if [ "$ACTUAL_SHA" = "$SHA" ]; then
        echo "[SKIP]    $ID  已存在且 sha256 校验通过（$FILE_NAME）"
        continue
      fi
      echo "[WARN]    $ID  已存在但 sha256 不匹配，重新下载"
      rm -f "$FINAL_PATH" "$PART_PATH"
    else
      echo "[WARN]    $ID  已存在但大小不一致（$ACTUAL_SIZE != $SIZE_BYTES），重新下载"
      rm -f "$FINAL_PATH" "$PART_PATH"
    fi
  fi

  CANDIDATES="$(build_candidates "$HF_URL" "$MS_URL" "$RESOLVED_REGION" "$HF_MIRROR")"
  if [ -z "$CANDIDATES" ]; then
    echo "[FAIL]    $ID  清单没有可用下载地址" >&2
    FAILED=$((FAILED + 1))
    continue
  fi

  echo "==> [$KINDV] $ID  $NAME"
  echo "    $FILE_NAME · 预期 $(format_bytes "$SIZE_BYTES") · 区域 $RESOLVED_REGION"
  OK=0
  while IFS= read -r URL; do
    [ -n "$URL" ] || continue
    echo "    <- $URL"
    if [ -f "$PART_PATH" ]; then curl -fL -C - --retry 3 --retry-delay 2 --connect-timeout 20 -o "$PART_PATH" "$URL" || true
    else curl -fL --retry 3 --retry-delay 2 --connect-timeout 20 -o "$PART_PATH" "$URL" || true; fi
    if [ -s "$PART_PATH" ]; then
      ACTUAL_SIZE="$(file_size "$PART_PATH")"
      if [ -n "$SIZE_BYTES" ] && [ "$ACTUAL_SIZE" != "$SIZE_BYTES" ]; then
        echo "    ✗ 大小不符（$ACTUAL_SIZE != $SIZE_BYTES），尝试下一个下载源" >&2
        continue
      fi
      if [ "$NO_VERIFY" -eq 0 ] && [ -n "$SHA" ]; then
        ACTUAL_SHA="$(sha256_file "$PART_PATH" | tr 'A-F' 'a-f')"
        if [ "$ACTUAL_SHA" != "$SHA" ]; then
          echo "    ✗ SHA256 校验失败（$ACTUAL_SHA != $SHA），删除并尝试下一个下载源" >&2
          rm -f "$PART_PATH"
          continue
        fi
      fi
      mv -f "$PART_PATH" "$FINAL_PATH"
      echo "    ✓ 下载完成并校验通过：$FINAL_PATH"
      OK=1
      break
    fi
    echo "    ✗ 下载失败，尝试下一个下载源" >&2
  done <<< "$CANDIDATES"
  if [ "$OK" -ne 1 ]; then
    echo "[FAIL]    $ID  所有下载源均失败" >&2
    FAILED=$((FAILED + 1))
  fi
done <<< "$RECORDS"

echo "------------------------------------------------------------------------"
if [ "$FAILED" -gt 0 ]; then
  echo "完成，但有 $FAILED 个模型下载失败。" >&2
  exit 1
fi
echo "全部模型下载完成（$DESTINATION）。"
