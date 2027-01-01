//! 状态浮窗：聆听态 / 波形 / 实时文本
//!
//! 阶段二接入：无边框置顶小窗（egui viewport），
//! Rust 侧计算 RMS 节流（100ms）推送波形数据。

/// 浮窗渲染（骨架占位）
pub fn render(_ctx: &egui::Context, _ui: &mut egui::Ui) {
    // TODO 阶段二：
    // - 聆听态图标 + 波形动画（读 AppState.session）
    // - 实时文本区（读 AppState.partial_text）
    // - 模式提示（InjectorMode::label）
}
