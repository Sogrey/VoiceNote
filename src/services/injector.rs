//! 焦点检测分流 + 文本注入 / 暂存
//!
//! 核心交互逻辑（docs/DESIGN.md 4.5）：
//! - 识别开始时检测前台焦点，锁定本次会话输出模式
//! - 模式A（输入框聚焦）：实时注入（节流全选替换）+ 结束最终文本替换
//! - 模式B（非输入组件）：实时文本暂存，结束后整条入暂存列表
//!
//! 剪贴板全程备份/恢复（arboard），模拟键鼠用 enigo（注入逻辑阶段三随
//! 文本输出接线；本阶段先落地焦点检测与暂存）。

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
];

/// 文本注入服务
pub struct InjectorService;

impl InjectorService {
    pub fn new() -> Self {
        Self
    }

    /// 检测前台窗口焦点，决定输出模式
    ///
    /// Win32：GetForegroundWindow + GetClassNameW 判定编辑类。
    /// 无法判定时保守归为 Stash。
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

    #[allow(dead_code)]
    /// 模式A：实时写入（partial 节流全选替换）
    ///
    /// TODO 阶段三：arboard 备份剪贴板 → enigo Ctrl+A → 写入剪贴板 → Ctrl+V → 恢复
    pub fn inject_realtime(&self, _text: &str) {}

    #[allow(dead_code)]
    /// 模式A：结束写入最终文本
    pub fn inject_final(&self, _text: &str) {}

    /// 模式B：整条存入暂存列表
    pub fn stash(&self, text: &str, stash: &StashService) {
        stash.add(text.into());
    }
}
