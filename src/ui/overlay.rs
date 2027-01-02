//! 状态浮窗：聆听态
//!
//! 布局（垂直分区）：标题 → 波形区（峰值归一化柱、铺满区域）→
//! 毛玻璃文字面板（半透明垫底 + 内边距，向上滚动最新在底）。

use std::sync::atomic::{AtomicU32, Ordering};

use egui::{pos2, Color32};

use crate::state::SessionState;

/// 平滑电平与峰值（0..=32767）——峰值归一化让柱铺满区域
static SMOOTH_LEVEL: AtomicU32 = AtomicU32::new(0);
static PEAK_LEVEL: AtomicU32 = AtomicU32::new(1);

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
        // 电平平滑 + 峰值跟踪（缓慢衰减）——峰值归一化
        let prev = SMOOTH_LEVEL.load(Ordering::Relaxed);
        let next = if level >= prev {
            level
        } else {
            (prev as f32 * 0.80 + level as f32 * 0.20) as u32
        };
        let peak = PEAK_LEVEL.load(Ordering::Relaxed);
        let new_peak = next.max((peak as f32 * 0.99) as u32).max(1);
        SMOOTH_LEVEL.store(next, Ordering::Relaxed);
        PEAK_LEVEL.store(new_peak, Ordering::Relaxed);

        // 波形区：独立分区（allocate_space 预留，柱铺满该区域）
        let base = ui.available_rect_before_wrap();
        ui.allocate_space(egui::vec2(base.width(), 88.0));
        let waveform_rect = egui::Rect::from_min_size(
            base.min + egui::vec2(8.0, 0.0),
            egui::vec2(base.width() - 16.0, 80.0),
        );
        ui.painter().rect_stroke(
            waveform_rect,
            0.0,
            egui::Stroke::new(1.0, Color32::from_rgb(70, 70, 76)),
        );
        let n = 32usize;
        let slot = waveform_rect.width() / n as f32;
        let bar_w = (slot * 0.42).max(1.5);
        let mid = waveform_rect.center().y;
        // 峰值归一化 + 幂律：小电平也能铺满区域
        let scaled = ((next as f32 / new_peak as f32).clamp(0.0, 1.0)).powf(0.5);
        for i in 0..n {
            let sample = scaled * (0.6 + 0.4 * ((i as f32) * 0.5).sin());
            let h = 4.0 + 72.0 * sample.clamp(0.0, 1.0);
            let x = waveform_rect.left() + i as f32 * slot + (slot - bar_w) / 2.0;
            let bar_rect = egui::Rect::from_min_size(pos2(x, mid - h / 2.0), egui::vec2(bar_w, h));
            ui.painter().rect_filled(
                bar_rect,
                1.0,
                Color32::from_rgba_unmultiplied(255, 150, 30, 200),
            );
        }

        // 毛玻璃文字面板：剩余区域（半透明垫底 + 高光边框 + 内边距）
        let text_area = egui::Rect::from_min_size(
            ui.available_rect_before_wrap().min + egui::vec2(6.0, 0.0),
            egui::vec2(ui.available_width() - 12.0, ui.available_height() - 4.0),
        );
        ui.painter().rect_filled(
            text_area,
            4.0,
            Color32::from_rgba_unmultiplied(12, 12, 16, 172),
        );
        ui.painter().rect_stroke(
            text_area,
            0.0,
            egui::Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 45)),
        );

        let mut buf = text.to_string();
        egui::TextEdit::multiline(&mut buf)
            .interactive(false)
            .id_salt("overlay_text")
            .font(egui::TextStyle::Monospace)
            .show(ui);

        ui.add_space(2.0);
    } else {
        SMOOTH_LEVEL.store(0, Ordering::Relaxed);
        PEAK_LEVEL.store(1, Ordering::Relaxed);
    }
}
