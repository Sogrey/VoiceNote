//! egui 应用：窗口管理与 UI 调度
//!
//! 窗口规划（docs/DESIGN.md 第 6 节）：
//! - 主窗口：设置页（默认隐藏到托盘，点击托盘「设置」显示）
//! - 状态浮窗：无边框置顶小窗（聆听/波形/实时文本）
//! - 暂存列表窗口：托盘菜单「暂存列表」打开

use eframe::{App, Frame};
use egui::CentralPanel;

use crate::state::AppState;
use crate::ui;

pub struct VoiceNoteApp {
    pub state: AppState,
    /// 状态浮窗（阶段二接入）
    pub overlay_viewport: egui::ViewportId,
    /// 暂存列表窗口（阶段三接入）
    pub stash_viewport: egui::ViewportId,
    /// 主窗口是否显示（启动即最小化到托盘）
    pub main_visible: bool,
}

impl VoiceNoteApp {
    pub fn new() -> Self {
        Self {
            state: AppState::new(),
            overlay_viewport: egui::ViewportId::from_hash_of("overlay"),
            stash_viewport: egui::ViewportId::from_hash_of("stash"),
            // 启动即进入后台：主窗口隐藏，仅托盘图标
            main_visible: false,
        }
    }
}

impl App for VoiceNoteApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut Frame) {
        CentralPanel::default().show(ctx, |ui| {
            ui.heading("语笺 VoiceNote");
            ui.label("静默后台待命，一键唤起，语音化作纸上文字。");
            ui.separator();

            // 当前会话状态展示
            let state = self.state.session.lock();
            match &*state {
                crate::state::SessionState::Idle => {
                    ui.label("状态：待命");
                }
                crate::state::SessionState::Listening { mode, .. } => {
                    ui.label(format!("状态：聆听中（输出模式：{}）", mode.label()));
                }
                crate::state::SessionState::Recognizing => {
                    ui.label("状态：识别中…");
                }
            }
            drop(state);

            ui.separator();
            ui::settings::render(ctx, ui, &mut self.state);
        });

        // 状态浮窗与暂存列表：阶段二/三以 egui viewport 多窗口接入，
        // 窗口 id 已预留于此。
        let _ = (&self.overlay_viewport, &self.stash_viewport);

        ctx.request_repaint();
    }
}
