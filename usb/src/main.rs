//! Prepares the USB stick that installs Odiseus (docs/specs/usb-install.md, P1 to P9).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod start;

fn main() {
    #[cfg(windows)]
    start::start();
    #[cfg(not(windows))]
    eprintln!("this program is for Windows");
}
