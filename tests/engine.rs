//! Engine tests against a double that plays the apps and can fail anywhere
//! (spec: state-and-steps, acceptance criteria).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use odiseus::adapters::Operation;
use odiseus::engine::{Apply, Check, Known, Outcome, Runner, Stop, Timing, run};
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
                }
            }
            Some((_, value, _)) => Check::Changed {
                field: "password".into(),
                current: value.clone(),
                wanted: WANTED.into(),
                secret: op.id.contains("download_client"),
            },
        })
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
