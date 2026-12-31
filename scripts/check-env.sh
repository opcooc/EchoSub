#!/usr/bin/env bash
# EchoSub 开发环境自检（Bash：Git Bash / Linux / macOS）
#
# 检查构建 EchoSub 所需工具链并给出修复指引：
#   rustc / cargo >= 1.94.0  （tauri-plugin-sql 2.7 的 MSRV；Tauri 基础仅需 1.77.2）
#   node          >= 20.0.0  （建议 22+）
#   pnpm          >= 9.0.0
#   cmake         >= 3.20.0
#   Windows 额外：VS Build Tools（C++ 工作负载）与 WebView2 Runtime
#   macOS 额外：xcode-select
# 任一必需项 FAIL 时退出码为 1，否则为 0。
#
# 用法：
#   ./scripts/check-env.sh [--json] [--quiet] [--help]
#
# 对应脚本：scripts/check-env.ps1

set -u

JSON=0
QUIET=0

usage() {
  sed -n '2,16p' "$0" | sed 's/^# \{0,1\}//'
}

while [ $# -gt 0 ]; do
  case "$1" in
    --json) JSON=1 ;;
    -q|--quiet) QUIET=1 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "未知参数: $1（使用 --help 查看用法）" >&2; exit 2 ;;
  esac
  shift
done

# ---------------------------------------------------------------------------
# Result storage
# ---------------------------------------------------------------------------
R_NAME=(); R_STATUS=(); R_FOUND=(); R_REQ=(); R_MSG=()

add_result() {
  # add_result <name> <status> <found> <required> <message>
  R_NAME+=("$1"); R_STATUS+=("$2"); R_FOUND+=("$3"); R_REQ+=("$4"); R_MSG+=("$5")
}

# version_ge A B -> 0 if A >= B
version_ge() {
  awk -v a="$1" -v b="$2" 'BEGIN {
    na = split(a, A, "."); nb = split(b, B, ".");
    n = (na > nb) ? na : nb;
    for (i = 1; i <= n; i++) {
      x = (i <= na) ? (A[i] + 0) : 0;
      y = (i <= nb) ? (B[i] + 0) : 0;
      if (x > y) exit 0;
      if (x < y) exit 1;
    }
    exit 0;
  }'
}

strip_cr() { tr -d '\r'; }

first_line() { head -n 1; }

# ---------------------------------------------------------------------------
# 1. Toolchain checks
# ---------------------------------------------------------------------------
check_tool() {
  # check_tool <name> <min> <warn_below_or_empty> <version_cmd_snippet> <hint>
  local name="$1" min="$2" warn_below="$3" hint="$4"
  local cmd="$1"
  local required="'$name' >= $min"

  if ! command -v "$cmd" >/dev/null 2>&1; then
    add_result "$name" "fail" "" "$required" "未找到 $name。$hint"
    return
  fi

  local out ver
  out="$("$name" --version 2>&1 | first_line | strip_cr)"
  case "$name" in
    rustc) ver="$(printf '%s' "$out" | sed -nE 's/.*rustc ([0-9]+\.[0-9]+(\.[0-9]+)?).*/\1/p')" ;;
    cargo) ver="$(printf '%s' "$out" | sed -nE 's/.*cargo ([0-9]+\.[0-9]+(\.[0-9]+)?).*/\1/p')" ;;
    node)  ver="$(printf '%s' "$out" | sed -E 's/^v//')" ;;
    pnpm)  ver="$out" ;;
    cmake) ver="$(printf '%s' "$out" | sed -nE 's/.*cmake version ([0-9]+\.[0-9]+(\.[0-9]+)?).*/\1/p')" ;;
  esac

  if ! printf '%s' "$ver" | grep -Eq '^[0-9]+\.[0-9]+(\.[0-9]+)?$'; then
    add_result "$name" "warn" "$out" "$required" "已找到命令，但无法解析版本号，请手动确认。"
    return
  fi

  if ! version_ge "$ver" "$min"; then
    add_result "$name" "fail" "$ver" "$required" "版本过低（当前 $ver，需要 >= $min）。$hint"
  elif [ -n "$warn_below" ] && ! version_ge "$ver" "$warn_below"; then
    add_result "$name" "warn" "$ver" "$required" "满足最低要求，但建议升级到 $warn_below+。"
  else
    add_result "$name" "ok" "$ver" "$required" ""
  fi
}

check_tool rustc 1.94.0 "" "运行 \`rustup update stable\` 升级到 1.94+（tauri-plugin-sql 2.7 的 MSRV；仅 Tauri 基础需 >= 1.77.2）。"
check_tool cargo 1.94.0 "" "随 rustup 一起升级：\`rustup update stable\`。"
check_tool node  20.0.0 22.0.0 "安装 Node.js 22 LTS 或更新版本：https://nodejs.org/"
check_tool pnpm  9.0.0 "" "启用 Corepack：\`corepack enable\`，或 \`npm i -g pnpm@latest\`。"
check_tool cmake 3.20.0 "" "安装 CMake 3.20+：https://cmake.org/download/（自编译 llama.cpp / ggml-vulkan 时需要）。"

# ---------------------------------------------------------------------------
# 2. Platform hints
# ---------------------------------------------------------------------------
UNAME_S="$(uname -s 2>/dev/null || echo unknown)"
PLATFORM="unix"
case "$UNAME_S" in
  MINGW*|MSYS*|CYGWIN*) PLATFORM="windows" ;;
  Darwin) PLATFORM="macos" ;;
  Linux) PLATFORM="linux" ;;
esac

if [ "$PLATFORM" = "windows" ]; then
  # Visual Studio Build Tools via vswhere
  PF86="$(printenv 'ProgramFiles(x86)' 2>/dev/null || true)"
  VSWHERE=""
  if [ -n "$PF86" ] && [ -f "$PF86/Microsoft Visual Studio/Installer/vswhere.exe" ]; then
    VSWHERE="$PF86/Microsoft Visual Studio/Installer/vswhere.exe"
  elif [ -f "/c/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe" ]; then
    VSWHERE="/c/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe"
  fi
  VS_PATH=""
  if [ -n "$VSWHERE" ]; then
    VS_PATH="$("$VSWHERE" -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>/dev/null | strip_cr | first_line)"
  fi
  if [ -n "$VS_PATH" ]; then
    add_result "vs-build-tools" "ok" "$VS_PATH" "Visual Studio Build Tools（C++ 工作负载）" ""
  else
    add_result "vs-build-tools" "fail" "" "Visual Studio Build Tools（C++ 工作负载）" "未检测到 MSVC C++ 生成工具。安装 Visual Studio Build Tools 2022，勾选「使用 C++ 的桌面开发」。"
  fi

  # WebView2 Runtime（可选提示）
  WV2=""
  for KEY in \
    'HKLM\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}' \
    'HKLM\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}' \
    'HKCU\Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'; do
    if command -v reg.exe >/dev/null 2>&1; then
      VAL="$(MSYS_NO_PATHCONV=1 MSYS2_ARG_CONV_EXCL='*' reg.exe query "$KEY" /v pv 2>/dev/null | strip_cr | awk '/pv[[:space:]]+REG_SZ/ {print $3}' | first_line)"
      if [ -n "$VAL" ] && [ "$VAL" != "0.0.0.0" ]; then WV2="$VAL"; break; fi
    fi
  done
  if [ -n "$WV2" ]; then
    add_result "webview2" "ok" "$WV2" "WebView2 Runtime" ""
  else
    add_result "webview2" "warn" "" "WebView2 Runtime" "未检测到 WebView2 Runtime（Win10 1809+ 通常已内置）。可从 https://developer.microsoft.com/microsoft-edge/webview2/ 安装；Tauri 打包可用 webviewInstallMode 兜底。"
  fi

  # Vulkan hint（可选）
  WIN_DIR="$(printenv SystemRoot 2>/dev/null || echo /c/Windows)"
  if command -v vulkaninfo >/dev/null 2>&1 || [ -f "$WIN_DIR/System32/vulkan-1.dll" ] || [ -f "/c/Windows/System32/vulkan-1.dll" ]; then
    add_result "vulkan" "info" "vulkan-1.dll / vulkaninfo" "可选（GPU 推理后端）" "检测到 Vulkan 运行时线索；实际后端可用性以放入 runtime/ 后的应用自检为准，无 GPU 自动降级 CPU。"
  else
    add_result "vulkan" "info" "" "可选（GPU 推理后端）" "未检测到 Vulkan 运行时；llama.cpp 会自动降级到 CPU，延迟可能升高。"
  fi
elif [ "$PLATFORM" = "macos" ]; then
  XCODE="$(xcode-select -p 2>/dev/null | first_line || true)"
  if [ -n "$XCODE" ]; then
    add_result "xcode-clt" "ok" "$XCODE" "Xcode Command Line Tools" ""
  else
    add_result "xcode-clt" "warn" "" "Xcode Command Line Tools" "未检测到 Xcode Command Line Tools；如构建桌面端请运行 \`xcode-select --install\`。"
  fi
  add_result "platform" "info" "macOS" "" "GPU 推理使用 Metal（系统自带）；Android 构建需 Android Studio + NDK + JDK 17。"
else
  add_result "platform" "info" "Unix ($UNAME_S)" "" "桌面端主目标为 Windows / macOS；Linux 可运行核心 crate 测试与脚本。"
fi

# ---------------------------------------------------------------------------
# 3. Report
# ---------------------------------------------------------------------------
OK_COUNT=0; WARN_COUNT=0; FAIL_COUNT=0
for st in "${R_STATUS[@]}"; do
  case "$st" in
    ok) OK_COUNT=$((OK_COUNT + 1)) ;;
    warn) WARN_COUNT=$((WARN_COUNT + 1)) ;;
    fail) FAIL_COUNT=$((FAIL_COUNT + 1)) ;;
  esac
done

EXIT_CODE=0
[ "$FAIL_COUNT" -gt 0 ] && EXIT_CODE=1

if [ "$JSON" -eq 1 ]; then
  if command -v node >/dev/null 2>&1; then
    NODE_SCRIPT='
      const items = JSON.parse(process.argv[1]);
      const ok = items.filter((x) => x.status === "ok").length;
      const warn = items.filter((x) => x.status === "warn").length;
      const fail = items.filter((x) => x.status === "fail").length;
      console.log(JSON.stringify({
        platform: process.argv[2],
        ok: fail === 0,
        summary: { ok, warn, fail },
        checks: items,
      }, null, 2));
    '
    # Pass results as JSON through node (avoid quoting issues with tabs).
    ITEMS_JSON="$(
      for i in "${!R_NAME[@]}"; do
        printf '%s\t%s\t%s\t%s\t%s\n' "${R_NAME[$i]}" "${R_STATUS[$i]}" "${R_FOUND[$i]}" "${R_REQ[$i]}" "${R_MSG[$i]}"
      done | node -e '
        let data = "";
        process.stdin.on("data", (c) => (data += c));
        process.stdin.on("end", () => {
          const items = data.split(/\r?\n/).filter(Boolean).map((line) => {
            const [name, status, found, required, message] = line.split("\t");
            return { name, status, found: found || "", required: required || "", message: message || "" };
          });
          process.stdout.write(JSON.stringify(items));
        });
      '
    )"
    node -e "$NODE_SCRIPT" "$ITEMS_JSON" "$PLATFORM"
  else
    # node 缺失时仍输出合法 JSON（无 node 时的降级路径）
    printf '{"platform":"%s","ok":%s,"summary":{"ok":%d,"warn":%d,"fail":%d},"checks":[]}\n' \
      "$PLATFORM" "$([ "$FAIL_COUNT" -eq 0 ] && echo true || echo false)" "$OK_COUNT" "$WARN_COUNT" "$FAIL_COUNT"
  fi
  exit "$EXIT_CODE"
fi

echo ""
echo "EchoSub environment check  ($UNAME_S / bash ${BASH_VERSION:-unknown})"
echo "------------------------------------------------------------------------"
for i in "${!R_NAME[@]}"; do
  st="${R_STATUS[$i]}"
  if [ "$QUIET" -eq 1 ] && { [ "$st" = "ok" ] || [ "$st" = "info" ]; }; then continue; fi
  case "$st" in
    ok) tag="[OK]  " ;;
    warn) tag="[WARN]" ;;
    fail) tag="[FAIL]" ;;
    *) tag="[INFO]" ;;
  esac
  line="  $tag ${R_NAME[$i]}"
  [ -n "${R_FOUND[$i]}" ] && line="$line  ${R_FOUND[$i]}"
  [ -n "${R_REQ[$i]}" ] && line="$line  (需要: ${R_REQ[$i]})"
  echo "$line"
  [ -n "${R_MSG[$i]}" ] && echo "         ${R_MSG[$i]}"
done
echo "------------------------------------------------------------------------"
echo "Summary: $OK_COUNT ok, $WARN_COUNT warn, $FAIL_COUNT fail"
if [ "$FAIL_COUNT" -gt 0 ]; then
  echo "结果：未满足全部必需项，请按上面的指引修复后重试。"
else
  echo "结果：环境满足 EchoSub 开发要求。"
fi
exit "$EXIT_CODE"
