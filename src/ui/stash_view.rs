//! 暂存列表窗口：模式B 输出目标
//!
//! 阶段三接入：每条可复制到剪贴板 / 删除 / 粘贴到当前窗口。

use egui::ScrollArea;

use crate::services::stash::StashService;

/// 暂存列表渲染（骨架占位）
pub fn render(_ctx: &egui::Context, ui: &mut egui::Ui, stash: &StashService) {
    ui.heading("暂存列表");
    ui.label("非输入组件聚焦时，实时转写文本暂存于此，可查看复制。");

    ScrollArea::both().show(ui, |ui| {
        for entry in stash.entries() {
            ui.horizontal(|ui| {
                ui.label(format!("条目 #{}", entry.id));
                ui.label(entry.text.as_str());
                ui.label("复制 / 删除（阶段三接入）");
            });
            ui.separator();
        }
    });
}
