//! Win32 辅助：窗口查找/显隐/屏外移动 + 单实例锁
//!
//! eframe 0.29 的程序化 ViewportCommand（Visible/Close）实测不可靠，
//! 托盘菜单动作改用 Win32 直达。关键教训：**隐藏主窗口会杀死 eframe
//! 的重绘循环**（隐藏窗口收不到 RedrawRequested → update() 不再被
//! 调用）——所以主窗口用「移到屏幕外」代替隐藏，保持重绘循环存活。

use windows::core::PCWSTR;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextW, GetWindowThreadProcessId, SendMessageW, SetForegroundWindow,
    SetWindowPos, ShowWindow, HWND_BOTTOM, HWND_TOP, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOSIZE,
    SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, WM_CLOSE,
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

/// 按进程 ID 枚举顶层窗口，返回第一个带标题的窗口（不要求可见——
/// 隐藏窗口也要能找到）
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
        if n > 0 {
            *target = Some(hwnd);
            return BOOL(0); // 找到即停
        }
    }
    BOOL(1)
}

/// 按标题查找窗口
fn find_window_by_title(title: &str) -> Option<HWND> {
    unsafe {
        let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        match windows::Win32::UI::WindowsAndMessaging::FindWindowW(None, PCWSTR(wide.as_ptr())) {
            Ok(h) if !h.is_invalid() => Some(h),
            _ => None,
        }
    }
}

/// 查找主窗口（标题优先，PID 兜底）
fn find_main_window() -> Option<HWND> {
    find_window_by_title(MAIN_WINDOW_TITLE).or_else(|| find_main_window_by_pid())
}

/// 主窗口移到屏幕外（保持「可见」让 eframe 持续重绘）
pub fn move_window_offscreen() -> bool {
    unsafe {
        let Some(hwnd) = find_main_window() else {
            tracing::error!("未找到主窗口（移屏外失败）");
            return false;
        };
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetWindowPos(
            hwnd,
            HWND_BOTTOM,
            -10000,
            -10000,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        true
    }
}

/// 主窗口移回屏幕并前置
pub fn move_window_onscreen() -> bool {
    unsafe {
        let Some(hwnd) = find_main_window() else {
            tracing::error!("未找到主窗口（移回失败）");
            return false;
        };
        let _ = ShowWindow(hwnd, SW_SHOW);
        // 置顶 + 激活：确保不被其他窗口压住（设置窗消失十几版的元凶）
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            100,
            100,
            0,
            0,
            SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        let _ = SetForegroundWindow(hwnd);
        true
    }
}

/// 按标题设置窗口可见性（浮窗用：ShowWindow 直达，绕过 egui 视口命令）
pub fn set_window_visible(title: &str, visible: bool) -> bool {
    unsafe {
        let Some(hwnd) = find_window_by_title(title) else {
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

/// 挂 Windows 11 系统毛玻璃（Acrylic）背景——真实玻璃质感
pub fn set_acrylic_backdrop(title: &str) {
    unsafe {
        use windows::Win32::Graphics::Dwm::{
            DwmSetWindowAttribute, DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE,
            DWMWINDOWATTRIBUTE, DWM_SYSTEMBACKDROP_TYPE,
        };
        let Some(hwnd) = find_window_by_title(title) else {
            return;
        };
        let backdrop = DWM_SYSTEMBACKDROP_TYPE(DWMSBT_TRANSIENTWINDOW.0);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &backdrop as *const _ as *const core::ffi::c_void,
            std::mem::size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
        );
    }
}

/// 主显示器尺寸（像素）
/// 进程 DPI 感知（让 GetSystemMetrics 与 Tauri 物理坐标一致）
pub fn set_dpi_aware() {
    unsafe {
        use windows::Win32::UI::HiDpi::SetProcessDpiAwareness;
        // PROCESS_PER_MONITOR_DPI_AWARE = 2
        let _ = SetProcessDpiAwareness(windows::Win32::UI::HiDpi::PROCESS_PER_MONITOR_DPI_AWARE);
    }
}

pub fn screen_size() -> (i32, i32) {
    unsafe {
        let w = windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
            windows::Win32::UI::WindowsAndMessaging::SYSTEM_METRICS_INDEX(0),
        );
        let h = windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
            windows::Win32::UI::WindowsAndMessaging::SYSTEM_METRICS_INDEX(1),
        );
        (w, h)
    }
}

/// 浮窗移到屏幕右下角（主显示器工作区）
pub fn move_window_bottom_right(title: &str) -> bool {
    unsafe {
        let Some(hwnd) = find_window_by_title(title) else {
            return false;
        };
        let w = windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
            windows::Win32::UI::WindowsAndMessaging::SYSTEM_METRICS_INDEX(0),
        );
        let h = windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
            windows::Win32::UI::WindowsAndMessaging::SYSTEM_METRICS_INDEX(1),
        );
        let x = (w - 360).max(0);
        let y = (h - 200).max(0);
        let ok = SetWindowPos(
            hwnd,
            HWND_TOP,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        crate::services::debuglog::log(if ok.is_ok() {
            "window moved bottom-right OK"
        } else {
            "window moved bottom-right FAILED"
        });
        ok.is_ok()
    }
}

/// 主窗口去任务栏图标（WS_EX_TOOLWINDOW）
pub fn set_window_toolwindow() {
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{
            GetWindowLongW, SetWindowLongW, GWL_EXSTYLE, WS_EX_TOOLWINDOW,
        };
        let Some(hwnd) = find_main_window() else {
            return;
        };
        let style = GetWindowLongW(hwnd, GWL_EXSTYLE);
        let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, style | WS_EX_TOOLWINDOW.0 as i32);
    }
}

/// 向主窗口发送 WM_CLOSE（保留备用；退出现走 process::exit）
#[allow(dead_code)]
pub fn close_main_window() -> bool {
    unsafe {
        let Some(hwnd) = find_main_window() else {
            tracing::error!("未找到主窗口");
            return false;
        };
        let _ = SendMessageW(hwnd, WM_CLOSE, None, None);
        true
    }
}

#[allow(dead_code)]
fn unused_visible_marker(_b: BOOL) {}
