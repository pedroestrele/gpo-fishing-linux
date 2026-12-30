use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;

use crate::core::platform::{Ocr, PlatformError, Result};
use crate::core::types::Frame;

const MIN_HEIGHT: usize = 320;
const MAX_SCALE: usize = 4;
const OUTLINE_LUMA: u8 = 110;
const TEXT_LUMA: u8 = 190;
const KEEP_CONFIDENCE: f32 = 30.0;
const SURE_CONFIDENCE: f32 = 60.0;

#[derive(Default)]
pub struct TesseractOcr {
    ok: OnceLock<bool>,
}

impl TesseractOcr {
    pub fn new() -> Self {
        Self::default()
    }
}

fn luma(f: &Frame, x: usize, y: usize) -> u8 {
    let (r, g, b) = f.px(x, y);
    ((r as u32 * 3 + g as u32 * 6 + b as u32) / 10) as u8
}

/// Marks everything reachable from the border without crossing dark pixels.
/// Game text has a dark outline, so this finds the scenery around the letters.
fn scenery(f: &Frame) -> Vec<bool> {
    let mut seen = vec![false; f.w * f.h];
    let mut queue: Vec<(usize, usize)> = (0..f.w)
        .flat_map(|x| [(x, 0), (x, f.h - 1)])
        .chain((0..f.h).flat_map(|y| [(0, y), (f.w - 1, y)]))
        .collect();
    while let Some((x, y)) = queue.pop() {
        if seen[y * f.w + x] || luma(f, x, y) < OUTLINE_LUMA {
            continue;
        }
        seen[y * f.w + x] = true;
        if x > 0 {
            queue.push((x - 1, y));
        }
        if y > 0 {
            queue.push((x, y - 1));
        }
        if x + 1 < f.w {
            queue.push((x + 1, y));
        }
        if y + 1 < f.h {
            queue.push((x, y + 1));
        }
    }
    seen
}

/// Dark-on-light, enlarged grayscale PGM; Tesseract does poorly on small light text.
/// `ink` gives each pixel's darkness, 255 being solid text.
fn prepare(f: &Frame, ink: impl Fn(usize, usize) -> u8) -> Vec<u8> {
    let scale = MIN_HEIGHT.div_ceil(f.h).clamp(2, MAX_SCALE);
    let img = image::GrayImage::from_fn(f.w as u32, f.h as u32, |x, y| image::Luma([255 - ink(x as usize, y as usize)]));
    let (w, h) = ((f.w * scale) as u32, (f.h * scale) as u32);
    let big = image::imageops::resize(&img, w, h, image::imageops::FilterType::CatmullRom);
    let mut out = format!("P5\n{w} {h}\n255\n").into_bytes();
    out.extend_from_slice(big.as_raw());
    out
}

/// Keeps plausible words from Tesseract's TSV output. The score is the number
/// of characters it was sure about.
fn parse_tsv(tsv: &str) -> (usize, String) {
    let mut score = 0;
    let mut words = Vec::new();
    for line in tsv.lines().skip(1) {
        let cols: Vec<&str> = line.split('\t').collect();
        let (Some(&"5"), Some(conf), Some(word)) = (cols.first(), cols.get(10), cols.get(11)) else { continue };
        let conf: f32 = conf.parse().unwrap_or(0.0);
        let word = word.trim();
        if word.is_empty() || conf < KEEP_CONFIDENCE {
            continue;
        }
        if conf >= SURE_CONFIDENCE {
            score += word.chars().count();
        }
        words.push(word);
    }
    (score, words.join(" "))
}

fn spawn(pgm: &[u8]) -> std::io::Result<Child> {
    let mut child = Command::new("tesseract")
        .args(["stdin", "stdout", "-l", "eng", "--psm", "6", "--dpi", "150", "tsv"])
        .env("OMP_THREAD_LIMIT", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    // Tesseract reads all of stdin before printing, so this cannot deadlock.
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(pgm)?;
    }
    Ok(child)
}

fn finish(child: Child) -> Result<(usize, String)> {
    let out = child.wait_with_output().map_err(|e| PlatformError::Ocr(e.to_string()))?;
    if !out.status.success() {
        return Err(PlatformError::Ocr(format!("tesseract: {}", out.status)));
    }
    Ok(parse_tsv(&String::from_utf8_lossy(&out.stdout)))
}

impl Ocr for TesseractOcr {
    fn available(&self) -> bool {
        *self.ok.get_or_init(|| {
            let ok = Command::new("tesseract")
                .arg("--list-langs")
                .output()
                .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).lines().any(|l| l.trim() == "eng"));
            if !ok {
                tracing::warn!("tesseract with English data not found; fruit detection disabled");
            }
            ok
        })
    }

    fn read(&self, frame: &Frame) -> Result<String> {
        if !self.available() {
            return Err(PlatformError::OcrUnavailable);
        }
        if frame.w < 8 || frame.h < 8 {
            return Ok(String::new());
        }
        let err = |e: std::io::Error| PlatformError::Ocr(e.to_string());
        // No single filter suits every scene behind the popup, so read it three
        // ways at once and keep the result Tesseract is surest about.
        let around = scenery(frame);
        let images = [
            prepare(frame, |x, y| luma(frame, x, y)),
            prepare(frame, |x, y| 255 - TEXT_LUMA.saturating_sub(luma(frame, x, y)).saturating_mul(4)),
            prepare(frame, |x, y| if around[y * frame.w + x] { 0 } else { luma(frame, x, y) }),
        ];
        let children: Vec<_> = images.iter().map(|i| spawn(i).map_err(err)).collect();
        let mut best = (0, String::new());
        // Collect every child before returning, so none is left as a zombie.
        let results: Vec<_> = children.into_iter().map(|c| finish(c?)).collect();
        for r in results {
            let r = r?;
            // With no sure word anywhere, a guess still beats nothing: matching is fuzzy.
            if r.0 > best.0 || best.1.is_empty() {
                best = r;
            }
        }
        Ok(best.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tsv_keeps_confident_words() {
        let head = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n";
        let tsv = format!("{head}4\t1\t1\t1\t1\t0\t0\t0\t9\t9\t-1\t\n5\t1\t1\t1\t1\t1\t0\t0\t9\t9\t95.5\tNew\n5\t1\t1\t1\t1\t2\t0\t0\t9\t9\t40\tltem\n5\t1\t1\t1\t1\t3\t0\t0\t9\t9\t3\t|~\n");
        assert_eq!(parse_tsv(&tsv), (3, "New ltem".into()));
    }

    #[test]
    fn scenery_stops_at_the_outline() {
        // 5x5 bright field with a dark ring around the centre pixel.
        let mut rgba = vec![200u8; 5 * 5 * 4];
        for (x, y) in [(1, 1), (2, 1), (3, 1), (1, 2), (3, 2), (1, 3), (2, 3), (3, 3)] {
            rgba[(y * 5 + x) * 4..][..3].fill(0);
        }
        let mask = scenery(&Frame::new(5, 5, rgba));
        assert!(mask[0] && !mask[2 * 5 + 2] && !mask[5 + 1]);
    }

    /// Reads PNGs the way the bot would: OCR_IMAGES="a.png b.png" cargo test read_images -- --ignored --nocapture
    #[test]
    #[ignore]
    fn read_images() {
        for path in std::env::var("OCR_IMAGES").expect("OCR_IMAGES").split_whitespace() {
            let img = image::open(path).unwrap().to_rgba8();
            let frame = Frame::new(img.width() as usize, img.height() as usize, img.into_raw());
            let t = std::time::Instant::now();
            println!("READ {path} {:?} in {:?}", TesseractOcr::new().read(&frame).unwrap(), t.elapsed());
        }
    }
}
