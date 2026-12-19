//! The run lock across processes (spec: state-and-steps, R14).
//! Uses util-linux `flock`, which takes the same kind of lock.

use std::process::{Command, Stdio};
use std::time::Duration;

use odiseus::lock::{LockError, acquire};

#[test]
fn lock_held_by_another_process_is_refused_and_freed_when_it_dies() {
    if Command::new("flock").arg("--version").output().is_err() {
        eprintln!("flock not installed; skipping");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lock");
    std::fs::write(&path, "started at unix time 1, pid 1").unwrap();
    let mut child = Command::new("flock")
        .arg("-n")
        // Run the command in place of flock itself, so killing it frees the lock.
        .arg("--no-fork")
        .arg(&path)
        .arg("sleep")
        .arg("30")
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    // Give the child time to take the lock.
    let mut busy = false;
    for _ in 0..50 {
        std::thread::sleep(Duration::from_millis(50));
        if let Err(LockError::Busy(who)) = acquire(&path) {
            assert!(who.contains("started at unix time"), "{who}");
            busy = true;
            break;
        }
    }
    assert!(busy, "the other process never held the lock");
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(
        acquire(&path).is_ok(),
        "lock not freed after the holder died"
    );
}
