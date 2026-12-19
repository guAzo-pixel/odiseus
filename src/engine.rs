//! Running a plan: check, apply, record, and resume (spec: state-and-steps, R2 to R9).
//!
//! The engine does not know how to talk to apps. A `Runner` does that: the installer
//! (#7) provides the real one; tests provide a double.

use std::collections::HashSet;
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::adapters::Operation;
use crate::state::{OpState, State, StateError};

/// What Odiseus remembers about an operation, passed to checks so they can find the
/// resource by id and compare with the old fingerprint (R2, R3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Known {
    pub resource_id: Option<String>,
    pub fingerprint: Option<String>,
}

/// What a check finds (R3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Check {
    Missing,
    /// Every owned field has the wanted value. The fingerprint must not contain
    /// secret values (hash them); it is stored, after redaction, in the state.
    Correct {
        resource_id: Option<String>,
        fingerprint: String,
    },
    /// An owned field differs from what Odiseus wants and from its old fingerprint.
    Changed {
        field: String,
        current: String,
        wanted: String,
        /// The values are secrets and must never be shown.
        secret: bool,
    },
    /// The field differs from what Odiseus wants but equals the old fingerprint:
    /// a newer Odiseus wants something else. Applied by updates (#9).
    PlannedUpdate {
        field: String,
    },
    CannotCheck(String),
}

/// How applying went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Apply {
    Ok,
    /// Failed or unknown: the change may or may not have happened.
    Failed(String),
    /// The change may have happened, but the app's container could not be started
    /// again after a `needs_stopped` operation (R9). Always a failure.
    RestartFailed(String),
    /// The process is going away (Ctrl+C, shutdown). Nothing more is recorded.
    Interrupted,
}

/// Talks to the apps. Implementations must be safe to call from another thread,
/// because every call runs with a time limit (R7). An `apply` that outlives its limit
/// is waited for before the run ends, so the runner should use its own timeouts too.
pub trait Runner: Send + Sync + 'static {
    fn check(&self, op: &'static Operation, known: &Known) -> Check;
    /// `op.needs_stopped` tells the runner to stop the container first and start it
    /// after (R9).
    fn apply(&self, op: &'static Operation) -> Apply;
    /// Time limits for one operation, when they differ from the run's defaults.
    fn timing(&self, _op: &'static Operation) -> Option<Timing> {
        None
    }
}

/// Time limits and pauses (R7).
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    pub check: Duration,
    pub apply: Duration,
    pub settle: Duration,
    pub retry_for: Duration,
    pub pause: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Timing {
            check: Duration::from_secs(30),
            apply: Duration::from_secs(120),
            settle: Duration::from_secs(60),
            retry_for: Duration::from_secs(300),
            pause: Duration::from_secs(2),
        }
    }
}

/// Why a run stopped before the end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    Changed {
        field: String,
        current: String,
        wanted: String,
    },
    PlannedUpdate {
        field: String,
    },
    CannotCheck(String),
    ApplyFailed(String),
    DependencyNotDone(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Completed,
    Stopped { operation: String, reason: Stop },
    Interrupted { operation: String },
}

/// Runs `f` with a time limit. On timeout returns the thread still running.
fn timed<T: Send + 'static>(
    limit: Duration,
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<T, JoinHandle<()>> {
    let (tx, rx) = mpsc::channel();
    let handle = thread::spawn(move || {
        let _ = tx.send(f());
    });
    match rx.recv_timeout(limit) {
        Ok(v) => {
            let _ = handle.join();
            Ok(v)
        }
        Err(_) => Err(handle),
    }
}

struct Engine<'a> {
    runner: Arc<dyn Runner>,
    state: &'a mut State,
    defaults: Timing,
    redact: &'a dyn Fn(&str) -> String,
    /// Applies that outlived their limit. Waited for before the run ends, so nothing
    /// keeps changing apps after the lock is released.
    stragglers: Vec<JoinHandle<()>>,
}

impl Engine<'_> {
    fn timing(&self, op: &'static Operation) -> Timing {
        self.runner.timing(op).unwrap_or(self.defaults)
    }

    fn check_once(&self, op: &'static Operation, known: &Known) -> Check {
        let runner = Arc::clone(&self.runner);
        let known = known.clone();
        // A hung check is abandoned; checks only read.
        timed(self.timing(op).check, move || runner.check(op, &known))
            .unwrap_or_else(|_| Check::CannotCheck("the check did not answer in time".into()))
    }

    /// Checks, retrying "cannot check" until `retry_for` passes.
    fn check(&self, op: &'static Operation, known: &Known) -> Check {
        let t = self.timing(op);
        let deadline = Instant::now() + t.retry_for;
        loop {
            let c = self.check_once(op, known);
            if !matches!(c, Check::CannotCheck(_)) || Instant::now() >= deadline {
                return c;
            }
            thread::sleep(t.pause);
        }
    }

    /// Checks repeatedly for the settle time (R6). Returns the first result that is not
    /// "missing". "Missing" is returned only if every check in the window said so; if
    /// some could not check, the result is "cannot check".
    fn settle(&self, op: &'static Operation, known: &Known) -> Check {
        let t = self.timing(op);
        let deadline = Instant::now() + t.settle;
        let mut unsure = None;
        loop {
            match self.check_once(op, known) {
                Check::Missing => {}
                Check::CannotCheck(r) => unsure = Some(r),
                other => return other,
            }
            if Instant::now() >= deadline {
                return match unsure {
                    Some(r) => Check::CannotCheck(format!("could not confirm the result: {r}")),
                    None => Check::Missing,
                };
            }
            thread::sleep(t.pause);
        }
    }

    fn apply(&mut self, op: &'static Operation) -> Result<Apply, ()> {
        let runner = Arc::clone(&self.runner);
        match timed(self.timing(op).apply, move || runner.apply(op)) {
            Ok(a) => Ok(a),
            Err(handle) => {
                self.stragglers.push(handle);
                Err(())
            }
        }
    }

    /// Stops the run. An operation Odiseus made (`done`) or may have made (`applying`)
    /// keeps that state, so the next run still refuses to recreate it (R2, R6).
    fn stop(&mut self, op: &'static Operation, reason: Stop) -> Result<Outcome, StateError> {
        // Redact the whole text first, then shorten it, so no part of a secret survives.
        let message: String = (self.redact)(&format!("{reason:?}"))
            .chars()
            .take(1000)
            .collect();
        let keep = match self.state.operation(op.id)?.map(|r| r.state) {
            Some(s @ (OpState::Done | OpState::Applying)) => s,
            _ => OpState::Failed,
        };
        self.state
            .set_operation(op.id, keep, None, None, Some(&message))?;
        Ok(Outcome::Stopped {
            operation: op.id.to_owned(),
            reason,
        })
    }

    /// Turns a final check into the operation's result.
    fn finish(&mut self, op: &'static Operation, c: Check) -> Result<Option<Outcome>, StateError> {
        match c {
            Check::Correct {
                resource_id,
                fingerprint,
            } => {
                let fingerprint = (self.redact)(&fingerprint);
                self.state.set_operation(
                    op.id,
                    OpState::Done,
                    resource_id.as_deref(),
                    Some(&fingerprint),
                    None,
                )?;
                Ok(None)
            }
            Check::Changed {
                field,
                current,
                wanted,
                secret,
            } => {
                let (current, wanted) = if secret {
                    ("<secret>".to_owned(), "<secret>".to_owned())
                } else {
                    ((self.redact)(&current), (self.redact)(&wanted))
                };
                self.stop(
                    op,
                    Stop::Changed {
                        field,
                        current,
                        wanted,
                    },
                )
                .map(Some)
            }
            Check::PlannedUpdate { field } => {
                self.stop(op, Stop::PlannedUpdate { field }).map(Some)
            }
            Check::CannotCheck(r) => {
                let r = (self.redact)(&r);
                self.stop(op, Stop::CannotCheck(r)).map(Some)
            }
            Check::Missing => self
                .stop(
                    op,
                    Stop::ApplyFailed("applied, but the change cannot be found".into()),
                )
                .map(Some),
        }
    }

    fn run_operation(&mut self, op: &'static Operation) -> Result<Option<Outcome>, StateError> {
        let record = self.state.operation(op.id)?;
        let known = Known {
            resource_id: record.as_ref().and_then(|r| r.resource_id.clone()),
            fingerprint: record.as_ref().and_then(|r| r.fingerprint.clone()),
        };
        let was = record.map(|r| r.state);

        let mut c = self.check(op, &known);
        if c == Check::Missing && was == Some(OpState::Applying) {
            // Cut while applying last time: it may still appear (R6).
            c = self.settle(op, &known);
        }
        if c == Check::Missing && was == Some(OpState::Done) {
            // Odiseus made it and it is gone: the user removed or renamed it (R2).
            return self
                .stop(
                    op,
                    Stop::Changed {
                        field: "(the whole resource)".into(),
                        current: "not found".into(),
                        wanted: format!("present ({})", op.find_by),
                    },
                )
                .map(Some);
        }
        if c != Check::Missing {
            return self.finish(op, c);
        }

        // Missing: apply. Apply again only after a prompt failure and a settle window
        // that saw nothing, never after a timeout (the first apply may still be running).
        for attempt in 0..2 {
            self.state
                .set_operation(op.id, OpState::Applying, None, None, None)?;
            match self.apply(op) {
                Err(()) => {
                    let after = self.settle(op, &known);
                    if after != Check::Missing {
                        return self.finish(op, after);
                    }
                    return self
                        .stop(
                            op,
                            Stop::ApplyFailed("applying did not finish in time".into()),
                        )
                        .map(Some);
                }
                Ok(Apply::Interrupted) => {
                    return Ok(Some(Outcome::Interrupted {
                        operation: op.id.to_owned(),
                    }));
                }
                Ok(Apply::RestartFailed(e)) => {
                    let e = (self.redact)(&e);
                    return self
                        .stop(
                            op,
                            Stop::ApplyFailed(format!("the container did not start again: {e}")),
                        )
                        .map(Some);
                }
                Ok(Apply::Ok) => {
                    let after = self.settle(op, &known);
                    return self.finish(op, after);
                }
                Ok(Apply::Failed(e)) => {
                    let after = self.settle(op, &known);
                    if after != Check::Missing {
                        return self.finish(op, after);
                    }
                    if attempt == 1 {
                        let e = (self.redact)(&e);
                        return self.stop(op, Stop::ApplyFailed(e)).map(Some);
                    }
                }
            }
        }
        unreachable!("the loop always returns")
    }
}

/// Runs a plan against the apps, recording progress in `state`.
/// `redact` hides secret values in anything that is stored or shown.
/// `state` can only be opened under the run lock, so this runs under it too.
pub fn run(
    plan: &[&'static Operation],
    runner: Arc<dyn Runner>,
    state: &mut State,
    timing: Timing,
    redact: &dyn Fn(&str) -> String,
) -> Result<Outcome, StateError> {
    let run_id = state.start_run("install")?;
    let mut engine = Engine {
        runner,
        state,
        defaults: timing,
        redact,
        stragglers: Vec::new(),
    };
    let mut done: HashSet<&str> = HashSet::new();
    let mut outcome = Outcome::Completed;
    for op in plan {
        if let Some(d) = op.depends_on.iter().find(|d| !done.contains(*d)) {
            outcome = engine.stop(op, Stop::DependencyNotDone((*d).to_owned()))?;
            break;
        }
        match engine.run_operation(op) {
            Ok(None) => {
                done.insert(op.id);
            }
            Ok(Some(o)) => {
                outcome = o;
                break;
            }
            Err(e) => {
                for h in engine.stragglers.drain(..) {
                    let _ = h.join();
                }
                return Err(e);
            }
        }
    }
    for h in engine.stragglers.drain(..) {
        let _ = h.join();
    }
    if !matches!(outcome, Outcome::Interrupted { .. }) {
        let result = redact(&format!("{outcome:?}"));
        engine.state.end_run(run_id, &result)?;
    }
    Ok(outcome)
}
