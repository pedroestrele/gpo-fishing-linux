use std::sync::Arc;

use evdev::uinput::VirtualDevice;
use evdev::{AbsInfo, AbsoluteAxisCode, AttributeSet, EventType, InputEvent, KeyCode, RelativeAxisCode, UinputAbsSetup};
use parking_lot::Mutex;

use super::kwin::KWin;
use crate::core::platform::Input;
use crate::core::types::{Key, MouseButton, PxPoint, PxRect};

const ABS_MAX: i32 = 65535;

struct Devices {
    pointer: VirtualDevice,
    keyboard: VirtualDevice,
}

pub struct UinputBackend {
    kwin: Arc<KWin>,
    devices: Mutex<Option<Devices>>,
    pos: Mutex<PxPoint>,
}

fn open() -> std::io::Result<Devices> {
    let mut buttons = AttributeSet::<KeyCode>::new();
    buttons.insert(KeyCode::BTN_LEFT);
    buttons.insert(KeyCode::BTN_RIGHT);
    buttons.insert(KeyCode::BTN_MIDDLE);
    let mut rel = AttributeSet::<RelativeAxisCode>::new();
    rel.insert(RelativeAxisCode::REL_WHEEL);
    let abs = AbsInfo::new(0, 0, ABS_MAX, 0, 0, 0);
    let pointer = VirtualDevice::builder()?
        .name("GPO Autofish pointer")
        .with_keys(&buttons)?
        .with_relative_axes(&rel)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_X, abs))?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_Y, abs))?
        .build()?;

    // Codes 1..=127 cover a full keyboard, so libinput sees an ordinary one.
    let mut keys = AttributeSet::<KeyCode>::new();
    for code in 1..=127 {
        keys.insert(KeyCode::new(code));
    }
    let keyboard = VirtualDevice::builder()?.name("GPO Autofish keyboard").with_keys(&keys)?.build()?;
    Ok(Devices { pointer, keyboard })
}

/// Physical key for a character on a QWERTY layout.
fn char_key(c: char) -> Option<KeyCode> {
    const ROWS: [(&str, u16); 4] = [("1234567890-=", 2), ("qwertyuiop[]", 16), ("asdfghjkl;'`", 30), ("\\zxcvbnm,./", 43)];
    if c == ' ' {
        return Some(KeyCode::KEY_SPACE);
    }
    let c = c.to_ascii_lowercase();
    ROWS.iter().find_map(|(row, base)| row.find(c).map(|i| KeyCode::new(base + i as u16)))
}

fn key_code(k: Key) -> Option<KeyCode> {
    match k {
        Key::Backspace => Some(KeyCode::KEY_BACKSPACE),
        Key::Delete => Some(KeyCode::KEY_DELETE),
        Key::Enter => Some(KeyCode::KEY_ENTER),
        Key::Escape => Some(KeyCode::KEY_ESC),
        Key::Control => Some(KeyCode::KEY_LEFTCTRL),
        Key::Char(c) => char_key(c),
    }
}

fn to_abs(v: i32, origin: i32, size: i32) -> i32 {
    let size = size.max(1) as i64;
    let v = ((v - origin) as i64).clamp(0, size - 1);
    // Aim for the pixel centre so rounding never lands on a neighbour.
    ((v * 2 + 1) * (ABS_MAX as i64 + 1) / (size * 2)) as i32
}

impl UinputBackend {
    pub fn new(kwin: Arc<KWin>) -> Self {
        let devices = match open() {
            Ok(d) => Some(d),
            Err(e) => {
                tracing::error!("Cannot open /dev/uinput ({e}); the bot will not be able to click or type");
                None
            }
        };
        Self { kwin, devices: Mutex::new(devices), pos: Mutex::new(PxPoint::default()) }
    }

    fn send(&self, keyboard: bool, events: &[InputEvent]) {
        if let Some(d) = self.devices.lock().as_mut() {
            let dev = if keyboard { &mut d.keyboard } else { &mut d.pointer };
            if let Err(e) = dev.emit(events) {
                tracing::warn!("uinput: {e}");
            }
        }
    }

    fn warp(&self, p: PxPoint) {
        let s = self.screen();
        self.send(
            false,
            &[
                InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_X.0, to_abs(p.x, s.x, s.w)),
                InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_Y.0, to_abs(p.y, s.y, s.h)),
            ],
        );
    }
}

impl Input for UinputBackend {
    fn move_to(&self, p: PxPoint) {
        // The one pixel wiggle makes the game notice a pointer that was already there.
        self.warp(PxPoint { x: p.x, y: p.y + 1 });
        self.warp(p);
        *self.pos.lock() = p;
    }

    fn button(&self, b: MouseButton, down: bool) {
        let code = match b {
            MouseButton::Left => KeyCode::BTN_LEFT,
            MouseButton::Right => KeyCode::BTN_RIGHT,
        };
        self.send(false, &[InputEvent::new(EventType::KEY.0, code.0, down as i32)]);
    }

    fn key(&self, k: Key, down: bool) {
        match key_code(k) {
            Some(code) => self.send(true, &[InputEvent::new(EventType::KEY.0, code.0, down as i32)]),
            None => tracing::warn!("no key for {k:?}"),
        }
    }

    fn wheel(&self, delta: i32) {
        self.send(false, &[InputEvent::new(EventType::RELATIVE.0, RelativeAxisCode::REL_WHEEL.0, delta / 120)]);
    }

    fn type_text(&self, s: &str) {
        for c in s.chars() {
            self.key(Key::Char(c), true);
            self.key(Key::Char(c), false);
        }
    }

    fn cursor(&self) -> PxPoint {
        *self.pos.lock()
    }

    fn screen(&self) -> PxRect {
        self.kwin.screen()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters_map_to_physical_keys() {
        for (c, k) in [
            ('1', KeyCode::KEY_1),
            ('0', KeyCode::KEY_0),
            ('e', KeyCode::KEY_E),
            ('A', KeyCode::KEY_A),
            ('p', KeyCode::KEY_P),
            ('l', KeyCode::KEY_L),
            ('z', KeyCode::KEY_Z),
            ('/', KeyCode::KEY_SLASH),
        ] {
            assert_eq!(char_key(c), Some(k), "{c}");
        }
        assert_eq!(char_key('ç'), None);
    }

    #[test]
    fn absolute_position_round_trips_to_the_same_pixel() {
        for x in 0..3840 {
            let v = to_abs(x, 0, 3840) as f64;
            assert_eq!((v * 3840.0 / (ABS_MAX as f64 + 1.0)).floor() as i32, x);
        }
    }

    /// Moves the real pointer. Run by hand:
    /// cargo test --release live_pointer -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_pointer() {
        let kwin = KWin::connect().expect("kwin");
        let screen = kwin.screen();
        let input = UinputBackend::new(Arc::clone(&kwin));
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let mut results = vec![(None, super::super::kwin::cursor_pos(&kwin))];
        for (fx, fy) in [(1, 1), (1, 3), (3, 1), (3, 3), (2, 2)] {
            let p = PxPoint { x: screen.x + screen.w * fx / 4, y: screen.y + screen.h * fy / 4 };
            input.move_to(p);
            std::thread::sleep(std::time::Duration::from_millis(4));
            results.push((Some(p), super::super::kwin::cursor_pos(&kwin)));
        }
        super::super::kwin::cleanup();
        println!("{results:?}");
        // A little slack, since a hand may be on the real mouse.
        let near = |a: &PxPoint, b: &PxPoint| (a.x - b.x).abs() <= 3 && (a.y - b.y).abs() <= 3;
        assert!(results[1..].iter().all(|(want, got)| matches!((want, got), (Some(a), Some(b)) if near(a, b))));
    }
}
