//! Local llama.cpp backend for Hy-MT3-StreamRevise GGUF models.
//!
//! The backend spawns the bundled `llama-server` executable (from the
//! llama.cpp release in `runtime/llama/`) on a free localhost port, loads the
//! GGUF once with `n_ctx = 2048`, and serves each translation through
//! `POST /completion` using the exact StreamRevise prompt + Hy-MT3 chat
//! template. Greedy decoding (`temperature=0, top_k=1, repeat_penalty=1.0`,
//! `n_predict <= 160`, stop token `<｜hy_place▁holder▁no▁2｜>`) and prompt
//! caching are passed in every request.
//!
//! The server process is a child of the translator and is terminated on drop.

use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use subtitle_protocol::ApiError;

use crate::{
    apply_chat_template, render_streaming_prompt, DecodeConfig, TranslateReq, TranslationEngine,
    HY_STOP_TOKEN_TEXT,
};

/// Configuration for the local llama.cpp Hy-MT3 engine.
#[derive(Clone, Debug, PartialEq)]
pub struct LlamaCppConfig {
    /// Path to the GGUF model (e.g. `Hy-MT3-1.8B-StreamRevise-Q4_K_M.gguf`).
    pub model_path: PathBuf,
    /// Path to the `llama-server` executable from the llama.cpp runtime zip.
    pub server_exe: PathBuf,
    /// Context window size; `n_ctx = 2048` is enough (architecture §1).
    pub n_ctx: u32,
    /// Layers offloaded to GPU (`-1` = all, `0` = CPU only).
    pub gpu_layers: i32,
    /// `"auto"` | `"vulkan"` | `"metal"` | `"cpu"`.
    pub backend: String,
    /// Worker threads passed to `llama-server -t`.
    pub threads: usize,
    /// Greedy decode parameters.
    pub decode: DecodeConfig,
}

impl Default for LlamaCppConfig {
    fn default() -> Self {
        Self {
            model_path: PathBuf::new(),
            server_exe: PathBuf::new(),
            n_ctx: crate::decode::DEFAULT_N_CTX,
            gpu_layers: -1,
            backend: "auto".into(),
            threads: 4,
            decode: DecodeConfig::greedy(),
        }
    }
}

/// Error used when the llama.cpp runtime is missing or cannot start.
pub fn llama_not_linked_error() -> ApiError {
    ApiError::Engine(
        "llama.cpp runtime not configured: provide the llama-server executable path and the \
         Hy-MT3 GGUF model path"
            .to_string(),
    )
}

/// Local Hy-MT3 translator backed by a persistent `llama-server` child process.
pub struct LlamaCppTranslator {
    cfg: LlamaCppConfig,
    child: Option<Child>,
    #[cfg(feature = "cloud")]
    client: reqwest::blocking::Client,
    base_url: String,
}

impl std::fmt::Debug for LlamaCppTranslator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LlamaCppTranslator")
            .field("cfg", &self.cfg)
            .field("base_url", &self.base_url)
            .field("ready", &self.is_ready())
            .finish()
    }
}

impl Drop for LlamaCppTranslator {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn free_local_port() -> Result<u16, ApiError> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| ApiError::Engine(format!("无法分配本地翻译端口：{e}")))?;
    let port = listener
        .local_addr()
        .map_err(|e| ApiError::Engine(format!("无法读取本地翻译端口：{e}")))?
        .port();
    drop(listener);
    Ok(port)
}

impl LlamaCppTranslator {
    /// Start `llama-server` with the configured GGUF model and wait until the
    /// HTTP health endpoint reports ready.
    pub fn load(cfg: LlamaCppConfig) -> Result<Self, ApiError> {
        if cfg.model_path.as_os_str().is_empty() || !cfg.model_path.is_file() {
            return Err(ApiError::Engine(format!(
                "翻译模型文件不存在：{}",
                cfg.model_path.display()
            )));
        }
        if cfg.server_exe.as_os_str().is_empty() || !cfg.server_exe.is_file() {
            return Err(ApiError::Engine(format!(
                "未找到 llama.cpp 运行时 llama-server：{}（请运行 scripts/bootstrap 或检查 runtime/llama）",
                cfg.server_exe.display()
            )));
        }

        let port = free_local_port()?;
        let base_url = format!("http://127.0.0.1:{port}");

        let mut cmd = Command::new(&cfg.server_exe);
        cmd.arg("-m")
            .arg(&cfg.model_path)
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg(port.to_string())
            .arg("-c")
            .arg(cfg.n_ctx.to_string())
            .arg("-t")
            .arg(cfg.threads.max(1).to_string())
            .arg("--no-webui")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        // Run from the runtime directory so sibling DLLs are resolved even on
        // systems without the runtime directory in PATH.
        if let Some(parent) = cfg.server_exe.parent() {
            cmd.current_dir(parent);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| ApiError::Engine(format!("无法启动 llama-server：{e}")))?;

        #[cfg(feature = "cloud")]
        let client = reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| ApiError::Engine(format!("无法创建本地翻译 HTTP 客户端：{e}")))?;

        // Wait for /health (model load normally takes ~1-3 s on CPU).
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            if let Ok(Some(status)) = child.try_wait() {
                return Err(ApiError::Engine(format!(
                    "llama-server 提前退出（状态 {status}）；请检查模型文件与运行时 DLL"
                )));
            }
            #[cfg(feature = "cloud")]
            {
                if let Ok(resp) = client
                    .get(format!("{base_url}/health"))
                    .timeout(Duration::from_millis(500))
                    .send()
                {
                    if resp.status().is_success() {
                        break;
                    }
                }
            }
            #[cfg(not(feature = "cloud"))]
            {
                return Err(llama_not_linked_error());
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ApiError::Engine(format!(
                    "llama-server 在 60 秒内未就绪（端口 {port}）"
                )));
            }
            std::thread::sleep(Duration::from_millis(120));
        }

        Ok(Self {
            cfg,
            child: Some(child),
            #[cfg(feature = "cloud")]
            client,
            base_url,
        })
    }

    /// Alias of [`load`](Self::load).
    pub fn new(cfg: LlamaCppConfig) -> Result<Self, ApiError> {
        Self::load(cfg)
    }

    /// Same as [`llama_not_linked_error`].
    pub fn not_linked_error() -> ApiError {
        llama_not_linked_error()
    }

    pub fn config(&self) -> &LlamaCppConfig {
        &self.cfg
    }

    /// Full prompt fed to llama.cpp: StreamRevise prompt wrapped in the Hy-MT3
    /// chat template (`<｜hy_begin▁of▁sentence｜><｜hy_User｜>...<｜hy_Assistant｜>`).
    pub fn build_full_prompt(req: &TranslateReq) -> String {
        let prompt = render_streaming_prompt(
            &req.target,
            &req.source,
            req.is_final,
            &req.history,
            req.previous_translation.as_deref(),
        );
        apply_chat_template(&prompt)
    }
}

impl TranslationEngine for LlamaCppTranslator {
    fn name(&self) -> &str {
        "llama.cpp"
    }

    fn is_ready(&self) -> bool {
        self.child.is_some()
    }

    fn translate(&mut self, req: TranslateReq) -> Result<String, ApiError> {
        let prompt = Self::build_full_prompt(&req);
        #[cfg(feature = "cloud")]
        {
            let body = serde_json::json!({
                "prompt": prompt,
                "n_predict": self.cfg.decode.n_predict,
                "temperature": 0.0,
                "top_k": 1,
                "repeat_penalty": 1.0,
                "cache_prompt": self.cfg.decode.cache_prompt,
                "stop": [HY_STOP_TOKEN_TEXT],
            });
            let resp = self
                .client
                .post(format!("{}/completion", self.base_url))
                .json(&body)
                .timeout(Duration::from_secs(60))
                .send()
                .map_err(|e| ApiError::Engine(format!("llama-server 请求失败：{e}")))?;
            if !resp.status().is_success() {
                let status = resp.status();
                let text = resp.text().unwrap_or_default();
                return Err(ApiError::Engine(format!(
                    "llama-server 返回 {status}：{}",
                    text.chars().take(200).collect::<String>()
                )));
            }
            let value: serde_json::Value = resp
                .json()
                .map_err(|e| ApiError::Engine(format!("解析 llama-server 响应失败：{e}")))?;
            let content = value
                .get("content")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if content.is_empty() {
                return Err(ApiError::Engine("llama-server 返回了空译文".to_string()));
            }
            Ok(content)
        }
        #[cfg(not(feature = "cloud"))]
        {
            let _ = prompt;
            Err(llama_not_linked_error())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Lang, HY_ASSISTANT, HY_BEGIN_OF_SENTENCE, HY_STOP_TOKEN_ID, HY_USER};

    #[test]
    fn default_config_is_greedy_and_matches_model_requirements() {
        let c = LlamaCppConfig::default();
        assert_eq!(c.n_ctx, 2048);
        assert_eq!(c.gpu_layers, -1);
        assert_eq!(c.backend, "auto");
        assert_eq!(c.threads, 4);
        assert_eq!(c.decode, DecodeConfig::greedy());
        assert!(c.decode.cache_prompt);
        assert!(c.decode.n_predict <= 160);
        assert_eq!(HY_STOP_TOKEN_ID, 120_020);
    }

    #[test]
    fn load_reports_missing_runtime_or_model() {
        let err = LlamaCppTranslator::load(LlamaCppConfig::default()).unwrap_err();
        match &err {
            ApiError::Engine(msg) => assert!(msg.contains("翻译模型文件不存在"), "{msg}"),
            other => panic!("expected Engine error, got {other:?}"),
        }
        let mut cfg = LlamaCppConfig::default();
        cfg.model_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let err = LlamaCppTranslator::load(cfg).unwrap_err();
        match &err {
            ApiError::Engine(msg) => assert!(msg.contains("llama-server"), "{msg}"),
            other => panic!("expected Engine error, got {other:?}"),
        }
        assert_eq!(llama_not_linked_error().to_string().contains("llama.cpp runtime not configured"), true);
    }

    #[test]
    fn full_prompt_uses_chat_template() {
        let req = TranslateReq::new("hello", true, Lang::from_code("ja").unwrap())
            .with_history(vec!["a".into()])
            .with_previous(Some("prev".into()));
        let full = LlamaCppTranslator::build_full_prompt(&req);
        assert!(full.starts_with(HY_BEGIN_OF_SENTENCE));
        assert!(full.starts_with(&format!("{HY_BEGIN_OF_SENTENCE}{HY_USER}【背景信息】\n")));
        assert!(full.ends_with(HY_ASSISTANT));
        assert!(full.contains("【待翻译文本】\nhello"));
        assert!(full.contains("状态：本句结束"));
        // Exactly one template wrapper around the rendered prompt.
        let inner =
            &full[HY_BEGIN_OF_SENTENCE.len() + HY_USER.len()..full.len() - HY_ASSISTANT.len()];
        assert_eq!(
            inner,
            render_streaming_prompt(
                &req.target,
                &req.source,
                req.is_final,
                &req.history,
                req.previous_translation.as_deref()
            )
        );
    }
}
