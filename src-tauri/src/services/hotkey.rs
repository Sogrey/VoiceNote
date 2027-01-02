//! 全局快捷键（Win32 RegisterHotKey 自实现）
//!
//! global-hotkey 0.7 的 VK 映射表缺 ControlRight（右 Ctrl 注册报
//! Unknown VKCode），弃用该库：自建消息窗口 + RegisterHotKey，
//! 任意键位支持（单键右/左 Ctrl、字母、组合键…）。
//! 事件经 crossbeam 通道转发给控制器。

use parking_lot::Mutex;

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassExW,
    TranslateMessage, HMENU, HWND_MESSAGE, MSG, WM_HOTKEY, WNDCLASSEXW, WNDCLASS_STYLES,
};

use crate::error::{Result, VoiceNoteError};
/// Win32 修饰键标志
const MOD_CONTROL: u32 = 0x0002;
const MOD_SHIFT: u32 = 0x0004;
const MOD_ALT: u32 = 0x0001;
const MOD_WIN: u32 = 0x0008;
/// 不重复触发（按住不连发）
const MOD_NOREPEAT: u32 = 0x4000;

/// 快捷键服务
pub struct HotkeyService {
    combo: Mutex<String>,
}

/// 把 "RCtrl" / "Ctrl+Shift+V" / "右Ctrl" 解析为 (修饰键, 虚拟键码)
fn parse_combo(combo: &str) -> Result<(u32, u32)> {
    let mut mods = 0u32;
    let mut key_part: Option<String> = None;
    for part in combo.split('+') {
        let p = part.trim().to_lowercase();
        match p.as_str() {
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "shift" => mods |= MOD_SHIFT,
            "alt" => mods |= MOD_ALT,
            "win" | "super" | "meta" => mods |= MOD_WIN,
            "" => {}
            other => key_part = Some(other.to_string()),
        }
    }
    let key_part =
        key_part.ok_or_else(|| VoiceNoteError::Hotkey(format!("快捷键缺少主键: {combo}")))?;
    let vk = key_to_vk(&key_part)
        .ok_or_else(|| VoiceNoteError::Hotkey(format!("不支持快捷键主键: {key_part}")))?;
    Ok((mods, vk))
}

/// 主键名 → Win32 虚拟键码
fn key_to_vk(s: &str) -> Option<u32> {
    if s.is_empty() {
        return None;
    }
    match s.to_lowercase().as_str() {
        "rctrl" | "右ctrl" | "右control" | "rcontrol" => return Some(0xA2),
        "lctrl" | "左ctrl" | "leftcontrol" => return Some(0xA0),
        "enter" => return Some(0x0D),
        "space" => return Some(0x20),
        "esc" | "escape" => return Some(0x1B),
        _ => {}
    }
    // 字母 A-Z / 数字 0-9
    if s.len() == 1 {
        let c = s.chars().next().unwrap();
        if c.is_ascii_alphabetic() {
            return Some(c.to_ascii_uppercase() as u32 - 'A' as u32 + 0x41);
        }
        if c.is_ascii_digit() {
            return Some(c.to_digit(10)? + 0x30);
        }
    }
    // 功能键 F1-F12
    if let Some(n) = s.strip_prefix('f') {
        if let Ok(n) = n.parse::<u32>() {
            if (1..=12).contains(&n) {
                return Some(0x70 + n - 1);
            }
        }
    }
    None
}

/// 消息窗口类名
const CLASS_NAME: &str = "VoiceNoteHotkeyWindow";

impl HotkeyService {
    pub fn new(combo: &str) -> Result<Self> {
        parse_combo(combo)?; // 启动即校验键位
        Ok(Self {
            combo: Mutex::new(combo.to_string()),
        })
    }

    /// 注册快捷键（在独立线程的消息循环里），事件经 tx 转发
    pub fn register(&self, tx: crossbeam_channel::Sender<bool>, hold_mode: bool) -> Result<()> {
        let combo = self.combo.lock().clone();
        let combo_for_log = combo.clone();
        std::thread::Builder::new()
            .name("voicenote-hotkey".into())
            .spawn(move || {
                let _ = unsafe { run_hotkey_thread(combo, tx, hold_mode) };
            })
            .map_err(|e| VoiceNoteError::Hotkey(e.to_string()))?;
        tracing::info!("全局快捷键已注册: {combo_for_log}");
        Ok(())
    }

    /// 更新组合键并重新注册（保存配置后调用）
    pub fn reregister(
        &self,
        combo: &str,
        tx: crossbeam_channel::Sender<bool>,
        hold_mode: bool,
    ) -> Result<()> {
        *self.combo.lock() = combo.to_string();
        self.register(tx, hold_mode)
    }
}

/// 快捷键线程：消息窗口 → RegisterHotKey → 消息循环 → 通道
unsafe fn run_hotkey_thread(
    combo: String,
    tx: crossbeam_channel::Sender<bool>,
    hold_mode: bool,
) -> Result<()> {
    use windows::core::PCWSTR;

    let (mods, vk) = parse_combo(&combo)?;

    // 注册窗口类（WNDCLASSEXW）
    let class_wide: Vec<u16> = CLASS_NAME
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let wnd_class = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: WNDCLASS_STYLES(0),
        lpfnWndProc: Some(wnd_proc),
        hInstance: HINSTANCE::default(),
        lpszClassName: PCWSTR(class_wide.as_ptr()),
        ..Default::default()
    };
    let atom = RegisterClassExW(&wnd_class);
    if atom == 0 {
        crate::services::debuglog::log("hotkey: RegisterClassExW 失败");
        return Err(VoiceNoteError::Hotkey("RegisterClassExW 失败".into()));
    }

    // 创建消息窗口（message-only，不可见）
    let hwnd = CreateWindowExW(
        Default::default(),
        PCWSTR(class_wide.as_ptr()),
        PCWSTR(class_wide.as_ptr()),
        Default::default(),
        0,
        0,
        0,
        0,
        HWND_MESSAGE,
        HMENU::default(),
        HINSTANCE::default(),
        None,
    )
    .map_err(|e| VoiceNoteError::Hotkey(format!("CreateWindowExW 失败: {e}")))?;

    // 注册全局快捷键
    RegisterHotKey(
        hwnd,
        1,
        windows::Win32::UI::Input::KeyboardAndMouse::HOT_KEY_MODIFIERS(mods | MOD_NOREPEAT),
        vk,
    )
    .map_err(|e| {
        crate::services::debuglog::log(&format!("hotkey: RegisterHotKey 失败: {e}"));
        VoiceNoteError::Hotkey(format!("RegisterHotKey 失败: {e}"))
    })?;
    crate::services::debuglog::log(&format!("hotkey thread: ready (vk=0x{vk:02X})"));

    // 消息循环：WM_HOTKEY → 通道
    let mut msg = MSG::default();
    loop {
        let ret = GetMessageW(&mut msg, None, 0, 0);
        if ret.0 <= 0 {
            break;
        }
        if msg.message == WM_HOTKEY && msg.wParam.0 == 1 {
            crate::services::debuglog::log("hotkey event: WM_HOTKEY received");
            let _ = tx.send(true);
            // hold 模式：轮询按键抬起 → release 事件（RegisterHotKey 自身不发 release）
            // 防抖：连续 3 帧（30ms）读到松开才触发——GetAsyncKeyState 单帧抖动
            // 会导致会话提前结束（「监听中自己中断」的元凶）
            if hold_mode {
                let mut low_frames = 0u32;
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    let state =
                        windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(vk as i32);
                    if (state as i32) & 0x8000 == 0 {
                        low_frames += 1;
                        if low_frames >= 3 {
                            break;
                        }
                    } else {
                        low_frames = 0;
                    }
                }
                let _ = tx.send(false);
            }
        }
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    let _ = UnregisterHotKey(hwnd, 1);
    Ok(())
}

/// 窗口过程：全部交给默认处理（WM_HOTKEY 在消息循环里统一分发）
unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
