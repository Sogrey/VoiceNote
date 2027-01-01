//! 设置窗口：引擎 / 快捷键 / 语言 / 输出

use egui::Grid;
use parking_lot::RwLock;

use crate::services::config::Config;
use crate::services::session::SessionController;

/// 设置页渲染（配置双向绑定，保存即时生效）
pub fn render(
    _ctx: &egui::Context,
    ui: &mut egui::Ui,
    config: &mut RwLock<Config>,
    controller: &SessionController,
) {
    ui.collapsing("识别引擎", |ui| {
        ui.label("本地（tinyasr，不出网）— 默认");
        ui.label("云端（OpenAI 兼容）— 可选扩展，默认关闭");
    });

    ui.collapsing("快捷键", |ui| {
        Grid::new("hotkey_grid").striped(true).show(ui, |ui| {
            ui.label("全局快捷键");
            ui.text_edit_singleline(&mut config.write().global_hotkey);
            ui.end_row();
            ui.label("模式");
            {
                let mut cfg = config.write();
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
        ui.checkbox(&mut config.write().realtime_inject, "输入框聚焦时实时写入");
        ui.checkbox(&mut config.write().auto_paste, "结束时自动粘贴");
    });

    ui.collapsing("VAD（语音活动检测）", |ui| {
        let mut cfg = config.write();
        ui.add(
            egui::Slider::new(&mut cfg.vad.silence_timeout_ms, 500..=5000).text("静音超时（ms）"),
        );
        ui.add(
            egui::Slider::new(&mut cfg.vad.max_duration_ms, 10_000..=120_000)
                .text("单次时长上限（ms）"),
        );
        drop(cfg);
    });

    ui.separator();
    if ui.button("保存配置").clicked() {
        let cfg = config.write().clone();
        if let Err(e) = cfg.save() {
            ui.colored_label(egui::Color32::RED, &format!("保存失败: {e}"));
        } else {
            controller.set_config(cfg);
            ui.label("配置已保存并即时生效");
        }
    }
}
