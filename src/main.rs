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
    // 单实例锁：端口 7878 已占用说明已有实例，直接退出
    // 单实例锁：端口 7878 已占用说明已有实例——把它的窗口唤到前台后退出
    if crate::services::win32::is_port_busy() {
        tracing::info!("已有实例运行，唤起其窗口后退出");
        crate::services::win32::set_window_visible(crate::services::win32::MAIN_WINDOW_TITLE, true);
        return Ok(());
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([420.0, 560.0])
            .with_title("语笺 VoiceNote")
            // 关闭按钮禁用：设置窗口 X 只隐藏到托盘，退出仅走托盘菜单
            // 注意：不在此处 with_visible(false)——该版本 egui 对创建即隐藏的
            // 窗口后续 Visible/Close 命令全部失效；改为创建后首帧发隐藏命令。
            .with_close_button(false),
        ..Default::default()
    };

    // 主窗口承载设置页（启动隐藏到托盘）；状态浮窗与暂存列表
    // 由 app.rs 以 egui viewport 管理。
    eframe::run_native(
        "语笺 VoiceNote",
        options,
        Box::new(|cc| {
            // egui 默认字体无中文字形：加载系统黑体修复乱码
            let t0 = std::time::Instant::now();
            let _ = cc.egui_ctx.set_fonts(load_chinese_fonts());
            crate::services::debuglog::log(&format!("fonts loaded in {:?}", t0.elapsed()));
            Ok(Box::new(app::VoiceNoteApp::new()))
        }),
    )
}

/// 加载系统中文字体（egui 默认字体不含 CJK 字形）
fn load_chinese_fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();

    // 候选字体路径（Windows 自带）
    const CANDIDATES: &[&str] = &[
        r"C:\Windows\Fonts\simhei.ttf", // 黑体（纯 ttf，egui 可直接解析）
        r"C:\Windows\Fonts\msyh.ttc",   // 微软雅黑（ttc 集合，部分版本可解析）
        r"C:\Windows\Fonts\simsun.ttc", // 宋体
    ];

    for path in CANDIDATES {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("cjk".to_owned(), egui::FontData::from_owned(bytes));
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts
                    .families
                    .entry(family)
                    .or_default()
                    .insert(0, "cjk".to_owned());
            }
            tracing::info!("中文字体已加载: {path}");
            return fonts;
        }
    }

    tracing::warn!("未找到系统中文字体，界面中文可能显示为方块");
    fonts
}
