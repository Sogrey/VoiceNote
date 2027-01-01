//! 全局快捷键（global-hotkey 0.7）
//!
//! toggle 模式：按下触发开始/结束；hold 模式：按下开始、松开结束。
//! 事件回调发生在热键库线程，经 crossbeam 通道转发给 App 主线程轮询。
//! 注册冲突返回错误，由 UI 提示换键。

use global_hotkey::hotkey::{Code, HotKey, Modifiers};

use crate::error::{Result, VoiceNoteError};

/// 快捷键服务
pub struct HotkeyService {
    mgr: global_hotkey::GlobalHotKeyManager,
    combo: String,
    /// 已注册的 HotKey（unregister 用）
    hotkey: parking_lot::Mutex<Option<HotKey>>,
}

/// 把 "Ctrl+Shift+V" 解析为 HotKey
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
    let name = if s.len() == 1 {
        let c = s.chars().next().unwrap();
        format!("Key{}", c.to_ascii_uppercase())
    } else {
        format!("Key{s}")
    };
    code_from_name(&name)
}

fn code_from_name(name: &str) -> Result<Code> {
    use global_hotkey::hotkey::Code::*;
    let code: Code = match name {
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
        "KeySpace" => Space,
        "KeyEnter" => Enter,
        "KeyEsc" => Escape,
        other => {
            return Err(VoiceNoteError::Hotkey(format!(
                "暂不支持快捷键主键: {other}（v1 支持字母/Enter/Esc/Space）"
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
            combo: combo.to_string(),
            hotkey: parking_lot::Mutex::new(Some(hotkey)),
        })
    }

    /// 注册快捷键，事件经 tx 转发（pressed=true 表示按下）
    pub fn register(&self, tx: crossbeam_channel::Sender<bool>) -> Result<()> {
        let hotkey = parse_combo(&self.combo)?;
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
        tracing::info!("全局快捷键已注册: {}", self.combo);
        Ok(())
    }

    #[allow(dead_code)]
    pub fn unregister(&self) -> Result<()> {
        if let Some(hotkey) = self.hotkey.lock().clone() {
            self.mgr
                .unregister(hotkey)
                .map_err(|e| VoiceNoteError::Hotkey(e.to_string()))?;
        }
        Ok(())
    }
}
