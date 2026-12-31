#!/usr/bin/env bash
# EchoSub 跨平台基础环境初始化（Bash：Windows Git Bash / macOS / Linux）
#
# 依次执行：
#   1. 工具链自检（scripts/check-env.sh）
#   2. 前端依赖安装（apps/desktop：pnpm install；可选 --mobile 也安装 apps/mobile）
#   3. Rust 依赖拉取（cargo fetch：核心 workspace + Tauri 壳）
#   4. 推理运行时动态库（scripts/fetch-runtime.sh，可选 --skip-runtime）
#   5. 字幕字体（scripts/fetch-fonts.sh，可选 --skip-fonts）
#   6. 远端模型下载（scripts/download-models.sh，默认下载 defaultActive 必需模型到
#      应用模型目录，应用启动后可自动识别并使用；可用 --skip-models 跳过）
#
# 用法：
#   ./scripts/bootstrap.sh [选项]
#
# 选项：
#   --region <auto|cn|global>  模型下载区域（默认 auto：中国 ModelScope / 国外 HuggingFace）
#   --models-dir <dir>         模型下载目录（默认：当前平台的应用模型目录）
#   --mirror <url>             HF 镜像前缀（默认 https://hf-mirror.com）
#   --skip-models              跳过模型下载
#   --skip-runtime             跳过 llama.cpp 运行时下载
#   --skip-fonts               跳过字体下载
#   --mobile                   同时安装 app/mobile 依赖（Expo）
#   -h, --help                 显示帮助
#
# 对应脚本：scripts/bootstrap.ps1

set -euo pipefail

REGION="${ECHOSUB_DOWNLOAD_REGION:-auto}"
MODELS_DIR=""
MIRROR="${ECHOSUB_HF_MIRROR:-}"
SKIP_MODELS=0
SKIP_RUNTIME=0
SKIP_FONTS=0
MOBILE=0

usage() { sed -n '2,28p' "$0" | sed 's/^# \{0,1\}//'; }

while [ $# -gt 0 ]; do
  case "$1" in
    --region) [ $# -ge 2 ] || { echo "--region 需要参数" >&2; exit 2; }; REGION="$2"; shift 2 ;;
    --region=*) REGION="${1#*=}"; shift ;;
    --models-dir) [ $# -ge 2 ] || { echo "--models-dir 需要参数" >&2; exit 2; }; MODELS_DIR="$2"; shift 2 ;;
    --models-dir=*) MODELS_DIR="${1#*=}"; shift ;;
    --mirror) [ $# -ge 2 ] || { echo "--mirror 需要参数" >&2; exit 2; }; MIRROR="$2"; shift 2 ;;
    --mirror=*) MIRROR="${1#*=}"; shift ;;
    --skip-models) SKIP_MODELS=1; shift ;;
    --skip-runtime) SKIP_RUNTIME=1; shift ;;
    --skip-fonts) SKIP_FONTS=1; shift ;;
    --mobile) MOBILE=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "未知参数: $1（使用 --help 查看用法）" >&2; exit 2 ;;
  esac
done

case "$REGION" in auto|cn|global) ;; *) echo "--region 只支持 auto | cn | global" >&2; exit 2 ;; esac

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$REPO_ROOT"

UNAME_S="$(uname -s 2>/dev/null || echo unknown)"
if [ -z "$MODELS_DIR" ]; then
  case "$UNAME_S" in
    Darwin) MODELS_DIR="$HOME/Library/Application Support/com.echosub.app/models" ;;
    MINGW*|MSYS*|CYGWIN*|Windows_NT)
      MODELS_DIR="${LOCALAPPDATA:-$HOME/AppData/Local}/com.echosub.app/models" ;;
    *) MODELS_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/com.echosub.app/models" ;;
  esac
fi

echo "EchoSub bootstrap · platform: $UNAME_S · models: $MODELS_DIR · region: $REGION"
echo "========================================================================"

echo "[1/6] 工具链自检"
bash "$SCRIPT_DIR/check-env.sh"

echo "[2/6] 安装桌面端前端依赖（apps/desktop）"
(cd "$REPO_ROOT/apps/desktop" && pnpm install --frozen-lockfile)

if [ "$MOBILE" -eq 1 ]; then
  echo "[2b] 安装移动端依赖（apps/mobile）"
  (cd "$REPO_ROOT/apps/mobile" && pnpm install --frozen-lockfile)
fi

echo "[3/6] 拉取 Rust 依赖（核心 workspace + Tauri 壳）"
cargo fetch --manifest-path "$REPO_ROOT/Cargo.toml"
cargo fetch --manifest-path "$REPO_ROOT/apps/desktop/src-tauri/Cargo.toml"

echo "[4/6] 获取 llama.cpp 运行时动态库"
if [ "$SKIP_RUNTIME" -eq 1 ]; then
  echo "  (跳过)"
else
  if ! bash "$SCRIPT_DIR/fetch-runtime.sh"; then
    echo "  ⚠ 运行时动态库获取失败/需要自备（模型仍可下载；原生推理接入前演示管线可运行）。" >&2
  fi
fi

echo "[5/6] 获取字幕字体"
if [ "$SKIP_FONTS" -eq 1 ]; then
  echo "  (跳过)"
else
  if ! bash "$SCRIPT_DIR/fetch-fonts.sh"; then
    echo "  ⚠ 字体获取失败，可稍后重试 scripts/fetch-fonts.sh（不影响核心功能）。" >&2
  fi
fi

echo "[6/6] 远端下载模型（安装包不含模型）"
if [ "$SKIP_MODELS" -eq 1 ]; then
  echo "  (跳过；稍后可运行 scripts/download-models.sh，或在应用首次引导中下载)"
else
  DOWNLOAD_ARGS=(--region "$REGION" --destination "$MODELS_DIR")
  [ -n "$MIRROR" ] && DOWNLOAD_ARGS+=(--mirror "$MIRROR")
  bash "$SCRIPT_DIR/download-models.sh" "${DOWNLOAD_ARGS[@]}"
  echo "  ✓ 模型已下载到应用模型目录：$MODELS_DIR（应用启动时自动识别；激活/加载时校验 SHA256）"
fi

echo "========================================================================"
echo "基础环境就绪。下一步："
echo "  开发运行：cd apps/desktop && pnpm tauri dev"
echo "  构建安装包：cd apps/desktop && pnpm tauri build"
echo "  核心测试：cargo test --workspace"
echo "  若使用脚本离线预置模型：确保文件位于 $MODELS_DIR（文件名与 models/models.json 的 fileName 一致）"
