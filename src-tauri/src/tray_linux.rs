//! Tray icon over the StatusNotifierItem protocol, which Plasma speaks natively.
use std::sync::OnceLock;

use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{MenuItem, StandardItem};
use tauri::AppHandle;

use crate::windows;

static HANDLE: OnceLock<Handle<AppTray>> = OnceLock::new();

struct AppTray {
    app: AppHandle,
    icon: Vec<ksni::Icon>,
    status: String,
}

fn item(label: &str, id: &'static str) -> MenuItem<AppTray> {
    StandardItem {
        label: label.into(),
        activate: Box::new(move |t: &mut AppTray| {
            // The handlers update this tray again, so they must not run inside its callback.
            let app = t.app.clone();
            std::thread::spawn(move || super::tray::menu_action(&app, id));
        }),
        ..Default::default()
    }
    .into()
}

impl ksni::Tray for AppTray {
    fn id(&self) -> String {
        "gpo-autofish".into()
    }
    fn title(&self) -> String {
        "GPO Autofish".into()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.icon.clone()
    }
    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip { title: format!("GPO Autofish — {}", self.status), ..Default::default() }
    }
    fn activate(&mut self, _x: i32, _y: i32) {
        let app = self.app.clone();
        std::thread::spawn(move || windows::show_panel(&app));
    }
    fn menu(&self) -> Vec<MenuItem<Self>> {
        vec![
            item("Start / pause fishing", "toggle"),
            item("Open / hide panel", "panel"),
            item("Show / hide HUD", "hud"),
            MenuItem::Separator,
            item("Quit", "quit"),
        ]
    }
}

pub fn build(app: &AppHandle) {
    let icon = app
        .default_window_icon()
        .map(|i| ksni::Icon {
            width: i.width() as i32,
            height: i.height() as i32,
            data: i.rgba().chunks_exact(4).flat_map(|p| [p[3], p[0], p[1], p[2]]).collect(),
        })
        .into_iter()
        .collect();
    match (AppTray { app: app.clone(), icon, status: "Idle".into() }).spawn() {
        Ok(h) => {
            let _ = HANDLE.set(h);
        }
        Err(e) => tracing::warn!("tray icon: {e}"),
    }
}

pub fn set_status(label: &str) {
    if let Some(h) = HANDLE.get() {
        h.update(|t| t.status = label.to_string());
    }
}
