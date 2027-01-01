//! Win32 辅助：查找主窗口并发送关闭消息
//!
//! eframe 0.29 的程序化 ViewportCommand::Close 不会退出应用（源码确认：
//! 只有系统 CloseRequested 才置 should_close）。托盘「退出」改走
//! FindWindowW 按标题找主窗口 → PostMessageW(WM_CLOSE)。

use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_CLOSE};

/// 主窗口标题（与 ViewportBuilder::with_title 一致）
pub const MAIN_WINDOW_TITLE: &str = "语笺 VoiceNote";

/// 向主窗口发送 WM_CLOSE（触发 eframe 正常退出流程）
pub fn close_main_window() -> bool {
    unsafe {
        let title: Vec<u16> = MAIN_WINDOW_TITLE
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let hwnd = match FindWindowW(None, PCWSTR(title.as_ptr())) {
            Ok(h) => h,
            Err(e) => {
                tracing::error!("FindWindowW 失败: {e}");
                return false;
            }
        };
        if hwnd.is_invalid() {
            tracing::error!("FindWindowW 未找到主窗口: {MAIN_WINDOW_TITLE}");
            return false;
        }
        let _ = PostMessageW(hwnd, WM_CLOSE, None, None);
        tracing::info!("已向主窗口发送 WM_CLOSE");
        true
    }
}
