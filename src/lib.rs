//! Odiseus: simple, secure home server management.

pub mod adapters;
pub mod engine;
pub mod lock;
pub mod package;
pub mod plan;
pub mod secrets;
pub mod state;

/// Name and version shown by the binary.
pub fn version_line() -> String {
    format!("odiseus {}", env!("CARGO_PKG_VERSION"))
}
