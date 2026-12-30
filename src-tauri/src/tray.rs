#[cfg(not(target_os = "linux"))]
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
#[cfg(not(target_os = "linux"))]
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

use crate::app::AppState;
use crate::events::BotState;
use crate::windows;

#[cfg(not(target_os = "linux"))]
const TRAY_ID: &str = "main";

#[cfg(not(target_os = "linux"))]
pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let toggle = MenuItem::with_id(app, "toggle", "Start fishing", true, None::<&str>)?;
    let panel = MenuItem::with_id(app, "panel", "Open / hide panel", true, None::<&str>)?;
    let hud = MenuItem::with_id(app, "hud", "Show / hide HUD", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&toggle, &panel, &hud, &PredefinedMenuItem::separator(app)?, &quit])?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(app.default_window_icon().cloned().expect("tray icon"))
        .tooltip("GPO Autofish")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| menu_action(app, ev.id().as_ref()))
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                windows::show_panel(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

#[cfg(target_os = "linux")]
pub fn build(app: &AppHandle) -> tauri::Result<()> {
    crate::tray_linux::build(app);
    Ok(())
}

pub(crate) fn menu_action(app: &AppHandle, id: &str) {
    let st = app.state::<AppState>();
    match id {
        "toggle" => st.bot.toggle(),
        "panel" => windows::toggle_panel(app),
        "hud" => {
            let mut s = st.settings.read().clone();
            s.ui.hud_visible = !s.ui.hud_visible;
            let v = s.ui.hud_visible;
            *st.settings.write() = s.clone();
            let _ = st.store.save(&s);
            windows::set_hud_visible(app, v);
        }
        "quit" => {
            st.bot.stop();
            app.exit(0);
        }
        _ => {}
    }
}

pub fn update(app: &AppHandle, state: BotState) {
    let label = match state {
        BotState::Stopped => "Idle",
        BotState::Paused => "Paused",
        BotState::WaitingForRoblox => "Waiting for Roblox",
        BotState::Recovering => "Recovering",
        _ => "Fishing",
    };
    #[cfg(target_os = "linux")]
    {
        let _ = app;
        crate::tray_linux::set_status(label);
    }
    #[cfg(not(target_os = "linux"))]
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(Some(format!("GPO Autofish — {label}")));
    }
}
