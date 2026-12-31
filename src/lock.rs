//! One run at a time (spec: state-and-steps, R14).

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Holds the exclusive lock until dropped. The OS also releases it if the process dies.
#[derive(Debug)]
pub struct RunLock {
    _file: File,
    /// Held by a run that others wait for.
    _passing: Option<File>,
}

/// How long a run is waited for when it is one that ends by itself.
const PATIENCE: Duration = Duration::from_secs(20 * 60);

#[derive(Debug, PartialEq, Eq)]
pub enum LockError {
    /// Another run holds the lock. Carries what it wrote: its start time (Unix seconds)
    /// and process id, when readable.
    Busy(String),
    Io(String),
}

/// What is said when it is not free, for who waits for its turn.
pub const BUSY: &str = "Odiseus run is in progress";

impl std::fmt::Display for LockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LockError::Busy(who) => write!(f, "another {BUSY} ({who})"),
            LockError::Io(e) => write!(f, "cannot take the run lock: {e}"),
        }
    }
}

/// The file that says that who holds the lock is only looking, from the timer.
fn passing_file(path: &Path) -> PathBuf {
    path.with_extension("passing")
}

/// Takes the lock for a short look that the timer repeats. It does not wait, and whoever
/// asks for the lock meanwhile waits for it instead of being refused.
pub fn passing(path: &Path) -> Result<RunLock, LockError> {
    let marker = passing_file(path);
    let io = |e: std::io::Error| LockError::Io(e.to_string());
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&marker)
        .map_err(io)?;
    match file.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => {
            return Err(LockError::Busy("a look of the timer".into()));
        }
        Err(std::fs::TryLockError::Error(e)) => return Err(io(e)),
    }
    let mut lock = take(path)?;
    lock._passing = Some(file);
    Ok(lock)
}

/// Takes the lock at `path`, waiting only for a look of the timer. The file is created if needed and never
/// deleted, so every run locks the same file. Rust opens files close-on-exec, so child
/// processes do not inherit the lock.
pub fn acquire(path: &Path) -> Result<RunLock, LockError> {
    let until = Instant::now() + PATIENCE;
    loop {
        match take(path) {
            Err(LockError::Busy(_)) if is_busy(&passing_file(path)) && Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(500));
            }
            other => return other,
        }
    }
}

fn take(path: &Path) -> Result<RunLock, LockError> {
    if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(LockError::Io(format!(
            "{} is a symbolic link",
            path.display()
        )));
    }
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|e| LockError::Io(e.to_string()))?;
    match file.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => {
            let mut who = String::new();
            let _ = file.read_to_string(&mut who);
            let who = who.trim();
            return Err(LockError::Busy(if who.is_empty() {
                "unknown start time".into()
            } else {
                who.to_owned()
            }));
        }
        Err(std::fs::TryLockError::Error(e)) => return Err(LockError::Io(e.to_string())),
    }
    let started = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let note = format!("started at unix time {started}, pid {}", std::process::id());
    let _ = file.set_len(0);
    let _ = file.seek(SeekFrom::Start(0));
    let _ = file.write_all(note.as_bytes());
    let _ = file.sync_all();
    Ok(RunLock {
        _file: file,
        _passing: None,
    })
}

/// Is another run holding the lock? Reads only: opens the file read-only and asks for
/// a shared lock, which conflicts with a run's exclusive one.
pub fn is_busy(path: &Path) -> bool {
    let Ok(f) = File::open(path) else {
        return false;
    };
    matches!(f.try_lock_shared(), Err(std::fs::TryLockError::WouldBlock))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_lock_is_refused_until_the_first_is_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lock");
        let first = acquire(&path).unwrap();
        match acquire(&path) {
            Err(LockError::Busy(who)) => assert!(who.contains("started at unix time"), "{who}"),
            other => panic!("expected Busy, got {other:?}"),
        }
        assert!(is_busy(&path));
        drop(first);
        assert!(!is_busy(&path));
        assert!(acquire(&path).is_ok());
    }

    #[test]
    fn a_look_of_the_timer_is_waited_for() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lock");
        let look = passing(&path).unwrap();
        assert!(matches!(passing(&path), Err(LockError::Busy(_))));
        let ends = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(700));
            drop(look);
        });
        let began = Instant::now();
        assert!(acquire(&path).is_ok());
        assert!(began.elapsed() >= Duration::from_millis(600));
        ends.join().unwrap();
        // And it does not wait for a run of another kind.
        let _held = acquire(&path).unwrap();
        assert!(matches!(passing(&path), Err(LockError::Busy(_))));
        assert!(matches!(acquire(&path), Err(LockError::Busy(_))));
    }
}
