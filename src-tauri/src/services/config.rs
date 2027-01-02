//! 配置管理：加载/保存/热生效
//!
//! 存储路径：`%APPDATA%\VoiceNote\config.json`
//! apiKey（可选扩展）存 Windows 凭据管理器，不落明文。

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::error::{Result, VoiceNoteError};

/// VAD 参数
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VadConfig {
    /// 静音超时（ms）：无语音自动结束
    pub silence_timeout_ms: u64,
    /// 单次时长上限（ms）：防失控
    pub max_duration_ms: u64,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            silence_timeout_ms: 1500,
            max_duration_ms: 60_000,
        }
    }
}

/// 云端可选扩展配置（默认关闭，出网需明示）
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CloudConfig {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
}

/// 全局配置
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    /// 全局唤起快捷键，如 "Ctrl+Shift+V"
    pub global_hotkey: String,
    /// 引擎：local（默认，不出网）| cloud（可选扩展）
    pub engine: String,
    /// 云端配置（engine=cloud 时生效）
    pub cloud: CloudConfig,
    /// 识别语言
    pub language: String,
    /// 结束时自动粘贴（模式A）
    pub auto_paste: bool,
    /// 输入框聚焦时实时写入（false：浮窗显示，结束时一次性写入）
    pub realtime_inject: bool,
    /// 快捷键模式：toggle（按下开始/再按结束）| hold（按住说话/松开结束）
    pub hotkey_mode: String,
    /// 采集源：mic（麦克风）| system（系统声音 loopback，无麦场景）
    #[serde(default = "default_capture")]
    pub capture: String,
    /// 是否显示状态浮窗
    pub show_status_window: bool,
    /// VAD 参数
    pub vad: VadConfig,
}

/// 默认采集源
fn default_capture() -> String {
    "mic".to_owned()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            global_hotkey: "RCtrl".into(),
            engine: "local".into(),
            cloud: CloudConfig::default(),
            language: "zh-CN".into(),
            auto_paste: true,
            realtime_inject: true,
            hotkey_mode: "toggle".into(),
            capture: "mic".into(),
            show_status_window: true,
            vad: VadConfig::default(),
        }
    }
}

impl Config {
    /// 配置目录：`%APPDATA%\VoiceNote`
    pub fn config_dir() -> PathBuf {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            PathBuf::from(appdata).join("VoiceNote")
        } else {
            PathBuf::from(".voicenote")
        }
    }

    pub fn config_path() -> PathBuf {
        Self::config_dir().join("config.json")
    }

    /// 从磁盘加载；不存在或损坏时返回默认配置
    pub fn load() -> Result<Self> {
        let path = Self::config_path();
        if !path.exists() {
            return Ok(Config::default());
        }
        let raw = std::fs::read_to_string(&path)
            .map_err(|e| VoiceNoteError::Config(format!("读取 {path:?} 失败: {e}")))?;
        serde_json::from_str(&raw)
            .map_err(|e| VoiceNoteError::Config(format!("解析 {path:?} 失败: {e}")))
    }

    /// 保存到磁盘
    pub fn save(&self) -> Result<()> {
        let dir = Self::config_dir();
        std::fs::create_dir_all(&dir)
            .map_err(|e| VoiceNoteError::Config(format!("创建目录 {dir:?} 失败: {e}")))?;
        let path = Self::config_path();
        let raw = serde_json::to_string_pretty(self)
            .map_err(|e| VoiceNoteError::Config(e.to_string()))?;
        std::fs::write(&path, raw).map_err(|e| VoiceNoteError::Config(e.to_string()))?;
        tracing::info!("配置已保存: {path:?}");
        Ok(())
    }
}
