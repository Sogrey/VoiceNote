//! 麦克风音频采集（cpal）
//!
//! 阶段二实现：cpal 默认输入设备，16kHz 单声道 f32，
//! 独立线程环形缓冲，PCM 帧经 crossbeam-channel 推给 VAD。
//! 启动自检：设备缺失 / 系统麦克风权限拦截 → Mic 错误事件引导。

use crate::error::{Result, VoiceNoteError};

/// 采样率：tinyasr / 流式引擎标准输入
pub const SAMPLE_RATE: u32 = 16_000;

/// 音频服务（骨架：采集逻辑待阶段二接入 cpal）
pub struct AudioService;

impl AudioService {
    pub fn new() -> Self {
        Self
    }

    /// 开始采集。设备自检失败返回 Mic 错误。
    ///
    /// TODO 阶段二：
    /// - cpal::default_input_device() 缺失 → Mic("未找到麦克风设备")
    /// - Windows 隐私设置拦截 → Mic("麦克风权限被系统设置拦截")
    /// - 独立任务采集 16kHz mono f32，帧推送到 crossbeam Sender<Vec<f32>>
    pub fn start(&self) -> Result<crossbeam_channel::Sender<Vec<f32>>> {
        Err(VoiceNoteError::Mic(
            "AudioService 为骨架占位，阶段二实现".into(),
        ))
    }

    /// 停止采集
    pub fn stop(&self) -> Result<()> {
        Ok(())
    }
}
