pub mod app;
pub mod bot;
#[cfg(target_os = "linux")]
pub mod check;
pub mod commands;
pub mod config;
pub mod core;
pub mod events;
pub mod hotkeys;
#[cfg(target_os = "linux")]
pub mod kglobalaccel;
pub mod tray;
#[cfg(target_os = "linux")]
mod tray_linux;
pub mod webhook;
pub mod windows;

use tauri::Manager;

/// Leave through the normal exit path on Ctrl+C or logout, so the global
/// hotkeys and the KWin script do not outlive the app.
#[cfg(target_os = "linux")]
fn exit_on_signal(app: tauri::AppHandle) {
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
    match signal_hook::iterator::Signals::new([SIGHUP, SIGINT, SIGTERM]) {
        Ok(mut signals) => {
            std::thread::spawn(move || {
                if signals.forever().next().is_some() {
                    app.state::<app::AppState>().bot.stop();
                    app.exit(0);
                }
            });
        }
        Err(e) => tracing::warn!("signal handler: {e}"),
    }
}

pub fn run() {
    // Only X11 windows can place themselves and stay on top, which the HUD and
    // the area editor rely on, so the UI runs through XWayland.
    #[cfg(target_os = "linux")]
    std::env::set_var("GDK_BACKEND", "x11");
    let state = app::build_state();
    tauri::Builder::default()
        .manage(state)
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            windows::show_panel(app);
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let st = app.state::<app::AppState>();
            app::setup(&handle, &st)?;
            #[cfg(target_os = "linux")]
            exit_on_signal(handle);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "panel" {
                    api.prevent_close();
                    windows::hide_panel(window.app_handle());
                }
                if window.label() == "guide" {
                    api.prevent_close();
                    windows::hide_guide(window.app_handle());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::snapshot,
            commands::bot_start,
            commands::bot_pause,
            commands::bot_stop,
            commands::bot_toggle,
            commands::settings_get,
            commands::settings_set,
            commands::settings_reset,
            commands::preset_list,
            commands::preset_save,
            commands::preset_load,
            commands::preset_delete,
            commands::legacy_import,
            commands::overlay_open,
            commands::overlay_commit,
            commands::overlay_cancel,
            commands::overlay_open_regions,
            commands::overlay_pending,
            commands::overlay_commit_regions,
            commands::panel_placement_changed,
            commands::region_preview,
            commands::ocr_test,
            commands::webhook_test,
            commands::detect_bar_region,
            commands::hud_set_offset,
            commands::hud_toggle,
            commands::panel_show,
            commands::panel_hide,
            commands::panel_toggle,
            commands::panel_visible,
            commands::guide_open,
            commands::guide_hide,
            commands::app_quit,
            commands::open_url,
            commands::data_dir,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            #[cfg(target_os = "linux")]
            if matches!(event, tauri::RunEvent::Exit) {
                kglobalaccel::unregister_all();
                core::platform::linux::kwin::cleanup();
            }
            if let tauri::RunEvent::ExitRequested { api, code, .. } = event {
                if code.is_none() {
                    api.prevent_exit();
                    if let Some(p) = app.get_webview_window("panel") {
                        let _ = p.hide();
                    }
                }
            }
        });
}
