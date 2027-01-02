//! 状态浮窗：聆听态 / 真实音频波形 / 实时文本
//!
//! 波形条高度来自采集泵线程计算的 RMS 电平（audio_level），
//! 模块级平滑（上升直取、下降缓落）——跟随真实语音起伏。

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

    ui.add_space(6.0);
    ui.label(
        egui::RichText::new("语笺")
            .color(Color32::from_rgb(255, 140, 0))
            .size(14.0)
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
        }),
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

        ui.add_space(8.0);
        ui.allocate_space(egui::vec2(ui.available_width(), 44.0));
        let rect = ui.available_rect_before_wrap();
        let n = 28usize;
        let slot = rect.width() / n as f32;
        let bar_w = (slot * 0.55).max(2.0);
        let mid = rect.center().y;
        // 非线性增益：RMS 电平做 0.35 次幂——普通语音电平很小（~1000/32767），
        // 线性绘制几乎不动；幂律后起伏明显
        let scaled = (next as f32 / 32767.0).powf(0.35);
        for i in 0..n {
            // 每根柱以中心为轴上下对称；高度随电平 + 微差起伏
            let sample = scaled * (0.55 + 0.45 * ((i as f32) * 0.55).sin());
            let h = 4.0 + 38.0 * sample.clamp(0.0, 1.0);
            let x = rect.left() + i as f32 * slot + (slot - bar_w) / 2.0;
            let bar_rect = egui::Rect::from_min_size(pos2(x, mid - h / 2.0), egui::vec2(bar_w, h));
            ui.painter()
                .rect_filled(bar_rect, 0.0, Color32::from_rgb(255, 140, 0));
        }

        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(if text.is_empty() {
                "…".to_string()
            } else {
                text.to_string()
            })
            .color(Color32::from_rgb(230, 230, 230)),
        );
    } else {
        SMOOTH_LEVEL.store(0, Ordering::Relaxed);
    }
}
