//! 应用状态组装：配置 + 会话状态
//!
//! 实时链路（Hotkey → Audio → VAD → AsrEngine → Injector/Stash）全部在
//! Rust 侧完成，UI 层只读展示。详见 docs/DESIGN.md 第 3 节。

use parking_lot::{Mutex, RwLock};
use std::time::Instant;

use crate::services::config::Config;
use crate::services::injector::InjectorMode;

/// 会话状态机：Idle → Listening → Recognizing → Injecting → Idle
#[derive(Clone, Debug, Default)]
pub enum SessionState {
    #[default]
    Idle,
    Listening {
        started_at: Instant,
        mode: InjectorMode,
    },
    Recognizing,
}

impl SessionState {
    pub fn is_active(&self) -> bool {
        !matches!(self, SessionState::Idle)
    }
}

/// 应用全局状态（UI 线程独占访问，服务层内部各自加锁）
#[derive(Default)]
pub struct AppState {
    /// 配置（热生效：Idle 状态下修改即时应用）
    pub config: RwLock<Config>,
    /// 会话状态
    pub session: Mutex<SessionState>,
    /// 当前实时识别文本（浮窗展示）
    pub partial_text: Mutex<String>,
}

impl AppState {
    pub fn new() -> Self {
        let config = Config::load().unwrap_or_else(|e| {
            tracing::warn!("配置加载失败，使用默认: {e}");
            Config::default()
        });
        Self {
            config: RwLock::new(config),
            ..Default::default()
        }
    }
}
