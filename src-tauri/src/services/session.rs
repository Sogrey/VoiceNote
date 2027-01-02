//! 会话控制器：快捷键状态机 + 采集 + VAD + ASR 编排
//!
//! 锁纪律（关键）：inner 互斥锁每处只拿一次、作用域最短——
//! 旧版 on_hotkey_pressed 持锁后再调 start_inner 重入同一把锁
//!（parking_lot 不可重入）→ 死锁冻结全应用。

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use crate::engines::local::LocalEngine;
use crate::engines::{AsrEngine, AsrSession};
use crate::services::audio::{AudioService, CaptureMode};
use crate::services::config::Config;
use crate::services::injector::{InjectorMode, InjectorService};
use crate::services::model;
use crate::services::stash::StashService;
use crate::services::vad::{VadEvent, VadService};
use crate::state::SessionState;

/// 会话控制器（内部 Arc 共享）
pub struct SessionController {
    inner: Arc<Mutex<ControllerInner>>,
    stash: Arc<StashService>,
    config: Arc<Mutex<Config>>,
    engine: Arc<LocalEngine>,
    /// 菜单启动请求通道（后台启动线程消费）
    starter_tx: crossbeam_channel::Sender<()>,
    /// 最新音频电平（RMS 定点 0..=32767）——波形窗真实波动
    audio_level: Arc<AtomicU32>,
}

struct ControllerInner {
    state: SessionState,
    started_at: Option<Instant>,
    mode: InjectorMode,
    last_voice_at: Option<Instant>,
    vad: VadService,
    audio: AudioService,
    asr: Option<Box<dyn AsrSession>>,
    text: String,
    final_text: String,
    auto_end: bool,
}

impl SessionController {
    pub fn new(config: Config) -> Self {
        let (starter_tx, starter_rx) = crossbeam_channel::unbounded::<()>();
        let inner = Arc::new(Mutex::new(ControllerInner {
            state: SessionState::Idle,
            started_at: None,
            mode: InjectorMode::Stash,
            last_voice_at: None,
            vad: VadService::new(),
            audio: AudioService::new(),
            asr: None,
            text: String::new(),
            final_text: String::new(),
            auto_end: true,
        }));
        let stash = Arc::new(StashService::new(&config));
        let engine = Arc::new(LocalEngine::new());
        let audio_level = Arc::new(AtomicU32::new(0));
        let config = Arc::new(Mutex::new(config));

        // 后台启动线程：菜单「开始聆听」→ 异步启动（模型加载不卡 UI）
        {
            let thread_inner = inner.clone();
            let thread_engine = engine.clone();
            let thread_config = config.clone();
            let thread_level = audio_level.clone();
            std::thread::Builder::new()
                .name("voicenote-starter".into())
                .spawn(move || {
                    while let Ok(()) = starter_rx.recv() {
                        let rx = {
                            let mut guard = thread_inner.lock();
                            if matches!(guard.state, SessionState::Idle) {
                                Self::run_start(&mut guard, &thread_engine, &thread_config, false)
                            } else {
                                None
                            }
                        };
                        if let Some(rx) = rx {
                            Self::spawn_pump(&thread_inner, rx, thread_level.clone());
                        }
                    }
                })
                .ok();
        }

        Self {
            inner,
            stash,
            config,
            engine,
            starter_tx,
            audio_level,
        }
    }

    pub fn set_config(&self, config: Config) {
        *self.config.lock() = config;
    }

    /// 菜单「开始聆听」：经通道交后台线程（UI 不阻塞）
    pub fn on_menu_toggle(&self) {
        match self.inner.lock().state {
            SessionState::Idle => {
                let _ = self.starter_tx.send(());
            }
            SessionState::Listening { .. } => {
                crate::services::debuglog::log("menu: session finish (toggle)");
                self.finish_async();
            }
            SessionState::Recognizing => {}
        }
    }

    /// 快捷键按下（toggle 开始 / hold 开始）——热键泵线程调用
    pub fn on_hotkey_pressed(&self) {
        let rx = {
            let mut guard = self.inner.lock();
            match guard.state {
                SessionState::Idle => {
                    // 锁只此一次：启动逻辑内联执行（不重入）
                    Self::run_start(&mut guard, &self.engine, &self.config, true)
                }
                SessionState::Listening { .. } => {
                    drop(guard);
                    self.finish_async();
                    None
                }
                SessionState::Recognizing => None,
            }
        };
        if let Some(rx) = rx {
            Self::spawn_pump(&self.inner, rx, self.audio_level.clone());
        }
    }

    /// hold 模式快捷键松开
    pub fn on_hotkey_released(&self) {
        // 仅 hold 模式结束会话；toggle 模式忽略松开（等二次按下）
        if self.config.lock().hotkey_mode == "hold" {
            let active = matches!(self.inner.lock().state, SessionState::Listening { .. });
            if active {
                self.finish_async();
            }
        }
    }

    /// 会话启动（调用方必须已持有 inner 锁；auto_end：是否受时长上限约束）
    fn run_start(
        guard: &mut ControllerInner,
        engine: &Arc<LocalEngine>,
        config: &Arc<Mutex<Config>>,
        auto_end: bool,
    ) -> Option<crossbeam_channel::Receiver<Vec<f32>>> {
        guard.auto_end = auto_end;
        if !model::is_ready() {
            tracing::warn!("模型未就绪，触发后台下载");
            Self::trigger_model_download();
            guard.text = "模型准备中（首次使用需下载约 38MB）".into();
            guard.state = SessionState::Idle;
            return None;
        }
        let capture = CaptureMode::parse(&config.lock().capture).unwrap_or(CaptureMode::Mic);
        let rx = match guard.audio.start(capture) {
            Ok(rx) => rx,
            Err(e) => {
                tracing::error!("音频启动失败: {e}");
                guard.text = format!("音频不可用：{e}");
                guard.state = SessionState::Idle;
                return None;
            }
        };
        match engine.start("zh-Hans") {
            Ok(session) => guard.asr = Some(session),
            Err(e) => {
                tracing::error!("ASR 会话创建失败: {e}");
                guard.text = format!("识别引擎不可用：{e}");
                guard.state = SessionState::Idle;
                return None;
            }
        }
        let mode = InjectorService::new().detect_mode();
        guard.mode = mode;
        guard.vad.reset();
        guard.state = SessionState::Listening { mode };
        guard.started_at = Some(Instant::now());
        guard.last_voice_at = Some(Instant::now());
        guard.text = String::new();
        guard.final_text = String::new();
        tracing::info!("会话开始，输出模式: {}", mode.label());
        crate::services::debuglog::log(&format!("session start: mode={:?}", mode));
        Some(rx)
    }

    /// 采集泵线程：消费 PCM → VAD + ASR + 电平
    fn spawn_pump(
        inner: &Arc<Mutex<ControllerInner>>,
        rx: crossbeam_channel::Receiver<Vec<f32>>,
        audio_level: Arc<AtomicU32>,
    ) {
        let pump_inner = inner.clone();
        std::thread::spawn(move || {
            let mut pending: Vec<f32> = Vec::new();
            while let Ok(frame) = rx.recv() {
                // 真实音频电平（RMS）
                let rms: f32 = frame.iter().map(|s| s * s).sum::<f32>().sqrt();
                audio_level.store(
                    (rms * 32767.0).clamp(0.0, 32767.0) as u32,
                    Ordering::Relaxed,
                );
                pending.extend_from_slice(&frame);
                let mut to_analyze = Vec::new();
                std::mem::swap(&mut pending, &mut to_analyze);
                let mut guard = pump_inner.lock();
                let vad_events = guard.vad.analyze(&to_analyze);
                for e in &vad_events {
                    match e {
                        VadEvent::SpeechStart | VadEvent::SpeechEnd => {
                            guard.last_voice_at = Some(Instant::now());
                        }
                        _ => {}
                    }
                }
                if let Some(asr) = guard.asr.as_mut() {
                    for event in asr.accept_chunk(to_analyze.clone()) {
                        use crate::engines::StreamEvent::*;
                        match event {
                            Partial { text } => guard.text = text,
                            Segment { text } => guard.text = text,
                            crate::engines::StreamEvent::Eou { p } => {
                                tracing::debug!("EOU p={p:.2}（不自动收尾）");
                            }
                        }
                    }
                }
                drop(guard);
            }
            tracing::debug!("采集泵结束");
        });
    }

    /// 异步结束会话：UI 线程立即返回；ASR 二遍精修在后台
    pub fn finish_async(&self) {
        let (asr, mode, stash, current_text) = {
            let mut inner = self.inner.lock();
            if !inner.state.is_active() {
                return;
            }
            inner.audio.stop();
            inner.state = SessionState::Idle;
            inner.started_at = None;
            inner.last_voice_at = None;
            let current_text = inner.text.clone();
            inner.text = String::new();
            let mode = inner.mode;
            (inner.asr.take(), mode, self.stash.clone(), current_text)
        };
        crate::services::debuglog::log("session finish: async (background refinement)");
        if let Some(mut asr) = asr {
            std::thread::spawn(move || {
                // 结束瞬间立即可粘贴：当前已转写文本马上写剪贴板
                //（在后台线程——UI 线程碰剪贴板会被 OpenClipboard 占用而卡死）
                if !current_text.is_empty() {
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        let _ = cb.set_text(&current_text);
                    }
                    crate::services::debuglog::log(&format!(
                        "finish: immediate clipboard write ({} chars)",
                        current_text.chars().count()
                    ));
                }
                let recognition_text = match asr.finish() {
                    Ok(text) => text,
                    Err(e) => {
                        tracing::error!("识别收尾失败: {e}");
                        String::new()
                    }
                };
                if mode == InjectorMode::Stash {
                    if !recognition_text.is_empty() {
                        InjectorService::new().stash(&recognition_text, &stash);
                        if let Ok(mut cb) = arboard::Clipboard::new() {
                            let _ = cb.set_text(&recognition_text);
                        }
                    }
                } else if !recognition_text.is_empty() {
                    InjectorService::new().inject_final(&recognition_text);
                }
            });
        }
    }

    /// UI 每帧：仅时长上限自动结束（静音时段不打断）
    pub fn tick(&self) {
        let should_end = {
            let inner = self.inner.lock();
            if !inner.state.is_active() || !inner.auto_end {
                false
            } else {
                let max_ms = self.config.lock().vad.max_duration_ms;
                let now = Instant::now();
                matches!(
                    inner.started_at,
                    Some(started)
                    if now.duration_since(started) >= Duration::from_millis(max_ms)
                )
            }
        };
        if should_end {
            self.finish_async();
        }
    }

    fn trigger_model_download() {
        if model::is_ready() {
            return;
        }
        std::thread::spawn(|| {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("tokio runtime");
            let _ = rt.block_on(async {
                if let Err(e) = model::ensure_models().await {
                    crate::services::debuglog::log(&format!("model download failed: {e}"));
                }
            });
        });
    }

    pub fn state(&self) -> SessionState {
        self.inner.lock().state.clone()
    }
    pub fn partial_text(&self) -> String {
        self.inner.lock().text.clone()
    }
    pub fn clear_text(&self) {
        self.inner.lock().text = String::new();
    }
    pub fn final_text(&self) -> String {
        self.inner.lock().final_text.clone()
    }
    /// 最新音频电平（RMS 0..=32767）——波形窗真实波动
    pub fn audio_level(&self) -> u32 {
        self.audio_level.load(Ordering::Relaxed)
    }

    /// 已聆听秒数（计时行展示）
    pub fn elapsed_secs(&self) -> u64 {
        let inner = self.inner.lock();
        inner.started_at.map(|t| t.elapsed().as_secs()).unwrap_or(0)
    }
    pub fn stash_entries(&self) -> Vec<crate::services::stash::StashEntry> {
        self.stash.entries()
    }
    pub fn remove_stash_entry(&self, id: u64) {
        self.stash.remove(id);
    }
}
