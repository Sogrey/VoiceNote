//! 全局错误类型

use thiserror::Error;

/// 语笺统一错误
#[derive(Error, Debug)]
pub enum VoiceNoteError {
    #[error("配置错误: {0}")]
    Config(String),

    #[error("音频错误: {0}")]
    Audio(String),

    #[error("麦克风不可用: {0}")]
    Mic(String),

    #[error("快捷键注册失败: {0}")]
    Hotkey(String),

    #[error("识别引擎错误: {0}")]
    #[allow(dead_code)]
    Engine(String),

    #[error("文本注入失败: {0}")]
    #[allow(dead_code)]
    Inject(String),

    #[error("IO 错误: {0}")]
    Io(#[from] std::io::Error),

    #[error("其他: {0}")]
    #[allow(dead_code)]
    Other(String),
}

pub type Result<T> = std::result::Result<T, VoiceNoteError>;
