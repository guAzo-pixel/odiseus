//! Odiseus: simple, secure home server management.

pub mod adapters;
pub mod package;

/// Name and version shown by the binary.
pub fn version_line() -> String {
    format!("odiseus {}", env!("CARGO_PKG_VERSION"))
}
