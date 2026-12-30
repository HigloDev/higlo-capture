#![windows_subsystem = "windows"]
// The binary identity and profile directory stay stable across display-name changes.
const APP_NAME: &str = env!("HIGLO_PRODUCT_NAME");
macro_rules! app_title {
    ($section:literal) => {
        concat!(env!("HIGLO_PRODUCT_NAME"), " · ", $section)
    };
}
mod ai;
mod bitmap;
mod clipboard;
mod codes;
mod dialog;
mod editor;
mod geom;
mod insight;
mod layout;
mod links;
mod mcp;
mod native;
mod paint;
mod panorama;
mod pin;
mod prefs;
mod providers;
mod scroll;
mod settings;
mod tray;
mod ui;
mod vectors;
mod win;
use bitmap::Frame;
use windows_sys::Win32::UI::HiDpi::*;
type Res<T> = Result<T, String>;
fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let mode = std::env::args().nth(1);
    let result = match mode.as_deref() {
        Some("--mcp") => {
            if let Err(e) = mcp::serve() {
                eprintln!("{e}");
                std::process::exit(1)
            }
            return;
        }
        Some("--snip") | Some("--delay") => {
            if mode.as_deref() == Some("--delay") {
                std::thread::sleep(std::time::Duration::from_secs(prefs::Prefs::load().delay))
            }
            editor::snip(None).map(|_| ())
        }
        Some("--settings") => settings::open(0),
        Some("--ai-settings") => settings::open(6),
        None => tray::run(),
        _ => Err("支持的参数为 --snip、--delay、--settings、--ai-settings、--mcp。".into()),
    };
    if let Err(e) = result {
        win::msg(win::null_mut(), &e);
        std::process::exit(1)
    }
}
#[cfg(test)]
mod verification;
