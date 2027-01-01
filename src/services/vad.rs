#![allow(dead_code)]
//! VAD 静音检测
//!
//! v1 能量 VAD（短时能量 + 双门限滞回）：
//! - 能量 > enter 阈值 → 进入语音（需连续 min_speech_frames 帧）
//! - 能量 < exit 阈值 持续 hang_frames 帧 → SpeechEnd
//! - 未进入语音即长时间静音 → Silence 事件（会话级自动结束由控制器处理）
//!
//! 阶段四：切换 tinyasr 内置 Silero VAD。

use std::time::Duration;

/// VAD 事件流
#[derive(Clone, Debug)]
pub enum VadEvent {
    /// 检测到语音开始
    SpeechStart,
    /// 检测到语音段结束
    SpeechEnd,
    /// 持续静音（duration_ms）
    Silence { duration_ms: u64 },
}

/// 能量 VAD 服务（每会话 reset）
pub struct VadService {
    /// 进入语音的能量门限（短时平均能量，f32 域约 0.002~0.02）
    enter: f32,
    /// 退出语音的能量门限（滞回，避免边界抖动）
    exit: f32,
    /// 连续多少帧超 enter 才算语音开始
    min_speech_frames: u32,
    /// 连续多少帧低于 exit 才算语音结束
    hang_frames: u32,
    /// 帧长（采样数，10ms @16k = 160）
    frame: usize,
    /// 当前是否处于语音中
    speaking: bool,
    /// 候选语音连续帧数
    cand: u32,
    /// 静音连续帧数
    silence: u32,
}

impl Default for VadService {
    fn default() -> Self {
        Self::new()
    }
}

impl VadService {
    pub fn new() -> Self {
        Self {
            enter: 0.008,
            exit: 0.003,
            min_speech_frames: 3, // 30ms
            hang_frames: 15,      // 150ms 尾静音
            frame: 160,
            speaking: false,
            cand: 0,
            silence: 0,
        }
    }

    /// 每会话开始/结束时重置状态
    pub fn reset(&mut self) {
        self.speaking = false;
        self.cand = 0;
        self.silence = 0;
    }

    /// 分析一帧 PCM（任意长度，内部按 frame 切分）
    pub fn analyze(&mut self, pcm: &[f32]) -> Vec<VadEvent> {
        let mut events = Vec::new();
        for chunk in pcm.chunks(self.frame) {
            if chunk.len() < self.frame / 2 {
                continue;
            }
            let energy: f32 = chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len() as f32;
            if self.speaking {
                if energy < self.exit {
                    self.silence += 1;
                    if self.silence >= self.hang_frames {
                        self.speaking = false;
                        self.silence = 0;
                        self.cand = 0;
                        events.push(VadEvent::SpeechEnd);
                    }
                } else {
                    self.silence = 0;
                }
            } else {
                if energy > self.enter {
                    self.cand += 1;
                    if self.cand >= self.min_speech_frames {
                        self.speaking = true;
                        self.cand = 0;
                        events.push(VadEvent::SpeechStart);
                    }
                } else {
                    self.cand = 0;
                    self.silence += 1;
                }
            }
        }
        events
    }

    /// 是否处于语音中（控制器用于静音超时计时）
    pub fn is_speaking(&self) -> bool {
        self.speaking
    }

    /// 调试用：当前能量门限
    pub fn thresholds(&self) -> (f32, f32) {
        (self.enter, self.exit)
    }

    /// 构造一个每秒触发一次的静音心跳（控制器兜底用）
    pub fn silence_heartbeat(&self) -> Option<VadEvent> {
        None
    }

    /// 便捷：Duration → ms（保留扩展位）
    pub fn ms(d: Duration) -> u64 {
        d.as_millis() as u64
    }
}
