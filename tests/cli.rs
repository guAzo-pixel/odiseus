//! Tests for the `odiseus` command line (R8 exit codes, R1 folder contents).

use std::path::PathBuf;
use std::process::Command;

fn odiseus(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_odiseus"))
        .args(args)
        .output()
        .expect("run odiseus")
}

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("odiseus-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn version_prints_name_and_version() {
    let out = odiseus(&["--version"]);
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        text.trim(),
        format!("odiseus {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn official_package_exits_zero() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/packages/multimedia");
    let out = odiseus(&["package", "check", dir]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .contains("multimedia 0.2.0: ok")
    );
}

#[test]
fn broken_package_exits_one_and_names_the_line() {
    let dir = temp_dir("broken");
    std::fs::write(dir.join("package.toml"), "[package]\nname = 1\n").unwrap();
    let out = odiseus(&["package", "check", dir.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(
        err.contains("package.toml:2: error: `name` in [package] must be text"),
        "{err}"
    );
}

#[test]
fn extra_files_in_package_folder_are_rejected() {
    let dir = temp_dir("extra");
    let official = include_str!("../packages/multimedia/package.toml");
    std::fs::write(dir.join("package.toml"), official).unwrap();
    std::fs::write(dir.join("install.sh"), "echo hi").unwrap();
    let out = odiseus(&["package", "check", dir.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(err.contains("also found: install.sh"), "{err}");
}

#[test]
fn unknown_command_exits_two() {
    assert_eq!(odiseus(&["frobnicate"]).status.code(), Some(2));
}

#[test]
fn malformed_manual_and_status_commands_exit_two() {
    for args in [
        vec!["manual"],
        vec!["manual", "host.compose_file"],
        vec!["manual", "host.compose_file", "yes"],
        vec!["manual", "host.compose_file", "on", "extra"],
        vec!["status", "extra"],
    ] {
        let out = odiseus(&args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(err.contains("odiseus status"));
        assert!(err.contains("odiseus manual <operation-id> on|off"));
    }
}

/// The program must work with no other file beside it.
#[test]
fn the_official_package_is_inside_the_program() {
    let empty = temp_dir("alone");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_odiseus"))
            .args(args)
            .current_dir(&empty)
            .output()
            .expect("run odiseus")
    };
    let out = run(&["package", "check", "multimedia"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("multimedia 0.2.0: ok"));
    // A path is a folder, also with that name, and an unknown name is not a package.
    for path in ["./multimedia", "other"] {
        assert_eq!(run(&["package", "check", path]).status.code(), Some(1));
    }
}
