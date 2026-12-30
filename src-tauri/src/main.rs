#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(target_os = "linux")]
    if std::env::args().any(|a| a == "--check") {
        std::process::exit(gpo_autofish_lib::check::run());
    }
    gpo_autofish_lib::run();
}
