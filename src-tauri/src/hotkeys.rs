use tauri::{AppHandle, Manager};
#[cfg(not(target_os = "linux"))]
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::app::AppState;
use crate::config::Hotkeys;
use crate::windows;

#[derive(Clone, Copy)]
enum Action {
    Toggle,
    Overlay,
    Quit,
    HideHud,
}

#[cfg(not(target_os = "linux"))]
pub fn register(app: &AppHandle, keys: &Hotkeys) -> Result<(), String> {
    let gs = app.global_shortcut();
    gs.unregister_all().map_err(|e| e.to_string())?;
    let bindings = [
        (keys.toggle.as_str(), Action::Toggle),
        (keys.overlay.as_str(), Action::Overlay),
        (keys.quit.as_str(), Action::Quit),
        (keys.hide_hud.as_str(), Action::HideHud),
    ];
    for (combo, action) in bindings {
        if combo.trim().is_empty() {
            continue;
        }
        let shortcut: Shortcut = combo.parse().map_err(|_| format!("Invalid hotkey: {combo}"))?;
        gs.on_shortcut(shortcut, move |app, _sc, ev| {
            if ev.state() != ShortcutState::Pressed {
                return;
            }
            dispatch(app, action);
        })
        .map_err(|e| format!("Could not bind {combo}: {e}"))?;
    }
    Ok(())
}

#[cfg(target_os = "linux")]
pub fn register(app: &AppHandle, keys: &Hotkeys) -> Result<(), String> {
    use crate::kglobalaccel;
    use std::sync::atomic::{AtomicBool, Ordering};

    static LISTENING: AtomicBool = AtomicBool::new(false);
    if !LISTENING.load(Ordering::SeqCst) {
        let handle = app.clone();
        kglobalaccel::listen(move |name| {
            let action = match name {
                "toggle" => Action::Toggle,
                "overlay" => Action::Overlay,
                "quit" => Action::Quit,
                "hide_hud" => Action::HideHud,
                _ => return,
            };
            dispatch(&handle, action);
        })?;
        LISTENING.store(true, Ordering::SeqCst);
    }
    kglobalaccel::unregister_all();
    let bindings = [
        ("toggle", "Start / pause fishing", &keys.toggle),
        ("overlay", "Edit areas on screen", &keys.overlay),
        ("quit", "Emergency stop and exit", &keys.quit),
        ("hide_hud", "Show / hide HUD", &keys.hide_hud),
    ];
    // Bind as many as possible: one taken key must not cost the others.
    let errors: Vec<String> = bindings
        .into_iter()
        .filter(|(_, _, combo)| !combo.trim().is_empty())
        .filter_map(|(name, label, combo)| kglobalaccel::bind(name, label, combo).err())
        .collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

fn dispatch(app: &AppHandle, action: Action) {
    let st = app.state::<AppState>();
    match action {
        Action::Toggle => {
            let bot = std::sync::Arc::clone(&st.bot);
            std::thread::spawn(move || bot.toggle());
        }
        Action::Overlay => {
            if windows::overlay_visible(app) {
                windows::hide_overlay(app);
            } else if let Err(e) = crate::commands::open_regions_editor(app) {
                tracing::warn!("regions editor: {e}");
            }
        }
        Action::Quit => {
            st.bot.stop();
            app.exit(0);
        }
        Action::HideHud => {
            let mut s = st.settings.read().clone();
            s.ui.hud_visible = !s.ui.hud_visible;
            let v = s.ui.hud_visible;
            *st.settings.write() = s.clone();
            let _ = st.store.save(&s);
            windows::set_hud_visible(app, v);
        }
    }
}
