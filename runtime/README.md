# runtime/ — 推理运行时动态库（llama.cpp）

本目录存放随应用分发的 **llama.cpp 动态库**（不提交二进制，`.dll` / `.dylib` / `.so` 已被根 `.gitignore` 忽略）。Rust 核心（`crates/subtitle-mt`）以 **FFI 动态库**方式加载它们（不是启动 `llama-server` 子进程），设计见 `docs/design-ui.md` §16.3 与 `docs/realtime-subtitle-rust-architecture.md` §4.5。

## 期望文件（Windows x64 · Vulkan）

| 文件 | 必需 | 说明 |
|---|---|---|
| `llama.dll` | ✅ | llama.cpp 推理 API |
| `ggml.dll` | ✅ | ggml 基础库 |
| `ggml-base.dll` / `ggml-cpu.dll` | 建议 | b6xxx+ 拆分出的 ggml 组件（按 zip 实际内容为准） |
| `ggml-vulkan.dll` | ✅ | Vulkan 后端（`llama-cpp-2` 的 `backend_dynamic` 需显式 `load_backend`） |
| `libomp.dll` | ✅ | OpenMP 运行时（LLVM，Apache-2.0 with LLVM-exception） |
| `mtmd.dll` | 可选 | 多模态库，字幕翻译不需要 |

> 没有 Vulkan 设备/驱动的机器上，llama.cpp 会自动降级到 CPU（延迟可能升高）；macOS 用 Metal 编译版（`.dylib`），Android 用 `jniLibs/arm64-v8a/*.so`。

## 获取方式

### 方式 A：脚本拉取（推荐）

清单在 `models/runtime.json`（默认条目 `llamacpp-win-vulkan-x64-min`，llama.cpp **b11985**，`llama-b11985-bin-win-vulkan-x64-min.zip`）。

```powershell
# Windows PowerShell
pwsh -File scripts/fetch-runtime.ps1 -DryRun          # 先看计划
$env:LLAMACPP_RUNTIME_URL = '<官方 release 的 zip 直链>'
pwsh -File scripts/fetch-runtime.ps1                  # 下载 + 校验(若有 sha256) + 解压 *.dll 到 runtime/
```

```bash
# Git Bash / macOS / Linux
./scripts/fetch-runtime.sh --dry-run
LLAMACPP_RUNTIME_URL='<官方 release 的 zip 直链>' ./scripts/fetch-runtime.sh
```

- 清单里的 URL 是 **占位符**（`urlsArePlaceholders: true`）：脚本不会猜测地址，未提供 `-Url` / `LLAMACPP_RUNTIME_URL` 时会打印指引并以退出码 2 结束。
- 下载后脚本会把归档里的 `*.dll` 平铺复制到 `runtime/` 并检查关键文件；临时归档放在系统临时目录，用完即删。
- 清单 `sha256` 为空时只告警跳过校验并打印本机计算的哈希；请从官方 release 页面核对后填入 `models/runtime.json`（同时填精确 `sizeBytes`）。

### 方式 B：自行编译

- **Windows（Vulkan + CPU）**：
  ```powershell
  git clone https://github.com/ggml-org/llama.cpp && cd llama.cpp
  cmake -B build -DGGML_VULKAN=ON -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_EXAMPLES=OFF -DBUILD_SHARED_LIBS=ON
  cmake --build build --config Release
  # 把 build/bin/Release 下的 llama.dll / ggml*.dll / ggml-vulkan.dll / libomp.dll 复制到本目录
  ```
- **macOS**：`cmake -B build -DGGML_METAL=ON -DBUILD_SHARED_LIBS=ON && cmake --build build --config Release`，产出 `libllama.dylib` / `libggml*.dylib`（或使用 Homebrew 的 `libllama`）。
- **Android**：`cargo ndk -t arm64-v8a` + CMake 交叉编译 Vulkan 后端为 `.so`，放入 `jniLibs/arm64-v8a/`（M3 阶段）。

## 运行时加载与校验

- 应用启动自检会检查动态库是否齐全、Vulkan 是否可用；缺失/失败时在「设置 → 诊断」给出修复指引，并自动降级 CPU。
- 本地开发时 `runtime/` 下的 DLL 可直接被 `cargo run` / `tauri dev` 加载（路径由 Rust 侧通过 `app_data_dir`/可执行文件目录探测）。
- 许可证：llama.cpp 为 **MIT**；`libomp.dll` 来自 LLVM（Apache-2.0 with LLVM-exception）。随安装包分发时请附带对应许可证文本。
