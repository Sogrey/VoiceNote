//! 全局快捷键与状态机触发
//!
//! 阶段二实现：global-hotkey crate 注册；toggle/hold 两种模式；
//! 冲突检测与设置页提示换键。

use crate::error::{Result, VoiceNoteError};

/// 快捷键模式
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyMode {
    /// 按下开始，再次按下结束
    Toggle,
    /// 按住说话，松开结束
    Hold,
}

impl HotkeyMode {
    pub fn parse(s: &str) -> Result<Self> {
        match s {
            "toggle" => Ok(HotkeyMode::Toggle),
            "hold" => Ok(HotkeyMode::Hold),
            other => Err(VoiceNoteError::Config(format!("未知 hotkeyMode: {other}"))),
        }
    }
}

/// 快捷键服务（骨架：注册逻辑待阶段二接入 global-hotkey crate）
pub struct HotkeyService;

impl HotkeyService {
    pub fn new() -> Self {
        Self
    }

    /// 注册全局快捷键。冲突时返回错误，由 UI 提示换键。
    ///
    /// TODO 阶段二：
    /// - global_hotkey::GlobalHotKeyManager::register(Shortcut::new(...))
    /// - 回调中触发 start_session / stop_session
    pub fn register(&self, _combo: &str) -> Result<()> {
        tracing::warn!("HotkeyService::register 为骨架占位，阶段二实现");
        let _ = _combo;
        Ok(())
    }

    pub fn unregister(&self) -> Result<()> {
        Ok(())
    }
}
