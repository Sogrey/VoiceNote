#![allow(dead_code)]
//! 可插拔识别引擎（trait 抽象）
//!
//! 本地（tinyasr，不出网，默认）与云端（OpenAI 兼容，可选扩展）
//! 平级实现，配置切换。详见 docs/DESIGN.md 4.4。
//!
//! 骨架阶段 trait 为同步签名；阶段三接入 tinyasr / reqwest 后
//! 引入 async_trait crate 升级为 async。

use crate::error::Result;

/// 流式识别增量事件
#[derive(Clone, Debug)]
pub enum StreamEvent {
    /// 实时部分文本（浮窗刷新 / 模式A 注入）
    Partial { text: String },
    /// 语音段完成
    Segment { text: String },
}

/// 识别会话：一次「按下快捷键 → 结束」的识别过程
pub trait AsrSession: Send + Sync {
    /// 送入 PCM 帧（16kHz mono f32），返回增量事件
    fn accept_chunk(&mut self, pcm: Vec<f32>) -> Vec<StreamEvent>;

    /// 结束，返回最终文本（第二遍精修）
    fn finish(&mut self) -> Result<String>;
}

/// 引擎工厂：按配置创建会话
pub trait AsrEngine: Send + Sync {
    fn name(&self) -> &'static str;

    /// 开始一次识别会话
    fn start(&self, lang: &str) -> Result<Box<dyn AsrSession>>;

    /// 引擎是否可用（模型/网络就绪检查）
    fn is_ready(&self) -> bool {
        true
    }
}
