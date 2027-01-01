//! 暂存列表：模式B 输出目标
//!
//! 每条可复制到剪贴板 / 删除（arboard + 回调）。

use arboard::Clipboard;
use egui::ScrollArea;

use crate::services::stash::StashEntry;

/// 暂存列表渲染（on_copy/on_remove 由 App 注入副作用）
pub fn render(
    _ctx: &egui::Context,
    ui: &mut egui::Ui,
    entries: &[StashEntry],
    on_copy: &mut bool,
    on_remove: &mut u64,
) {
    ui.heading("暂存列表");
    ui.label("非输入组件聚焦时，实时转写文本暂存于此，可查看复制。");

    ScrollArea::both().show(ui, |ui| {
        if entries.is_empty() {
            ui.label("（暂无）");
            return;
        }
        for entry in entries {
            ui.horizontal(|ui| {
                ui.label(format!("条目 #{}", entry.id));
                ui.label(entry.text.as_str());
                if ui.button("复制").clicked() {
                    *on_copy = true;
                    if let Ok(mut cb) = Clipboard::new() {
                        let _ = cb.set_text(&entry.text);
                    }
                }
                if ui.button("删除").clicked() {
                    *on_remove = entry.id;
                }
            });
            ui.separator();
        }
    });
}
