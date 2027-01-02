//! 本地引擎：tinyasr（流式 + 二遍精修，不出网）
//!
//! 集成（crates.io tinyasr 0.1，作者发布）：
//! - `tinyasr::Models::load(Files{asr, vad})` → Models（只读，可多会话共享）
//! - `Session::new(&models, &["zh-CN"], Options)` → 流式会话
//! - `session.push(pcm)` → Vec<Event>（Commit/Partial/Language/Eou）
//! - `session.finish()` → Replace/Commit（二遍精修）
//!
//! 线程安全说明：tinyasr::Session 因 Options.clock 字段类型（Box<dyn Fn>）
//! 在类型层面 !Send。本引擎以 clock=None 构造（Options::default），
//! 且 Session 仅经 Mutex 互斥访问，运行时 Send/Sync 成立——
//! 以 unsafe impl 断言，文档约束：Session 只允许在 LocalSession
//! 的 Mutex 保护下跨线程访问。

use std::sync::Arc;

use parking_lot::Mutex;

use crate::engines::{AsrEngine, AsrSession, StreamEvent};
use crate::error::{Result, VoiceNoteError};
use crate::services::model;

/// tinyasr 本地引擎
pub struct LocalEngine {
    models: Mutex<Option<Arc<tinyasr::Models>>>,
}

/// 本地流式会话
pub struct LocalSession {
    session: Mutex<Option<tinyasr::Session<'static>>>,
    /// 已提交的稳定文本（Commit 事件累积）
    committed: Mutex<String>,
    /// 实时部分文本（Partial 事件，皮肤刷新）
    partial: Mutex<String>,
}

// SAFETY：Session 以 clock=None 构造（Options::default），内部无跨线程
// 资源；仅经下方 Mutex 互斥访问。断言 Send/Sync 成立。
unsafe impl Send for LocalSession {}
unsafe impl Sync for LocalSession {}

impl LocalEngine {
    pub fn new() -> Self {
        Self {
            models: Mutex::new(None),
        }
    }

    /// 懒加载模型（首次会话开始时调用）
    pub fn ensure_loaded(&self) -> Result<()> {
        let mut guard = self.models.lock();
        if guard.is_some() {
            return Ok(());
        }
        let models = model::load_tinyasr()?;
        *guard = Some(Arc::new(models));
        Ok(())
    }
}

impl AsrEngine for LocalEngine {
    fn name(&self) -> &'static str {
        "local (tinyasr)"
    }

    fn start(&self, lang: &str) -> Result<Box<dyn AsrSession>> {
        self.ensure_loaded()?;
        let models = self
            .models
            .lock()
            .clone()
            .ok_or_else(|| VoiceNoteError::Engine("本地模型未加载".into()))?;

        // SAFETY: Models 由引擎长期持有（Arc），Session 的 'static 借用
        // 与引擎同生命周期；引擎销毁前 Session 必然已销毁。
        let models_ref: &'static tinyasr::Models =
            unsafe { Arc::into_raw(models).as_ref().unwrap() };
        let session = {
            // 低 CPU 模式：中端设备省电（话轮结束头按较短窗口运行）
            let mut opt = tinyasr::Options::default();
            opt.low_cpu = true;
            tinyasr::Session::new(models_ref, lang, opt)
                .map_err(|e| VoiceNoteError::Engine(format!("会话创建失败: {e}")))?
        };

        Ok(Box::new(LocalSession {
            session: Mutex::new(Some(session)),
            committed: Mutex::new(String::new()),
            partial: Mutex::new(String::new()),
        }))
    }

    fn is_ready(&self) -> bool {
        model::is_ready()
    }
}

impl AsrSession for LocalSession {
    fn accept_chunk(&mut self, pcm: Vec<f32>) -> Vec<StreamEvent> {
        let mut events = Vec::new();
        let mut guard = self.session.lock();
        if let Some(session) = guard.as_mut() {
            for event in session.push(&pcm) {
                match event {
                    tinyasr::Event::Commit(words) => {
                        let text: String = words.iter().map(|w| w.text.as_str()).collect();
                        let mut committed = self.committed.lock();
                        committed.push_str(&text);
                        events.push(StreamEvent::Segment {
                            text: committed.clone(),
                        });
                    }
                    tinyasr::Event::Replace(words) => {
                        // 二遍精修：整体替换
                        let text: String = words.iter().map(|w| w.text.as_str()).collect();
                        *self.committed.lock() = text.clone();
                        events.push(StreamEvent::Segment { text });
                    }
                    tinyasr::Event::Partial { open, tail } => {
                        let mut open_text: String = open.iter().map(|w| w.text.as_str()).collect();
                        let tail_text: String = tail.iter().map(|w| w.text.as_str()).collect();
                        if !tail_text.is_empty() {
                            open_text.push_str(&tail_text);
                        }
                        *self.partial.lock() = open_text.clone();
                        events.push(StreamEvent::Partial { text: open_text });
                    }
                    tinyasr::Event::Eou { at, p } => {
                        tracing::debug!("话轮结束: t={at:.2}s p={p:.2}");
                        events.push(StreamEvent::Eou { p });
                    }
                }
            }
        }
        events
    }

    fn finish(&mut self) -> Result<String> {
        let mut guard = self.session.lock();
        let mut final_text = String::new();
        if let Some(session) = guard.as_mut() {
            for event in session.finish() {
                match event {
                    tinyasr::Event::Commit(words) => {
                        final_text.extend(words.iter().map(|w| w.text.as_str()));
                    }
                    tinyasr::Event::Replace(words) => {
                        final_text = words.iter().map(|w| w.text.as_str()).collect();
                    }
                    _ => {}
                }
            }
        }
        *self.committed.lock() = final_text.clone();
        *self.partial.lock() = String::new();
        Ok(final_text)
    }
}
