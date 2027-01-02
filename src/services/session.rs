//! 会话控制器：快捷键状态机 + 采集 + VAD + ASR 编排
//!
//! 链路：快捷键 → AudioService 采集 → VAD 检测 →
//! LocalSession（tinyasr 流式）→ partial 实时上屏 →
//! finish 二遍精修 → 模式A 注入 / 模式B 暂存 → Idle
//!
//! 线程模型：采集泵线程消费 PCM（VAD + ASR 推理）；UI 主线程 tick()。

use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use crate::engines::local::LocalEngine;
use crate::engines::{AsrEngine, AsrSession};
use crate::services::audio::AudioService;
use crate::services::config::Config;
use crate::services::injector::{InjectorMode, InjectorService};
use crate::services::model;
use crate::services::stash::StashService;
use crate::services::vad::{VadEvent, VadService};
use crate::state::SessionState;

/// 会话控制器（内部 Arc 共享，泵线程克隆句柄）
pub struct SessionController {
    inner: Arc<Mutex<ControllerInner>>,
    stash: Arc<StashService>,
    config: Arc<Mutex<Config>>,
    /// 本地 ASR 引擎（模型懒加载）
    engine: LocalEngine,
}

struct ControllerInner {
    state: SessionState,
    started_at: Option<Instant>,
    /// 会话开始锁定的输出模式
    mode: InjectorMode,
    /// 静音计时基准
    last_voice_at: Option<Instant>,
    /// 是否允许自动结束（静音超时/时长上限）；菜单开始的会话为 false（仅手动结束）
    auto_end: bool,
    vad: VadService,
    audio: AudioService,
    /// ASR 会话（会话开始创建）
    asr: Option<Box<dyn AsrSession>>,
    /// 实时文本（浮窗展示）
    text: String,
    /// 最终文本（finish 后）
    final_text: String,
    /// EOU 高置信 → 请求自动收尾（话轮结束检测）
    eou_finish: bool,
}

impl SessionController {
    pub fn new(config: Config) -> Self {
        Self {
            inner: Arc::new(Mutex::new(ControllerInner {
                state: SessionState::Idle,
                started_at: None,
                mode: InjectorMode::Stash,
                last_voice_at: None,
                auto_end: true,
                vad: VadService::new(),
                audio: AudioService::new(),
                asr: None,
                text: String::new(),
                final_text: String::new(),
                eou_finish: false,
            })),
            stash: Arc::new(StashService::new(&config)),
            config: Arc::new(Mutex::new(config)),
            engine: LocalEngine::new(),
        }
    }

    /// App 在配置热更新后调用
    pub fn set_config(&self, config: Config) {
        *self.config.lock() = config;
    }

    /// toggle 模式快捷键按下 / hold 模式开始
    pub fn on_hotkey_pressed(&self) {
        let rx = {
            let mut inner = self.inner.lock();
            match inner.state {
                SessionState::Idle => self.start(&mut inner, true),
                SessionState::Listening { .. } => {
                    drop(inner);
                    // 结束：异步收尾（ASR 二遍精修不阻塞 UI 线程）
                    self.finish_async();
                    None
                }
                SessionState::Recognizing => None,
            }
        };
        if let Some(rx) = rx {
            self.spawn_pump(rx);
        }
    }

    /// 异步结束会话：UI 线程立即返回；ASR 二遍精修 + 输出在后台线程完成
    ///（同步 finish 会阻塞 UI 数秒，波形窗「卡住」的根因）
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

        // 结束瞬间立即可粘贴：当前已转写文本马上写剪贴板（不等二遍精修）
        if !current_text.is_empty() {
            if let Ok(mut cb) = arboard::Clipboard::new() {
                let _ = cb.set_text(&current_text);
            }
            crate::services::debuglog::log(&format!(
                "finish: immediate clipboard write ({} chars)",
                current_text.chars().count()
            ));
        }

        crate::services::debuglog::log("session finish: async (background refinement)");
        if let Some(mut asr) = asr {
            std::thread::spawn(move || {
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
                        // 未检测到输入框：暂存同时写剪贴板，可直接 Ctrl+V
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

    /// 菜单「开始聆听/结束聆听」切换：Idle→开始（不受自动结束约束）；
    /// 聆听中→结束会话
    pub fn on_menu_toggle(&self) {
        let mut inner = self.inner.lock();
        match inner.state {
            SessionState::Idle => {
                drop(inner);
                if let Some(rx) = self.start(&mut self.inner.lock(), false) {
                    self.spawn_pump(rx);
                }
            }
            SessionState::Listening { .. } => {
                crate::services::debuglog::log("menu: session finish (toggle)");
                drop(inner);
                self.finish_async();
            }
            SessionState::Recognizing => {}
        }
    }

    /// hold 模式快捷键松开
    pub fn on_hotkey_released(&self) {
        let active = {
            let inner = self.inner.lock();
            matches!(inner.state, SessionState::Listening { .. })
        };
        if active {
            self.finish_async();
        }
    }

    fn start(
        &self,
        inner: &mut ControllerInner,
        auto_end: bool,
    ) -> Option<crossbeam_channel::Receiver<Vec<f32>>> {
        inner.auto_end = auto_end;
        // 模型就绪检查：未就绪时后台触发下载，本次会话提示等待
        if !model::is_ready() {
            tracing::warn!("模型未就绪，触发后台下载");
            self.trigger_model_download();
            inner.text = "模型准备中（首次使用需下载约 38MB）".into();
            inner.state = SessionState::Idle;
            return None;
        }

        let capture = crate::services::audio::CaptureMode::parse(&self.config.lock().capture)
            .unwrap_or(crate::services::audio::CaptureMode::Mic);
        let rx = match inner.audio.start(capture) {
            Ok(rx) => rx,
            Err(e) => {
                tracing::error!("麦克风启动失败: {e}");
                inner.text = format!("麦克风不可用：{e}");
                inner.state = SessionState::Idle;
                return None;
            }
        };

        // ASR 会话（tinyasr 流式）
        // vendored tinyasr 需要 BCP-47 代码（zh-Hans），非 zh-CN
        match self.engine.start("zh-Hans") {
            Ok(session) => inner.asr = Some(session),
            Err(e) => {
                tracing::error!("ASR 会话创建失败: {e}");
                inner.text = format!("识别引擎不可用：{e}");
                inner.state = SessionState::Idle;
                return None;
            }
        }

        let mode = InjectorService::new().detect_mode();
        inner.mode = mode;
        inner.vad.reset();
        inner.state = SessionState::Listening { mode };
        inner.started_at = Some(Instant::now());
        inner.last_voice_at = Some(Instant::now());
        inner.text = String::new();
        inner.final_text = String::new();
        tracing::info!("会话开始，输出模式: {}", mode.label());
        crate::services::debuglog::log(&format!("session start: mode={:?}, capture ok", mode));
        Some(rx)
    }

    /// 后台线程下载模型（断点续传，已下载文件跳过）
    fn trigger_model_download(&self) {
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

    /// 采集泵线程：消费 PCM → VAD + ASR → 更新状态
    fn spawn_pump(&self, rx: crossbeam_channel::Receiver<Vec<f32>>) {
        let inner = self.inner.clone();
        std::thread::spawn(move || {
            let mut pending: Vec<f32> = Vec::new();
            while let Ok(frame) = rx.recv() {
                pending.extend_from_slice(&frame);
                let mut to_analyze = Vec::new();
                std::mem::swap(&mut pending, &mut to_analyze);
                let mut guard = inner.lock();
                // VAD
                let vad_events = guard.vad.analyze(&to_analyze);
                for e in &vad_events {
                    match e {
                        VadEvent::SpeechStart => {
                            guard.last_voice_at = Some(Instant::now());
                        }
                        VadEvent::SpeechEnd => {
                            guard.last_voice_at = Some(Instant::now());
                        }
                        _ => {}
                    }
                }
                // ASR 流式识别（tinyasr 内部自带 VAD，可仅喂音频）
                if let Some(asr) = guard.asr.as_mut() {
                    for event in asr.accept_chunk(to_analyze.clone()) {
                        use crate::engines::StreamEvent::*;
                        match event {
                            Partial { text } => {
                                guard.text = text;
                            }
                            Segment { text } => {
                                guard.text = text;
                            }
                            // 话轮结束检测：EOU 高置信 → 自动收尾
                            crate::engines::StreamEvent::Eou { p } => {
                                // EOU 话轮结束检测暂不自动收尾（视频音频的句子间隙会误判
                                // 「说完了」导致会话 2-3 秒就退出）；会话结束仅由：
                                // 手动再按快捷键 / 静音超时 / 时长上限 触发。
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

    /// 会话结束（快捷键再按 / 静音超时 / 时长上限）
    fn finish(&self, inner: &mut ControllerInner) {
        inner.audio.stop();
        let mode = inner.mode;

        // ASR 二遍精修
        let recognition_text = if let Some(mut asr) = inner.asr.take() {
            match asr.finish() {
                Ok(text) => text,
                Err(e) => {
                    tracing::error!("识别收尾失败: {e}");
                    String::new()
                }
            }
        } else {
            String::new()
        };

        crate::services::debuglog::log(&format!(
            "session finish: text_len={}",
            recognition_text.chars().count()
        ));
        inner.state = SessionState::Idle;
        inner.started_at = None;
        inner.last_voice_at = None;

        if mode == InjectorMode::Stash {
            if !recognition_text.is_empty() {
                InjectorService::new().stash(&recognition_text, &self.stash);
                // 未检测到输入框：暂存同时写剪贴板，可直接 Ctrl+V 粘贴
                if let Ok(mut cb) = arboard::Clipboard::new() {
                    let _ = cb.set_text(&recognition_text);
                }
            }
            tracing::info!(
                "会话结束，文本已暂存（{} 字）",
                recognition_text.chars().count()
            );
        } else {
            // 模式A：注入最终文本（全选替换；实时注入节流为后续优化项）
            if !recognition_text.is_empty() {
                InjectorService::new().inject_final(&recognition_text);
                tracing::info!(
                    "会话结束，模式A 已注入（{} 字）",
                    recognition_text.chars().count()
                );
            }
            inner.final_text = recognition_text;
        }
        inner.text = String::new();
    }

    /// UI 每帧调用：静音超时 / 时长上限自动结束（异步收尾，不阻塞 UI）
    pub fn tick(&self) {
        let should_end = {
            let mut inner = self.inner.lock();
            if !inner.state.is_active() {
                false
            } else if !inner.auto_end {
                // 菜单开始的会话：不受静音超时/时长上限约束（仅手动结束）
                false
            } else {
                let silence_ms = self.config.lock().vad.silence_timeout_ms;
                let max_ms = self.config.lock().vad.max_duration_ms;
                let now = Instant::now();
                if let Some(started) = inner.started_at {
                    if now.duration_since(started) >= Duration::from_millis(max_ms) {
                        tracing::info!("达到单次时长上限，自动结束");
                        true
                    } else if let Some(last) = inner.last_voice_at {
                        if !inner.vad.is_speaking()
                            && now.duration_since(last) >= Duration::from_millis(silence_ms)
                        {
                            tracing::info!("静音超时，自动结束");
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                } else {
                    false
                }
            }
        };
        if should_end {
            self.finish_async();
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

    /// 清空实时文本（错误展示超时后调用）
    pub fn clear_text(&self) {
        self.inner.lock().text = String::new();
    }

    /// 最终文本（模式A 注入结果展示）
    pub fn final_text(&self) -> String {
        self.inner.lock().final_text.clone()
    }

    /// 暂存列表条目（UI 展示）
    pub fn stash_entries(&self) -> Vec<crate::services::stash::StashEntry> {
        self.stash.entries()
    }

    /// 删除暂存条目
    pub fn remove_stash_entry(&self, id: u64) {
        self.stash.remove(id);
    }
}
