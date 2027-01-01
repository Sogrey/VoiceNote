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
}

/// 生成托盘图标 RGBA（32x32，复古像素风：黑底橙框 + 白色话筒）
pub fn icon_rgba() -> (Vec<u8>, u32, u32) {
    const S: u32 = 32;
    let mut rgba = Vec::with_capacity((S * S * 4) as usize);
    for y in 0..S {
        for x in 0..S {
            let on_border = x == 0 || y == 0 || x == S - 1 || y == S - 1;
            // 话筒主体：竖条 x∈[13,18], y∈[8,17] + 底座 y=18, x∈[11,20]
            let mic = (x >= 13 && x <= 18 && y >= 8 && y <= 17) || (y == 18 && x >= 11 && x <= 20);
            let (r, g, b) = if on_border {
                (255, 140, 0)
            } else if mic {
                (255, 255, 255)
            } else {
                (20, 20, 24)
            };
            rgba.extend_from_slice(&[r, g, b, 255]);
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
        let built = build_menu(false);
        let icon = build_icon(built.menu);
        Self {
            id_listen: built.ids.listen,
            id_settings: built.ids.settings,
            id_stash: built.ids.stash,
            id_quit: built.ids.quit,
            icon,
        }
    }

    /// 引擎模型就绪后刷新菜单文案（重建菜单并刷新 id）
    pub fn set_engine_ready(&mut self, ready: bool) {
        let built = build_menu(ready);
        self.id_listen = built.ids.listen;
        self.id_settings = built.ids.settings;
        self.id_stash = built.ids.stash;
        self.id_quit = built.ids.quit;
        let _ = self.icon.set_menu(Some(Box::new(built.menu)));
    }

    /// 每帧轮询：左键单击显示主窗口
    pub fn poll_icon_events(&self, on_show_main: &mut bool) {
        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click {
                button: tray_icon::MouseButton::Left,
                button_state: tray_icon::MouseButtonState::Up,
                ..
            } = event
            {
                *on_show_main = true;
            }
        }
    }

    /// 每帧轮询：菜单项事件
    pub fn poll_menu_events(&self) -> Vec<MenuAction> {
        let mut actions = Vec::new();
        while let Ok(event) = MenuEvent::receiver().try_recv() {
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

/// 构建菜单（ready：模型就绪文案）
fn build_menu(ready: bool) -> BuiltMenu {
    let menu = Menu::new();
    let item_listen = MenuItem::new("开始聆听", true, None);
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
