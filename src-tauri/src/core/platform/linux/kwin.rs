use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};
use serde::Deserialize;
use zbus::blocking::Connection;

use crate::core::platform::GameWindow;
use crate::core::types::{PxRect, WindowInfo};

const BRIDGE_JS: &str = include_str!("bridge.js");
const BRIDGE_NAME: &str = "gpo-autofish-bridge";
const BUS_NAME: &str = "dev.gpofish.Autofish";
const FOCUS_NAME: &str = "gpo-autofish-focus";

#[derive(Debug, Clone, Deserialize)]
struct Game {
    id: String,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    visible: bool,
    active: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct Report {
    game: Option<Game>,
    active_pid: i64,
    screen: PxRect,
}

#[derive(Default)]
struct Shared {
    report: Mutex<Option<Report>>,
    changed: Condvar,
}

struct Bridge(Arc<Shared>);

#[zbus::interface(name = "dev.gpofish.Bridge")]
impl Bridge {
    fn update(&self, msg: &str) {
        match serde_json::from_str::<Report>(msg) {
            Ok(r) => {
                *self.0.report.lock() = Some(r);
                self.0.changed.notify_all();
            }
            Err(e) => tracing::warn!("kwin bridge: {e}"),
        }
    }
}

pub struct KWin {
    conn: Connection,
    shared: Arc<Shared>,
}

fn script_path(name: &str) -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    dir.join(format!("{name}.js"))
}

fn unload(conn: &Connection, name: &str) {
    let _ = conn.call_method(Some("org.kde.KWin"), "/Scripting", Some("org.kde.kwin.Scripting"), "unloadScript", &(name,));
}

fn run_script(conn: &Connection, name: &str, body: &str) -> Result<(), String> {
    let path = script_path(name);
    std::fs::write(&path, body).map_err(|e| e.to_string())?;
    unload(conn, name);
    let id: i32 = conn
        .call_method(
            Some("org.kde.KWin"),
            "/Scripting",
            Some("org.kde.kwin.Scripting"),
            "loadScript",
            &(path.to_string_lossy().as_ref(), name),
        )
        .and_then(|r| r.body().deserialize())
        .map_err(|e| e.to_string())?;
    if id < 0 {
        return Err("KWin refused the script".into());
    }
    conn.call_method(
        Some("org.kde.KWin"),
        format!("/Scripting/Script{id}").as_str(),
        Some("org.kde.kwin.Script"),
        "run",
        &(),
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

impl KWin {
    pub fn connect() -> Result<Arc<Self>, String> {
        let conn = Connection::session().map_err(|e| e.to_string())?;
        let shared = Arc::new(Shared::default());
        conn.object_server().at("/bridge", Bridge(Arc::clone(&shared))).map_err(|e| e.to_string())?;
        // A second launch only hands over to the running app; it must not touch that app's script.
        conn.request_name_with_flags(BUS_NAME, zbus::fdo::RequestNameFlags::DoNotQueue.into())
            .map_err(|_| "already running".to_string())?;
        let service = conn.unique_name().ok_or("no D-Bus name")?.to_string();
        run_script(&conn, BRIDGE_NAME, &BRIDGE_JS.replace("@SERVICE@", &service))?;

        let kwin = Arc::new(Self { conn, shared });
        let mut report = kwin.shared.report.lock();
        if report.is_none() {
            kwin.shared.changed.wait_for(&mut report, Duration::from_secs(2));
        }
        if report.is_none() {
            tracing::warn!("KWin has not reported any window state yet");
        }
        drop(report);
        Ok(kwin)
    }

    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    /// Bounding box of all monitors.
    pub fn screen(&self) -> PxRect {
        self.shared.report.lock().as_ref().map(|r| r.screen).unwrap_or_default()
    }

    fn game(&self) -> Option<Game> {
        self.shared.report.lock().as_ref().and_then(|r| r.game.clone())
    }
}

/// Removes our script from KWin. Safe to call when nothing is loaded.
pub fn cleanup() {
    if let Ok(conn) = Connection::session() {
        unload(&conn, BRIDGE_NAME);
        unload(&conn, FOCUS_NAME);
    }
    let _ = std::fs::remove_file(script_path(BRIDGE_NAME));
    let _ = std::fs::remove_file(script_path(FOCUS_NAME));
}

pub struct KWinWindow(pub Arc<KWin>);

impl GameWindow for KWinWindow {
    fn find(&self) -> Option<WindowInfo> {
        let report = self.0.shared.report.lock();
        let r = report.as_ref()?;
        let g = r.game.as_ref()?;
        let client = PxRect { x: g.x, y: g.y, w: g.w, h: g.h };
        if client.is_empty() {
            return None;
        }
        Some(WindowInfo {
            client,
            is_foreground: g.active || r.active_pid == std::process::id() as i64,
            visible: g.visible,
            dpi: 96,
        })
    }

    fn focus(&self) -> bool {
        let Some(g) = self.0.game() else { return false };
        if g.active {
            return true;
        }
        let id = serde_json::to_string(&g.id).unwrap_or_default();
        let js = format!(
            "const w = workspace.windowList().find((w) => String(w.internalId) === {id});\n\
             if (w) {{ w.minimized = false; workspace.activeWindow = w; }}"
        );
        if let Err(e) = run_script(&self.0.conn, FOCUS_NAME, &js) {
            tracing::warn!("focus: {e}");
            return false;
        }
        let deadline = Instant::now() + Duration::from_millis(500);
        let mut report = self.0.shared.report.lock();
        loop {
            if report.as_ref().and_then(|r| r.game.as_ref()).is_some_and(|g| g.active) {
                return true;
            }
            if self.0.shared.changed.wait_until(&mut report, deadline).timed_out() {
                return false;
            }
        }
    }
}

#[cfg(test)]
pub(super) fn cursor_pos(kwin: &KWin) -> Option<crate::core::types::PxPoint> {
    struct Probe(Arc<Mutex<Option<crate::core::types::PxPoint>>>);
    #[zbus::interface(name = "dev.gpofish.Probe")]
    impl Probe {
        fn cursor(&self, x: i32, y: i32) {
            *self.0.lock() = Some(crate::core::types::PxPoint { x, y });
        }
    }
    let out = Arc::new(Mutex::new(None));
    let _ = kwin.conn.object_server().remove::<Probe, _>("/probe");
    kwin.conn.object_server().at("/probe", Probe(Arc::clone(&out))).ok()?;
    let service = kwin.conn.unique_name()?.to_string();
    let js = format!(
        "const p = workspace.cursorPos; callDBus('{service}', '/probe', 'dev.gpofish.Probe', 'Cursor', Math.floor(p.x), Math.floor(p.y));"
    );
    run_script(&kwin.conn, "gpo-autofish-probe", &js).ok()?;
    // Poll quickly: a hand on the real mouse would move the pointer on.
    let deadline = Instant::now() + Duration::from_millis(500);
    while out.lock().is_none() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_micros(200));
    }
    unload(&kwin.conn, "gpo-autofish-probe");
    let _ = std::fs::remove_file(script_path("gpo-autofish-probe"));
    let p = *out.lock();
    p
}
