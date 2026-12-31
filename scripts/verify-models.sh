#!/usr/bin/env bash
# 按 models/models.json 校验已下载模型文件的大小与 SHA-256（Bash：Git Bash / Linux / macOS）
#
# 用法：
#   ./scripts/verify-models.sh [选项]
#
# 选项：
#   --models <id[,id...]>   只校验指定 id（可重复传入；默认校验全部条目）
#   --kind <mt|asr|langpack|langid> 只校验某一类
#   --skip-missing          本地不存在的文件记为 SKIP，不计失败
#   --no-hash               跳过 SHA-256 计算（只比大小，大文件省时）
#   --manifest <path>       models.json 路径（默认 <repo>/models/models.json）
#   --destination <dir>     模型文件目录（默认 <repo>/models/files）
#   -h, --help              显示帮助
#
# 语义：
#   - sha256 非空且一致          -> [OK]
#   - sha256 非空且不一致        -> [FAIL]
#   - sha256 为空                -> 只校验大小；一致 -> [OK]（注明未校验哈希）；
#                                   不一致或没有 sizeBytes -> [FAIL]/[WARN]
#   - 本脚本绝不伪造校验和；清单 sha256 为空时只告警。
# 任一 FAIL 退出码为 1，否则 0；参数/环境错误为 2。
#
# 对应脚本：scripts/verify-models.ps1

set -u

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
MANIFEST="$REPO_ROOT/models/models.json"
DESTINATION="$REPO_ROOT/models/files"
FILTER_IDS=""
KIND=""
SKIP_MISSING=0
NO_HASH=0

usage() { sed -n '2,24p' "$0" | sed 's/^# \{0,1\}//'; }

while [ $# -gt 0 ]; do
  case "$1" in
    --models) [ $# -ge 2 ] || { echo "--models 需要参数" >&2; exit 2; }; FILTER_IDS="$FILTER_IDS,$2"; shift 2 ;;
    --models=*) FILTER_IDS="$FILTER_IDS,${1#*=}"; shift ;;
    --kind) [ $# -ge 2 ] || { echo "--kind 需要参数" >&2; exit 2; }; KIND="$2"; shift 2 ;;
    --kind=*) KIND="${1#*=}"; shift ;;
    --skip-missing) SKIP_MISSING=1; shift ;;
    --no-hash) NO_HASH=1; shift ;;
    --manifest) [ $# -ge 2 ] || { echo "--manifest 需要参数" >&2; exit 2; }; MANIFEST="$2"; shift 2 ;;
    --manifest=*) MANIFEST="${1#*=}"; shift ;;
    --destination) [ $# -ge 2 ] || { echo "--destination 需要参数" >&2; exit 2; }; DESTINATION="$2"; shift 2 ;;
    --destination=*) DESTINATION="${1#*=}"; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "未知参数: $1（使用 --help 查看用法）" >&2; exit 2 ;;
  esac
done

case "$KIND" in
  ''|mt|asr|langpack|langid|langid) ;;
  *) echo "--kind 只支持 mt | asr | langpack | langid" >&2; exit 2 ;;
esac

[ -f "$MANIFEST" ] || { echo "找不到模型清单：$MANIFEST" >&2; exit 2; }
command -v node >/dev/null 2>&1 || { echo "需要 Node.js 来解析 JSON 清单（node 不在 PATH 中）。" >&2; exit 2; }
command -v sha256sum >/dev/null 2>&1 && HAVE_SHA256SUM=1 || HAVE_SHA256SUM=0

# --- SHA-256 helper ---------------------------------------------------------
compute_sha256() {
  local file="$1"
  if [ "$HAVE_SHA256SUM" -eq 1 ]; then
    sha256sum < "$file" | awk '{print $1}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 < "$file" | awk '{print $1}'
  elif command -v openssl >/dev/null 2>&1; then
    openssl dgst -sha256 < "$file" | awk '{print $NF}'
  else
    return 1
  fi
}

if [ "$NO_HASH" -eq 0 ] && ! command -v sha256sum >/dev/null 2>&1 && ! command -v shasum >/dev/null 2>&1 && ! command -v openssl >/dev/null 2>&1; then
  echo "警告：未找到 sha256sum / shasum / openssl，无法计算 SHA-256，将仅校验大小。" >&2
  NO_HASH=1
fi

# --- Read manifest through node -> TSV records ------------------------------
# Fields: id \t kind \t fileName \t sizeBytes \t sha256 \t name
RECORDS="$(
  FILTER_IDS="$FILTER_IDS" KIND="$KIND" node -e '
    const fs = require("fs");
    const manifest = JSON.parse(fs.readFileSync(process.argv[1], "utf8"));
    const models = Array.isArray(manifest.models) ? manifest.models : [];
    const filter = (process.env.FILTER_IDS || "").split(",").map((s) => s.trim().toLowerCase()).filter(Boolean);
    const kind = (process.env.KIND || "").trim();
    if (filter.length) {
      const known = new Set(models.map((m) => String(m.id).toLowerCase()));
      for (const id of filter) if (!known.has(id)) console.error(`警告：清单中没有 id = "${id}" 的模型，已忽略。`);
    }
    for (const m of models) {
      const id = String(m.id);
      if (filter.length && !filter.includes(id.toLowerCase())) continue;
      if (kind && String(m.kind) !== kind) continue;
      const fields = [
        id,
        String(m.kind ?? ""),
        String(m.fileName ?? ""),
        String(m.sizeBytes ?? 0),
        String(m.sha256 ?? "").trim().toLowerCase(),
        String(m.name ?? ""),
      ].map((v) => String(v).replace(/[\x00-\x1f]/g, " "));
      process.stdout.write(fields.join("\x1f") + "\n");
    }
  ' "$MANIFEST"
)" || { echo "解析模型清单失败：$MANIFEST" >&2; exit 2; }

if [ -z "$RECORDS" ]; then
  echo "没有匹配的模型条目。"
  exit 0
fi

echo "EchoSub model verify · manifest: $MANIFEST"
echo "目标目录: $DESTINATION"
echo "------------------------------------------------------------------------"

OK_COUNT=0; FAIL_COUNT=0; MISSING_COUNT=0; SKIP_COUNT=0; WARN_COUNT=0

while IFS=$'\x1f' read -r ID KINDV FILE_NAME SIZE_BYTES SHA NAME; do
  [ -n "$ID" ] || continue
  PATH_FILE="$DESTINATION/$FILE_NAME"

  if [ ! -f "$PATH_FILE" ]; then
    if [ "$SKIP_MISSING" -eq 1 ]; then
      SKIP_COUNT=$((SKIP_COUNT + 1))
      echo "[SKIP]    $ID  (未下载: $FILE_NAME)"
    else
      MISSING_COUNT=$((MISSING_COUNT + 1))
      FAIL_COUNT=$((FAIL_COUNT + 1))
      echo "[MISSING] $ID  (期望文件: $PATH_FILE)"
    fi
    continue
  fi

  ACTUAL_SIZE="$(wc -c < "$PATH_FILE" | tr -d '[:space:]')"
  SIZE_KNOWN=0
  SIZE_MATCH=0
  if [ -n "$SIZE_BYTES" ] && [ "$SIZE_BYTES" != "0" ]; then
    SIZE_KNOWN=1
    [ "$ACTUAL_SIZE" = "$SIZE_BYTES" ] && SIZE_MATCH=1
  fi

  if [ "$NO_HASH" -eq 0 ] && [ -n "$SHA" ]; then
    ACTUAL_HASH="$(compute_sha256 "$PATH_FILE" | tr 'A-F' 'a-f')"
    if [ "$ACTUAL_HASH" = "$SHA" ]; then
      OK_COUNT=$((OK_COUNT + 1))
      if [ "$SIZE_KNOWN" -eq 1 ] && [ "$SIZE_MATCH" -eq 0 ]; then
        WARN_COUNT=$((WARN_COUNT + 1))
        echo "[OK]      $ID  sha256 校验通过 (大小与清单不一致: 清单 $SIZE_BYTES B / 实际 $ACTUAL_SIZE B，请更新 sizeBytes)"
      else
        echo "[OK]      $ID  sha256 校验通过 ($ACTUAL_SIZE B)"
      fi
    else
      FAIL_COUNT=$((FAIL_COUNT + 1))
      echo "[FAIL]    $ID  sha256 不一致"
      echo "          期望: $SHA"
      echo "          实际: $ACTUAL_HASH"
    fi
    continue
  fi

  if [ "$NO_HASH" -eq 1 ] && [ -n "$SHA" ]; then
    if [ "$SIZE_KNOWN" -eq 1 ] && [ "$SIZE_MATCH" -eq 1 ]; then
      OK_COUNT=$((OK_COUNT + 1))
      echo "[OK]      $ID  size 校验通过 ($ACTUAL_SIZE B；已用 --no-hash 跳过 SHA-256)"
    elif [ "$SIZE_KNOWN" -eq 0 ]; then
      WARN_COUNT=$((WARN_COUNT + 1))
      echo "[WARN]    $ID  已跳过哈希且清单无 sizeBytes，无法校验"
    else
      FAIL_COUNT=$((FAIL_COUNT + 1))
      echo "[FAIL]    $ID  大小不一致: 清单 $SIZE_BYTES B / 实际 $ACTUAL_SIZE B（已用 --no-hash 跳过 SHA-256）"
    fi
    continue
  fi

  # Manifest has no sha256 for this entry.
  if [ "$SIZE_KNOWN" -eq 0 ]; then
    WARN_COUNT=$((WARN_COUNT + 1))
    echo "[WARN]    $ID  文件存在 ($ACTUAL_SIZE B)，但清单未填写 sizeBytes / sha256，无法校验"
  elif [ "$SIZE_MATCH" -eq 1 ]; then
    OK_COUNT=$((OK_COUNT + 1))
    echo "[OK]      $ID  size 校验通过 ($ACTUAL_SIZE B)；⚠ 清单 sha256 为空，未做哈希校验（请从官方来源填入）"
  else
    FAIL_COUNT=$((FAIL_COUNT + 1))
    echo "[FAIL]    $ID  大小不一致: 清单 $SIZE_BYTES B / 实际 $ACTUAL_SIZE B；且清单 sha256 为空，无法确认文件完整性"
    echo "          如文件来自官方来源，请把 models.json 的 sizeBytes 更新为 $ACTUAL_SIZE 并填入官方 sha256。"
  fi
done <<< "$RECORDS"

echo "------------------------------------------------------------------------"
echo "Summary: $OK_COUNT ok, $WARN_COUNT warn, $FAIL_COUNT failed, $MISSING_COUNT missing, $SKIP_COUNT skipped"
if [ "$FAIL_COUNT" -gt 0 ]; then
  echo "结果：校验未通过。"
  exit 1
fi
echo "结果：校验通过（⚠ 标记的条目仅做了大小校验，sha256 仍为空）。"
exit 0
