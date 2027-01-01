//! 设置窗口：引擎 / 快捷键（按键录制）/ 语言 / 输出

use egui::Grid;
use parking_lot::RwLock;

use crate::services::config::Config;
use crate::services::session::SessionController;

/// 设置页渲染（配置双向绑定；保存点击置 save_requested，由 App 统一处理副作用）
pub fn render(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    config: &mut RwLock<Config>,
    _controller: &SessionController,
    save_requested: &mut bool,
    hotkey_error: Option<&str>,
    capturing: &mut bool,
) {
    if let Some(err) = hotkey_error {
        ui.colored_label(egui::Color32::RED, err);
        ui.add_space(4.0);
    }
    ui.collapsing("识别引擎", |ui| {
        ui.label("本地（tinyasr，不出网）— 默认");
        ui.label("云端（OpenAI 兼容）— 可选扩展，默认关闭");
    });

    ui.collapsing("快捷键", |ui| {
        Grid::new("hotkey_grid").striped(true).show(ui, |ui| {
            ui.label("全局快捷键");
            if *capturing {
                // 录制中：等待用户按下（含组合键）
                ui.label(
                    egui::RichText::new("按下快捷键…（Esc 取消）")
                        .color(egui::Color32::from_rgb(255, 140, 0)),
                );
                let key = ctx.input(|i| i.keys_down.iter().next().copied());
                if let Some(key) = key {
                    if key == egui::Key::Escape {
                        *capturing = false;
                    } else {
                        let mods = ctx.input(|i| i.modifiers);
                        if let Some(combo) = record_combo(key, mods) {
                            config.write().global_hotkey = combo.clone();
                            crate::services::debuglog::log(&format!("hotkey recorded: {combo}"));
                            *capturing = false;
                        }
                    }
                }
            } else {
                let cfg = config.read();
                if ui
                    .button(format!(
                        "{}  （点击录制）",
                        display_hotkey(&cfg.global_hotkey)
                    ))
                    .clicked()
                {
                    *capturing = true;
                }
            }
            ui.end_row();
            ui.label("模式");
            {
                let mut cfg = config.write();
                egui::ComboBox::from_id_salt("hotkey_mode")
                    .selected_text(mode_display(&cfg.hotkey_mode))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut cfg.hotkey_mode,
                            "toggle".to_owned(),
                            "按下开始，再按结束",
                        );
                        ui.selectable_value(
                            &mut cfg.hotkey_mode,
                            "hold".to_owned(),
                            "按住说话，松开结束",
                        );
                    });
            }
            ui.end_row();
        });
    });

    ui.collapsing("采集源", |ui| {
        let mut cfg = config.write();
        egui::ComboBox::from_id_salt("capture_mode")
            .selected_text(match cfg.capture.as_str() {
                "system" => "系统声音（录电脑播放，无麦场景）",
                _ => "麦克风",
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut cfg.capture, "mic".to_owned(), "麦克风");
                ui.selectable_value(
                    &mut cfg.capture,
                    "system".to_owned(),
                    "系统声音（录电脑播放）",
                );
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
        if let Err(e) = config.write().save() {
            ui.colored_label(egui::Color32::RED, &format!("保存失败: {e}"));
        } else {
            *save_requested = true;
            ui.label("配置已保存，正在生效…");
        }
    }
}

/// 录制：把 egui 按键 + 修饰键转成 parse_combo 可解析的组合串
///
/// 返回 None 表示该键无法录制。egui 不区分左右 Ctrl：仅按 Ctrl 时
/// 默认记为右 Ctrl（RCtrl）——与产品默认一致。
fn record_combo(key: egui::Key, mods: egui::Modifiers) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    if mods.ctrl {
        parts.push("Ctrl");
    }
    if mods.shift {
        parts.push("Shift");
    }
    if mods.alt {
        parts.push("Alt");
    }

    let main = key_to_main(key)?;
    if main.is_empty() {
        // 仅修饰键：只有 Ctrl 单独按下有意义（默认右 Ctrl）
        if parts.len() == 1 && parts[0] == "Ctrl" {
            return Some("RCtrl".to_owned());
        }
        return None;
    }

    let mut combo = parts.join("+");
    if !combo.is_empty() {
        combo.push('+');
    }
    combo.push_str(&main);
    Some(combo)
}

/// egui Key → 主键名（parse_combo 可解析）
fn key_to_main(key: egui::Key) -> Option<String> {
    match key {
        egui::Key::Enter => Some("Enter".to_owned()),
        egui::Key::Space => Some("Space".to_owned()),
        egui::Key::Num0 => Some("0".to_owned()),
        egui::Key::Num1 => Some("1".to_owned()),
        egui::Key::Num2 => Some("2".to_owned()),
        egui::Key::Num3 => Some("3".to_owned()),
        egui::Key::Num4 => Some("4".to_owned()),
        egui::Key::Num5 => Some("5".to_owned()),
        egui::Key::Num6 => Some("6".to_owned()),
        egui::Key::Num7 => Some("7".to_owned()),
        egui::Key::Num8 => Some("8".to_owned()),
        egui::Key::Num9 => Some("9".to_owned()),
        // 字母 A-Z（egui Key 无 Display，显式匹配）
        egui::Key::A => Some("A".to_owned()),
        egui::Key::B => Some("B".to_owned()),
        egui::Key::C => Some("C".to_owned()),
        egui::Key::D => Some("D".to_owned()),
        egui::Key::E => Some("E".to_owned()),
        egui::Key::F => Some("F".to_owned()),
        egui::Key::G => Some("G".to_owned()),
        egui::Key::H => Some("H".to_owned()),
        egui::Key::I => Some("I".to_owned()),
        egui::Key::J => Some("J".to_owned()),
        egui::Key::K => Some("K".to_owned()),
        egui::Key::L => Some("L".to_owned()),
        egui::Key::M => Some("M".to_owned()),
        egui::Key::N => Some("N".to_owned()),
        egui::Key::O => Some("O".to_owned()),
        egui::Key::P => Some("P".to_owned()),
        egui::Key::Q => Some("Q".to_owned()),
        egui::Key::R => Some("R".to_owned()),
        egui::Key::S => Some("S".to_owned()),
        egui::Key::T => Some("T".to_owned()),
        egui::Key::U => Some("U".to_owned()),
        egui::Key::V => Some("V".to_owned()),
        egui::Key::W => Some("W".to_owned()),
        egui::Key::X => Some("X".to_owned()),
        egui::Key::Y => Some("Y".to_owned()),
        egui::Key::Z => Some("Z".to_owned()),
        _ => None,
    }
}

/// 组合串 → 友好显示（中文）
fn display_hotkey(combo: &str) -> String {
    combo.replace("RCtrl", "右 Ctrl")
}

/// 模式值 → 中文显示
fn mode_display(value: &str) -> String {
    match value {
        "toggle" => "按下开始，再按结束".to_owned(),
        "hold" => "按住说话，松开结束".to_owned(),
        other => other.to_owned(),
    }
}
