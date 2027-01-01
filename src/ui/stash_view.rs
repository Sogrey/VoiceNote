//! 暂存列表：模式B 输出目标
//!
//! 每条可复制到剪贴板 / 删除（复制交互随阶段三接入 arboard）。

use egui::ScrollArea;

use crate::services::stash::StashEntry;

/// 暂存列表渲染
pub fn render(_ctx: &egui::Context, ui: &mut egui::Ui, entries: &[StashEntry]) {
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
                ui.label("复制 / 删除（阶段三接入）");
            });
            ui.separator();
        }
    });
}
