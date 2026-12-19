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
    let mut child = Command::new(program)
        .args(args)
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
    let out_t = thread::spawn(move || {
        let mut s = String::new();
        let _ = out.read_to_string(&mut s);
        s
    });
    let err_t = thread::spawn(move || {
        let mut s = String::new();
        let _ = err.read_to_string(&mut s);
        s
    });
    let deadline = Instant::now() + limit;
    let status = loop {
        match child.try_wait().map_err(|e| RunError::Io(e.to_string()))? {
            Some(s) => break s,
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(RunError::TimedOut(program.to_owned()));
            }
            None => thread::sleep(Duration::from_millis(50)),
        }
    };
    Ok(Output {
        status: status.code().unwrap_or(-1),
        stdout: out_t.join().unwrap_or_default(),
        stderr: err_t.join().unwrap_or_default(),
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
    fn missing_program_is_reported() {
        let e = run("odiseus-no-such-program", &[], None, Duration::from_secs(1)).unwrap_err();
        assert!(matches!(e, RunError::NotFound(_)));
    }
}
