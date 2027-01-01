//! 状态浮窗：无边框置顶小窗（聆听态 / 波形 / 实时文本）
//!
//! 由 App 在会话激活时以 egui viewport 显示（decorations=false,
//! always_on_top），会话结束自动关闭。

use egui::{pos2, Color32};

use crate::state::SessionState;

/// 浮窗内容渲染
pub fn render(ctx: &egui::Context, ui: &mut egui::Ui, state: &SessionState, text: &str) {
    let active = state.is_active();

    // 聆听态呼吸底色（复古橙强调， painter 绘制半透明层）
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
        // 波形动画（阶段二占位：正弦波；阶段三接真实 RMS）
        let t = ctx.input(|i| i.time) as f32;
        ui.add_space(8.0);
        ui.allocate_space(egui::vec2(ui.available_width(), 28.0));
        let rect = ui.available_rect_before_wrap();
        let n = (rect.width() / 6.0).floor() as usize;
        let mid = rect.center().y;
        for i in 0..n {
            let phase = t * 6.0_f32 + (i as f32) * 0.55;
            let h = 6.0 + 10.0 * (0.5 + 0.5 * phase.sin()).abs();
            let x = rect.left() + i as f32 * 6.0_f32;
            ui.painter().line_segment(
                [pos2(x, mid - h / 2.0), pos2(x, mid + h / 2.0)],
                egui::Stroke::new(2.0_f32, Color32::from_rgb(255, 140, 0)),
            );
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
    }
}
