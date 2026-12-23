//! Engine tests against a double that plays the apps and can fail anywhere
//! (spec: state-and-steps, acceptance criteria).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use odiseus::adapters::Operation;
use odiseus::engine::{
    Apply, Check, Choice, Drift, Known, Outcome, RunReport, Runner, Stop, Timing, run,
    run_with_choices,
};
use odiseus::plan::plan;
use odiseus::state::{OpState, State};

const WANTED: &str = "wanted";
const SECRET: &str = "s3cr3t-value-0123456789";

#[derive(Default)]
struct Apps {
    /// op id -> (resource id, value of its owned field, checks before it becomes visible)
    resources: HashMap<String, (String, String, u32)>,
    creations: HashMap<String, u32>,
    next_id: u32,
    interrupt_before: Option<String>,
    interrupt_after: Option<String>,
    timeout_after_create: Option<String>,
    fail_once: Option<String>,
    fail_times: u32,
    restart_fail: Option<String>,
    hidden_for: Option<(String, u32)>,
    hang_check: Option<String>,
    checks: HashMap<String, u32>,
    overwrites: HashMap<String, u32>,
    overwrite_enabled: bool,
    overwrite_no_change: bool,
    overwrite_result: Option<Apply>,
    overwrite_delay: Option<Duration>,
    overwrite_known: Option<Known>,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<Apps>>);

impl Fake {
    fn with<R>(&self, f: impl FnOnce(&mut Apps) -> R) -> R {
        f(&mut self.0.lock().unwrap())
    }
    fn create(a: &mut Apps, id: &str) {
        a.next_id += 1;
        let hidden = match &a.hidden_for {
            Some((op, n)) if op == id => *n,
            _ => 0,
        };
        a.resources
            .insert(id.into(), (a.next_id.to_string(), WANTED.into(), hidden));
        *a.creations.entry(id.into()).or_default() += 1;
    }
}

impl Runner for Fake {
    fn check(&self, op: &'static Operation, known: &Known) -> Check {
        self.with(|a| *a.checks.entry(op.id.into()).or_default() += 1);
        if self.with(|a| a.hang_check.as_deref() == Some(op.id)) {
            std::thread::sleep(Duration::from_secs(1));
        }
        self.with(|a| match a.resources.get_mut(op.id) {
            None => Check::Missing,
            Some((_, _, hidden)) if *hidden > 0 => {
                *hidden -= 1;
                Check::Missing
            }
            Some((rid, value, _)) if value == WANTED => Check::Correct {
                resource_id: Some(rid.clone()),
                fingerprint: value.clone(),
            },
            Some((_, value, _)) if known.fingerprint.as_deref() == Some(value.as_str()) => {
                Check::PlannedUpdate {
                    field: "path".into(),
                    observed: Known::default(),
                }
            }
            Some((rid, value, _)) => Check::Changed {
                field: "password".into(),
                current: value.clone(),
                wanted: WANTED.into(),
                secret: op.id.contains("download_client"),
                observed: Known {
                    resource_id: Some(rid.clone()),
                    fingerprint: Some(value.clone()),
                },
            },
        })
    }

    fn only_runs(&self, op: &'static Operation) -> bool {
        op.id.ends_with(".start")
    }

    fn apply(&self, op: &'static Operation) -> Apply {
        let mut a = self.0.lock().unwrap();
        if a.interrupt_before.as_deref() == Some(op.id) {
            a.interrupt_before = None;
            return Apply::Interrupted;
        }
        if a.fail_once.as_deref() == Some(op.id) {
            if a.fail_times <= 1 {
                a.fail_once = None;
            }
            a.fail_times = a.fail_times.saturating_sub(1);
            return Apply::Failed(format!("server said no to {SECRET}"));
        }
        Fake::create(&mut a, op.id);
        if a.restart_fail.as_deref() == Some(op.id) {
            return Apply::RestartFailed("container exited".into());
        }
        if a.interrupt_after.as_deref() == Some(op.id) {
            a.interrupt_after = None;
            return Apply::Interrupted;
        }
        if a.timeout_after_create.as_deref() == Some(op.id) {
            a.timeout_after_create = None;
            drop(a);
            std::thread::sleep(Duration::from_secs(1));
            return Apply::Ok;
        }
        Apply::Ok
    }

    fn supports_overwrite(&self, _op: &'static Operation) -> bool {
        self.with(|a| a.overwrite_enabled)
    }

    fn overwrite(&self, op: &'static Operation, known: &Known) -> Apply {
        let (result, delay) = self.with(|a| {
            *a.overwrites.entry(op.id.into()).or_default() += 1;
            a.overwrite_known = Some(known.clone());
            if !a.overwrite_no_change {
                if let Some((_, value, _)) = a.resources.get_mut(op.id) {
                    *value = WANTED.into();
                } else {
                    return (Apply::Failed("resource missing".into()), None);
                }
            }
            (
                a.overwrite_result.clone().unwrap_or(Apply::Ok),
                a.overwrite_delay,
            )
        });
        if let Some(delay) = delay {
            std::thread::sleep(delay);
        }
        result
    }
}

fn timing() -> Timing {
    Timing {
        check: Duration::from_millis(200),
        apply: Duration::from_millis(300),
        settle: Duration::from_millis(300),
        retry_for: Duration::from_millis(300),
        pause: Duration::from_millis(20),
    }
}

fn ops() -> Vec<&'static Operation> {
    // Leak once per test: plans hold &'static operations already; the package itself is local.
    let pkg = odiseus::package::check(include_str!("../packages/multimedia/package.toml")).unwrap();
    plan(&pkg)
}

fn redact(s: &str) -> String {
    s.replace(SECRET, "<secret>")
}

fn go(fake: &Fake, state: &mut State) -> Outcome {
    let runner: Arc<dyn Runner> = Arc::new(fake.clone());
    run(&ops(), runner, state, timing(), &redact).unwrap()
}

fn db() -> (tempfile::TempDir, State) {
    let dir = tempfile::tempdir().unwrap();
    let lock = odiseus::lock::acquire(&dir.path().join("lock")).unwrap();
    let s = State::open(&dir.path().join("odiseus.db"), &lock).unwrap();
    (dir, s)
}

fn assert_all_done_once(fake: &Fake, state: &State) {
    for op in ops() {
        assert_eq!(
            state.operation(op.id).unwrap().map(|r| r.state),
            Some(OpState::Done),
            "{} not done",
            op.id
        );
        let n = fake.with(|a| a.creations.get(op.id).copied().unwrap_or(0));
        assert_eq!(n, 1, "{} created {n} times", op.id);
    }
}

#[test]
fn clean_run_completes_and_records_everything() {
    let (_d, mut s) = db();
    let fake = Fake::default();
    assert_eq!(go(&fake, &mut s), Outcome::Completed);
    assert_all_done_once(&fake, &s);
    let r = s.operation("sonarr.root_folder").unwrap().unwrap();
    assert!(r.resource_id.is_some());
    assert_eq!(r.fingerprint.as_deref(), Some(WANTED));
}

#[test]
fn second_run_changes_nothing() {
    let (_d, mut s) = db();
    let fake = Fake::default();
    go(&fake, &mut s);
    assert_eq!(go(&fake, &mut s), Outcome::Completed);
    assert_all_done_once(&fake, &s);
}

#[test]
fn cut_before_any_operation_then_rerun() {
    for op in ops() {
        let (_d, mut s) = db();
        let fake = Fake::default();
        fake.with(|a| a.interrupt_before = Some(op.id.into()));
        assert!(matches!(go(&fake, &mut s), Outcome::Interrupted { .. }));
        assert_eq!(
            go(&fake, &mut s),
            Outcome::Completed,
            "after cut before {}",
            op.id
        );
        assert_all_done_once(&fake, &s);
    }
}

#[test]
fn cut_after_any_operation_took_effect_then_rerun() {
    for op in ops() {
        let (_d, mut s) = db();
        let fake = Fake::default();
        fake.with(|a| a.interrupt_after = Some(op.id.into()));
        assert!(matches!(go(&fake, &mut s), Outcome::Interrupted { .. }));
        assert_eq!(
            s.operation(op.id).unwrap().unwrap().state,
            OpState::Applying
        );
        assert_eq!(
            go(&fake, &mut s),
            Outcome::Completed,
            "after cut after {}",
            op.id
        );
        assert_all_done_once(&fake, &s);
    }
}

#[test]
fn timeout_after_creating_does_not_create_twice() {
    let (_d, mut s) = db();
    let fake = Fake::default();
    fake.with(|a| a.timeout_after_create = Some("sonarr.download_client.qbittorrent".into()));
    assert_eq!(go(&fake, &mut s), Outcome::Completed);
    assert_all_done_once(&fake, &s);
}

#[test]
fn late_appearing_resource_is_adopted() {
    let (_d, mut s) = db();
    let fake = Fake::default();
    fake.with(|a| a.hidden_for = Some(("jellyfin.library.movies".into(), 3)));
    assert_eq!(go(&fake, &mut s), Outcome::Completed);
    assert_all_done_once(&fake, &s);
}

#[test]
fn a_failed_apply_that_did_nothing_is_retried_once() {
    let (_d, mut s) = db();
    let fake = Fake::default();
    fake.with(|a| a.fail_once = Some("bazarr.connect.sonarr".into()));
    assert_eq!(go(&fake, &mut s), Outcome::Completed);
    assert_all_done_once(&fake, &s);
}

#[test]
fn resource_removed_by_the_user_is_not_recreated() {
    let (_d, mut s) = db();
    let fake = Fake::default();
    go(&fake, &mut s);
    fake.with(|a| a.resources.remove("prowlarr.application.radarr"));
    match go(&fake, &mut s) {
        Outcome::Stopped {
            operation,
            reason: Stop::Changed { field, .. },
        } => {
            assert_eq!(operation, "prowlarr.application.radarr");
            assert_eq!(field, "(the whole resource)");
        }
        other => panic!("expected a stop, got {other:?}"),
    }
    assert_eq!(fake.with(|a| a.creations["prowlarr.application.radarr"]), 1);
    // And it keeps refusing on the next run too.
    assert!(matches!(go(&fake, &mut s), Outcome::Stopped { .. }));
    assert_eq!(fake.with(|a| a.creations["prowlarr.application.radarr"]), 1);
}

#[test]
fn an_app_that_stopped_is_started_again_without_asking() {
    let (_d, mut s) = db();
    let fake = Fake::default();
    go(&fake, &mut s);
    fake.with(|a| a.resources.remove("radarr.start"));
    assert_eq!(go(&fake, &mut s), Outcome::Completed);
    assert_eq!(fake.with(|a| a.creations["radarr.start"]), 2);
    // Another image or settings is still a question.
    fake.with(|a| a.resources.get_mut("radarr.start").unwrap().1 = "mine".into());
    assert!(matches!(go(&fake, &mut s), Outcome::Stopped { .. }));
    assert_eq!(fake.with(|a| a.creations["radarr.start"]), 2);
}

#[test]
fn failed_restart_is_a_failure_even_if_the_change_is_there() {
    let (_d, mut s) = db();
    let fake = Fake::default();
    fake.with(|a| a.restart_fail = Some("qbittorrent.config".into()));
    assert!(matches!(
        go(&fake, &mut s),
        Outcome::Stopped {
            reason: Stop::ApplyFailed(_),
            ..
        }
    ));
    assert_ne!(
        s.operation("qbittorrent.config").unwrap().unwrap().state,
        OpState::Done
    );
}

#[test]
fn changed_field_stops_the_run_and_redacts_secrets() {
    let (_d, mut s) = db();
    let fake = Fake::default();
    go(&fake, &mut s);
    let id = "radarr.download_client.qbittorrent";
    fake.with(|a| a.resources.get_mut(id).unwrap().1 = "user-password".into());
    match go(&fake, &mut s) {
        Outcome::Stopped {
            operation,
            reason:
                Stop::Changed {
                    field,
                    current,
                    wanted,
                },
        } => {
            assert_eq!(operation, id);
            assert_eq!(field, "password");
            assert_eq!(current, "<secret>");
            assert_eq!(wanted, "<secret>");
        }
        other => panic!("expected a stop, got {other:?}"),
    }
    assert!(!s.dump().unwrap().contains("user-password"));
}

#[test]
fn old_fingerprint_is_a_planned_update() {
    let (_d, mut s) = db();
    let fake = Fake::default();
    go(&fake, &mut s);
    // Pretend the previous Odiseus stored "old" and the app still has it.
    let id = "sonarr.root_folder";
    s.set_operation(id, OpState::Done, None, Some("old"), None)
        .unwrap();
    fake.with(|a| a.resources.get_mut(id).unwrap().1 = "old".into());
    assert!(matches!(
        go(&fake, &mut s),
        Outcome::Stopped {
            reason: Stop::PlannedUpdate { .. },
            ..
        }
    ));
}

#[test]
fn hanging_check_fails_within_its_limits() {
    let (_d, mut s) = db();
    let fake = Fake::default();
    // The first operation of the plan, so nothing before it was created.
    fake.with(|a| a.hang_check = Some(ops()[0].id.into()));
    let start = Instant::now();
    let outcome = go(&fake, &mut s);
    assert!(matches!(
        outcome,
        Outcome::Stopped {
            reason: Stop::CannotCheck(_),
            ..
        }
    ));
    assert!(
        start.elapsed() < Duration::from_secs(3),
        "{:?}",
        start.elapsed()
    );
    // Nothing after the failed operation was attempted.
    assert!(fake.with(|a| a.creations.is_empty()));
}

#[test]
fn secrets_never_reach_the_state() {
    let (_d, mut s) = db();
    let fake = Fake::default();
    // Fails twice in a row so the error (which contains the secret) is recorded.
    fake.with(|a| {
        a.fail_once = Some("seerr.folders".into());
        a.fail_times = 2;
    });
    assert!(matches!(
        go(&fake, &mut s),
        Outcome::Stopped {
            reason: Stop::ApplyFailed(_),
            ..
        }
    ));
    let err = s
        .operation("seerr.folders")
        .unwrap()
        .unwrap()
        .last_error
        .unwrap();
    assert!(err.contains("<secret>"), "{err}");
    let dump = s.dump().unwrap();
    assert!(!dump.contains(SECRET), "{dump}");
}

// Small graph: a -> b -> c, plus independent d. c uses an optional `after` edge.
const BASE_OP: Operation = Operation {
    id: "test.a",
    depends_on: &[],
    after: &[],
    needs_stopped: false,
    owned_fields: &["value"],
    find_by: "marker",
};

static DRIFT_OPS: [Operation; 4] = [
    BASE_OP,
    Operation {
        id: "test.b",
        depends_on: &["test.a"],
        ..BASE_OP
    },
    Operation {
        id: "test.c",
        after: &["test.b", "not.included"],
        ..BASE_OP
    },
    Operation {
        id: "test.d",
        ..BASE_OP
    },
];

fn drift_run(
    fake: &Fake,
    state: &mut State,
    choose: &mut dyn FnMut(&Drift) -> Choice,
) -> RunReport {
    run_with_choices(
        &DRIFT_OPS.iter().collect::<Vec<_>>(),
        Arc::new(fake.clone()),
        state,
        timing(),
        &redact,
        choose,
    )
    .unwrap()
}

fn changed_resource(fake: &Fake, state: &mut State) {
    fake.with(|a| {
        Fake::create(a, "test.a");
        a.resources.get_mut("test.a").unwrap().1 = "user value".into();
        a.overwrite_enabled = true;
    });
    state
        .set_operation("test.a", OpState::Done, Some("1"), Some(WANTED), None)
        .unwrap();
}

#[test]
fn keep_skips_transitive_dependents_and_continues_independent_work() {
    let (_d, mut state) = db();
    let fake = Fake::default();
    changed_resource(&fake, &mut state);
    let mut prompts = Vec::new();
    let report = drift_run(&fake, &mut state, &mut |drift| {
        prompts.push(drift.clone());
        Choice::Keep
    });
    assert_eq!(report.outcome, Outcome::Completed);
    assert_eq!(report.manual, ["test.a"]);
    assert_eq!(
        report
            .skipped
            .iter()
            .map(|s| s.operation.as_str())
            .collect::<Vec<_>>(),
        ["test.b", "test.c"]
    );
    assert_eq!(prompts.len(), 1);
    assert_eq!(prompts[0].current, "user value");
    assert_eq!(prompts[0].wanted, WANTED);
    assert_eq!(
        state.operation("test.a").unwrap().unwrap().state,
        OpState::Manual
    );
    assert_eq!(
        state.operation("test.b").unwrap().unwrap().state,
        OpState::Pending
    );
    assert_eq!(
        state.operation("test.d").unwrap().unwrap().state,
        OpState::Done
    );
    assert_eq!(state.operations().unwrap().len(), 4);
    fake.with(|a| {
        assert_eq!(a.checks["test.a"], 1);
        assert!(!a.checks.contains_key("test.b"));
        assert!(!a.checks.contains_key("test.c"));
        assert_eq!(a.creations["test.d"], 1);
        assert!(a.overwrites.is_empty());
    });
    let again = drift_run(&fake, &mut state, &mut |_| panic!("manual must not prompt"));
    assert_eq!(again, report);
    assert_eq!(fake.with(|a| a.checks["test.a"]), 1);
    state.set_manual("test.a", false).unwrap();
    assert!(matches!(
        drift_run(&fake, &mut state, &mut |_| Choice::Stop).outcome,
        Outcome::Stopped { .. }
    ));
}

#[test]
fn manual_operations_are_reported_even_after_an_earlier_stop() {
    let (_d, mut state) = db();
    let fake = Fake::default();
    changed_resource(&fake, &mut state);
    state
        .register_operations(&["test.d", "another.package"])
        .unwrap();
    state.set_manual("test.d", true).unwrap();
    state.set_manual("another.package", true).unwrap();
    let report = drift_run(&fake, &mut state, &mut |_| Choice::Stop);
    assert!(matches!(report.outcome, Outcome::Stopped { .. }));
    assert_eq!(report.manual, ["test.d"]);
    assert!(!fake.with(|a| a.checks.contains_key("test.d")));
}

#[test]
fn a_stop_still_reports_later_dependents_of_manual_steps() {
    let (_d, mut state) = db();
    let fake = Fake::default();
    state.register_operations(&["test.a"]).unwrap();
    state.set_manual("test.a", true).unwrap();
    fake.with(|a| a.restart_fail = Some("test.d".into()));
    let [a, b, c, d] = &DRIFT_OPS;
    let report = run_with_choices(
        &[a, d, b, c],
        Arc::new(fake.clone()),
        &mut state,
        timing(),
        &redact,
        &mut |_| panic!("unexpected prompt"),
    )
    .unwrap();
    let Outcome::Stopped { operation, .. } = report.outcome else {
        panic!("expected a stop");
    };
    assert_eq!(operation, d.id);
    assert_eq!(report.manual, [a.id]);
    assert_eq!(report.skipped.len(), 2);
    assert_eq!(report.skipped[0].operation, b.id);
    assert_eq!(report.skipped[1].operation, c.id);
    assert_eq!(report.skipped[1].dependency, b.id);
    assert_eq!(fake.with(|a| a.checks.len()), 1);
}

#[test]
fn unrelated_manual_steps_do_not_make_a_completed_plan_partial() {
    let (_d, mut state) = db();
    state.register_operations(&["another.package"]).unwrap();
    state.set_manual("another.package", true).unwrap();
    let report = drift_run(&Fake::default(), &mut state, &mut |_| Choice::Stop);
    assert_eq!(report.outcome, Outcome::Completed);
    assert!(report.manual.is_empty());
    assert!(report.skipped.is_empty());
}

#[test]
fn overwrite_preserves_identity_and_verifies_before_continuing() {
    let (_d, mut state) = db();
    let fake = Fake::default();
    changed_resource(&fake, &mut state);
    // The marker found id 1, but the last successful run recorded a stale id.
    state
        .set_operation("test.a", OpState::Done, Some("99"), Some(WANTED), None)
        .unwrap();
    let report = drift_run(&fake, &mut state, &mut |_| Choice::Overwrite);
    assert_eq!(report.outcome, Outcome::Completed);
    let record = state.operation("test.a").unwrap().unwrap();
    assert_eq!(record.state, OpState::Done);
    assert_eq!(record.resource_id.as_deref(), Some("1"));
    assert_eq!(record.fingerprint.as_deref(), Some(WANTED));
    assert!(record.last_error.is_none());
    fake.with(|a| {
        assert_eq!(a.checks["test.a"], 2);
        assert_eq!(a.creations["test.a"], 1);
        assert_eq!(a.overwrites["test.a"], 1);
        let observed = a.overwrite_known.as_ref().unwrap();
        assert_eq!(observed.resource_id.as_deref(), Some("1"));
        assert_eq!(observed.fingerprint.as_deref(), Some("user value"));
    });
}

#[test]
fn unsuccessful_overwrite_is_not_retried_or_granted_consent_on_rerun() {
    for result in [
        Apply::Ok,
        Apply::Failed(format!("rejected {SECRET}")),
        Apply::Interrupted,
        Apply::RestartFailed(format!("restart {SECRET}")),
    ] {
        let (_d, mut state) = db();
        let fake = Fake::default();
        changed_resource(&fake, &mut state);
        fake.with(|a| {
            a.overwrite_result = Some(result.clone());
            a.overwrite_no_change = true;
        });
        let mut prompts = 0;
        let report = drift_run(&fake, &mut state, &mut |_| {
            prompts += 1;
            Choice::Overwrite
        });
        assert_ne!(report.outcome, Outcome::Completed);
        assert_eq!(prompts, 1);
        assert_eq!(
            state.operation("test.a").unwrap().unwrap().state,
            OpState::Changed
        );
        // Even a missing resource on rerun must not enter the ordinary create path.
        fake.with(|a| a.resources.remove("test.a"));
        let next = drift_run(&fake, &mut state, &mut |_| Choice::Stop);
        assert!(matches!(
            next.outcome,
            Outcome::Stopped {
                reason: Stop::Changed { .. },
                ..
            }
        ));
        assert_eq!(fake.with(|a| a.overwrites["test.a"]), 1);
        assert_eq!(fake.with(|a| a.creations["test.a"]), 1);
        assert!(!state.dump().unwrap().contains(SECRET));
    }
}

#[test]
fn overwrite_timeout_settles_without_a_second_apply() {
    for changed in [false, true] {
        let (_d, mut state) = db();
        let fake = Fake::default();
        changed_resource(&fake, &mut state);
        fake.with(|a| {
            a.overwrite_delay = Some(Duration::from_millis(450));
            a.overwrite_no_change = !changed;
        });
        let report = drift_run(&fake, &mut state, &mut |_| Choice::Overwrite);
        assert_eq!(report.outcome == Outcome::Completed, changed);
        assert_eq!(fake.with(|a| a.overwrites["test.a"]), 1);
        assert_eq!(fake.with(|a| a.creations["test.a"]), 1);
    }
}

#[test]
fn unsupported_overwrite_never_calls_the_runner() {
    let (_d, mut state) = db();
    let fake = Fake::default();
    changed_resource(&fake, &mut state);
    fake.with(|a| a.overwrite_enabled = false);
    let report = drift_run(&fake, &mut state, &mut |drift| {
        assert!(!drift.overwrite_supported);
        Choice::Overwrite
    });
    assert!(
        matches!(report.outcome, Outcome::Stopped { reason: Stop::ApplyFailed(ref e), .. }
        if e.contains("not supported yet, keep or stop"))
    );
    assert!(fake.with(|a| a.overwrites.is_empty()));
    assert_eq!(fake.with(|a| a.creations.len()), 1);
}

#[test]
fn prompt_receives_only_redacted_values() {
    let (_d, mut state) = db();
    let fake = Fake::default();
    go(&fake, &mut state);
    let id = "radarr.download_client.qbittorrent";
    fake.with(|a| a.resources.get_mut(id).unwrap().1 = "unknown-user-secret".into());
    let mut prompts = 0;
    run_with_choices(
        &ops(),
        Arc::new(fake.clone()),
        &mut state,
        timing(),
        &redact,
        &mut |drift| {
            prompts += 1;
            assert_eq!(drift.operation, id);
            assert_eq!(drift.current, "<secret>");
            assert_eq!(drift.wanted, "<secret>");
            Choice::Keep
        },
    )
    .unwrap();
    assert_eq!(prompts, 1);
    assert!(!state.dump().unwrap().contains("unknown-user-secret"));
    state.set_manual(id, false).unwrap();
    fake.with(|a| a.resources.get_mut(id).unwrap().1 = WANTED.into());
    changed_resource(&fake, &mut state);
    fake.with(|a| a.resources.get_mut("test.a").unwrap().1 = SECRET.into());
    drift_run(&fake, &mut state, &mut |drift| {
        assert_eq!(drift.current, "<secret>");
        Choice::Stop
    });
    assert!(!state.dump().unwrap().contains(SECRET));
}
