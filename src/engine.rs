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
    /// The owned resource is correct, but a companion file needs creating.
    Incomplete,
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
        /// Identity and fingerprint at check time, only for this overwrite attempt.
        observed: Known,
    },
    /// The field differs from what Odiseus wants but equals the old fingerprint:
    /// a newer Odiseus wants something else. Applied by updates (#9).
    PlannedUpdate {
        field: String,
        /// As in `Changed`.
        observed: Known,
    },
    CannotCheck(String),
}

/// How applying went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Apply {
    Ok,
    /// A precondition failed before writing. A different resource cannot count as success.
    Refused(String),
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
    /// Complete a correct resource without creating or replacing the resource itself.
    fn complete(&self, _op: &'static Operation) -> Apply {
        Apply::Refused("cannot complete this operation".into())
    }
    /// It is something that runs, not a setting: when it stopped, starting it again
    /// undoes nobody's work, so no consent is needed.
    fn only_runs(&self, _op: &'static Operation) -> bool {
        false
    }
    /// Overwrite is opt-in per operation and is never the ordinary create path.
    fn supports_overwrite(&self, _op: &'static Operation) -> bool {
        false
    }
    /// It is exactly as Odiseus left it, so nobody's work is lost by moving it to what
    /// Odiseus wants now. Never for what holds an app's data or its version.
    fn moves_forward(&self, _op: &'static Operation) -> bool {
        false
    }
    fn overwrite(&self, _op: &'static Operation, _observed: &Known) -> Apply {
        Apply::Failed(OVERWRITE_UNSUPPORTED.into())
    }
    /// Time limits for one operation, when they differ from the run's defaults.
    fn timing(&self, _op: &'static Operation) -> Option<Timing> {
        None
    }
}

pub const OVERWRITE_UNSUPPORTED: &str = "overwrite not supported yet, keep or stop";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Keep,
    Overwrite,
    Stop,
}

/// Only redacted data reaches the caller that asks for consent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drift {
    pub operation: &'static str,
    pub field: String,
    pub current: String,
    pub wanted: String,
    pub overwrite_supported: bool,
    /// Stands for exactly what is there now: consent given to one change is not for another.
    pub seen: String,
}

/// A short name for what was observed. It says nothing about it.
pub fn seen(observed: &Known) -> String {
    use sha2::{Digest, Sha256};
    let text = format!("{:?}\n{:?}", observed.resource_id, observed.fingerprint);
    let hash = Sha256::digest(text.as_bytes());
    hash.iter().take(16).map(|b| format!("{b:02x}")).collect()
}

/// Odiseus made it and it is gone: the user removed or renamed it (R2).
pub fn if_gone(found: Check, was: Option<OpState>, op: &Operation, only_runs: bool) -> Check {
    if found != Check::Missing
        || only_runs
        || !matches!(was, Some(OpState::Done | OpState::Changed))
    {
        return found;
    }
    Check::Changed {
        field: "(the whole resource)".into(),
        current: "not found".into(),
        wanted: format!("present ({})", op.find_by),
        secret: false,
        observed: Known::default(),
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    pub operation: String,
    pub dependency: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunReport {
    pub outcome: Outcome,
    pub manual: Vec<String>,
    pub skipped: Vec<Skipped>,
}

/// Runs `f` with a time limit. On timeout returns the thread still running.
pub(crate) fn timed<T: Send + 'static>(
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
    choose: &'a mut dyn FnMut(&Drift) -> Choice,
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

    fn apply(
        &mut self,
        op: &'static Operation,
        action: impl FnOnce(&dyn Runner) -> Apply + Send + 'static,
    ) -> Result<Apply, ()> {
        let runner = Arc::clone(&self.runner);
        match timed(self.timing(op).apply, move || action(runner.as_ref())) {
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
        let keep = if matches!(reason, Stop::Changed { .. }) {
            OpState::Changed
        } else {
            match self.state.operation(op.id)?.map(|r| r.state) {
                Some(s @ (OpState::Done | OpState::Applying | OpState::Changed)) => s,
                _ => OpState::Failed,
            }
        };
        self.state
            .set_operation(op.id, keep, None, None, Some(&message))?;
        Ok(Outcome::Stopped {
            operation: op.id.to_owned(),
            reason,
        })
    }

    /// Turns a final check into the operation's result.
    fn finish(
        &mut self,
        op: &'static Operation,
        c: Check,
        ask: bool,
    ) -> Result<Option<Outcome>, StateError> {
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
                observed,
            } => {
                let (current, wanted) = if secret {
                    ("<secret>".to_owned(), "<secret>".to_owned())
                } else {
                    ((self.redact)(&current), (self.redact)(&wanted))
                };
                let drift = Drift {
                    operation: op.id,
                    field: (self.redact)(&field),
                    current,
                    wanted,
                    overwrite_supported: self.runner.supports_overwrite(op),
                    seen: seen(&observed),
                };
                let stopped = self.stop(
                    op,
                    Stop::Changed {
                        field: drift.field.clone(),
                        current: drift.current.clone(),
                        wanted: drift.wanted.clone(),
                    },
                )?;
                match if ask {
                    (self.choose)(&drift)
                } else {
                    Choice::Stop
                } {
                    Choice::Keep => {
                        self.state.set_manual(op.id, true)?;
                        Ok(None)
                    }
                    Choice::Overwrite if drift.overwrite_supported => self.overwrite(op, observed),
                    Choice::Overwrite => self
                        .stop(op, Stop::ApplyFailed(OVERWRITE_UNSUPPORTED.into()))
                        .map(Some),
                    Choice::Stop => Ok(Some(stopped)),
                }
            }
            Check::PlannedUpdate { observed, .. } if ask && self.runner.moves_forward(op) => {
                self.overwrite(op, observed)
            }
            Check::PlannedUpdate { field, .. } => {
                let field = (self.redact)(&field);
                self.stop(op, Stop::PlannedUpdate { field }).map(Some)
            }
            Check::CannotCheck(r) => {
                let r = (self.redact)(&r);
                self.stop(op, Stop::CannotCheck(r)).map(Some)
            }
            Check::Missing | Check::Incomplete => self
                .stop(
                    op,
                    Stop::ApplyFailed("applied, but the change cannot be found".into()),
                )
                .map(Some),
        }
    }

    /// Consent authorizes one attempt only. Keep `changed` until verified: a crash
    /// must not turn an overwrite into an ordinary create on the next run.
    fn overwrite(
        &mut self,
        op: &'static Operation,
        observed: Known,
    ) -> Result<Option<Outcome>, StateError> {
        let known = Known {
            resource_id: observed.resource_id.clone(),
            fingerprint: None,
        };
        let failure = match self.apply(op, move |r| r.overwrite(op, &observed)) {
            Ok(Apply::Refused(e)) => {
                return self
                    .stop(op, Stop::ApplyFailed((self.redact)(&e)))
                    .map(Some);
            }
            Ok(Apply::Interrupted) => {
                return Ok(Some(Outcome::Interrupted {
                    operation: op.id.into(),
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
            Ok(Apply::Ok) => None,
            Ok(Apply::Failed(e)) => Some((self.redact)(&e)),
            Err(()) => Some("overwriting did not finish in time".into()),
        };
        let after = self.settle(op, &known);
        if let Check::Correct { resource_id, .. } = &after
            && known.resource_id.is_some()
            && resource_id != &known.resource_id
        {
            let reason = Stop::ApplyFailed("the resource changed during overwrite".into());
            return self.stop(op, reason).map(Some);
        }
        if !matches!(after, Check::Correct { .. })
            && let Some(e) = failure
        {
            return self.stop(op, Stop::ApplyFailed(e)).map(Some);
        }
        self.finish(op, after, false)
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
        c = if_gone(c, was, op, self.runner.only_runs(op));
        if !matches!(c, Check::Missing | Check::Incomplete) {
            return self.finish(op, c, true);
        }

        // Completing a companion must not demote a done resource to applying:
        // after a crash that would authorize recreating a deleted resource.
        let incomplete = c == Check::Incomplete;
        for attempt in 0..2 {
            if !incomplete {
                self.state
                    .set_operation(op.id, OpState::Applying, None, None, None)?;
            }
            match self.apply(op, move |r| {
                if incomplete {
                    r.complete(op)
                } else {
                    r.apply(op)
                }
            }) {
                Err(()) => {
                    let after = self.settle(op, &known);
                    if after != Check::Missing {
                        return self.finish(op, after, true);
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
                Ok(Apply::Refused(e)) => {
                    return self
                        .stop(op, Stop::ApplyFailed((self.redact)(&e)))
                        .map(Some);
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
                    return self.finish(op, after, true);
                }
                Ok(Apply::Failed(e)) => {
                    let after = self.settle(op, &known);
                    if after != Check::Missing {
                        return self.finish(op, after, true);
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

    fn run_plan(&mut self, plan: &[&'static Operation]) -> Result<RunReport, StateError> {
        let included: HashSet<&str> = plan.iter().map(|op| op.id).collect();
        let mut done = HashSet::new();
        let mut blocked = HashSet::new();
        let mut manual = Vec::new();
        let mut skipped = Vec::new();
        let mut outcome = Outcome::Completed;
        let records = self.state.operations()?;
        // Done before and only skipped now, because an app it needs is off: that order was
        // kept already.
        let was_done: HashSet<&str> = records
            .iter()
            .filter(|(_, r)| r.state == OpState::Done)
            .map(|(id, _)| id.as_str())
            .collect();
        for op in plan {
            if self
                .state
                .operation(op.id)?
                .is_some_and(|r| r.state == OpState::Manual)
            {
                blocked.insert(op.id);
                manual.push(op.id.into());
                continue;
            }
            let dependencies: Vec<&str> = op
                .depends_on
                .iter()
                .chain(
                    op.after
                        .iter()
                        .filter(|d| included.contains(**d))
                        .filter(|d| !(blocked.contains(**d) && was_done.contains(**d))),
                )
                .copied()
                .collect();
            if let Some(d) = dependencies.iter().find(|d| blocked.contains(**d)) {
                blocked.insert(op.id);
                skipped.push(Skipped {
                    operation: op.id.into(),
                    dependency: (*d).into(),
                });
                continue;
            }
            // After a stop, keep following manual dependencies for the report only.
            if outcome != Outcome::Completed {
                continue;
            }
            if let Some(d) = dependencies.iter().find(|d| !done.contains(**d)) {
                outcome = self.stop(op, Stop::DependencyNotDone((*d).into()))?;
                continue;
            }
            if let Some(o) = self.run_operation(op)? {
                outcome = o;
                continue;
            }
            if self
                .state
                .operation(op.id)?
                .is_some_and(|r| r.state == OpState::Manual)
            {
                blocked.insert(op.id);
                manual.push(op.id.into());
            } else {
                done.insert(op.id);
            }
        }
        Ok(RunReport {
            outcome,
            manual,
            skipped,
        })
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
    run_with_choices(plan, runner, state, timing, redact, &mut |_| Choice::Stop).map(|r| r.outcome)
}

/// Runs a plan with explicit drift decisions. Non-interactive callers must choose Stop.
pub fn run_with_choices(
    plan: &[&'static Operation],
    runner: Arc<dyn Runner>,
    state: &mut State,
    timing: Timing,
    redact: &dyn Fn(&str) -> String,
    choose: &mut dyn FnMut(&Drift) -> Choice,
) -> Result<RunReport, StateError> {
    state.register_operations(&plan.iter().map(|op| op.id).collect::<Vec<_>>())?;
    let run_id = state.start_run("install")?;
    let mut engine = Engine {
        runner,
        state,
        defaults: timing,
        redact,
        choose,
        stragglers: Vec::new(),
    };
    let result = engine.run_plan(plan);
    for h in engine.stragglers.drain(..) {
        let _ = h.join();
    }
    let report = result?;
    if !matches!(report.outcome, Outcome::Interrupted { .. }) {
        let result = redact(&format!("{report:?}"));
        engine.state.end_run(run_id, &result)?;
    }
    Ok(report)
}
