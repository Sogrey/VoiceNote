#![allow(dead_code)]
//! 会话状态定义

/// 会话状态机：Idle → Listening → Recognizing → Injecting → Idle
#[derive(Clone, Debug, Default)]
pub enum SessionState {
    #[default]
    Idle,
    Listening {
        mode: crate::services::injector::InjectorMode,
    },
    Recognizing,
}

impl SessionState {
    pub fn is_active(&self) -> bool {
        !matches!(self, SessionState::Idle)
    }
}
