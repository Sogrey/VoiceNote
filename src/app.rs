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
    /// 主窗口 viewport id（启动隐藏）
    main_viewport: ViewportId,
    /// 托盘
    tray: TrayService,
    /// 主窗口是否显示
    main_visible: bool,
    /// 主窗口隐藏指令是否已发送
    main_hidden_sent: bool,
    /// 暂存列表是否显示（阶段三完善交互）
    stash_visible: bool,
    /// 退出标志
    quit: bool,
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
        if let Err(e) = hotkey.register(hotkey_tx.clone()) {
            tracing::error!("全局快捷键注册失败（可能被占用）: {e}");
        }

        // 快捷键事件泵：热键线程 → 通道 → 控制器
        let controller_thread = controller.clone();
        std::thread::spawn(move || {
            while let Ok(pressed) = hotkey_rx.recv() {
                if pressed {
                    controller_thread.on_hotkey_pressed();
                } else {
                    controller_thread.on_hotkey_released();
                }
            }
        });

        let tray = TrayService::new();

        Self {
            config: RwLock::new(config),
            controller,
            main_viewport: ViewportId::from_hash_of("main"),
            tray,
            // 启动即进入后台：主窗口隐藏，仅托盘图标
            main_visible: false,
            main_hidden_sent: false,
            stash_visible: false,
            quit: false,
        }
    }
}

impl App for VoiceNoteApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut Frame) {
        // 1) 会话控制器每帧 tick（静音超时/时长上限自动结束）
        self.controller.tick();

        // 2) 托盘事件轮询
        self.tray.poll_icon_events(&mut self.main_visible);
        for action in self.tray.poll_menu_events() {
            self.handle_menu(action, ctx);
        }

        // 3) 主窗口可见性（启动隐藏；显示/隐藏同步给 viewport）
        if self.main_visible {
            ctx.send_viewport_cmd_to(self.main_viewport, egui::ViewportCommand::Visible(true));
        } else if !self.main_hidden_sent {
            ctx.send_viewport_cmd_to(self.main_viewport, egui::ViewportCommand::Visible(false));
            self.main_hidden_sent = true;
        }
        // Esc 隐藏设置窗口（不退出应用）
        if self.main_visible && ctx.input(|i| i.key_down(egui::Key::Escape)) {
            self.main_visible = false;
        }

        // 3) 主窗口（设置页）——可见时渲染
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
                settings::render(ctx, ui, &mut self.config, &self.controller);

                // 暂存列表（阶段三完善为独立窗口）
                if self.stash_visible {
                    stash_view::render(ctx, ui, &self.controller.stash_entries());
                }
            });
        }

        // 4) 状态浮窗：会话激活时显示（无边框置顶），结束自动关闭
        let active = self.controller.state().is_active();
        let overlay_id = ViewportId::from_hash_of("overlay");
        if active {
            let state = self.controller.state();
            let text = self.controller.partial_text();
            let _ = ctx.show_viewport_immediate(
                overlay_id,
                ViewportBuilder::default()
                    .with_inner_size([340.0, 150.0])
                    .with_decorations(false)
                    .with_always_on_top(),
                |o_ctx, _class| {
                    CentralPanel::default().show(o_ctx, |ui| {
                        overlay::render(o_ctx, ui, &state, &text);
                    });
                },
            );
        } else {
            ctx.send_viewport_cmd_to(overlay_id, egui::ViewportCommand::Close);
        }

        if self.quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        ctx.request_repaint();
    }
}

impl VoiceNoteApp {
    fn handle_menu(&mut self, action: MenuAction, ctx: &egui::Context) {
        match action {
            MenuAction::StartListening => self.controller.on_hotkey_pressed(),
            MenuAction::ShowSettings => self.main_visible = true,
            MenuAction::ShowStash => self.stash_visible = true,
            MenuAction::Quit => self.quit = true,
        }
        let _ = ctx;
    }
}
