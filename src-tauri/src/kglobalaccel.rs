//! Global hotkeys through KDE's shortcut service. Wayland does not let an app
//! grab keys itself while another window has focus.
use std::sync::OnceLock;

use parking_lot::Mutex;
use zbus::blocking::{Connection, MessageIterator};
use zbus::zvariant::OwnedObjectPath;
use zbus::MatchRule;

const COMPONENT: &str = "gpo-autofish";
const FRIENDLY: &str = "GPO Autofish";
const SERVICE: &str = "org.kde.kglobalaccel";
const PATH: &str = "/kglobalaccel";
const IFACE: &str = "org.kde.KGlobalAccel";
// SetPresent | NoAutoloading: active now, and our key wins over a remembered one.
const FLAGS: u32 = 2 | 4;

static CONN: OnceLock<Connection> = OnceLock::new();
static BOUND: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Calls `on_press` with the action name whenever one of our hotkeys fires.
pub fn listen(on_press: impl Fn(&str) + Send + 'static) -> Result<(), String> {
    let err = |e: zbus::Error| e.to_string();
    let conn = Connection::session().map_err(err)?;
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.kde.kglobalaccel.Component")
        .and_then(|b| b.member("globalShortcutPressed"))
        .map_err(err)?
        .build();
    let events = MessageIterator::for_match_rule(rule, &conn, Some(16)).map_err(err)?;
    let _ = CONN.set(conn);
    std::thread::Builder::new()
        .name("hotkeys".into())
        .spawn(move || {
            for msg in events.flatten() {
                if let Ok((component, action, _ts)) = msg.body().deserialize::<(String, String, i64)>() {
                    if component == COMPONENT {
                        on_press(&action);
                    }
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn unregister_all() {
    let Some(conn) = CONN.get() else { return };
    for action in BOUND.lock().drain(..) {
        let _ = conn.call_method(Some(SERVICE), PATH, Some(IFACE), "unregister", &(COMPONENT, action.as_str()));
    }
}

pub fn bind(action: &str, label: &str, combo: &str) -> Result<(), String> {
    let key = qt_key(combo).ok_or_else(|| format!("Invalid hotkey: {combo}"))?;
    let conn = CONN.get().ok_or("hotkey service not running")?;
    let fail = |e: zbus::Error| format!("Could not bind {combo}: {e}");
    let id = [COMPONENT, action, FRIENDLY, label];
    conn.call_method(Some(SERVICE), PATH, Some(IFACE), "doRegister", &(&id[..],)).map_err(fail)?;
    BOUND.lock().push(action.to_string());
    let got: Vec<i32> = conn
        .call_method(Some(SERVICE), PATH, Some(IFACE), "setShortcut", &(&id[..], &[key][..], FLAGS))
        .and_then(|r| r.body().deserialize())
        .map_err(fail)?;
    if !got.contains(&key) {
        return Err(format!("{combo} is already used by another KDE shortcut"));
    }
    let _: OwnedObjectPath = conn
        .call_method(Some(SERVICE), PATH, Some(IFACE), "getComponent", &(COMPONENT,))
        .and_then(|r| r.body().deserialize())
        .map_err(fail)?;
    Ok(())
}

/// "Ctrl+Shift+F1" to the integer Qt uses for the same combination.
fn qt_key(combo: &str) -> Option<i32> {
    // A trailing "+" is the plus key itself.
    let (mods, key) = match combo.trim().strip_suffix("++") {
        Some(m) => (m, "+"),
        None => combo.trim().rsplit_once('+').filter(|(_, k)| !k.is_empty()).unwrap_or(("", combo.trim())),
    };
    let mut code = 0i32;
    for m in mods.split('+').filter(|m| !m.is_empty()) {
        code |= match m.trim().to_ascii_lowercase().as_str() {
            "shift" => 0x0200_0000,
            "ctrl" | "control" | "commandorcontrol" | "cmdorctrl" => 0x0400_0000,
            "alt" | "option" => 0x0800_0000,
            "super" | "meta" | "cmd" | "command" => 0x1000_0000,
            _ => return None,
        };
    }
    let k = key.trim().to_ascii_lowercase();
    let k = k.strip_prefix("key").or_else(|| k.strip_prefix("digit")).filter(|r| r.len() == 1).unwrap_or(&k);
    if let Some(n) = k.strip_prefix('f').and_then(|n| n.parse::<i32>().ok()).filter(|n| (1..=24).contains(n)) {
        return Some(code | (0x0100_0030 + n - 1));
    }
    let base = match k {
        "" => 0x20,
        "space" => 0x20,
        "tab" => 0x0100_0001,
        "backspace" => 0x0100_0003,
        "enter" => 0x0100_0004,
        "insert" => 0x0100_0006,
        "delete" => 0x0100_0007,
        "pause" => 0x0100_0008,
        "home" => 0x0100_0010,
        "end" => 0x0100_0011,
        "arrowleft" | "left" => 0x0100_0012,
        "arrowup" | "up" => 0x0100_0013,
        "arrowright" | "right" => 0x0100_0014,
        "arrowdown" | "down" => 0x0100_0015,
        "pageup" => 0x0100_0016,
        "pagedown" => 0x0100_0017,
        _ => {
            let mut chars = k.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) if c.is_ascii_graphic() => c.to_ascii_uppercase() as i32,
                _ => return None,
            }
        }
    };
    Some(code | base)
}

#[cfg(test)]
mod tests {
    use super::qt_key;

    #[test]
    fn combos_map_to_qt_codes() {
        assert_eq!(qt_key("F1"), Some(0x0100_0030));
        assert_eq!(qt_key("F12"), Some(0x0100_003b));
        assert_eq!(qt_key("Ctrl+Shift+a"), Some(0x0600_0041));
        assert_eq!(qt_key("Alt+KeyB"), Some(0x0800_0042));
        assert_eq!(qt_key("5"), Some(0x35));
        assert_eq!(qt_key("Ctrl++"), Some(0x0400_002b));
        assert_eq!(qt_key("Hyper+A"), None);
        assert_eq!(qt_key("Nonsense"), None);
    }
}
