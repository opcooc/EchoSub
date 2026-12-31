//! llama.cpp backend stub for Hy-MT3-StreamRevise GGUF models.
//!
//! The native runtime (`llama.dll` / `ggml-vulkan.dll` / `libomp`, or Metal on
//! macOS) is **not linked** in this build: the core crates stay pure Rust and
//! build without the llama.cpp toolchain. [`LlamaCppTranslator`] therefore
//! returns a clear [`ApiError::Engine`] from `load()` / `translate()`.
//!
//! # TODO (architecture doc §4.5 / §7)
//! 1. Add `llama-cpp-2` with its dynamic-backend API (or a thin C ABI wrapper)
//!    behind an optional `llama` feature and call `load_backend("ggml-vulkan")`
//!    so Vulkan/Metal backends are registered explicitly.
//! 2. Load the GGUF with `n_ctx = 2048`, `n_gpu_layers = gpu_layers`
//!    (`-1` = all layers on GPU, `0` = CPU only) and mmap enabled.
//! 3. Tokenize [`LlamaCppTranslator::build_full_prompt`] with the model's own
//!    vocabulary (the template markers must map to single special tokens).
//! 4. Decode greedily with [`DecodeConfig`] (`temperature=0, top_k=1,
//!    repeat_penalty=1.0, n_predict<=160`), stop on token
//!    [`crate::HY_STOP_TOKEN_ID`] (`120020`).
//! 5. `cache_prompt = true`: keep the KV cache of the static instruction +
//!    history prefix and only re-evaluate the tail (last ~128 tokens of the
//!    previous source are reused across revisions).
//! 6. Optional speculative decoding using the previous translation as draft.

use std::path::PathBuf;

use subtitle_protocol::ApiError;

use crate::{
    apply_chat_template, render_streaming_prompt, DecodeConfig, TranslateReq, TranslationEngine,
};

/// Configuration for the local llama.cpp Hy-MT3 engine.
#[derive(Clone, Debug, PartialEq)]
pub struct LlamaCppConfig {
    /// Path to the GGUF model (e.g. `Hy-MT3-1.8B-StreamRevise-Q4_K_M.gguf`).
    pub model_path: PathBuf,
    /// Context window size; `n_ctx = 2048` is enough (architecture §1).
    pub n_ctx: u32,
    /// Layers offloaded to GPU (`-1` = all, `0` = CPU only).
    pub gpu_layers: i32,
    /// `"auto"` | `"vulkan"` | `"metal"` | `"cpu"`.
    pub backend: String,
    /// Greedy decode parameters.
    pub decode: DecodeConfig,
}

impl Default for LlamaCppConfig {
    fn default() -> Self {
        Self {
            model_path: PathBuf::new(),
            n_ctx: crate::decode::DEFAULT_N_CTX,
            gpu_layers: -1,
            backend: "auto".into(),
            decode: DecodeConfig::greedy(),
        }
    }
}

/// The error returned while the llama.cpp backend is not linked.
pub fn llama_not_linked_error() -> ApiError {
    ApiError::Engine(
        "llama.cpp backend not linked in this build; place runtime libs and enable the `llama` \
         feature (llama-cpp-2 dynamic backend / thin C ABI) to load Hy-MT3 GGUF models"
            .to_string(),
    )
}

/// Stub translator for the local Hy-MT3 llama.cpp engine.
#[derive(Clone, Debug, Default)]
pub struct LlamaCppTranslator {
    cfg: LlamaCppConfig,
}

impl LlamaCppTranslator {
    /// Try to load the model. Always fails in this build with
    /// [`ApiError::Engine`].
    pub fn load(_cfg: LlamaCppConfig) -> Result<Self, ApiError> {
        Err(llama_not_linked_error())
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
        false
    }

    fn translate(&mut self, _req: TranslateReq) -> Result<String, ApiError> {
        Err(llama_not_linked_error())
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
        assert_eq!(c.decode, DecodeConfig::greedy());
        assert!(c.decode.cache_prompt);
        assert!(c.decode.n_predict <= 160);
        assert_eq!(HY_STOP_TOKEN_ID, 120_020);
    }

    #[test]
    fn load_and_translate_report_not_linked() {
        let err = LlamaCppTranslator::load(LlamaCppConfig::default()).unwrap_err();
        match &err {
            ApiError::Engine(msg) => {
                assert!(
                    msg.contains("llama.cpp backend not linked in this build"),
                    "{msg}"
                );
                assert!(msg.contains("runtime libs"));
            }
            other => panic!("expected Engine error, got {other:?}"),
        }
        let mut mt = LlamaCppTranslator::default();
        assert_eq!(mt.name(), "llama.cpp");
        assert!(!mt.is_ready());
        let err = mt
            .translate(TranslateReq::new("hi", false, Lang::zh()))
            .unwrap_err();
        assert!(matches!(err, ApiError::Engine(_)));
        assert!(matches!(
            LlamaCppTranslator::new(LlamaCppConfig::default()),
            Err(ApiError::Engine(_))
        ));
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
