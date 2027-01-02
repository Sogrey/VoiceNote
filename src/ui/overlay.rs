//! 状态浮窗（参考录音转写小窗口 UI）：
//!
//! 竖版分区：标题栏 → 计时行（红点 + 已录时长）→ 波形区
//!（中线对称细柱、峰值归一化、纯电平驱动）→ 文字面板
//!（内边距、自动滚动最新在底）。深色毛玻璃质感。

use std::sync::atomic::{AtomicU32, Ordering};

use egui::{pos2, Color32};

use crate::state::SessionState;

/// 平滑电平与峰值（0..=32767）
static SMOOTH_LEVEL: AtomicU32 = AtomicU32::new(0);
static PEAK_LEVEL: AtomicU32 = AtomicU32::new(1);

/// 浮窗内容渲染
pub fn render(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    state: &SessionState,
    text: &str,
    level: u32,
    elapsed_secs: u64,
) {
    let active = state.is_active();

    // 电平平滑 + 峰值跟踪（缓慢衰减）
    let prev = SMOOTH_LEVEL.load(Ordering::Relaxed);
    let next = if level >= prev {
        level
    } else {
        (prev as f32 * 0.80 + level as f32 * 0.20) as u32
    };
    let peak = PEAK_LEVEL.load(Ordering::Relaxed);
    let new_peak = next.max((peak as f32 * 0.99) as u32).max(1);
    if active {
        SMOOTH_LEVEL.store(next, Ordering::Relaxed);
        PEAK_LEVEL.store(new_peak, Ordering::Relaxed);
    } else {
        SMOOTH_LEVEL.store(0, Ordering::Relaxed);
        PEAK_LEVEL.store(1, Ordering::Relaxed);
    }

    // 标题栏：居中标题
    let base0 = ui.available_rect_before_wrap();
    let title_rect = egui::Rect::from_min_size(base0.min, egui::vec2(base0.width(), 22.0));
    ui.painter()
        .rect_filled(title_rect, 0.0, Color32::from_rgb(18, 18, 22));
    ui.allocate_rect(title_rect, egui::Sense::hover());
    ui.label(
        egui::RichText::new("语笺 VoiceNote")
            .color(Color32::from_rgb(240, 240, 240))
            .size(13.0)
            .strong(),
    );

    // 计时行：红点 + 已录时长（左）/ 状态（右）
    let base = ui.available_rect_before_wrap();
    let timer_rect = egui::Rect::from_min_size(
        base.min + egui::vec2(0.0, 22.0),
        egui::vec2(base.width(), 20.0),
    );
    ui.painter()
        .rect_filled(timer_rect, 0.0, Color32::from_rgb(22, 22, 26));
    ui.allocate_rect(timer_rect, egui::Sense::hover());
    if active {
        let dot = egui::Rect::from_min_size(
            pos2(timer_rect.left() + 10.0, timer_rect.top() + 7.0),
            egui::vec2(6.0, 6.0),
        );
        ui.painter()
            .rect_filled(dot, 3.0, Color32::from_rgb(235, 60, 60));
        ui.label(
            egui::RichText::new(format!(
                "已录 {:02}:{:02}",
                elapsed_secs / 60,
                elapsed_secs % 60
            ))
            .color(Color32::from_rgb(200, 200, 200))
            .size(12.0),
        );
        ui.label(
            egui::RichText::new("聆听中…（再按一次结束）")
                .color(Color32::from_rgb(255, 140, 0))
                .size(12.0),
        );
    } else {
        ui.label(
            egui::RichText::new("待命中 — 按下快捷键开始聆听")
                .color(Color32::DARK_GRAY)
                .size(12.0),
        );
    }

    if active {
        // 波形区：中线对称细柱、峰值归一化、纯电平驱动
        ui.allocate_space(egui::vec2(ui.available_width(), 130.0));
        let waveform_rect = egui::Rect::from_min_size(
            ui.available_rect_before_wrap().min + egui::vec2(10.0, 46.0),
            egui::vec2(ui.available_width() - 20.0, 84.0),
        );
        ui.painter().rect_stroke(
            waveform_rect,
            0.0,
            egui::Stroke::new(1.0, Color32::from_rgb(56, 56, 62)),
        );
        let mid = waveform_rect.center().y;
        ui.painter().line_segment(
            [
                pos2(waveform_rect.left(), mid),
                pos2(waveform_rect.right(), mid),
            ],
            egui::Stroke::new(1.0, Color32::from_rgb(48, 48, 54)),
        );
        let n = 34usize;
        let slot = waveform_rect.width() / n as f32;
        let bar_w = (slot * 0.42).max(1.5);
        // 峰值归一化：小电平也铺满
        let scaled = ((next as f32 / new_peak as f32).clamp(0.0, 1.0)).powf(0.5);
        for i in 0..n {
            let sample = scaled * (0.85 + 0.15 * ((i as f32) * 0.7).sin());
            let h = 3.0 + 74.0 * sample.clamp(0.0, 1.0);
            let x = waveform_rect.left() + i as f32 * slot + (slot - bar_w) / 2.0;
            let bar_rect = egui::Rect::from_min_size(pos2(x, mid - h / 2.0), egui::vec2(bar_w, h));
            ui.painter().rect_filled(
                bar_rect,
                1.0,
                Color32::from_rgba_unmultiplied(255, 150, 30, 220),
            );
        }

        // 文字面板：内边距 + 自动滚动（最新在底）
        let text_area = egui::Rect::from_min_size(
            ui.available_rect_before_wrap().min + egui::vec2(6.0, 0.0),
            egui::vec2(ui.available_width() - 12.0, ui.available_height() - 2.0),
        );
        ui.painter().rect_filled(
            text_area,
            4.0,
            Color32::from_rgba_unmultiplied(12, 12, 16, 168),
        );
        ui.painter().rect_stroke(
            text_area,
            0.0,
            egui::Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 40)),
        );

        let mut buf = text.to_string();
        egui::TextEdit::multiline(&mut buf)
            .interactive(false)
            .id_salt("overlay_text")
            .font(egui::TextStyle::Monospace)
            .show(ui);

        ui.add_space(2.0);
    }
}
