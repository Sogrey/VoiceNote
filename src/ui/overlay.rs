//! 状态浮窗：聆听态
//!
//! 布局：波形做整窗背景板（全宽细柱、中线对称）→ 文字毛玻璃浮层
//!（半透明面板垫底，向上滚动最新在底）。窗口位于任务栏之上。

use std::sync::atomic::{AtomicU32, Ordering};

use egui::{pos2, Color32};

use crate::state::SessionState;

/// 平滑后的显示电平（0..=32767）
static SMOOTH_LEVEL: AtomicU32 = AtomicU32::new(0);

/// 浮窗内容渲染
pub fn render(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    state: &SessionState,
    text: &str,
    level: u32,
) {
    let active = state.is_active();

    // 聆听态呼吸底色
    if active {
        let pulse = 0.5 + 0.5 * ((ctx.input(|i| i.time) as f32) * 2.0).sin();
        let tint = Color32::from_rgb(
            (26.0 + 30.0 * pulse) as u8,
            (26.0 + 24.0 * pulse) as u8,
            (30.0 + 14.0 * pulse) as u8,
        );
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0.0, tint);
    }

    // 波形背景板：整窗铺满细柱（毛玻璃之下的背景层）
    let base = ui.max_rect();
    let prev = SMOOTH_LEVEL.load(Ordering::Relaxed);
    let next = if level >= prev {
        level
    } else {
        (prev as f32 * 0.80 + level as f32 * 0.20) as u32
    };
    if active {
        SMOOTH_LEVEL.store(next, Ordering::Relaxed);
    } else {
        SMOOTH_LEVEL.store(0, Ordering::Relaxed);
    }

    if active {
        // 波形：整窗背景板——30 根细柱铺满全宽、中线对称
        let n = 30usize;
        let slot = base.width() / n as f32;
        let bar_w = (slot * 0.38).max(1.5);
        let mid = base.center().y;
        let scaled = (next as f32 / 32767.0).powf(0.35);
        for i in 0..n {
            let sample = scaled * (0.55 + 0.45 * ((i as f32) * 0.55).sin());
            let h = 6.0 + (base.height() * 0.55) * sample.clamp(0.0, 1.0);
            let x = base.left() + i as f32 * slot + (slot - bar_w) / 2.0;
            let bar_rect = egui::Rect::from_min_size(pos2(x, mid - h / 2.0), egui::vec2(bar_w, h));
            ui.painter().rect_filled(
                bar_rect,
                1.0,
                Color32::from_rgba_unmultiplied(255, 140, 0, 70),
            );
        }
    }

    // 标题
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new("语笺")
            .color(Color32::from_rgb(255, 140, 0))
            .size(13.0)
            .strong(),
    );
    ui.label(
        egui::RichText::new(match state {
            SessionState::Idle => "待命中 — 按下快捷键开始聆听",
            SessionState::Listening { .. } => "聆听中…（再按一次结束）",
            SessionState::Recognizing => "识别中…",
        })
        .color(if active {
            Color32::WHITE
        } else {
            Color32::DARK_GRAY
        })
        .size(12.0),
    );

    if active {
        // 毛玻璃浮层：半透明面板（垫在波形之上）+ 边框高光模拟玻璃质感
        let panel = egui::Rect::from_min_size(
            base.min + egui::vec2(8.0, 46.0),
            egui::vec2(base.width() - 16.0, base.height() - 54.0),
        );
        // 半透明深色填充
        ui.painter()
            .rect_filled(panel, 3.0, Color32::from_rgba_unmultiplied(12, 12, 16, 165));
        // 玻璃高光边框（上浅下深渐变感：内外双层描边）
        ui.painter().rect_stroke(
            panel,
            0.0,
            egui::Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 40)),
        );

        // 文本：向上滚动，最新一行永远在底部
        let mut buf = text.to_string();
        egui::TextEdit::multiline(&mut buf)
            .interactive(false)
            .id_salt("overlay_text")
            .font(egui::TextStyle::Monospace)
            .show(ui);
    }
}
