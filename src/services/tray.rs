//! 系统托盘：三态图标 + 右键菜单 + 单实例锁
//!
//! 阶段二实现（tray-icon crate）：
//! - 菜单项：开始聆听 / 设置 / 暂存列表 / 引擎状态 / 退出
//! - MenuEvent 分发到 HotkeyService 状态机
//! - 单实例锁（第二实例唤起主窗口）
//! - 三态图标：待命 / 聆听中 / 识别中

/// 托盘服务（骨架占位）
pub struct TrayService;

impl TrayService {
    pub fn new() -> Self {
        Self
    }

    /// 构建系统托盘图标与菜单
    ///
    /// TODO 阶段二：tray_icon::TrayIconBuilder 构建，
    /// 图标 assets/icon.png（32x32，复古像素风：黑底橙框）。
    pub fn build(&self) {
        tracing::warn!("TrayService::build 为骨架占位，阶段二实现");
    }
}
