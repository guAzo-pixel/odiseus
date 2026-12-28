//! The program that prepares the USB stick from Windows (docs/specs/usb-install.md, P1 to P9). What can do harm is
//! apart from Windows, so that it is tested everywhere: `disks` says what is a stick, `record` writes and checks.

pub mod disks;
pub mod fetch;
pub mod record;
#[cfg(windows)]
pub mod windows;
