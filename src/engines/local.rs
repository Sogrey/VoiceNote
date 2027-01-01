#![allow(dead_code)]
//! 本地引擎：tinyasr（流式 + 二遍精修，不出网）
//!
//! 阶段三实现（先 spike 验证）：
//! 1. vendoring C API 或 cargo 依赖 dkaraush/tinyasr
//! 2. 模型按需下载到 %APPDATA%\VoiceNote\models（35MB，断点续传）
//! 3. accept_chunk 转发流式接口；finish 触发 beam=4 二遍精修
//!
//! Plan B：sherpa-onnx streaming zipformer（中文 CER 更优，模型更大）

use crate::engines::{AsrEngine, AsrSession, StreamEvent};
use crate::error::{Result, VoiceNoteError};

/// tinyasr 本地引擎（骨架占位）
pub struct LocalEngine;

/// 本地会话（骨架占位）
struct LocalSession;

impl AsrEngine for LocalEngine {
    fn name(&self) -> &'static str {
        "local (tinyasr)"
    }

    fn start(&self, _lang: &str) -> Result<Box<dyn AsrSession>> {
        Err(VoiceNoteError::Engine(
            "LocalEngine 为骨架占位，阶段三 spike 后实现".into(),
        ))
    }

    fn is_ready(&self) -> bool {
        false
    }
}

impl AsrSession for LocalSession {
    fn accept_chunk(&mut self, _pcm: Vec<f32>) -> Vec<StreamEvent> {
        Vec::new()
    }

    fn finish(&mut self) -> Result<String> {
        Err(VoiceNoteError::Engine(
            "LocalSession 为骨架占位，阶段三 spike 后实现".into(),
        ))
    }
}
