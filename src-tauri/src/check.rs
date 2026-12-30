//! `gpo-autofish --check`: tests each piece the bot needs without clicking anything.
use std::time::Instant;

use crate::core::platform::{self, linux::kwin};
use crate::core::types::{Frame, PxRect};

fn line(ok: bool, what: &str, detail: String) -> bool {
    println!("[{}] {what}: {detail}", if ok { " ok " } else { "FAIL" });
    ok
}

pub fn run() -> i32 {
    let _ = tracing_subscriber::fmt().with_writer(std::io::stderr).try_init();
    let p = platform::build();
    let screen = p.input.screen();
    let mut ok = line(!screen.is_empty(), "KWin", format!("desktop {}x{}", screen.w, screen.h));

    let game = p.window.find();
    let rect = match game {
        Some(g) => {
            let c = g.client;
            line(true, "Game window", format!("{}x{} at {},{} (focused: {})", c.w, c.h, c.x, c.y, g.is_foreground));
            PxRect { x: c.x + c.w / 2, y: c.y + c.h / 4, w: c.w / 5, h: c.h / 2 }
        }
        None => {
            line(false, "Game window", "not found; is Sober running?".into());
            PxRect { x: screen.x, y: screen.y, w: 384, h: 540 }
        }
    };

    let mut times = Vec::new();
    let mut failure = None;
    for _ in 0..60 {
        let t = Instant::now();
        match p.capture.grab(rect) {
            Ok(_) => times.push(t.elapsed().as_secs_f32() * 1000.0),
            Err(e) => {
                failure = Some(e.to_string());
                break;
            }
        }
    }
    times.sort_by(f32::total_cmp);
    ok &= match failure {
        Some(e) => line(false, "Capture", e),
        None => line(
            true,
            "Capture",
            format!("{}x{} in {:.1} ms (slowest {:.1} ms)", rect.w, rect.h, times[times.len() / 2], times[times.len() - 1]),
        ),
    };

    let uinput = std::fs::OpenOptions::new().write(true).open("/dev/uinput");
    ok &= line(uinput.is_ok(), "Mouse and keyboard", uinput.map_or_else(|e| format!("/dev/uinput: {e}"), |_| "/dev/uinput writable".into()));

    let blank = Frame::new(64, 32, vec![255; 64 * 32 * 4]);
    let ocr = p.ocr.read(&blank);
    ok &= line(ocr.is_ok(), "Text recognition", ocr.map_or_else(|e| e.to_string(), |_| "tesseract works".into()));

    kwin::cleanup();
    i32::from(!ok)
}
