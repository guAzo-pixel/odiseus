//! The program that prepares the USB stick from Windows (docs/specs/usb-install.md, P1 to P9). What can do harm is
//! apart from Windows, so that it is tested everywhere: `disks` says what is a stick, `record` writes and checks.

pub mod disks;
pub mod drawn;
pub mod fetch;
#[cfg(windows)]
pub mod real;
pub mod record;
pub mod talk;

// The same pages as in the stick, and the same local server.
#[path = "../../src/page.rs"]
pub mod page;
#[path = "../../src/served.rs"]
pub mod served;

#[cfg(windows)]
pub mod windows;
