#![windows_subsystem = "windows"]
mod audio;
mod codec;
mod dsp;
mod framing;
mod hotkey;
mod level;
mod link;
mod protocol;
mod strong;
#[cfg(feature = "studio")]
mod studio;
mod ui;
mod usb;
fn main() {
    #[cfg(feature = "studio")]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|s| s == "--studio-worker")
    {
        std::process::exit(if studio::worker().is_ok() { 0 } else { 1 });
    }
    if std::env::args_os()
        .nth(1)
        .is_some_and(|s| s == "--strong-worker")
    {
        std::process::exit(if strong::worker().is_ok() { 0 } else { 1 });
    }
    unsafe { ui::run() }
}
