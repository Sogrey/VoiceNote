//! 会话控制器：快捷键状态机 + 采集 + VAD 编排
//!
//! 链路：快捷键 → AudioService 采集 → VADService 检测 →
//! （阶段三接 AsrEngine）→ 模式A 注入 / 模式B 暂存 → Idle
//!
//! 线程模型：采集泵在独立线程消费 PCM 帧（短锁分析 VAD）；
//! UI 主线程每帧 tick() 检查静音超时 / 时长上限。

use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use crate::services::audio::AudioService;
use crate::services::config::Config;
use crate::services::injector::{InjectorMode, InjectorService};
use crate::services::stash::StashService;
use crate::services::vad::{VadEvent, VadService};
use crate::state::SessionState;

/// 会话控制器（内部 Arc 共享，泵线程克隆句柄）
pub struct SessionController {
    inner: Arc<Mutex<ControllerInner>>,
    stash: Arc<StashService>,
    config: Arc<Mutex<Config>>,
}

struct ControllerInner {
    state: SessionState,
    started_at: Option<Instant>,
    /// 会话开始锁定的输出模式
    mode: InjectorMode,
    /// 静音计时基准（会话开始 / 最近一次 SpeechEnd）
    last_voice_at: Option<Instant>,
    vad: VadService,
    audio: AudioService,
    /// 实时文本（阶段三由 AsrEngine 增量更新；当前为提示占位）
    text: String,
}

impl SessionController {
    pub fn new(config: Config) -> Self {
        Self {
            inner: Arc::new(Mutex::new(ControllerInner {
                state: SessionState::Idle,
                started_at: None,
                mode: InjectorMode::Stash,
                last_voice_at: None,
                vad: VadService::new(),
                audio: AudioService::new(),
                text: String::new(),
            })),
            stash: Arc::new(StashService::new(&config)),
            config: Arc::new(Mutex::new(config)),
        }
    }

    /// App 在配置热更新后调用
    pub fn set_config(&self, config: Config) {
        *self.config.lock() = config;
    }

    /// toggle 模式快捷键按下 / hold 模式开始
    pub fn on_hotkey_pressed(&self) {
        let mut inner = self.inner.lock();
        let rx = match inner.state {
            SessionState::Idle => self.start(&mut inner),
            SessionState::Listening { .. } => {
                self.finish(&mut inner);
                None
            }
            SessionState::Recognizing => None,
        };
        // 释放锁后再起采集泵（泵线程需要抢同一把锁）
        drop(inner);
        if let Some(rx) = rx {
            self.spawn_pump(rx);
        }
    }

    /// hold 模式快捷键松开
    pub fn on_hotkey_released(&self) {
        let mut inner = self.inner.lock();
        if matches!(inner.state, SessionState::Listening { .. }) {
            self.finish(&mut inner);
        }
    }

    /// 开始会话；返回采集帧接收端（调用方释放锁后 spawn_pump）
    fn start(&self, inner: &mut ControllerInner) -> Option<crossbeam_channel::Receiver<Vec<f32>>> {
        let rx = match inner.audio.start() {
            Ok(rx) => rx,
            Err(e) => {
                tracing::error!("麦克风启动失败: {e}");
                inner.text = format!("麦克风不可用：{e}");
                inner.state = SessionState::Idle;
                return None;
            }
        };
        let mode = InjectorService::new().detect_mode();
        inner.mode = mode;
        inner.vad.reset();
        inner.state = SessionState::Listening { mode };
        inner.last_voice_at = Some(Instant::now());
        inner.text = String::new();
        tracing::info!("会话开始，输出模式: {}", mode.label());
        Some(rx)
    }

    /// 采集泵线程：消费 PCM → VAD → 更新状态
    fn spawn_pump(&self, rx: crossbeam_channel::Receiver<Vec<f32>>) {
        let inner = self.inner.clone();
        std::thread::spawn(move || {
            let mut pending: Vec<f32> = Vec::new();
            while let Ok(frame) = rx.recv() {
                pending.extend_from_slice(&frame);
                let mut to_analyze = Vec::new();
                std::mem::swap(&mut pending, &mut to_analyze);
                let mut guard = inner.lock();
                let events = guard.vad.analyze(&to_analyze);
                for e in &events {
                    match e {
                        VadEvent::SpeechStart => {
                            guard.last_voice_at = Some(Instant::now());
                            guard.text = "聆听中…".into();
                        }
                        VadEvent::SpeechEnd => {
                            guard.last_voice_at = Some(Instant::now());
                            guard.text = "（阶段三接入 tinyasr 后实时出字）".into();
                        }
                        VadEvent::Silence { duration_ms } => {
                            tracing::debug!("静音 {duration_ms}ms");
                        }
                    }
                }
            }
            tracing::debug!("采集泵结束");
        });
    }

    /// 会话结束（快捷键再按 / 静音超时 / 时长上限）
    fn finish(&self, inner: &mut ControllerInner) {
        inner.audio.stop();
        let text = inner.text.clone();
        let mode = inner.mode;
        inner.state = SessionState::Idle;
        inner.started_at = None;
        inner.last_voice_at = None;

        if mode == InjectorMode::Stash {
            if !text.is_empty() {
                InjectorService::new().stash(&text, &self.stash);
            }
            tracing::info!("会话结束，文本已暂存（{} 字）", text.chars().count());
        } else {
            // 模式A：注入逻辑随阶段三文本输出接线
            tracing::info!("会话结束，模式A 注入待阶段三接线");
        }
        inner.text = String::new();
    }

    /// UI 每帧调用：静音超时 / 时长上限自动结束
    pub fn tick(&self) {
        let mut inner = self.inner.lock();
        if !inner.state.is_active() {
            return;
        }
        let silence_ms = self.config.lock().vad.silence_timeout_ms;
        let max_ms = self.config.lock().vad.max_duration_ms;
        let now = Instant::now();

        if let Some(started) = inner.started_at {
            if now.duration_since(started) >= Duration::from_millis(max_ms) {
                tracing::info!("达到单次时长上限，自动结束");
                self.finish(&mut inner);
                return;
            }
        }
        if let Some(last) = inner.last_voice_at {
            if !inner.vad.is_speaking()
                && now.duration_since(last) >= Duration::from_millis(silence_ms)
            {
                tracing::info!("静音超时，自动结束");
                self.finish(&mut inner);
            }
        }
    }

    /// 当前会话状态（UI 展示）
    pub fn state(&self) -> SessionState {
        self.inner.lock().state.clone()
    }

    /// 实时文本（浮窗展示）
    pub fn partial_text(&self) -> String {
        self.inner.lock().text.clone()
    }

    /// 暂存列表条目（UI 展示）
    pub fn stash_entries(&self) -> Vec<crate::services::stash::StashEntry> {
        self.stash.entries()
    }
}
