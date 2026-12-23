//! Running programs on the server with a time limit (spec: installer, R9).
//!
//! Arguments are passed as a list, never through a shell, and secrets never go in them:
//! use `stdin` for anything secret.

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
}

impl Output {
    pub fn ok(&self) -> bool {
        self.status == 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    NotFound(String),
    TimedOut(String),
    Io(String),
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RunError::NotFound(p) => write!(f, "`{p}` is not installed"),
            RunError::TimedOut(p) => write!(f, "`{p}` did not finish in time and was stopped"),
            RunError::Io(e) => write!(f, "{e}"),
        }
    }
}

/// Runs `program` with `args`, feeding `stdin` if given, and kills it after `limit`.
pub fn run(
    program: &str,
    args: &[&str],
    stdin: Option<&str>,
    limit: Duration,
) -> Result<Output, RunError> {
    use std::os::unix::process::CommandExt;
    let mut child = Command::new(program)
        .args(args)
        // Its own process group, so a timeout kills everything it started.
        .process_group(0)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                RunError::NotFound(program.to_owned())
            } else {
                RunError::Io(format!("{program}: {e}"))
            }
        })?;
    if let (Some(input), Some(mut pipe)) = (stdin, child.stdin.take()) {
        let input = input.to_owned();
        thread::spawn(move || {
            let _ = pipe.write_all(input.as_bytes());
        });
    }
    let mut out = child.stdout.take().expect("piped");
    let mut err = child.stderr.take().expect("piped");
    let (out_tx, out_rx) = std::sync::mpsc::channel();
    let (err_tx, err_rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let mut s = String::new();
        let _ = out.read_to_string(&mut s);
        let _ = out_tx.send(s);
    });
    thread::spawn(move || {
        let mut s = String::new();
        let _ = err.read_to_string(&mut s);
        let _ = err_tx.send(s);
    });
    let deadline = Instant::now() + limit;
    let kill_group = |pid: u32| {
        let _ = Command::new("kill")
            .args(["-KILL", &format!("-{pid}")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    };
    let status = loop {
        match child.try_wait().map_err(|e| RunError::Io(e.to_string()))? {
            Some(s) => break s,
            None if Instant::now() >= deadline => {
                kill_group(child.id());
                let _ = child.kill();
                let _ = child.wait();
                return Err(RunError::TimedOut(program.to_owned()));
            }
            None => thread::sleep(Duration::from_millis(50)),
        }
    };
    // A process it left behind may keep the pipes open: wait a little, then give up.
    let grace = deadline
        .saturating_duration_since(Instant::now())
        .max(Duration::from_secs(2));
    let stdout = out_rx.recv_timeout(grace).unwrap_or_default();
    let stderr = err_rx
        .recv_timeout(Duration::from_secs(2))
        .unwrap_or_default();
    Ok(Output {
        status: status.code().unwrap_or(-1),
        stdout,
        stderr,
    })
}

/// Runs `program` with its output into `out`, or its input from `input`, without holding
/// it in memory. The group is killed after `limit`.
pub fn stream(
    program: &str,
    args: &[&str],
    input: Option<&mut dyn Read>,
    out: Option<&mut dyn Write>,
    limit: Duration,
) -> Result<Output, RunError> {
    use std::os::unix::process::CommandExt;
    use std::sync::atomic::{AtomicBool, Ordering};
    let pipe = |yes| if yes { Stdio::piped() } else { Stdio::null() };
    let mut child = Command::new(program)
        .args(args)
        .process_group(0)
        .stdin(pipe(input.is_some()))
        .stdout(pipe(out.is_some()))
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => RunError::NotFound(program.to_owned()),
            _ => RunError::Io(format!("{program}: {e}")),
        })?;
    let group = format!("-{}", child.id());
    let kill = move || {
        let mut kill = Command::new("kill");
        kill.args(["-KILL", "--", &group]).stderr(Stdio::null());
        let _ = kill.status();
    };
    let mut err = child.stderr.take().expect("piped");
    let late = AtomicBool::new(false);
    let (over, wait) = std::sync::mpsc::channel::<()>();
    let (copied, status, stderr) = thread::scope(|s| {
        let kill = &kill;
        s.spawn(|| {
            let wait = wait;
            if wait.recv_timeout(limit) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
                late.store(true, Ordering::SeqCst);
                kill();
            }
        });
        let said = s.spawn(move || {
            let mut text = Vec::new();
            let _ = err.read_to_end(&mut text);
            String::from_utf8_lossy(&text).into_owned()
        });
        let mut copied = Ok(());
        if let (Some(out), Some(mut from)) = (out, child.stdout.take()) {
            copied = std::io::copy(&mut from, out).map(drop);
        }
        if let (Some(input), Some(mut to)) = (input, child.stdin.take()) {
            copied = match std::io::copy(input, &mut to).map(drop) {
                // It had enough. Read the rest, as its end may be wrong.
                Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => {
                    std::io::copy(input, &mut std::io::sink()).map(drop)
                }
                other => other,
            };
        }
        if copied.is_err() {
            kill();
        }
        let status = child.wait();
        drop(over);
        (copied, status, said.join().unwrap_or_default())
    });
    if late.load(Ordering::SeqCst) {
        return Err(RunError::TimedOut(program.to_owned()));
    }
    copied.map_err(|e| RunError::Io(e.to_string()))?;
    Ok(Output {
        status: status
            .map_err(|e| RunError::Io(e.to_string()))?
            .code()
            .unwrap_or(-1),
        stdout: String::new(),
        stderr,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_and_captures_output() {
        let o = run(
            "sh",
            &["-c", "echo hi; echo err >&2; exit 3"],
            None,
            Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(o.status, 3);
        assert_eq!(o.stdout.trim(), "hi");
        assert_eq!(o.stderr.trim(), "err");
    }

    #[test]
    fn feeds_stdin() {
        let o = run("cat", &[], Some("secret"), Duration::from_secs(5)).unwrap();
        assert_eq!(o.stdout, "secret");
    }

    #[test]
    fn kills_after_the_limit() {
        let start = Instant::now();
        let e = run("sleep", &["10"], None, Duration::from_millis(200)).unwrap_err();
        assert_eq!(e, RunError::TimedOut("sleep".into()));
        // Well under the 10 s sleep, with room for a busy machine.
        assert!(
            start.elapsed() < Duration::from_secs(6),
            "{:?}",
            start.elapsed()
        );
    }

    #[test]
    fn left_behind_children_do_not_hang_the_call() {
        let start = Instant::now();
        // The shell exits at once but leaves a sleeper holding stdout.
        let o = run(
            "sh",
            &["-c", "sleep 30 & echo done"],
            None,
            Duration::from_secs(3),
        )
        .unwrap();
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "{:?}",
            start.elapsed()
        );
        assert_eq!(o.status, 0);
    }

    #[test]
    fn missing_program_is_reported() {
        let e = run("odiseus-no-such-program", &[], None, Duration::from_secs(1)).unwrap_err();
        assert!(matches!(e, RunError::NotFound(_)));
    }

    #[test]
    fn streams_both_ways_and_stops_what_takes_too_long() {
        let long = Duration::from_secs(5);
        let mut out = Vec::new();
        let args = ["-c", "head -c 300000 /dev/zero; echo bad >&2; exit 2"];
        let o = stream("sh", &args, None, Some(&mut out), long).unwrap();
        assert_eq!((o.status, out.len(), o.stderr.trim()), (2, 300_000, "bad"));
        let mut input = std::io::repeat(b'a').take(3_000_000);
        let o = stream("head", &["-c", "10"], Some(&mut input), None, long).unwrap();
        assert!(o.ok() && input.limit() == 0);
        let begun = Instant::now();
        let mut out = Vec::new();
        let short = Duration::from_millis(200);
        let e = stream("sleep", &["20"], None, Some(&mut out), short).unwrap_err();
        assert_eq!(e, RunError::TimedOut("sleep".into()));
        assert!(begun.elapsed() < long);
    }
}
