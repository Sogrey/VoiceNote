#![allow(dead_code)]
//! 云端引擎：OpenAI 兼容 HTTP（可选扩展，默认关闭）
//!
//! 阶段五实现：base_url / api_key / model 可配置；
//! 开启时明确告知音频出网；音频片段 PCM→WAV/base64 上传；
//! 失败重试与降级提示。

use crate::engines::{AsrEngine, AsrSession, StreamEvent};
use crate::error::{Result, VoiceNoteError};

/// 云端引擎（骨架占位）
pub struct CloudEngine {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
}

impl CloudEngine {
    pub fn new(cfg: &crate::services::config::CloudConfig) -> Self {
        Self {
            base_url: cfg.base_url.clone(),
            api_key: cfg.api_key.clone(),
            model: cfg.model.clone(),
        }
    }
}

struct CloudSession;

impl AsrEngine for CloudEngine {
    fn name(&self) -> &'static str {
        "cloud (OpenAI 兼容)"
    }

    fn start(&self, _lang: &str) -> Result<Box<dyn AsrSession>> {
        Err(VoiceNoteError::Engine(
            "CloudEngine 为骨架占位，阶段五实现".into(),
        ))
    }
}

impl AsrSession for CloudSession {
    fn accept_chunk(&mut self, _pcm: Vec<f32>) -> Vec<StreamEvent> {
        Vec::new()
    }

    fn finish(&mut self) -> Result<String> {
        Err(VoiceNoteError::Engine(
            "CloudSession 为骨架占位，阶段五实现".into(),
        ))
    }
}
