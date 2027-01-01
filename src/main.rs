//! 语笺 VoiceNote — 入口
//!
//! 静默后台待命，一键唤起，语音化作纸上文字。

#![warn(missing_docs)]

mod app;
mod engines;
mod error;
mod services;
mod state;
mod ui;

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([420.0, 560.0])
            .with_title("语笺 VoiceNote"),
        ..Default::default()
    };

    // MVP：主窗口承载设置页；状态浮窗与暂存列表窗口在阶段二/三接入
    //（egui viewport 多窗口：app.rs 中以 ViewportId 管理）。
    eframe::run_native(
        "语笺 VoiceNote",
        options,
        Box::new(|_cc| Ok(Box::new(app::VoiceNoteApp::new()))),
    )
}
