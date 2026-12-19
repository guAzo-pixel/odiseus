//! Odiseus: simple, secure home server management.
//!
//! This is only the project skeleton. Real commands arrive with the first spec.

fn main() {
    println!("{}", version_line());
}

/// Name and version shown by the binary.
fn version_line() -> String {
    format!("odiseus {}", env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_line_has_name_and_version() {
        assert_eq!(
            version_line(),
            format!("odiseus {}", env!("CARGO_PKG_VERSION"))
        );
    }
}
