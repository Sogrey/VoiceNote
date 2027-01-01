//! 焦点检测分流 + 文本注入 / 暂存
//!
//! 核心交互逻辑（docs/DESIGN.md 4.5）：
//! - 识别开始时检测前台焦点，锁定本次会话输出模式
//! - 模式A（输入框聚焦）：实时注入（节流全选替换）+ 结束最终文本替换
//! - 模式B（非输入组件）：实时文本暂存，结束后整条入暂存列表
//!
//! 剪贴板全程备份/恢复（arboard），模拟键鼠用 enigo。

use arboard::Clipboard;
use enigo::{Enigo, Key, Keyboard};
use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow};

use crate::services::stash::StashService;

/// 输出模式（会话开始时锁定）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InjectorMode {
    /// 输入框聚焦 → 实时注入输入框
    Inject,
    /// 非输入组件 → 暂存列表
    Stash,
}

impl InjectorMode {
    pub fn label(&self) -> &'static str {
        match self {
            InjectorMode::Inject => "实时注入输入框",
            InjectorMode::Stash => "暂存（未检测到输入框）",
        }
    }
}

/// 已知的编辑类窗口（前台类名命中其一 → 判定为输入框聚焦）
const EDIT_CLASSES: &[&str] = &[
    "Edit",
    "RICHEDIT50W",
    "RICHEDIT20W",
    "RICHEDIT10A",
    "RICHEDIT60W",
    "RichEdit20W",
    "WindowsForms10.EDIT.app",
    "Notepad",
    "WordpadClass",
    "Chrome_RenderWidgetHost",
    "MozillaWindowClass",
    "CabinetWClass",
    "OpusApp",
];

/// 文本注入服务
pub struct InjectorService;

impl InjectorService {
    pub fn new() -> Self {
        Self
    }

    /// 检测前台窗口焦点，决定输出模式
    pub fn detect_mode(&self) -> InjectorMode {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_invalid() {
                return InjectorMode::Stash;
            }
            let mut buf = [0u16; 256];
            let n = GetClassNameW(hwnd, &mut buf);
            if n <= 0 {
                return InjectorMode::Stash;
            }
            let len = (n as usize).min(buf.len());
            let class = String::from_utf16_lossy(&buf[..len]);
            if EDIT_CLASSES.iter().any(|c| class.eq_ignore_ascii_case(c)) {
                InjectorMode::Inject
            } else {
                InjectorMode::Stash
            }
        }
    }

    /// 模式A：实时写入（partial 节流全选替换）
    ///
    /// 备份剪贴板 → Ctrl+A 全选 → 写入剪贴板 → Ctrl+V 粘贴 → 恢复剪贴板。
    /// 注入失败（剪贴板被占用等）时静默降级，不阻塞识别链路。
    pub fn inject_realtime(&self, text: &str) {
        if text.is_empty() {
            return;
        }
        let Ok(mut cb) = Clipboard::new() else {
            tracing::warn!("剪贴板不可用，跳过实时注入");
            return;
        };
        let backup = cb.get_text().ok().unwrap_or_default();
        if cb.set_text(text).is_err() {
            tracing::warn!("剪贴板写入失败，跳过实时注入");
            return;
        }
        let mut enigo = Enigo::new(&enigo::Settings::default()).expect("enigo 初始化失败");
        enigo.key(Key::Control, enigo::Direction::Press).ok();
        enigo.key(Key::Unicode('a'), enigo::Direction::Press).ok();
        enigo.key(Key::Unicode('a'), enigo::Direction::Release).ok();
        enigo.key(Key::Control, enigo::Direction::Release).ok();
        enigo.key(Key::Unicode('v'), enigo::Direction::Press).ok();
        enigo.key(Key::Unicode('v'), enigo::Direction::Release).ok();
        // 恢复剪贴板（异步窗口下尽力而为）
        let _ = cb.set_text(&backup);
    }

    /// 模式A：结束写入最终文本（同样全选替换）
    pub fn inject_final(&self, text: &str) {
        self.inject_realtime(text);
    }

    /// 模式B：整条存入暂存列表
    pub fn stash(&self, text: &str, stash: &StashService) {
        stash.add(text.into());
    }
}
