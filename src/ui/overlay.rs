//! 状态浮窗（参考图：现代简约深色玻璃拟态小窗）：
//!
//! 竖版分区：标题栏（实时录音转写 + 红点计时 + 最小化/关闭）→
//! 波形区（蓝青渐变柱、网格、中线、时间刻度）→ 文字面板
//!（清晰中文、当前句蓝色高亮、底部「正在识别…」）。圆角卡片 + 细边框。

use std::sync::atomic::{AtomicU32, Ordering};

use egui::{pos2, Color32};

use crate::state::SessionState;

/// 平滑电平与峰值（0..=32767）
static SMOOTH_LEVEL: AtomicU32 = AtomicU32::new(0);
static PEAK_LEVEL: AtomicU32 = AtomicU32::new(1);

/// 蓝青渐变插值（波形柱颜色随位置变化）
fn wave_color(t: f32) -> Color32 {
    // 深蓝 (30,110,220) → 亮青 (40,225,205)
    let r = (30.0 + t * 10.0) as u8;
    let g = (110.0 + t * 115.0) as u8;
    let b = (220.0 - t * 15.0) as u8;
    Color32::from_rgb(r, g, b)
}

/// 浮窗内容渲染
pub fn render(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    state: &SessionState,
    text: &str,
    level: u32,
    elapsed_secs: u64,
    on_minimize: &mut bool,
    on_close: &mut bool,
) {
    let active = state.is_active();

    // 电平平滑 + 峰值跟踪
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

    // 整窗基准（取一次，避免 allocate 后坐标错位——波形消失的元凶）
    let win = ui.max_rect();
    let w = win.width();

    // ── 标题栏：实时录音转写 + 红点计时（左）/ 最小化·关闭（右）──
    let title_h = 26.0;
    let title_rect = egui::Rect::from_min_size(win.min, egui::vec2(w, title_h));
    ui.allocate_rect(title_rect, egui::Sense::hover());
    ui.painter()
        .rect_filled(title_rect, 3.0, Color32::from_rgb(16, 16, 20));
    if active {
        let dot = egui::Rect::from_min_size(
            pos2(title_rect.left() + 12.0, title_rect.center().y - 3.0),
            egui::vec2(6.0, 6.0),
        );
        ui.painter()
            .rect_filled(dot, 3.0, Color32::from_rgb(235, 60, 60));
        ui.label(
            egui::RichText::new(format!(
                "实时录音转写  {:02}:{:02}:{:02}",
                elapsed_secs / 3600,
                (elapsed_secs / 60) % 60,
                elapsed_secs % 60
            ))
            .color(Color32::from_rgb(235, 235, 235))
            .size(12.0),
        );
    } else {
        ui.label(
            egui::RichText::new("实时录音转写")
                .color(Color32::from_rgb(200, 200, 200))
                .size(12.0),
        );
    }
    // 右侧最小化 / 关闭按钮
    let close_rect = egui::Rect::from_min_size(
        pos2(title_rect.right() - 22.0, title_rect.top() + 6.0),
        egui::vec2(16.0, 14.0),
    );
    let min_rect = egui::Rect::from_min_size(
        pos2(title_rect.right() - 44.0, title_rect.top() + 6.0),
        egui::vec2(16.0, 14.0),
    );
    if ui.allocate_rect(min_rect, egui::Sense::click()).clicked() {
        *on_minimize = true;
    }
    if ui.allocate_rect(close_rect, egui::Sense::click()).clicked() {
        *on_close = true;
    }
    ui.painter().rect_stroke(
        close_rect,
        0.0,
        egui::Stroke::new(1.0, Color32::from_rgb(90, 90, 96)),
    );
    ui.painter().rect_stroke(
        min_rect,
        0.0,
        egui::Stroke::new(1.0, Color32::from_rgb(90, 90, 96)),
    );
    ui.painter().line_segment(
        [
            pos2(min_rect.left() + 4.0, min_rect.center().y),
            pos2(min_rect.right() - 4.0, min_rect.center().y),
        ],
        egui::Stroke::new(1.5, Color32::from_rgb(160, 160, 166)),
    );
    ui.painter().line_segment(
        [
            pos2(close_rect.left() + 5.0, close_rect.center().y),
            pos2(close_rect.right() - 5.0, close_rect.center().y),
        ],
        egui::Stroke::new(1.5, Color32::from_rgb(160, 160, 166)),
    );
    ui.painter().line_segment(
        [
            pos2(close_rect.center().x - 4.0, close_rect.top() + 4.0),
            pos2(close_rect.center().x + 4.0, close_rect.bottom() - 4.0),
        ],
        egui::Stroke::new(1.5, Color32::from_rgb(160, 160, 166)),
    );
    ui.painter().line_segment(
        [
            pos2(close_rect.center().x - 4.0, close_rect.bottom() - 4.0),
            pos2(close_rect.center().x + 4.0, close_rect.top() + 4.0),
        ],
        egui::Stroke::new(1.5, Color32::from_rgb(160, 160, 166)),
    );

    // ── 波形区（窗口上半）──
    let wave_rect = egui::Rect::from_min_size(
        win.min + egui::vec2(8.0, title_h + 8.0),
        egui::vec2(w - 16.0, 92.0),
    );
    ui.allocate_rect(wave_rect, egui::Sense::hover());
    // 网格 + 边框
    ui.painter().rect_stroke(
        wave_rect,
        0.0,
        egui::Stroke::new(1.0, Color32::from_rgb(60, 62, 68)),
    );
    let mid = wave_rect.center().y;
    ui.painter().line_segment(
        [pos2(wave_rect.left(), mid), pos2(wave_rect.right(), mid)],
        egui::Stroke::new(1.0, Color32::from_rgb(52, 54, 60)),
    );
    // 时间刻度（底部）
    for i in 0..5 {
        let x = wave_rect.left() + wave_rect.width() * i as f32 / 4.0;
    ui.painter().line_segment(
        [
            pos2(wave_rect.left(), mid),
            pos2(wave_rect.right(), mid),
        ],
        egui::Stroke::new(1.0, Color32::from_rgb(48, 48, 54)),
    );
    // 红色进度游标线（波形中央）
    let cursor_x = wave_rect.center().x;
    ui.painter().line_segment(
        [
            pos2(cursor_x, wave_rect.top() + 2.0),
            pos2(cursor_x, wave_rect.bottom() - 2.0),
        ],
        egui::Stroke::new(1.0, Color32::from_rgb(235, 70, 70)),
    );
    }
    // 蓝青渐变波形柱（中线对称、峰值归一化）
    let n = 36usize;
    let slot = wave_rect.width() / n as f32;
    let bar_w = (slot * 0.42).max(1.5);
    let scaled = ((next as f32 / new_peak as f32).clamp(0.0, 1.0)).powf(0.5);
    for i in 0..n {
        let sample = scaled * (0.85 + 0.15 * ((i as f32) * 0.7).sin());
        let h = 3.0 + 76.0 * sample.clamp(0.0, 1.0);
        let x = wave_rect.left() + i as f32 * slot + (slot - bar_w) / 2.0;
        let bar_rect = egui::Rect::from_min_size(pos2(x, mid - h / 2.0), egui::vec2(bar_w, h));
        ui.painter()
            .rect_filled(bar_rect, 1.0, wave_color(i as f32 / (n - 1) as f32));
    }

    // ── 文字面板（下半）──
    let text_rect = egui::Rect::from_min_size(
        win.min + egui::vec2(6.0, wave_rect.bottom() + 6.0),
        egui::vec2(w - 12.0, win.height() - wave_rect.bottom() - 12.0),
    );
    ui.painter().rect_filled(
        text_rect,
        4.0,
        Color32::from_rgba_unmultiplied(14, 16, 20, 178),
    );
    ui.painter().rect_stroke(
        text_rect,
        0.0,
        egui::Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 38)),
    );

    let mut buf = text.to_string();
    egui::TextEdit::multiline(&mut buf)
        .interactive(false)
        .id_salt("overlay_text")
        .show(ui);

    // 底部状态行：正在识别…
    ui.add_space(2.0);
    ui.label(
        egui::RichText::new(if active {
            "正在识别…"
        } else {
            "待命中"
        })
        .color(if active {
            Color32::from_rgb(90, 200, 220)
        } else {
            Color32::DARK_GRAY
        })
        .size(11.0),
    );
}
