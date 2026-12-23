//! Updates against a double that fails or is cut at every step
//! (spec: update-one-app, R1 to R9).

use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;

use odiseus::package::{self, Package};
use odiseus::state::{OpState, Stage, State, Update};
use odiseus::update::{Host, Outcome, Request, Verified, Version, prepare, run};

/// An app whose data remembers which version wrote it last.
struct Fake {
    steps: Cell<u32>,
    /// Fail at this step, or die just before or just after it.
    fail_at: Option<u32>,
    die_before: Option<u32>,
    die_after: Option<u32>,
    /// The new version starts but its checks never pass.
    new_is_broken: Cell<bool>,
    /// A Docker command of the killed run is still going.
    leftovers: Cell<bool>,
    log: RefCell<Vec<String>>,
    running: Cell<Option<Version>>,
    compose: Cell<Version>,
    data: RefCell<String>,
    copy: RefCell<Option<String>>,
    failed: RefCell<Option<String>>,
    forgotten: RefCell<Vec<i64>>,
}

impl Fake {
    fn new() -> Self {
        Fake {
            steps: Cell::new(0),
            fail_at: None,
            die_before: None,
            die_after: None,
            new_is_broken: Cell::new(false),
            leftovers: Cell::new(false),
            log: RefCell::default(),
            running: Cell::new(Some(Version::Old)),
            compose: Cell::new(Version::Old),
            data: RefCell::new("old data".into()),
            copy: RefCell::default(),
            failed: RefCell::default(),
            forgotten: RefCell::default(),
        }
    }

    fn step(&self, name: &str, act: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        let n = self.steps.get() + 1;
        self.steps.set(n);
        self.log.borrow_mut().push(name.into());
        assert_ne!(self.die_before, Some(n), "cut before");
        if self.fail_at == Some(n) {
            return Err(format!("{name} failed"));
        }
        let r = act();
        assert_ne!(self.die_after, Some(n), "cut after");
        r
    }

    /// The next run of Odiseus, with nothing going wrong.
    fn healthy(&mut self) {
        (self.fail_at, self.die_before, self.die_after) = (None, None, None);
        self.steps.set(0);
        self.log.borrow_mut().clear();
    }

    fn assert_old(&self) {
        assert_eq!(self.running.get(), Some(Version::Old));
        assert_eq!(self.compose.get(), Version::Old);
        assert_eq!(*self.data.borrow(), "old data");
    }

    fn assert_new(&self) {
        assert_eq!(self.running.get(), Some(Version::New));
        assert_eq!(*self.data.borrow(), "new data");
        assert_eq!(self.copy.borrow().as_deref(), Some("old data"));
    }
}

impl Host for Fake {
    fn verify(
        &self,
        _state: &State,
        version: Version,
        _patience: Option<Duration>,
    ) -> Result<Vec<Verified>, String> {
        self.step("verify", || {
            if self.running.get() != Some(version) {
                return Err("not running".into());
            }
            if version == Version::New && self.new_is_broken.get() {
                return Err("never answers".into());
            }
            Ok(())
        })?;
        Ok(vec![Verified {
            operation: "radarr.start",
            resource_id: None,
            fingerprint: format!("{version:?}"),
        }])
    }
    fn before_resuming(&self, _state: &State, _update: &Update) -> Result<(), String> {
        match self.leftovers.get() {
            true => Err("still going".into()),
            false => Ok(()),
        }
    }
    fn check_copy(&self) -> Result<(), String> {
        self.step("space", || Ok(()))
    }
    fn pull(&self) -> Result<(), String> {
        self.step("pull", || {
            assert!(self.running.get().is_some(), "pull with the app running");
            Ok(())
        })
    }
    fn stop(&self) -> Result<(), String> {
        self.step("stop", || {
            self.running.set(None);
            Ok(())
        })
    }
    fn backup(&self, _id: i64) -> Result<(), String> {
        self.step("backup", || {
            assert_eq!(self.running.get(), None, "copy only a stopped app");
            assert_eq!(*self.data.borrow(), "old data", "never copy new data");
            *self.copy.borrow_mut() = Some(self.data.borrow().clone());
            Ok(())
        })
    }
    fn restore(&self, _id: i64) -> Result<(), String> {
        self.step("restore", || {
            assert_eq!(self.running.get(), None);
            let copy = self.copy.borrow().clone().ok_or("no copy")?;
            if self.failed.borrow().is_none() {
                *self.failed.borrow_mut() = Some(self.data.replace(copy));
            }
            Ok(())
        })
    }
    fn write_compose(&self, version: Version) -> Result<(), String> {
        self.step("compose", || {
            self.compose.set(version);
            Ok(())
        })
    }
    fn start(&self, version: Version) -> Result<(), String> {
        self.step("start", || {
            if self.compose.get() != version {
                return Err("the compose files say another version".into());
            }
            self.running.set(Some(self.compose.get()));
            if self.compose.get() == Version::New {
                assert!(self.copy.borrow().is_some(), "started without a copy");
                *self.data.borrow_mut() = "new data".into();
            }
            Ok(())
        })
    }
    fn forget(&self, ids: &[i64]) -> Result<(), String> {
        self.forgotten.borrow_mut().extend(ids);
        Ok(())
    }
    fn say(&self, _what: &str) {}
}

fn request() -> Request {
    Request {
        service: "radarr".into(),
        package: "multimedia".into(),
        package_version: "0.2.0".into(),
        old_image: "r:1@sha256:a".into(),
        new_image: "r:2@sha256:b".into(),
    }
}

fn state() -> (tempfile::TempDir, State) {
    let dir = tempfile::tempdir().unwrap();
    let lock = odiseus::lock::acquire(&dir.path().join("lock")).unwrap();
    let mut s = State::open(&dir.path().join("odiseus.db"), &lock).unwrap();
    s.add_service_use("multimedia", "0.1.0", "radarr", "radarr", "r:1@sha256:a")
        .unwrap();
    s.set_operation("radarr.start", OpState::Done, None, Some("Old"), None)
        .unwrap();
    (dir, s)
}

/// (image, package version, fingerprint) as recorded.
fn recorded(s: &State) -> (String, String, String) {
    (
        s.service_image("radarr").unwrap().unwrap(),
        s.package_version("multimedia").unwrap().unwrap(),
        s.operation("radarr.start")
            .unwrap()
            .unwrap()
            .fingerprint
            .unwrap(),
    )
}

fn old_record() -> (String, String, String) {
    ("r:1@sha256:a".into(), "0.1.0".into(), "Old".into())
}

fn new_record() -> (String, String, String) {
    ("r:2@sha256:b".into(), "0.2.0".into(), "New".into())
}

/// Runs an update that may be cut.
fn go(f: &Fake, s: &mut State, rollback: bool) -> Option<Outcome> {
    catch_unwind(AssertUnwindSafe(|| {
        run(f, s, &request(), rollback).unwrap()
    }))
    .ok()
}

#[test]
fn a_good_update_copies_before_switching_and_records_the_result() {
    let (_d, mut s) = state();
    let f = Fake::new();
    let Some(Outcome::Updated { id }) = go(&f, &mut s, false) else {
        panic!("not updated");
    };
    assert_eq!(
        f.log.borrow().join(" "),
        "verify space pull stop backup compose start verify"
    );
    f.assert_new();
    assert_eq!(recorded(&s), new_record());
    assert!(f.forgotten.borrow().is_empty(), "keeps its own copy");
    assert_eq!(id, 1);
}

#[test]
fn a_failure_at_any_step_leaves_the_old_app_working() {
    for n in 1..=8 {
        let (_d, mut s) = state();
        let mut f = Fake::new();
        f.fail_at = Some(n);
        let outcome = go(&f, &mut s, false).unwrap();
        match n {
            1..=3 => {
                assert!(matches!(outcome, Outcome::NotStarted(_)), "{n}");
                assert!(!f.log.borrow().contains(&"stop".to_owned()));
            }
            4..=5 => assert!(matches!(outcome, Outcome::Cancelled(_)), "{n}"),
            _ => assert!(matches!(outcome, Outcome::RolledBack { .. }), "{n}"),
        }
        f.assert_old();
        assert_eq!(recorded(&s), old_record(), "{n}");
        assert_eq!(s.unfinished_update().unwrap(), None, "{n}");
    }
}

#[test]
fn going_back_keeps_what_the_new_version_left() {
    let (_d, mut s) = state();
    let f = Fake::new();
    f.new_is_broken.set(true);
    let outcome = go(&f, &mut s, false);
    assert!(matches!(outcome, Some(Outcome::RolledBack { .. })));
    f.assert_old();
    assert_eq!(f.failed.borrow().as_deref(), Some("new data"));
    // The next good update deletes the copies of the failed one.
    f.new_is_broken.set(false);
    let outcome = go(&f, &mut s, false);
    assert_eq!(outcome, Some(Outcome::Updated { id: 2 }));
    assert_eq!(*f.forgotten.borrow(), [1]);
}

#[test]
fn a_cut_at_any_step_of_a_good_update_is_finished_by_running_again() {
    for after in [false, true] {
        for n in 1..=8 {
            let (_d, mut s) = state();
            let mut f = Fake::new();
            if after {
                f.die_after = Some(n);
            } else {
                f.die_before = Some(n);
            }
            assert_eq!(go(&f, &mut s, false), None, "{n} must be cut");
            assert_eq!(recorded(&s), old_record());
            f.healthy();
            let outcome = go(&f, &mut s, false);
            assert!(matches!(outcome, Some(Outcome::Updated { .. })), "{n}");
            f.assert_new();
            assert_eq!(recorded(&s), new_record());
        }
    }
}

#[test]
fn a_cut_at_any_step_of_going_back_is_finished_by_running_again() {
    // Steps 9 to 13: stop, restore, compose, start, verify.
    for after in [false, true] {
        for n in 9..=13 {
            let (_d, mut s) = state();
            let mut f = Fake::new();
            f.new_is_broken.set(true);
            if after {
                f.die_after = Some(n);
            } else {
                f.die_before = Some(n);
            }
            assert_eq!(go(&f, &mut s, false), None, "{n} must be cut");
            f.healthy();
            let outcome = go(&f, &mut s, false);
            let Some(Outcome::RolledBack { reason, .. }) = outcome else {
                panic!("{n}: {outcome:?}");
            };
            assert_eq!(reason, "never answers");
            f.assert_old();
            assert_eq!(f.failed.borrow().as_deref(), Some("new data"));
            assert_eq!(recorded(&s), old_record());
        }
    }
}

#[test]
fn a_failure_while_going_back_stays_open_and_can_be_repeated() {
    for n in 9..=13 {
        let (_d, mut s) = state();
        let mut f = Fake::new();
        f.new_is_broken.set(true);
        f.fail_at = Some(n);
        let outcome = go(&f, &mut s, false);
        assert!(matches!(outcome, Some(Outcome::Unfinished { .. })), "{n}");
        assert_eq!(f.copy.borrow().as_deref(), Some("old data"));
        f.healthy();
        let outcome = go(&f, &mut s, false);
        assert!(matches!(outcome, Some(Outcome::RolledBack { .. })), "{n}");
        f.assert_old();
    }
}

#[test]
fn a_resumed_update_never_goes_back_without_being_asked() {
    let (_d, mut s) = state();
    let mut f = Fake::new();
    f.die_after = Some(7); // The new version started and may have been used since.
    assert_eq!(go(&f, &mut s, false), None);
    f.healthy();
    f.new_is_broken.set(true);
    let outcome = go(&f, &mut s, false);
    assert!(matches!(outcome, Some(Outcome::NeedsDecision { .. })));
    assert_eq!(*f.data.borrow(), "new data");
    assert_eq!(
        s.unfinished_update().unwrap().unwrap().stage,
        Stage::Switching
    );
    let outcome = go(&f, &mut s, true);
    assert!(matches!(outcome, Some(Outcome::RolledBack { .. })));
    f.assert_old();
    assert_eq!(f.failed.borrow().as_deref(), Some("new data"));
}

#[test]
fn rollback_while_copying_only_starts_the_old_app() {
    let (_d, mut s) = state();
    let mut f = Fake::new();
    f.die_after = Some(4);
    assert_eq!(go(&f, &mut s, false), None);
    f.healthy();
    let outcome = go(&f, &mut s, true);
    assert!(matches!(outcome, Some(Outcome::Cancelled(_))));
    assert_eq!(f.log.borrow().join(" "), "stop start verify");
    f.assert_old();
}

#[test]
fn nothing_is_touched_while_the_killed_run_still_acts() {
    let (_d, mut s) = state();
    let mut f = Fake::new();
    f.die_after = Some(7);
    assert_eq!(go(&f, &mut s, false), None);
    f.healthy();
    f.leftovers.set(true);
    for rollback in [false, true] {
        let outcome = go(&f, &mut s, rollback);
        assert!(matches!(outcome, Some(Outcome::Unfinished { .. })));
    }
    assert!(f.log.borrow().is_empty());
    f.leftovers.set(false);
    let outcome = go(&f, &mut s, false);
    assert!(matches!(outcome, Some(Outcome::Updated { .. })));
}

#[test]
fn cancelling_never_starts_a_version_written_by_someone_else() {
    let (_d, mut s) = state();
    let mut f = Fake::new();
    f.die_after = Some(4);
    assert_eq!(go(&f, &mut s, false), None);
    f.healthy();
    f.compose.set(Version::New);
    let outcome = go(&f, &mut s, true);
    assert!(matches!(outcome, Some(Outcome::Unfinished { .. })));
    assert_eq!(f.running.get(), None);
    assert_eq!(*f.data.borrow(), "old data");
}

#[test]
fn another_update_or_a_lone_rollback_is_refused() {
    let (_d, mut s) = state();
    let mut f = Fake::new();
    assert!(matches!(go(&f, &mut s, true), Some(Outcome::NotStarted(_))));
    f.die_after = Some(5);
    assert_eq!(go(&f, &mut s, false), None);
    f.healthy();
    let mut other = request();
    other.new_image = "r:3@sha256:c".into();
    let outcome = run(&f, &mut s, &other, false).unwrap();
    let Outcome::NotStarted(why) = outcome else {
        panic!("{outcome:?}");
    };
    assert!(why.contains("did not finish"), "{why}");
    assert!(f.log.borrow().is_empty(), "nothing was touched");
}

// ---- R1: what may change between packages

fn installed() -> (tempfile::TempDir, State, Package) {
    let p = package::check(include_str!("../packages/multimedia/package.toml")).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let lock = odiseus::lock::acquire(&dir.path().join("lock")).unwrap();
    let mut s = State::open(&dir.path().join("odiseus.db"), &lock).unwrap();
    for v in &p.services {
        s.add_service_use("multimedia", "0.2.0", &v.name, &v.app, &v.image)
            .unwrap();
    }
    let ids: Vec<_> = odiseus::plan::plan(&p).iter().map(|o| o.id).collect();
    s.register_operations(&ids).unwrap();
    (dir, s, p)
}

fn newer(p: &Package, service: &str, image: &str) -> Package {
    let mut p = p.clone();
    p.version = "0.3.0".parse().unwrap();
    let s = p.services.iter_mut().find(|s| s.name == service).unwrap();
    s.image = image.into();
    p
}

const RADARR_NEW: &str = "lscr.io/linuxserver/radarr:99.0.0-ls1@sha256:1";

#[test]
fn prepare_accepts_one_newer_app_and_rebuilds_the_old_package() {
    let (_d, s, p) = installed();
    let new = newer(&p, "radarr", RADARR_NEW);
    let (request, old) = prepare(&s, &new, None, &new, "radarr").unwrap();
    assert_eq!(request.new_image, RADARR_NEW);
    assert_eq!(request.package_version, "0.3.0");
    assert_eq!(old.services, p.services);
}

/// A package that has only some of the apps of Multimedia, and nothing between them.
fn part(p: &Package, name: &str, apps: &[&str]) -> Package {
    let mut p = p.clone();
    p.name = name.into();
    p.services.retain(|s| apps.contains(&s.name.as_str()));
    p.connections.clear();
    p
}

#[test]
fn an_update_goes_on_with_the_other_packages_and_after_removing_one() {
    let (_d, mut s, p) = installed();
    let films = part(&p, "films", &["radarr"]);
    s.add_service_use(
        "films",
        "0.2.0",
        "radarr",
        "radarr",
        &films.services[0].image,
    )
    .unwrap();
    let new = newer(&films, "radarr", RADARR_NEW);
    // Beside Multimedia: what the server had is all of it, with the old Radarr.
    let whole = newer(&p, "radarr", RADARR_NEW);
    let (request, old) = prepare(&s, &new, Some(&p), &whole, "radarr").unwrap();
    assert_eq!(request.package, "films");
    assert_eq!(old.services, p.services);
    // Without it: the steps that only Multimedia had are no reason to refuse.
    s.remove_package("multimedia").unwrap();
    assert!(prepare(&s, &new, Some(&films), &new, "radarr").is_ok());
    // And they do not count as made.
    let mut more = new.clone();
    more.connections = vec![("radarr".into(), "qbittorrent".into())];
    more.services
        .extend(part(&p, "", &["qbittorrent"]).services);
    assert!(prepare(&s, &more, Some(&films), &more, "radarr").is_err());
}

#[test]
fn prepare_refuses_everything_else() {
    let (_d, mut s, p) = installed();
    let new = newer(&p, "radarr", RADARR_NEW);
    let refused = |s: &State, p: &Package, service: &str, why: &str| {
        let e = prepare(s, p, None, p, service).unwrap_err();
        assert!(e.contains(why), "{e}");
    };
    refused(&s, &p, "radarr", "already on");
    refused(&s, &new, "nope", "not in this package");
    refused(&s, &new, "sonarr", "also changes radarr");
    let two = newer(&new, "sonarr", "lscr.io/linuxserver/sonarr:99-ls1@sha256:1");
    refused(&s, &two, "radarr", "also changes sonarr");
    let mut same_version = new.clone();
    same_version.version = p.version.clone();
    refused(&s, &same_version, "radarr", "needs a newer package");
    let older = newer(
        &p,
        "radarr",
        "lscr.io/linuxserver/radarr:5.0.0-ls1@sha256:1",
    );
    refused(&s, &older, "radarr", "cannot go back");
    let mut other = new.clone();
    other.name = "books".into();
    refused(&s, &other, "radarr", "not installed");
    let mut dropped = new.clone();
    dropped.connections.retain(|c| c.0 != "bazarr");
    refused(&s, &dropped, "radarr", "drops a step");
    s.set_operation(
        "sonarr.root_folder",
        OpState::Done,
        None,
        Some("/data/media/tv"),
        None,
    )
    .unwrap();
    let mut moved = new.clone();
    for f in &mut moved.folders {
        f.default = format!("other/{}", f.default);
    }
    refused(&s, &moved, "radarr", "moves the media folders");
    // The path still exists in the package, but for another role.
    let mut swapped = new.clone();
    for f in &mut swapped.folders {
        f.default = match f.role.as_str() {
            "media.tv" => "media/movies".into(),
            "media.movies" => "media/tv".into(),
            _ => f.default.clone(),
        };
    }
    refused(&s, &swapped, "radarr", "moves the media folders");
    // A connection the installed package did not have.
    let (_d2, mut s2) = {
        let dir = tempfile::tempdir().unwrap();
        let lock = odiseus::lock::acquire(&dir.path().join("lock")).unwrap();
        let s = State::open(&dir.path().join("odiseus.db"), &lock).unwrap();
        (dir, s)
    };
    for v in &p.services {
        s2.add_service_use("multimedia", "0.2.0", &v.name, &v.app, &v.image)
            .unwrap();
    }
    s2.register_operations(&["host.docker"]).unwrap();
    refused(&s2, &new, "radarr", "adds a step");
    s.set_manual("radarr.start", true).unwrap();
    assert!(
        prepare(&s, &new, None, &new, "radarr").is_ok(),
        "checked later, by R2"
    );
}
