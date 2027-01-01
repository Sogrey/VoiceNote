//! Win32 辅助：窗口查找/显隐/关闭
//!
//! eframe 0.29 的程序化 ViewportCommand（Visible/Close）实测不可靠，
//! 托盘菜单动作改用 Win32 直达：FindWindowW 按标题找窗口 →
//! ShowWindow(SW_SHOW/SW_HIDE) / PostMessageW(WM_CLOSE)。

use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, PostMessageW, ShowWindow, SW_HIDE, SW_SHOW, WM_CLOSE,
};

/// 主窗口标题（与 ViewportBuilder::with_title 一致）
pub const MAIN_WINDOW_TITLE: &str = "语笺 VoiceNote";
/// 状态浮窗标题（独立标题，Win32 定向用）
pub const OVERLAY_TITLE: &str = "语笺 VoiceNote · 聆听";

/// 按标题查找窗口 HWND（失败返回 None）
fn find_window(title: &str) -> Option<HWND> {
    unsafe {
        let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        match FindWindowW(None, PCWSTR(wide.as_ptr())) {
            Ok(h) if !h.is_invalid() => Some(h),
            _ => None,
        }
    }
}

/// 按标题设置窗口可见性（ShowWindow 直达，绕过 egui 视口命令）
pub fn set_window_visible(title: &str, visible: bool) -> bool {
    unsafe {
        let Some(hwnd) = find_window(title) else {
            // 隐藏时窗口不存在属正常（会话未激活），静默返回
            if visible {
                tracing::error!("FindWindowW 未找到窗口: {title}");
            }
            return false;
        };
        let cmd = if visible { SW_SHOW } else { SW_HIDE };
        let _ = ShowWindow(hwnd, cmd);
        true
    }
}

/// 向主窗口发送 WM_CLOSE（触发 eframe 正常退出流程）
pub fn close_main_window() -> bool {
    unsafe {
        let Some(hwnd) = find_window(MAIN_WINDOW_TITLE) else {
            tracing::error!("FindWindowW 未找到主窗口: {MAIN_WINDOW_TITLE}");
            return false;
        };
        let _ = PostMessageW(hwnd, WM_CLOSE, None, None);
        true
    }
}

/// 单实例锁（供 main 调用）：已占用返回 true
#[allow(dead_code)]
pub fn is_port_busy() -> bool {
    use std::net::TcpListener;
    TcpListener::bind("127.0.0.1:7878").is_err()
}
