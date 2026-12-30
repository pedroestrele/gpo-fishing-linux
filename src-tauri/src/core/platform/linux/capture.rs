use std::collections::HashMap;
use std::io::Read;
use std::os::fd::OwnedFd;
use std::sync::Arc;

use zbus::zvariant::{Fd, OwnedValue, Value};

use super::kwin::KWin;
use crate::core::platform::{Capture, PlatformError, Result};
use crate::core::types::{Frame, PxRect};

/// Screen capture through KWin's ScreenShot2 interface. KWin only answers
/// programs whose installed .desktop file asks for that interface, which is why
/// `install-linux.sh` has to be run once.
pub struct KWinCapture(pub Arc<KWin>);

fn err(e: impl std::fmt::Display) -> PlatformError {
    PlatformError::Capture(e.to_string())
}

fn num(meta: &HashMap<String, OwnedValue>, key: &str) -> Result<usize> {
    meta.get(key)
        .and_then(|v| u32::try_from(v).ok())
        .map(|v| v as usize)
        .ok_or_else(|| err(format!("KWin reply is missing {key}")))
}

/// Converts one of the QImage formats KWin uses to tightly packed RGBA.
fn to_rgba(data: &[u8], w: usize, h: usize, stride: usize, format: usize) -> Result<Vec<u8>> {
    if stride < w * 4 || data.len() < stride * h {
        return Err(err("short image data"));
    }
    let mut out = Vec::with_capacity(w * h * 4);
    for row in data.chunks_exact(stride).take(h) {
        for px in row[..w * 4].chunks_exact(4) {
            match format {
                // RGB32, ARGB32, ARGB32_Premultiplied
                4..=6 => out.extend_from_slice(&[px[2], px[1], px[0], 255]),
                // RGBX8888, RGBA8888, RGBA8888_Premultiplied
                16..=18 => out.extend_from_slice(&[px[0], px[1], px[2], 255]),
                _ => return Err(err(format!("unsupported pixel format {format}"))),
            }
        }
    }
    Ok(out)
}

fn resize_nearest(rgba: &[u8], w: usize, h: usize, tw: usize, th: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(tw * th * 4);
    for y in 0..th {
        let sy = y * h / th;
        for x in 0..tw {
            let i = (sy * w + x * w / tw) * 4;
            out.extend_from_slice(&rgba[i..i + 4]);
        }
    }
    out
}

impl Capture for KWinCapture {
    fn grab(&self, rect: PxRect) -> Result<Frame> {
        if rect.is_empty() {
            return Err(err("empty rect"));
        }
        let (mut reader, writer) = std::io::pipe().map_err(err)?;
        let writer: OwnedFd = writer.into();
        let mut options: HashMap<&str, Value> = HashMap::new();
        options.insert("include-cursor", Value::from(false));
        options.insert("native-resolution", Value::from(false));
        // Keeps the HUD out of the picture when it overlaps the drop area.
        options.insert("hide-caller-windows", Value::from(true));

        let reply = self
            .0
            .conn()
            .call_method(
                Some("org.kde.KWin"),
                "/org/kde/KWin/ScreenShot2",
                Some("org.kde.KWin.ScreenShot2"),
                "CaptureArea",
                &(rect.x, rect.y, rect.w as u32, rect.h as u32, options, Fd::from(&writer)),
            )
            .map_err(|e| {
                let text = e.to_string();
                if text.contains("NoAuthorized") {
                    err("KWin denied screen capture; run install-linux.sh and start the installed app")
                } else {
                    err(text)
                }
            })?;
        drop(writer);

        let meta: HashMap<String, OwnedValue> = reply.body().deserialize().map_err(err)?;
        let (w, h) = (num(&meta, "width")?, num(&meta, "height")?);
        let (stride, format) = (num(&meta, "stride")?, num(&meta, "format")?);
        let mut data = vec![0u8; stride * h];
        reader.read_exact(&mut data).map_err(err)?;
        if w == 0 || h == 0 {
            return Err(err("empty image"));
        }

        let mut rgba = to_rgba(&data, w, h, stride, format)?;
        let (tw, th) = (rect.w as usize, rect.h as usize);
        if (w, h) != (tw, th) {
            rgba = resize_nearest(&rgba, w, h, tw, th);
        }
        Ok(Frame::new(tw, th, rgba))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_bgra_and_strips_padding() {
        let data = [3, 2, 1, 0, 9, 9, 9, 9, 6, 5, 4, 0, 9, 9, 9, 9];
        assert_eq!(to_rgba(&data, 1, 2, 8, 6).unwrap(), [1, 2, 3, 255, 4, 5, 6, 255]);
        assert!(to_rgba(&data, 1, 2, 8, 99).is_err());
        assert!(to_rgba(&data, 1, 3, 8, 6).is_err());
    }
}
