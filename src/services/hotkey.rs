//! 全局快捷键（global-hotkey 0.7）
//!
//! 支持单键（如右 Ctrl）与组合键；事件经 crossbeam 通道转发给主线程轮询。
//! 注册冲突返回错误，由 UI 提示换键。

use global_hotkey::hotkey::{Code, HotKey, Modifiers};

use crate::error::{Result, VoiceNoteError};

/// 快捷键服务
pub struct HotkeyService {
    mgr: global_hotkey::GlobalHotKeyManager,
    /// 当前组合键（保存配置后可更新）
    combo: parking_lot::Mutex<String>,
    /// 已注册的 HotKey（unregister 用）
    hotkey: parking_lot::Mutex<Option<HotKey>>,
}

/// 把 "RCtrl" / "Ctrl+Shift+V" / "右Ctrl" 解析为 HotKey
pub fn parse_combo(combo: &str) -> Result<HotKey> {
    let mut mods = Modifiers::empty();
    let mut key_part: Option<String> = None;
    for part in combo.split('+') {
        let p = part.trim().to_lowercase();
        match p.as_str() {
            "ctrl" | "control" => mods |= Modifiers::CONTROL,
            "shift" => mods |= Modifiers::SHIFT,
            "alt" => mods |= Modifiers::ALT,
            "win" | "super" | "meta" => mods |= Modifiers::SUPER,
            "" => {}
            other => key_part = Some(other.to_string()),
        }
    }
    let key_part =
        key_part.ok_or_else(|| VoiceNoteError::Hotkey(format!("快捷键缺少主键: {combo}")))?;
    let code = parse_key(&key_part)?;
    Ok(HotKey::new(Some(mods), code))
}

fn parse_key(s: &str) -> Result<Code> {
    // 单键快捷键（右 Ctrl / 字母 / Enter / Esc / Space 等）
    let name = normalize_key_name(s);
    code_from_name(&name)
}

/// 归一化主键名：右Ctrl → ControlRight；单字母 → KeyA 形式
fn normalize_key_name(s: &str) -> String {
    let t = s.trim().to_lowercase();
    match t.as_str() {
        "rctrl" | "右ctrl" | "右control" | "rcontrol" => "ControlRight".to_owned(),
        "lctrl" | "左ctrl" | "leftcontrol" => "ControlLeft".to_owned(),
        _ => {
            if t.len() == 1 {
                let c = t.chars().next().unwrap();
                format!("Key{}", c.to_ascii_uppercase())
            } else {
                format!("Key{}", t)
            }
        }
    }
}

fn code_from_name(name: &str) -> Result<Code> {
    use global_hotkey::hotkey::Code::*;
    let code: Code = match name {
        "ControlRight" => ControlRight,
        "ControlLeft" => ControlLeft,
        "KeyV" => KeyV,
        "KeyC" => KeyC,
        "KeyD" => KeyD,
        "KeyS" => KeyS,
        "KeyF" => KeyF,
        "KeyA" => KeyA,
        "KeyG" => KeyG,
        "KeyT" => KeyT,
        "KeyB" => KeyB,
        "KeyN" => KeyN,
        "KeyM" => KeyM,
        "KeySpace" | "Space" => Space,
        "KeyEnter" | "Enter" => Enter,
        "KeyEsc" | "Escape" => Escape,
        other => {
            return Err(VoiceNoteError::Hotkey(format!(
                "暂不支持快捷键主键: {other}（v1 支持字母/右Ctrl/Enter/Esc/Space）"
            )))
        }
    };
    Ok(code)
}

impl HotkeyService {
    pub fn new(combo: &str) -> Result<Self> {
        let hotkey = parse_combo(combo)?;
        let mgr = global_hotkey::GlobalHotKeyManager::new()
            .map_err(|e| VoiceNoteError::Hotkey(e.to_string()))?;
        Ok(Self {
            mgr,
            combo: parking_lot::Mutex::new(combo.to_string()),
            hotkey: parking_lot::Mutex::new(Some(hotkey)),
        })
    }

    /// 更新组合键并重新注册（保存配置后调用）
    pub fn reregister(&self, combo: &str, tx: crossbeam_channel::Sender<bool>) -> Result<()> {
        let _ = self.unregister();
        self.register_with(combo.to_string(), tx)
    }

    /// 注册当前组合键，事件经 tx 转发（pressed=true 表示按下）
    pub fn register(&self, tx: crossbeam_channel::Sender<bool>) -> Result<()> {
        let combo = self.combo.lock().clone();
        self.register_with(combo, tx)
    }

    fn register_with(&self, combo: String, tx: crossbeam_channel::Sender<bool>) -> Result<()> {
        *self.combo.lock() = combo.clone();
        let hotkey = parse_combo(&combo)?;
        *self.hotkey.lock() = Some(hotkey.clone());
        global_hotkey::GlobalHotKeyEvent::set_event_handler(Some(
            move |event: global_hotkey::GlobalHotKeyEvent| {
                let pressed = event.state() == global_hotkey::HotKeyState::Pressed;
                // 通道满则丢弃（App 每帧轮询，丢一帧无碍）
                let _ = tx.send(pressed);
            },
        ));
        self.mgr
            .register(hotkey)
            .map_err(|e| VoiceNoteError::Hotkey(e.to_string()))?;
        tracing::info!("全局快捷键已注册: {combo}");
        Ok(())
    }

    pub fn unregister(&self) -> Result<()> {
        if let Some(hotkey) = self.hotkey.lock().clone() {
            self.mgr
                .unregister(hotkey)
                .map_err(|e| VoiceNoteError::Hotkey(e.to_string()))?;
        }
        Ok(())
    }
}
