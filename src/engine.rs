//! Running a plan: check, apply, record, and resume (spec: state-and-steps, R2 to R9).
//!
//! The engine does not know how to talk to apps. A `Runner` does that: the installer
//! (#7) provides the real one; tests provide a double.

use std::collections::HashSet;
use std::sync::{Arc, mpsc};
use std::thread;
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
    /// Every owned field has the wanted value.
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
    /// The process is going away (Ctrl+C, shutdown). Nothing more is recorded.
    Interrupted,
}

/// Talks to the apps. Implementations must be safe to call from another thread,
/// because every call runs with a time limit (R7).
pub trait Runner: Send + Sync + 'static {
    fn check(&self, op: &'static Operation, known: &Known) -> Check;
    /// `op.needs_stopped` tells the runner to stop the container first and start it
    /// after (R9); a failed restart is a `Failed`.
    fn apply(&self, op: &'static Operation) -> Apply;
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

/// Runs `f` with a time limit. On timeout the call is abandoned and `None` returned.
fn timed<T: Send + 'static>(limit: Duration, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(limit).ok()
}

struct Engine<'a> {
    runner: Arc<dyn Runner>,
    state: &'a mut State,
    timing: Timing,
    redact: &'a dyn Fn(&str) -> String,
}

impl Engine<'_> {
    fn check_once(&self, op: &'static Operation, known: &Known) -> Check {
        let runner = Arc::clone(&self.runner);
        let known = known.clone();
        timed(self.timing.check, move || runner.check(op, &known))
            .unwrap_or_else(|| Check::CannotCheck("the check did not answer in time".into()))
    }

    /// Checks, retrying "cannot check" until `retry_for` passes.
    fn check(&self, op: &'static Operation, known: &Known) -> Check {
        let deadline = Instant::now() + self.timing.retry_for;
        loop {
            let c = self.check_once(op, known);
            if !matches!(c, Check::CannotCheck(_)) || Instant::now() >= deadline {
                return c;
            }
            thread::sleep(self.timing.pause);
        }
    }

    /// Checks repeatedly until something other than "missing" shows up or the settle
    /// time passes (R6). Used when a change may have happened without us knowing.
    fn settle(&self, op: &'static Operation, known: &Known) -> Check {
        let deadline = Instant::now() + self.timing.settle;
        loop {
            let c = self.check(op, known);
            if c != Check::Missing || Instant::now() >= deadline {
                return c;
            }
            thread::sleep(self.timing.pause);
        }
    }

    fn apply(&self, op: &'static Operation) -> Apply {
        let runner = Arc::clone(&self.runner);
        timed(self.timing.apply, move || runner.apply(op))
            .unwrap_or_else(|| Apply::Failed("applying did not finish in time".into()))
    }

    fn stop(&mut self, op: &'static Operation, reason: Stop) -> Result<Outcome, StateError> {
        let message = (self.redact)(&format!("{reason:?}"));
        self.state
            .set_operation(op.id, OpState::Failed, None, None, Some(&message))?;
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

        // Missing: apply, at most twice, and only retry when we are sure nothing happened.
        for attempt in 0..2 {
            self.state
                .set_operation(op.id, OpState::Applying, None, None, None)?;
            match self.apply(op) {
                Apply::Interrupted => {
                    return Ok(Some(Outcome::Interrupted {
                        operation: op.id.to_owned(),
                    }));
                }
                Apply::Ok => {
                    let after = self.settle(op, &known);
                    return self.finish(op, after);
                }
                Apply::Failed(e) => {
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
/// Call only while holding the run lock.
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
        timing,
        redact,
    };
    let mut done: HashSet<&str> = HashSet::new();
    let mut outcome = Outcome::Completed;
    for op in plan {
        if let Some(d) = op.depends_on.iter().find(|d| !done.contains(*d)) {
            outcome = engine.stop(op, Stop::DependencyNotDone((*d).to_owned()))?;
            break;
        }
        if let Some(o) = engine.run_operation(op)? {
            outcome = o;
            break;
        }
        done.insert(op.id);
    }
    if !matches!(outcome, Outcome::Interrupted { .. }) {
        let result = redact(&format!("{outcome:?}"));
        engine.state.end_run(run_id, &result)?;
    }
    Ok(outcome)
}
