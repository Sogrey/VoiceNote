//! 语笺 VoiceNote — Tauri 2 入口
//!
//! 服务层（hotkey/audio/session/engine/injector/stash）原样复用，
//! UI 宿主换为 Tauri：主窗口（设置页）+ 浮窗（WebviewWindow，CSS 毛玻璃）。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod engines;
mod error;
mod services;
mod state;

use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use tauri::{
    menu::{Menu, MenuEvent, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder,
};

use services::config::Config;
use services::hotkey::HotkeyService;
use services::session::SessionController;
use services::win32;

/// 应用状态：会话控制器 + 配置 + 浮窗标志
struct AppState {
    controller: Arc<SessionController>,
    config: Mutex<Config>,
    overlay_shown: Mutex<bool>,
    last_menu_action: Mutex<Option<std::time::Instant>>,
}

fn main() -> tauri::Result<()> {
    // 单实例锁：端口 7878 持有到进程结束（static 持有 Listener，防止 drop 释放端口）
    static _INSTANCE_LOCK: std::sync::OnceLock<std::net::TcpListener> = std::sync::OnceLock::new();
    let _lock =
        _INSTANCE_LOCK.get_or_init(|| match std::net::TcpListener::bind("127.0.0.1:7878") {
            Ok(l) => l,
            Err(_) => {
                eprintln!("已有实例运行，退出");
                std::process::exit(0);
            }
        });
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let config = Config::load().unwrap_or_default();
            let config_for_hotkey = config.clone();
            let controller = Arc::new(SessionController::new(config.clone()));
            let state = AppState {
                controller: controller.clone(),
                config: Mutex::new(config),
                overlay_shown: Mutex::new(false),
                last_menu_action: Mutex::new(None),
            };
            app.manage(state);
            let app_handle = app.handle().clone();

            // 系统托盘（Tauri 原生）
            build_tray(app.handle(), false)?;

            // 全局快捷键（Win32 服务，事件桥接线程）
            {
                let controller = controller.clone();
                let app_handle = app_handle.clone();
                let (tx, rx) = crossbeam_channel::unbounded::<bool>();
                let hotkey = HotkeyService::new(&config_for_hotkey.global_hotkey)
                    .expect("快捷键服务初始化失败");
                let hold_mode = config_for_hotkey.hotkey_mode == "hold";
                if let Err(e) = hotkey.register(tx, hold_mode) {
                    tracing::error!("全局快捷键注册失败: {e}");
                }
                std::thread::spawn(move || {
                    while let Ok(pressed) = rx.recv() {
                        if pressed {
                            controller.on_hotkey_pressed();
                            // 快捷键开始的会话：显示浮窗
                            match show_overlay_window(&app_handle) {
                                Ok(()) => crate::services::debuglog::log("overlay: shown"),
                                Err(e) => crate::services::debuglog::log(&format!(
                                    "overlay: create failed: {e}"
                                )),
                            }
                        } else {
                            crate::services::debuglog::log("hotkey: released -> finish");
                            controller.on_hotkey_released();
                        }
                    }
                });
            }

            // 状态轮询任务：会话/文本/电平 → 前端事件；会话结束隐藏浮窗
            {
                let app = app_handle.clone();
                tauri::async_runtime::spawn(async move {
                    let mut last_active = false;
                    let mut tick_count = 0u32;
                    loop {
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        let state = app.state::<AppState>();
                        let active = state.controller.state().is_active();
                        let text = state.controller.partial_text();
                        let level = state.controller.audio_level();
                        tick_count += 1;
                        if tick_count % 50 == 0 {
                            crate::services::debuglog::log("poll: alive");
                        }
                        let _ = app.emit(
                            "session",
                            serde_json::json!({
                                "active": active,
                                "text": text,
                                "level": level,
                            }),
                        );
                        // 会话结束：隐藏浮窗
                        crate::services::debuglog::log("poll: session ended -> hide overlay");
                        if last_active && !active {
                            hide_overlay_window(&app);
                            if let Some(s) = app.try_state::<AppState>() {
                                *s.overlay_shown.lock() = false;
                            }
                        }
                        // 菜单文案随会话状态切换（开始聆听 ↔ 结束聆听）
                        if last_active != active {
                            let _ = rebuild_tray_menu(&app, active);
                        }
                        last_active = active;
                    }
                });
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            // 主窗口关闭按钮 → 拦截销毁，改为隐藏（第二次打开仍可用）
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .on_menu_event(|app, event| {
            // 菜单事件防抖：muda 通道单次点击重复投递 2-3 次（否则会话来回 flap）
            let now = std::time::Instant::now();
            let last = *app.state::<AppState>().last_menu_action.lock();
            if let Some(t) = last {
                if now.duration_since(t) < std::time::Duration::from_millis(500) {
                    return;
                }
            }
            *app.state::<AppState>().last_menu_action.lock() = Some(now);
            let state = app.state::<AppState>();
            match event.id().as_ref() {
                "listen" => {
                    // 控制器操作可能持锁（采集泵推理中）→ 后台线程执行，主线程不冻结
                    let app2 = app.clone();
                    std::thread::spawn(move || {
                        app2.state::<AppState>().controller.on_menu_toggle();
                        let _ = show_overlay_window(&app2);
                        if let Some(s) = app2.try_state::<AppState>() {
                            *s.overlay_shown.lock() = true;
                        }
                    });
                }
                "settings" => show_main_window_hash(app, "#/settings"),
                "stash" => show_main_window_hash(app, "#/stash"),
                "quit" => app.exit(0),
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        })
        .invoke_handler(tauri::generate_handler![
            open_settings,
            show_overlay,
            hide_overlay,
            get_config,
            save_config,
            get_stash,
            remove_stash,
            end_session,
            quit_app,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");

    Ok(())
}

/// 构建系统托盘
fn build_tray(app: &tauri::AppHandle, listening: bool) -> tauri::Result<()> {
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(
                app,
                "listen",
                if listening {
                    "结束聆听"
                } else {
                    "开始聆听"
                },
                true,
                None::<&str>,
            )?,
            &MenuItem::with_id(app, "settings", "设置", true, None::<&str>)?,
            &MenuItem::with_id(app, "stash", "暂存列表", true, None::<&str>)?,
            &MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?,
        ],
    )?;
    let _tray = TrayIconBuilder::with_id("main-tray")
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("语笺 VoiceNote — 静默待命")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .build(app)?;
    Ok(())
}

/// 重建托盘菜单（聆听态切换「开始聆听」↔「结束聆听」）
fn rebuild_tray_menu(app: &tauri::AppHandle, listening: bool) -> tauri::Result<()> {
    let listen_label = if listening {
        "结束聆听"
    } else {
        "开始聆听"
    };
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "listen", listen_label, true, None::<&str>)?,
            &MenuItem::with_id(app, "settings", "设置", true, None::<&str>)?,
            &MenuItem::with_id(app, "stash", "暂存列表", true, None::<&str>)?,
            &MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?,
        ],
    )?;
    if let Some(tray) = app.tray_by_id("main-tray") {
        tray.set_menu(Some(menu))?;
    }
    Ok(())
}

/// 显示主窗口（设置页）
/// 显示主窗口并跳转 hash 路由
fn show_main_window_hash(app: &tauri::AppHandle, hash: &str) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
        let _ = w.eval(&format!("window.location.hash = '{hash}'"));
    }
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
        let _ = w.eval("window.location.hash = '#/settings'");
    }
}

/// 显示浮窗（会话激活时；已存在则 show）
fn show_overlay_window(app: &tauri::AppHandle) -> tauri::Result<()> {
    if let Some(w) = app.get_webview_window("overlay") {
        let _ = w.show();
        let _ = w.set_focus();
        return Ok(());
    }
    let (sw, sh) = win32::screen_size();
    let win = WebviewWindowBuilder::new(app, "overlay", WebviewUrl::App("index.html".into()))
        .title("语笺 VoiceNote · 聆听")
        .inner_size(340.0, 300.0)
        .position((sw - 350) as f64, (sh - 350) as f64)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(true)
        .build()?;
    // hash 路由（WebviewUrl 的 fragment 不可靠，创建后 eval）
    let _ = win.eval("window.location.hash = '#/overlay'");
    Ok(())
}

/// 隐藏浮窗
fn hide_overlay_window(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("overlay") {
        let _ = w.hide();
    }
}

// ── Tauri 命令 ──

#[tauri::command]
fn open_settings(app: tauri::AppHandle) {
    show_main_window(&app);
}

#[tauri::command]
fn show_overlay(app: tauri::AppHandle) {
    let _ = show_overlay_window(&app);
    if let Some(state) = app.try_state::<AppState>() {
        *state.overlay_shown.lock() = true;
    }
}

/// 结束会话（浮窗关闭按钮 / 菜单「结束聆听」调用）
#[tauri::command]
fn end_session(app: tauri::AppHandle) {
    crate::services::debuglog::log("end_session invoked");
    // 控制器持锁（采集泵推理中）→ 后台线程执行，主线程不冻结
    let app2 = app.clone();
    std::thread::spawn(move || {
        if let Some(state) = app2.try_state::<AppState>() {
            let was_active = state.controller.state().is_active();
            state.controller.on_menu_toggle();
            if was_active {
                crate::services::debuglog::log("end_session: finished");
            }
        }
        let _ = hide_overlay(app2);
    });
}

#[tauri::command]
fn hide_overlay(app: tauri::AppHandle) {
    hide_overlay_window(&app);
    if let Some(state) = app.try_state::<AppState>() {
        *state.overlay_shown.lock() = false;
    }
}

#[tauri::command]
fn get_config(state: State<'_, AppState>) -> Config {
    state.config.lock().clone()
}

#[tauri::command]
fn save_config(app: tauri::AppHandle, config: Config) -> Result<(), String> {
    config.save().map_err(|e| e.to_string())?;
    if let Some(state) = app.try_state::<AppState>() {
        *state.config.lock() = config.clone();
        state.controller.set_config(config);
    }
    Ok(())
}

#[tauri::command]
fn get_stash(state: State<'_, AppState>) -> Vec<services::stash::StashEntry> {
    state.controller.stash_entries()
}

#[tauri::command]
fn remove_stash(state: State<'_, AppState>, id: u64) {
    state.controller.remove_stash_entry(id);
}

#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}
