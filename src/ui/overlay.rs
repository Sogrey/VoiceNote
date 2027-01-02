//! 状态浮窗：聆听态 / 真实音频波形 / 实时文本
//!
//! 布局：波形柱（细、中线对称、左右缩进居中）→ 半透明遮罩 →
//! 文本区（向上滚动，最新一行永远在底部）。窗口位于任务栏之上。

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
            (30.0 + 40.0 * pulse) as u8,
            (30.0 + 30.0 * pulse) as u8,
            (36.0 + 16.0 * pulse) as u8,
        );
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0.0, tint);
    }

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
        // 平滑电平：上升直取、下降缓落
        let prev = SMOOTH_LEVEL.load(Ordering::Relaxed);
        let next = if level >= prev {
            level
        } else {
            (prev as f32 * 0.80 + level as f32 * 0.20) as u32
        };
        SMOOTH_LEVEL.store(next, Ordering::Relaxed);

        // 波形区：细柱、中线对称、左右缩进居中（带描边框）
        ui.allocate_space(egui::vec2(ui.available_width(), 34.0));
        let base = ui.available_rect_before_wrap();
        let waveform_rect = egui::Rect::from_min_size(
            base.min + egui::vec2(12.0, 0.0),
            egui::vec2(base.width() - 24.0, 30.0),
        );
        ui.painter().rect_stroke(
            waveform_rect,
            0.0,
            egui::Stroke::new(1.0, Color32::from_rgb(60, 60, 66)),
        );
        let n = 30usize;
        let slot = waveform_rect.width() / n as f32;
        let bar_w = (slot * 0.38).max(1.5);
        let mid = waveform_rect.center().y;
        // 非线性增益：幂律放大小信号
        let scaled = (next as f32 / 32767.0).powf(0.35);
        for i in 0..n {
            let sample = scaled * (0.55 + 0.45 * ((i as f32) * 0.55).sin());
            let h = 2.0 + 24.0 * sample.clamp(0.0, 1.0);
            let x = waveform_rect.left() + i as f32 * slot + (slot - bar_w) / 2.0;
            let bar_rect = egui::Rect::from_min_size(pos2(x, mid - h / 2.0), egui::vec2(bar_w, h));
            ui.painter()
                .rect_filled(bar_rect, 0.0, Color32::from_rgb(255, 140, 0));
        }

        // 文本区：半透明遮垫（文字在波形之上、叠加不乱）
        let text_area = egui::Rect::from_min_size(
            base.min + egui::vec2(8.0, 0.0),
            egui::vec2(base.width() - 16.0, base.height() - 4.0),
        );
        ui.painter().rect_filled(
            text_area,
            2.0,
            Color32::from_rgba_unmultiplied(16, 16, 20, 175),
        );

        // 文本：向上滚动，最新一行永远在底部（TextEdit 光标在末尾自动滚到底）
        let mut buf = text.to_string();
        egui::TextEdit::multiline(&mut buf)
            .interactive(false)
            .id_salt("overlay_text")
            .font(egui::TextStyle::Monospace)
            .show(ui);

        ui.add_space(2.0);
    } else {
        SMOOTH_LEVEL.store(0, Ordering::Relaxed);
    }
}
