//! Linux backend for KDE Plasma 6 on Wayland.
//!
//! Window tracking and capture go through KWin's D-Bus API, input through
//! /dev/uinput, OCR through the `tesseract` command line tool.
pub mod capture;
pub mod input;
pub mod kwin;
pub mod ocr;
