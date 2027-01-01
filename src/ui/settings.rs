//! 设置窗口：引擎 / 快捷键 / 语言 / 隐私

use egui::Grid;

use crate::state::AppState;

/// 设置页渲染（骨架：表单占位，阶段二接 ConfigService 双向绑定）
pub fn render(_ctx: &egui::Context, ui: &mut egui::Ui, state: &mut AppState) {
    ui.collapsing("识别引擎", |ui| {
        ui.label("本地（tinyasr，不出网）— 默认");
        ui.label("云端（OpenAI 兼容）— 可选扩展，默认关闭");
    });

    ui.collapsing("快捷键", |ui| {
        Grid::new("hotkey_grid").striped(true).show(ui, |ui| {
            ui.label("全局快捷键");
            ui.text_edit_singleline(&mut state.config.write().global_hotkey);
            ui.end_row();
            ui.label("模式");
            {
                let mut cfg = state.config.write();
                egui::ComboBox::from_id_salt("hotkey_mode")
                    .selected_text(cfg.hotkey_mode.clone())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut cfg.hotkey_mode,
                            "toggle".to_owned(),
                            "按下开始/再按结束",
                        );
                        ui.selectable_value(
                            &mut cfg.hotkey_mode,
                            "hold".to_owned(),
                            "按住说话/松开结束",
                        );
                    });
            }
            ui.end_row();
        });
    });

    ui.collapsing("语言与输出", |ui| {
        ui.label("识别语言：中文（zh-CN）");
        ui.checkbox(
            &mut state.config.write().realtime_inject,
            "输入框聚焦时实时写入",
        );
        ui.checkbox(&mut state.config.write().auto_paste, "结束时自动粘贴");
    });

    ui.separator();
    if ui.button("保存配置").clicked() {
        if let Err(e) = state.config.write().save() {
            ui.colored_label(egui::Color32::RED, &format!("保存失败: {e}"));
        } else {
            ui.label("配置已保存");
        }
    }
}
