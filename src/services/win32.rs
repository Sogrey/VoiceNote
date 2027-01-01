//! Win32 辅助：窗口查找/显隐/关闭 + 单实例锁
//!
//! eframe 0.29 的程序化 ViewportCommand（Visible/Close）实测不可靠，
//! 托盘菜单动作改用 Win32 直达：EnumWindows 按进程 ID 找窗口 →
//! ShowWindow(SW_SHOW/SW_HIDE) / PostMessageW(WM_CLOSE)。
//! 按 PID 查找免疫窗口标题匹配问题。

use windows::core::PCWSTR;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, SendMessageW,
    ShowWindow, SW_HIDE, SW_SHOW, WM_CLOSE,
};

/// 主窗口标题（与 ViewportBuilder::with_title 一致；备用匹配）
pub const MAIN_WINDOW_TITLE: &str = "语笺 VoiceNote";
/// 状态浮窗标题（独立标题，Win32 定向用）
pub const OVERLAY_TITLE: &str = "语笺 VoiceNote · 聆听";

/// 单实例锁（供 main 调用）：已占用返回 true
#[allow(dead_code)]
pub fn is_port_busy() -> bool {
    use std::net::TcpListener;
    TcpListener::bind("127.0.0.1:7878").is_err()
}

/// 按进程 ID 枚举顶层窗口，返回第一个可见的带标题窗口（主窗口）
fn find_main_window_by_pid() -> Option<HWND> {
    unsafe {
        let mut result: Option<HWND> = None;
        let lparam = LPARAM(&mut result as *const Option<HWND> as isize);
        EnumWindows(Some(enum_cb), lparam);
        result
    }
}

unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let target = unsafe { &mut *(lparam.0 as *mut Option<HWND>) };
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == std::process::id() {
        let mut buf = vec![0u16; 256];
        let n = GetWindowTextW(hwnd, &mut buf);
        if n > 0 && IsWindowVisible(hwnd) != BOOL(0) {
            *target = Some(hwnd);
            return BOOL(0); // 找到即停
        }
    }
    BOOL(1)
}

/// 按标题设置窗口可见性（ShowWindow 直达，绕过 egui 视口命令）
pub fn set_window_visible(title: &str, visible: bool) -> bool {
    unsafe {
        let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        let mut hwnd =
            windows::Win32::UI::WindowsAndMessaging::FindWindowW(None, PCWSTR(wide.as_ptr()))
                .ok()
                .filter(|h| !h.is_invalid());
        if hwnd.is_none() {
            // 标题匹配失败时按 PID 兜底
            hwnd = find_main_window_by_pid();
        }
        let Some(hwnd) = hwnd else {
            if visible {
                tracing::error!("未找到窗口: {title}");
            }
            return false;
        };
        let cmd = if visible { SW_SHOW } else { SW_HIDE };
        let _ = ShowWindow(hwnd, cmd);
        true
    }
}

/// 向主窗口发送 WM_CLOSE（保留备用；退出现走 process::exit）
#[allow(dead_code)]
pub fn close_main_window() -> bool {
    unsafe {
        // 优先按 PID 查找（免疫标题匹配问题）
        let Some(hwnd) = find_main_window_by_pid() else {
            tracing::error!("EnumWindows 未找到主窗口");
            return false;
        };
        let _ = SendMessageW(hwnd, WM_CLOSE, None, None);
        true
    }
}
