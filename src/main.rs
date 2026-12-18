#![windows_subsystem = "windows"]
mod audio;
mod codec;
mod download;
mod dsp;
mod framing;
mod hotkey;
mod level;
mod link;
mod protocol;
mod strong;
mod studio;
mod ui;
mod updates;
mod usb;
fn main() {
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
