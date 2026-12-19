//! Odiseus: simple, secure home server management.

pub mod adapters;
pub mod compose;
pub mod engine;
pub mod lock;
pub mod media;
pub mod package;
pub mod plan;
pub mod preflight;
pub mod qbit;
pub mod secrets;
pub mod servarr;
pub mod server;
pub mod state;
pub mod system;

/// Name and version shown by the binary.
pub fn version_line() -> String {
    format!("odiseus {}", env!("CARGO_PKG_VERSION"))
}
