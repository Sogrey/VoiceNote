//! VAD 静音检测
//!
//! v1 二级策略（docs/DESIGN.md 4.3）：
//! - 能量 VAD（默认，零依赖）：短时能量 + 过零率双门限
//! - Silero VAD（随 tinyasr 内置，阶段四升级）：话轮切分 + 话轮结束检测

/// VAD 事件流语义
#[derive(Clone, Debug)]
pub enum VadEvent {
    /// 检测到语音开始
    SpeechStart,
    /// 检测到语音段结束
    SpeechEnd,
    /// 持续静音（duration_ms）
    Silence { duration_ms: u64 },
}

/// VAD 服务（骨架：能量 VAD 待阶段二实现）
pub struct VadService;

impl VadService {
    pub fn new() -> Self {
        Self
    }

    /// 分析一帧 PCM（16kHz mono f32），产出事件
    ///
    /// TODO 阶段二：短时能量 + 短时过零率双门限判定语音起止；
    /// 阶段四：切换 tinyasr 内置 Silero VAD。
    pub fn analyze(&self, _pcm: &[f32]) -> Vec<VadEvent> {
        Vec::new()
    }
}
