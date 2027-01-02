//! 系统托盘：图标 + 右键菜单 + 菜单事件分发
//!
//! 菜单项：开始聆听 / 设置 / 暂存列表 / 引擎状态 / 退出
//! 事件：TrayIconEvent（左键单击显示主窗口）+ MenuEvent（菜单项点击，
//! 以记录的 MenuId 匹配；重建菜单后刷新 id）

use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
use tray_icon::{TrayIcon, TrayIconBuilder, TrayIconEvent};

/// 托盘服务
pub struct TrayService {
    icon: TrayIcon,
    /// 菜单项 id（事件匹配用；重建菜单后刷新）
    id_listen: MenuId,
    id_settings: MenuId,
    id_stash: MenuId,
    id_quit: MenuId,
    /// 菜单聆听态（「开始聆听」↔「结束聆听」文案）
    menu_listening: bool,
}

/// 生成托盘图标 RGBA（32x32，复古像素风：黑底橙框 + 白色话筒）
pub fn icon_rgba() -> (Vec<u8>, u32, u32) {
    listening_icon_rgba(0.0)
}

/// 聆听中图标：黑底橙框 + 波形拨动（橙条随相位起伏）
pub fn listening_icon_rgba(t: f32) -> (Vec<u8>, u32, u32) {
    const S: u32 = 32;
    let mut rgba = vec![0u8; (S * S * 4) as usize];
    let dark = [20, 20, 24];

    for y in 0..S {
        for x in 0..S {
            let on_border = x == 0 || y == 0 || x == S - 1 || y == S - 1;
            let idx = ((y * S + x) * 4) as usize;
            if on_border {
                rgba[idx..idx + 4].copy_from_slice(&[255, 140, 0, 255]);
                continue;
            }
            // 波形条：8 根橙条，高度随正弦相位拨动
            let bar_w = 3u32;
            let gap = 1u32;
            let n = 8u32;
            let total_w = n * bar_w + (n - 1) * gap;
            let x0 = (S - total_w) / 2;
            let mut is_bar = false;
            for i in 0..n {
                let bar_x = x0 + i * (bar_w + gap);
                if x >= bar_x && x < bar_x + bar_w {
                    let phase = t * 5.0 + (i as f32) * 0.7;
                    let h = 6.0 + 12.0 * (0.5 + 0.5 * phase.sin()).abs();
                    let half = h / 2.0;
                    let mid = 16.0f32;
                    if (y as f32) >= mid - half && (y as f32) < mid + half {
                        is_bar = true;
                    }
                }
            }
            if is_bar {
                rgba[idx..idx + 4].copy_from_slice(&[255, 140, 0, 255]);
            } else {
                rgba[idx..idx + 4].copy_from_slice(&[dark[0], dark[1], dark[2], 255]);
            }
        }
    }
    (rgba, S, S)
}

/// 菜单 + 菜单项 id
struct BuiltMenu {
    menu: Menu,
    ids: MenuIds,
}

struct MenuIds {
    listen: MenuId,
    settings: MenuId,
    stash: MenuId,
    quit: MenuId,
}

impl TrayService {
    pub fn new() -> Self {
        let built = build_menu(false, false);
        let icon = build_icon(built.menu);
        Self {
            id_listen: built.ids.listen,
            id_settings: built.ids.settings,
            id_stash: built.ids.stash,
            id_quit: built.ids.quit,
            menu_listening: false,
            icon,
        }
    }

    /// 引擎模型就绪后刷新菜单文案（重建菜单并刷新 id）
    pub fn set_engine_ready(&mut self, ready: bool) {
        let built = build_menu(ready, self.menu_listening);
        self.id_listen = built.ids.listen;
        self.id_settings = built.ids.settings;
        self.id_stash = built.ids.stash;
        self.id_quit = built.ids.quit;
        let _ = self.icon.set_menu(Some(Box::new(built.menu)));
    }

    /// 聆听状态切换：菜单项「开始聆听」↔「结束聆听」（再点即结束会话）
    pub fn set_listening_menu(&mut self, listening: bool) {
        if self.menu_listening == listening {
            return;
        }
        self.menu_listening = listening;
        let built = build_menu(true, listening);
        self.id_listen = built.ids.listen;
        self.id_settings = built.ids.settings;
        self.id_stash = built.ids.stash;
        self.id_quit = built.ids.quit;
        let _ = self.icon.set_menu(Some(Box::new(built.menu)));
    }

    /// 聆听状态切换：图标在「话筒」与「波形拨动」间切换（波形每帧动画）
    pub fn set_listening(&self, listening: bool, t: f32) {
        let (rgba, w, h) = if listening {
            listening_icon_rgba(t)
        } else {
            icon_rgba()
        };
        let icon = tray_icon::Icon::from_rgba(rgba, w, h).expect("图标数据无效");
        let _ = self.icon.set_icon(Some(icon));
    }

    /// 每帧轮询：左键单击/双击 → 显示主窗口（设置）
    pub fn poll_icon_events(&self, on_show_main: &mut bool) {
        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            crate::services::debuglog::log(&format!("icon event: {event:?}"));
            match event {
                TrayIconEvent::Click {
                    button: tray_icon::MouseButton::Left,
                    button_state: tray_icon::MouseButtonState::Up,
                    ..
                }
                | TrayIconEvent::DoubleClick {
                    button: tray_icon::MouseButton::Left,
                    ..
                } => {
                    *on_show_main = true;
                }
                _ => {}
            }
        }
    }

    /// 每帧轮询：菜单项事件
    pub fn poll_menu_events(&self) -> Vec<MenuAction> {
        let mut actions = Vec::new();
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            crate::services::debuglog::log(&format!("menu event: id={:?}", event.id));
            let action = if event.id == self.id_listen {
                MenuAction::StartListening
            } else if event.id == self.id_settings {
                MenuAction::ShowSettings
            } else if event.id == self.id_stash {
                MenuAction::ShowStash
            } else if event.id == self.id_quit {
                MenuAction::Quit
            } else {
                continue;
            };
            actions.push(action);
        }
        actions
    }
}

/// 构建菜单（ready：模型就绪文案；listening：聆听中菜单项变「结束聆听」）
fn build_menu(ready: bool, listening: bool) -> BuiltMenu {
    let menu = Menu::new();
    let item_listen = MenuItem::new(
        if listening {
            "结束聆听"
        } else {
            "开始聆听"
        },
        true,
        None,
    );
    let item_settings = MenuItem::new("设置", true, None);
    let item_stash = MenuItem::new("暂存列表", true, None);
    let item_engine = MenuItem::new(
        if ready {
            "引擎状态: 本地 tinyasr ✓"
        } else {
            "引擎状态: 本地 tinyasr（模型待下载）"
        },
        false,
        None,
    );
    let item_quit = MenuItem::new("退出", true, None);
    menu.append_items(&[
        &item_listen,
        &item_settings,
        &item_stash,
        &item_engine,
        &item_quit,
    ])
    .ok();
    BuiltMenu {
        menu,
        ids: MenuIds {
            listen: item_listen.id().clone(),
            settings: item_settings.id().clone(),
            stash: item_stash.id().clone(),
            quit: item_quit.id().clone(),
        },
    }
}

/// 构建托盘图标
fn build_icon(menu: Menu) -> TrayIcon {
    let (rgba, w, h) = icon_rgba();
    let icon = tray_icon::Icon::from_rgba(rgba, w, h).expect("托盘图标数据无效");
    TrayIconBuilder::new()
        .with_icon(icon)
        .with_menu(Box::new(menu))
        .with_tooltip("语笺 VoiceNote — 静默待命")
        .build()
        .expect("托盘图标创建失败")
}

/// 菜单动作
#[derive(Clone, Copy, Debug)]
pub enum MenuAction {
    StartListening,
    ShowSettings,
    ShowStash,
    Quit,
}
