//! egui 应用：窗口管理 + 服务接线 + UI 调度
//!
//! 窗口规划（docs/DESIGN.md 第 6 节）：
//! - 主窗口：设置页（启动隐藏到托盘，托盘「设置」/左键单击显示）
//! - 状态浮窗：无边框置顶小窗（会话激活时显示，结束自动隐藏）
//! - 暂存列表：阶段三接入（当前主窗口内嵌展示）

use std::sync::Arc;

use eframe::{App, Frame};
use egui::{CentralPanel, ViewportBuilder, ViewportId};
use parking_lot::RwLock;

use crate::services::config::Config;
use crate::services::hotkey::HotkeyService;
use crate::services::session::SessionController;
use crate::services::tray::{MenuAction, TrayService};
use crate::state::SessionState;
use crate::ui::{overlay, settings, stash_view};

pub struct VoiceNoteApp {
    /// 配置（UI 可写，热更新即时生效）
    pub config: RwLock<Config>,
    /// 会话控制器（快捷键/采集/VAD 编排）
    controller: Arc<SessionController>,
    /// 快捷键服务（保存配置后重新注册）
    hotkey: HotkeyService,
    /// 快捷键事件通道（服务重注册时复用）
    hotkey_tx: crossbeam_channel::Sender<bool>,
    /// 快捷键注册错误（UI 提示换键）
    hotkey_error: Option<String>,
    /// 托盘
    tray: TrayService,
    /// 主窗口是否显示
    main_visible: bool,
    /// 主窗口 Win32 可见状态（仅变化时发 ShowWindow）
    main_win_state: Option<bool>,
    /// 引擎模型就绪（刷新托盘菜单文案用）
    engine_ready: bool,
    /// 状态浮窗当前是否显示（隐藏命令仅切换帧发送）
    overlay_active: bool,
    /// 托盘菜单聆听态（「开始聆听」↔「结束聆听」）
    tray_listening: bool,
    /// 上次菜单动作时间（防抖）
    last_menu_action: Option<std::time::Instant>,
    /// 快捷键录制中（设置页按下按键捕获）
    hotkey_capturing: bool,
    /// 错误文本展示截止（会话失败时浮窗显示 6 秒）
    error_until: Option<std::time::Instant>,
    /// 暂存列表是否显示（阶段三完善交互）
    stash_visible: bool,
    /// 帧计数（心跳日志用）
    frames: u64,
}

impl VoiceNoteApp {
    pub fn new() -> Self {
        let config = Config::load().unwrap_or_else(|e| {
            tracing::warn!("配置加载失败，使用默认: {e}");
            Config::default()
        });
        let controller = Arc::new(SessionController::new(config.clone()));

        // 快捷键事件通道
        let (hotkey_tx, hotkey_rx) = crossbeam_channel::unbounded::<bool>();
        let hotkey = HotkeyService::new(&config.global_hotkey).expect("快捷键服务初始化失败");
        let hold_mode = config.hotkey_mode == "hold";
        let hotkey_error = match hotkey.register(hotkey_tx.clone(), hold_mode) {
            Ok(()) => None,
            Err(e) => {
                tracing::error!("全局快捷键注册失败（可能被占用）: {e}");
                Some(format!("快捷键注册失败（可能被其他程序占用）：{e}"))
            }
        };

        // 快捷键事件泵：热键线程 → 通道 → 控制器
        let controller_thread = controller.clone();
        std::thread::spawn(move || {
            while let Ok(pressed) = hotkey_rx.recv() {
                crate::services::debuglog::log(if pressed {
                    "hotkey pump: event received -> on_hotkey_pressed"
                } else {
                    "hotkey pump: release event"
                });
                if pressed {
                    controller_thread.on_hotkey_pressed();
                } else {
                    controller_thread.on_hotkey_released();
                }
            }
        });

        let tray = TrayService::new();

        crate::services::debuglog::log(
            "app started: tray ready, main window hidden on first frame",
        );

        Self {
            config: RwLock::new(config),
            controller,
            hotkey,
            hotkey_tx,
            hotkey_error,
            tray,
            // 启动即进入后台：首帧 Win32 隐藏主窗口
            main_visible: false,
            // 窗口启动时默认可见（eframe 创建即显示）——首帧移到屏外
            main_win_state: Some(true),
            engine_ready: false,
            overlay_active: false,
            tray_listening: false,
            last_menu_action: None,
            hotkey_capturing: false,
            error_until: None,
            stash_visible: false,
            frames: 0,
        }
    }
}

impl App for VoiceNoteApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut Frame) {
        // 0) 心跳：每 120 帧记录一次，确认事件循环存活
        self.frames += 1;
        if self.frames % 120 == 1 {
            crate::services::debuglog::log(&format!(
                "tick alive: main_visible={}, state={:?}",
                self.main_visible,
                self.controller.state()
            ));
        }

        // 1) 会话控制器每帧 tick（静音超时/时长上限自动结束）
        self.controller.tick();

        // 1a) 聆听状态 → 托盘图标波形动画（屏幕右下角指示）
        let active = self.controller.state().is_active();
        self.tray
            .set_listening(active, ctx.input(|i| i.time) as f32);
        // 菜单项「开始聆听」↔「结束聆听」随会话状态切换（再点即结束）
        if self.tray_listening != active {
            self.tray_listening = active;
            self.tray.set_listening_menu(active);
        }

        // 1b) 引擎模型就绪状态 → 刷新托盘菜单文案（仅变化帧）
        let ready = crate::services::model::is_ready();
        if self.engine_ready != ready {
            self.engine_ready = ready;
            self.tray.set_engine_ready(ready);
            crate::services::debuglog::log(if ready {
                "engine models ready"
            } else {
                "engine models missing"
            });
        }

        // 2) 托盘事件轮询
        self.tray.poll_icon_events(&mut self.main_visible);
        // 菜单事件防抖：muda 通道对同一次点击会重复投递 2-3 次，
        // 500ms 内的重复事件直接忽略（否则「开始聆听」会被立刻 toggle 关闭）
        let now = std::time::Instant::now();
        for action in self.tray.poll_menu_events() {
            if self
                .last_menu_action
                .map(|t| now.duration_since(t) < std::time::Duration::from_millis(500))
                .unwrap_or(false)
            {
                continue;
            }
            self.last_menu_action = Some(now);
            self.handle_menu(action, ctx);
        }

        // 3) 主窗口可见性：Win32 ShowWindow 直达（egui Visible 命令实测不可靠）
        // 主窗口：屏外（启动）/ 屏内（设置打开）。隐藏会杀死 eframe 重绘循环，
        // 用 SetWindowPos 移动代替 SW_HIDE。
        if self.main_visible != self.main_win_state.unwrap_or(false) {
            let ok = if self.main_visible {
                crate::services::win32::move_window_onscreen()
            } else {
                crate::services::win32::move_window_offscreen()
            };
            crate::services::debuglog::log(&format!(
                "main window move {} (visible={})",
                if ok { "OK" } else { "FAILED" },
                self.main_visible
            ));
            if ok {
                self.main_win_state = Some(self.main_visible);
            }
        }
        // 主窗口去任务栏图标（WS_EX_TOOLWINDOW）
        if self.frames == 1 {
            crate::services::win32::set_window_toolwindow();
        }
        // 启动期诊断：前 30 帧逐段记录，确认事件循环存活
        if self.frames < 30 {
            crate::services::debuglog::log(&format!(
                "frame {} post-window: main_visible={}",
                self.frames, self.main_visible
            ));
        }
        // Esc 隐藏设置窗口（不退出应用）
        if self.main_visible && ctx.input(|i| i.key_down(egui::Key::Escape)) {
            self.main_visible = false;
        }

        // 3) 主窗口（设置页）——可见时渲染
        let mut save_requested = false;
        if self.main_visible {
            CentralPanel::default().show(ctx, |ui| {
                ui.heading("语笺 VoiceNote");
                ui.label("静默后台待命，一键唤起，语音化作纸上文字。");
                ui.separator();

                let state = self.controller.state();
                match &state {
                    SessionState::Idle => {
                        ui.label("状态：待命");
                    }
                    SessionState::Listening { mode, .. } => {
                        ui.label(format!("状态：聆听中（输出模式：{}）", mode.label()));
                    }
                    SessionState::Recognizing => {
                        ui.label("状态：识别中…");
                    }
                }

                ui.separator();
                settings::render(
                    ctx,
                    ui,
                    &mut self.config,
                    &self.controller,
                    &mut save_requested,
                    self.hotkey_error.as_deref(),
                    &mut self.hotkey_capturing,
                );

                // 暂存列表（阶段三：复制/删除交互）
                if self.stash_visible {
                    let mut copy_clicked = false;
                    let mut remove_id: u64 = 0;
                    stash_view::render(
                        ctx,
                        ui,
                        &self.controller.stash_entries(),
                        &mut copy_clicked,
                        &mut remove_id,
                    );
                    if remove_id != 0 {
                        self.controller.remove_stash_entry(remove_id);
                    }
                    let _ = copy_clicked;
                }
            });
        }

        // 4) 状态浮窗：会话激活时显示（无边框置顶），结束 Win32 隐藏（仅切换帧）
        let active = self.controller.state().is_active();
        // 会话失败（麦克风不可用等）：浮窗显示错误文本 6 秒
        let text = self.controller.partial_text();
        if !active && !text.is_empty() && self.error_until.is_none() {
            self.error_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(6));
        }
        if let Some(until) = self.error_until {
            if std::time::Instant::now() >= until {
                self.controller.clear_text();
                self.error_until = None;
            }
        }
        let show_overlay = active || self.error_until.is_some();
        if show_overlay && !self.overlay_active {
            self.overlay_active = true;
            // 挂 Windows 11 系统毛玻璃（Acrylic）——真实玻璃质感
            crate::services::win32::set_acrylic_backdrop(crate::services::win32::OVERLAY_TITLE);
        }
        let overlay_id = ViewportId::from_hash_of("overlay");
        if show_overlay {
            let state = self.controller.state();
            let _ = ctx.show_viewport_immediate(
                overlay_id,
                ViewportBuilder::default()
                    .with_inner_size([340.0, 300.0])
                    .with_decorations(false)
                    .with_transparent(true)
                    .with_always_on_top()
                    // 创建即定位屏幕右下角、抬到任务栏之上（任务栏约 48px）
                    .with_position([
                        (crate::services::win32::screen_size().0 - 350) as f32,
                        (crate::services::win32::screen_size().1 - 348) as f32,
                    ])
                    .with_title(crate::services::win32::OVERLAY_TITLE),
                |o_ctx, _class| {
                    CentralPanel::default().show(o_ctx, |ui| {
                        let mut on_minimize = false;
                        let mut on_close = false;
                        overlay::render(
                            o_ctx,
                            ui,
                            &state,
                            &text,
                            self.controller.audio_level(),
                            self.controller.elapsed_secs(),
                            &mut on_minimize,
                            &mut on_close,
                        );
                        // 关闭按钮 → 结束会话（等同再按快捷键）
                        if on_close {
                            self.controller.on_menu_toggle();
                        }
                    });
                },
            );
        } else if self.overlay_active {
            // 会话结束：Win32 隐藏一次（该版本 egui Visible 命令不生效）
            self.overlay_active = false;
            crate::services::win32::set_window_visible(
                crate::services::win32::OVERLAY_TITLE,
                false,
            );
        }

        // 5) 保存请求：快捷键重注册 + 控制器热更新
        if save_requested {
            let cfg = self.config.read().clone();
            self.reregister_hotkey(&cfg.global_hotkey);
            self.controller.set_config(cfg);
            crate::services::debuglog::log("config saved & applied");
        }

        ctx.request_repaint();
    }
}

impl VoiceNoteApp {
    fn handle_menu(&mut self, action: MenuAction, ctx: &egui::Context) {
        crate::services::debuglog::log(&format!("menu action handled: {action:?}"));
        match action {
            // 菜单「开始聆听/结束聆听」切换：聆听中点它即结束
            MenuAction::StartListening => self.controller.on_menu_toggle(),
            MenuAction::ShowSettings => self.main_visible = true,
            MenuAction::ShowStash => self.stash_visible = true,
            // 退出：Win32 消息对隐藏窗口不可靠，直接终止进程
            //（托盘菜单事件送达已被日志反复证实；托盘应用无需优雅关闭）
            MenuAction::Quit => {
                crate::services::debuglog::log("quit: process exit");
                std::process::exit(0);
            }
        }
        let _ = ctx;
    }

    /// 重新注册全局快捷键（配置保存后调用）
    fn reregister_hotkey(&mut self, combo: &str) {
        let hold_mode = self.config.read().hotkey_mode == "hold";
        match self
            .hotkey
            .reregister(combo, self.hotkey_tx.clone(), hold_mode)
        {
            Ok(()) => {}
            Err(e) => {
                tracing::error!("快捷键重注册失败: {e}");
                self.hotkey_error = Some(format!("快捷键注册失败（可能被其他程序占用）：{e}"));
            }
        }
    }
}
