//! Updating one app to a newer image without losing its data (spec: update-one-app).
//!
//! `run` is the order of the steps and what is recorded between them; it knows nothing
//! about Docker. `ServerHost` carries the steps out. Tests use a double.

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::thread;
use std::time::{Duration, Instant};

use crate::adapters::Operation;
use crate::compose::{self, Layout};
use crate::engine::{Check, Known, Runner, Timing, timed};
use crate::package::Package;
use crate::secrets::SecretStore;
use crate::server::{self, ServerRunner};
use crate::state::{OpState, Stage, State, StateError, Update};
use crate::system;

/// What is being updated. Images are full references with their digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub service: String,
    pub package: String,
    pub package_version: String,
    pub old_image: String,
    pub new_image: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Version {
    Old,
    New,
}

/// An operation found correct, to record once the update is accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified {
    pub operation: &'static str,
    pub resource_id: Option<String>,
    pub fingerprint: String,
}

/// The steps. Every one can be repeated: an interrupted update runs them again.
pub trait Host {
    /// Checks the app and its connections, waiting for up to `patience` per operation
    /// (or as long as an install would, if `None`).
    fn verify(
        &self,
        state: &State,
        version: Version,
        patience: Option<Duration>,
    ) -> Result<Vec<Verified>, String>;
    /// Before touching an interrupted update: wait for what the killed run left going,
    /// respect manual mode, and once the copy is recorded as made, make sure it is there.
    fn before_resuming(&self, state: &State, update: &Update) -> Result<(), String>;
    /// Is the app's data where the copy will be taken from, and is there room?
    fn check_copy(&self) -> Result<(), String>;
    fn pull(&self) -> Result<(), String>;
    /// Returns Ok only when the container is known not to be running.
    fn stop(&self) -> Result<(), String>;
    /// Copies the stopped app's data. When it returns, the copy is complete and on disk.
    fn backup(&self, id: i64) -> Result<(), String>;
    /// Puts the copy back, keeping the data that was there.
    fn restore(&self, id: i64) -> Result<(), String>;
    fn write_compose(&self, version: Version) -> Result<(), String>;
    /// Refuses unless what would start is `version` on the app's own data.
    fn start(&self, version: Version) -> Result<(), String>;
    /// Deletes the copies of these earlier, finished updates, but not data that a user
    /// may have only there.
    fn forget(&self, ids: &[i64]) -> Result<(), String>;
    fn say(&self, what: &str);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The copy of the old data stays in the folder of this update.
    Updated { id: i64 },
    /// Nothing was changed and the app was not stopped.
    NotStarted(String),
    /// The app was stopped, but it runs again as before.
    Cancelled(String),
    /// The new version failed and the old one is back.
    RolledBack { id: i64, reason: String },
    /// Not finished: run the same command again.
    Unfinished { id: i64, reason: String },
    /// A resumed update runs the new version, but its checks fail. The user decides.
    NeedsDecision { id: i64, reason: String },
}

const BEFORE: Duration = Duration::from_secs(60);

/// Starts an update, or continues the unfinished one in `state`.
pub fn run(
    host: &dyn Host,
    state: &mut State,
    req: &Request,
    rollback: bool,
) -> Result<Outcome, StateError> {
    if let Some(u) = state.unfinished_update()? {
        if (&u.service, &u.package_version, &u.new_image)
            != (&req.service, &req.package_version, &req.new_image)
            || u.old_image != req.old_image
        {
            return Ok(Outcome::NotStarted(unfinished_message(&u)));
        }
        host.say("Continuing the update that was interrupted.");
        if let Err(reason) = host.before_resuming(state, &u) {
            return Ok(Outcome::Unfinished { id: u.id, reason });
        }
        return match u.stage {
            // The new version never started: going back is only starting the old one.
            Stage::Copying if rollback => cancel(host, state, u.id, "asked to go back".into()),
            Stage::Copying => copy_and_switch(host, state, u.id),
            _ if rollback => go_back(host, state, u.id, "asked to go back".into()),
            Stage::Switching => switch(host, state, u.id, true),
            Stage::RollingBack => {
                let reason = u.error.unwrap_or_else(|| "unknown".into());
                go_back(host, state, u.id, reason)
            }
        };
    }
    if rollback {
        return Ok(Outcome::NotStarted(
            "there is no unfinished update to go back from".into(),
        ));
    }

    host.say("Checking that everything works before the update.");
    if let Err(e) = host.verify(state, Version::Old, Some(BEFORE)) {
        return Ok(Outcome::NotStarted(e));
    }
    if let Err(e) = host.check_copy() {
        return Ok(Outcome::NotStarted(e));
    }
    host.say("Downloading the new version. The app keeps running.");
    if let Err(e) = host.pull() {
        return Ok(Outcome::NotStarted(e));
    }
    let id = state.begin_update(req)?;
    copy_and_switch(host, state, id)
}

pub fn unfinished_message(u: &Update) -> String {
    format!(
        "the update of `{}` to {} (package version {}) did not finish. Run `odiseus update {} <package>` again first: it carries on with the package it began with.",
        u.service,
        short_image(&u.new_image),
        u.package_version,
        u.service
    )
}

fn copy_and_switch(host: &dyn Host, state: &mut State, id: i64) -> Result<Outcome, StateError> {
    host.say("Stopping the app and copying its data.");
    if let Err(e) = host.stop().and_then(|()| host.backup(id)) {
        return cancel(host, state, id, e);
    }
    state.set_update_stage(id, Stage::Switching, None)?;
    switch(host, state, id, false)
}

/// Before the switch, only the app's container was touched.
fn cancel(
    host: &dyn Host,
    state: &mut State,
    id: i64,
    reason: String,
) -> Result<Outcome, StateError> {
    // Docker finishes a stop that a killed run asked for, even after we start the app
    // again. Wait for it with a stop of our own; if that fails, starting is still right.
    let _ = host.stop();
    let result = host
        .start(Version::Old)
        .and_then(|()| host.verify(state, Version::Old, None));
    if let Err(e) = result {
        let reason = format!("{reason}; and the app does not work again yet: {e}");
        return Ok(Outcome::Unfinished { id, reason });
    }
    state.end_update(id, "cancelled", &reason)?;
    Ok(Outcome::Cancelled(reason))
}

fn switch(
    host: &dyn Host,
    state: &mut State,
    id: i64,
    resumed: bool,
) -> Result<Outcome, StateError> {
    host.say("Starting the new version and checking it. It has up to 15 minutes to answer.");
    let result = host
        .write_compose(Version::New)
        .and_then(|()| host.start(Version::New))
        .and_then(|()| host.verify(state, Version::New, None));
    match result {
        Ok(verified) => {
            state.finish_update(id, &verified)?;
            let service = state.update_service(id)?;
            let earlier = state.earlier_updates(&service, id)?;
            if let Err(e) = host.forget(&earlier) {
                host.say(&format!("Could not delete older copies: {e}"));
            }
            Ok(Outcome::Updated { id })
        }
        // People may have used the new version since: going back would hide that work.
        Err(reason) if resumed => Ok(Outcome::NeedsDecision { id, reason }),
        Err(reason) => go_back(host, state, id, reason),
    }
}

fn go_back(
    host: &dyn Host,
    state: &mut State,
    id: i64,
    reason: String,
) -> Result<Outcome, StateError> {
    host.say(&format!("Going back to the previous version: {reason}"));
    state.set_update_stage(id, Stage::RollingBack, Some(&reason))?;
    let result = host
        .stop()
        .and_then(|()| host.restore(id))
        .and_then(|()| host.write_compose(Version::Old))
        .and_then(|()| host.start(Version::Old))
        .and_then(|()| host.verify(state, Version::Old, None));
    match result {
        Ok(_) => {
            state.end_update(id, "rolled_back", &reason)?;
            Ok(Outcome::RolledBack { id, reason })
        }
        Err(e) => Ok(Outcome::Unfinished {
            id,
            reason: format!("{reason}; and going back failed: {e}"),
        }),
    }
}

/// `repo:tag` without the digest, for people.
pub fn short_image(image: &str) -> &str {
    image.split('@').next().unwrap_or(image)
}

/// The app version in an image tag, as numbers: "v1.6.2-ls367" -> [1, 6, 2].
pub fn app_version(image: &str) -> Vec<u64> {
    let tag = short_image(image).rsplit(':').next().unwrap_or_default();
    tag.trim_start_matches('v')
        .split(|c: char| !c.is_ascii_digit() && c != '.')
        .next()
        .unwrap_or_default()
        .split('.')
        .map_while(|n| n.parse().ok())
        .collect()
}

/// What a package changes: each app with its image now and after.
pub fn changes(state: &State, package: &Package) -> Result<Vec<(String, String, String)>, String> {
    let mut found = Vec::new();
    for s in &package.services {
        let now = state.service_image(&s.name).map_err(|e| e.to_string())?;
        if let Some(now) = now.filter(|now| *now != s.image) {
            found.push((s.name.clone(), now, s.image.clone()));
        }
    }
    Ok(found)
}

const STEP: &str = "step";

/// The text of `package` with only its first change, so that each app is updated on its own.
/// Its version is between the installed one and the new one: 0.3.0-step.1, 0.3.0-step.2, 0.3.0.
pub fn one_step(
    text: &str,
    package: &Package,
    installed: &str,
    changes: &[(String, String, String)],
) -> Result<(Package, String), String> {
    let bad = |e: String| format!("cannot divide this package in steps: {e}");
    let [_, later @ ..] = changes else {
        return Err("there is nothing to update".into());
    };
    if later.is_empty() {
        return Ok((package.clone(), text.to_owned()));
    }
    if !package.version.pre.is_empty() {
        return Err(bad(format!("its version is {}", package.version)));
    }
    let installed = semver::Version::parse(installed).map_err(|e| bad(e.to_string()))?;
    let before = installed.pre.as_str().strip_prefix("step.");
    let same = |v: &semver::Version| (v.major, v.minor, v.patch);
    let n = before
        .filter(|_| same(&installed) == same(&package.version))
        .and_then(|n| n.parse::<u32>().ok())
        .unwrap_or(0)
        + 1;
    let mut wanted = package.clone();
    wanted.version.pre = semver::Prerelease::new(&format!("{STEP}.{n}")).expect("valid");
    let quoted = |t: &str| format!("\"{t}\"");
    let (old, new) = (package.version.to_string(), wanted.version.to_string());
    let mut text = text.replacen(&quoted(&old), &quoted(&new), 1);
    for (name, now, after) in later {
        text = text.replacen(&quoted(after), &quoted(now), 1);
        for s in wanted.services.iter_mut().filter(|s| s.name == *name) {
            s.image.clone_from(now);
        }
    }
    let got = crate::package::check(&text).map_err(|p| {
        let all: Vec<String> = p.iter().map(ToString::to_string).collect();
        bad(all.join("; "))
    })?;
    // The text is what is kept, so it must say exactly this.
    if got != wanted {
        return Err(bad("its text is written in an unexpected way".into()));
    }
    Ok((got, text))
}

/// Compares the new package with what is installed (R1). `whole` is all the server with that
/// package in it. Returns the request and the server as it was: `whole` with the old image.
pub fn prepare(
    state: &State,
    package: &Package,
    now: Option<&Package>,
    whole: &Package,
    service: &str,
) -> Result<(Request, Package), String> {
    let db = |e: StateError| e.to_string();
    let installed = state
        .package_version(&package.name)
        .map_err(db)?
        .ok_or_else(|| format!("the package `{}` is not installed", package.name))?;
    let new = package
        .services
        .iter()
        .find(|s| s.name == service)
        .ok_or_else(|| {
            let names: Vec<&str> = package.services.iter().map(|s| s.name.as_str()).collect();
            format!(
                "`{service}` is not in this package; it has {}",
                names.join(", ")
            )
        })?;
    let mut before = whole.clone();
    let mut old_package = package.clone();
    let mut others = Vec::new();
    for s in &mut old_package.services {
        // One that this server does without is not updated: only its image is written down.
        if !whole.services.iter().any(|w| w.name == s.name) {
            continue;
        }
        match state.service_image(&s.name).map_err(db)? {
            Some(image) if image == s.image => {}
            Some(image) if s.name == service => s.image = image,
            _ => others.push(s.name.clone()),
        }
    }
    let old = old_package
        .services
        .iter()
        .find(|s| s.name == service)
        .expect("same services");
    if !others.is_empty() {
        return Err(format!(
            "this package also changes {}. To update them all, one after another: odiseus update all <package>",
            others.join(", ")
        ));
    }
    if old.image == new.image {
        return Err(format!(
            "`{service}` is already on {}",
            short_image(&new.image)
        ));
    }
    let installed_version = semver::Version::parse(&installed).map_err(|e| e.to_string())?;
    if package.version <= installed_version {
        return Err(format!(
            "this package is {}, and {installed} is installed; an update needs a newer package",
            package.version
        ));
    }
    if app_version(&new.image) < app_version(&old.image) {
        return Err(format!(
            "{} is older than {}; apps cannot go back with newer data",
            short_image(&new.image),
            short_image(&old.image)
        ));
    }
    for s in old_package.services.iter().filter(|s| s.name == service) {
        for w in before.services.iter_mut().filter(|w| w.name == s.name) {
            w.image.clone_from(&s.image);
        }
    }
    let plan = crate::plan::plan(whole);
    let now = now.map(crate::plan::plan);
    // The rest are of a package that was removed.
    let has = |id: &str| now.as_ref().is_none_or(|p| p.iter().any(|o| o.id == id));
    for (id, record) in state.operations().map_err(db)? {
        if !has(&id) {
            continue;
        }
        if !plan.iter().any(|op| op.id == id) {
            return Err(format!(
                "this package drops a step the installed one has ({id}); updating that is not supported yet"
            ));
        }
        // A root folder's fingerprint is its path.
        if let Some(app) = id.strip_suffix(".root_folder")
            && let Some(path) = record.fingerprint
        {
            let role = ServerRunner::root_role(app);
            let mut folders = whole.folders.iter().filter(|f| f.role == role);
            if !folders.any(|f| path == format!("/data/{}", f.default.trim_end_matches('/'))) {
                return Err(
                    "this package moves the media folders; updating that is not supported yet"
                        .into(),
                );
            }
        }
    }
    for op in plan {
        if !has(op.id) || state.operation(op.id).map_err(db)?.is_none() {
            return Err(format!(
                "this package adds a step the installed one does not have ({}); updating that is not supported yet",
                op.id
            ));
        }
    }
    let request = Request {
        service: service.into(),
        package: package.name.clone(),
        package_version: package.version.to_string(),
        old_image: old.image.clone(),
        new_image: new.image.clone(),
    };
    Ok((request, before))
}

/// The operations that say whether `app` works: the server, the app, and its
/// connections in both directions. Manual ones, and what depends on them, are left out
/// unless the app needs them to run (R2).
pub fn relevant(
    plan: &[&'static Operation],
    app: &str,
    manual: &HashSet<String>,
) -> Result<Vec<&'static Operation>, String> {
    // Everything the app needs to run, found backwards from its `ready` operation.
    let mut needed: HashSet<&str> = HashSet::new();
    for op in plan.iter().rev() {
        if op.id == format!("{app}.ready") || needed.contains(op.id) {
            needed.insert(op.id);
            needed.extend(op.depends_on);
        }
    }
    if let Some(id) = plan
        .iter()
        .map(|o| o.id)
        .find(|id| needed.contains(id) && manual.contains(*id))
    {
        return Err(format!(
            "`{id}` is in manual mode, so Odiseus leaves this app to you. To update it here: odiseus manual {id} off"
        ));
    }
    let (start, end) = (format!("{app}."), format!(".{app}"));
    // Its database starts with it; and whoever needs this one must still work.
    let keeper = format!("{}.", crate::adapters::keeper(app));
    let user = crate::adapters::ADAPTERS
        .iter()
        .find(|a| crate::adapters::helpers(a.app).contains(&app))
        .map(|a| format!("{}.ready", a.app));
    let mut left_out: HashSet<&str> = HashSet::new();
    let mut ops = Vec::new();
    for op in plan {
        // Skipped because an app is off, it holds nobody else.
        let after = op.after.iter().filter(|d| manual.contains(**d));
        let mut before = op.depends_on.iter().chain(after);
        if manual.contains(op.id) || before.any(|d| left_out.contains(d)) {
            left_out.insert(op.id);
        } else if op.id.starts_with("host.")
            || op.id.starts_with(&start)
            || op.id.ends_with(&end)
            || op.id.starts_with(&keeper)
            || user.as_deref() == Some(op.id)
        {
            ops.push(*op);
        }
    }
    Ok(ops)
}

/// The id and fingerprint of a correct check, or in words what is not right. Not redacted.
pub(crate) fn explain(check: Check) -> Result<(Option<String>, String), String> {
    Err(match check {
        Check::Correct {
            resource_id,
            fingerprint,
        } => return Ok((resource_id, fingerprint)),
        Check::Missing => "not found or not answering".into(),
        Check::Incomplete => "incomplete; run `odiseus install` first".into(),
        Check::PlannedUpdate { field, .. } => {
            format!("this package or this Odiseus also changes {field}")
        }
        Check::Changed {
            field,
            secret: true,
            ..
        } => format!("{field} was changed"),
        Check::Changed {
            field,
            current,
            wanted,
            ..
        } => format!("{field} is {current}, expected {wanted}"),
        Check::CannotCheck(e) => e,
    })
}

/// Checks `ops` in order until each is correct or its time is over. Reads only.
pub fn wait_correct(
    runner: &Arc<dyn Runner>,
    state: &State,
    ops: &[&'static Operation],
    patience: Option<Duration>,
    redact: &dyn Fn(&str) -> String,
) -> Result<Vec<Verified>, String> {
    let mut verified = Vec::new();
    for op in ops.iter().copied() {
        let record = state.operation(op.id).map_err(|e| e.to_string())?;
        let known = Known {
            resource_id: record.as_ref().and_then(|r| r.resource_id.clone()),
            fingerprint: record.and_then(|r| r.fingerprint),
        };
        let t = runner.timing(op).unwrap_or(Timing::default());
        let deadline = Instant::now() + patience.unwrap_or(t.settle.max(t.retry_for));
        loop {
            let (r, k) = (Arc::clone(runner), known.clone());
            let check = timed(t.check, move || r.check(op, &k))
                .unwrap_or_else(|_| Check::CannotCheck("the check did not answer in time".into()));
            let why = match explain(check) {
                Ok((resource_id, fingerprint)) => {
                    verified.push(Verified {
                        operation: op.id,
                        resource_id,
                        fingerprint: redact(&fingerprint),
                    });
                    break;
                }
                Err(why) => why,
            };
            if Instant::now() >= deadline {
                return Err(redact(&format!("`{}` is not right: {why}", op.id)));
            }
            thread::sleep(t.pause);
        }
    }
    Ok(verified)
}

/// Copies of an app's data, in one folder per update:
/// `app` (the copy), `failed` (what a version that did not work left).
#[derive(Debug, Clone)]
pub struct Copies {
    /// `/srv/odiseus/state/updates`.
    pub root: PathBuf,
    pub service: String,
    /// The app's config folder.
    pub live: PathBuf,
}

pub(crate) const COPY_LIMIT: Duration = Duration::from_secs(4 * 3600);

pub(crate) fn exists(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("cannot inspect {}: {e}", path.display())),
    }
}

/// A real folder, not a link that would take us (and a deletion) somewhere else.
pub(crate) fn real_dir(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => Ok(true),
        Ok(_) => Err(format!("{} is not a real folder", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("cannot inspect {}: {e}", path.display())),
    }
}

pub(crate) fn make_private_dir(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::DirBuilderExt;
    if real_dir(path)? {
        return Ok(());
    }
    fs::DirBuilder::new()
        .mode(0o700)
        .create(path)
        .map_err(|e| format!("cannot create {}: {e}", path.display()))
}

pub(crate) fn rename(from: &Path, to: &Path) -> Result<(), String> {
    fs::rename(from, to).map_err(|e| format!("cannot move {}: {e}", from.display()))
}

pub(crate) fn command(program: &str, args: &[&str], limit: Duration) -> Result<String, String> {
    let o = system::run(program, args, None, limit).map_err(|e| e.to_string())?;
    if o.ok() {
        Ok(o.stdout)
    } else {
        let why = o.stderr.trim().lines().last().unwrap_or("").to_owned();
        Err(format!("{program} failed: {why}"))
    }
}

/// Waits until no program's command line matches `pattern`.
pub(crate) fn wait_until_gone(pattern: &str) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        let args = ["-f", "--", pattern];
        let o = system::run("pgrep", &args, None, Duration::from_secs(10))
            .map_err(|e| e.to_string())?;
        match o.status {
            1 => return Ok(()),
            0 if Instant::now() < deadline => thread::sleep(Duration::from_secs(1)),
            0 => {
                return Err(
                    "a command of the interrupted run is still going; wait and try again".into(),
                );
            }
            _ => return Err("cannot see which programs are running".into()),
        }
    }
}

/// Everything written to this folder's filesystem reaches the disk.
pub(crate) fn sync(dir: &Path) -> Result<(), String> {
    command(
        "sync",
        &["-f", &dir.to_string_lossy()],
        Duration::from_secs(600),
    )
    .map(drop)
}

impl Copies {
    pub fn dir(&self, id: i64) -> PathBuf {
        self.root.join(format!("{}-{id}", self.service))
    }

    /// Copies under a name of its own, then renames: a folder called `to` is complete.
    /// A `cp` left behind by a killed run keeps writing to its own name, not to ours.
    fn copy(&self, from: &Path, dir: &Path, to: &str) -> Result<(), String> {
        let partial = tempfile::Builder::new()
            .prefix("partial-")
            .tempdir_in(dir)
            .map_err(|e| format!("cannot write in {}: {e}", dir.display()))?;
        let inside = partial.path().join("copy");
        command(
            "cp",
            &[
                "-a",
                "--reflink=auto",
                "--",
                &from.to_string_lossy(),
                &inside.to_string_lossy(),
            ],
            COPY_LIMIT,
        )?;
        sync(dir)?;
        rename(&inside, &dir.join(to))?;
        sync(dir)
    }

    pub fn backup(&self, id: i64) -> Result<(), String> {
        make_private_dir(&self.root)?;
        let dir = self.dir(id);
        make_private_dir(&dir)?;
        self.clear_partial(&dir)?;
        // From an earlier try: the app may have run since, so copy again.
        let copy = dir.join("app");
        if exists(&copy)? {
            fs::remove_dir_all(&copy).map_err(|e| e.to_string())?;
        }
        self.check_space()?;
        self.copy(&self.live, &dir, "app")
    }

    /// Unfinished copies of a killed run. Its `cp` must be over.
    fn clear_partial(&self, dir: &Path) -> Result<(), String> {
        for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            if entry.file_name().to_string_lossy().starts_with("partial-") {
                fs::remove_dir_all(entry.path()).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    /// The copy of an update that already passed the copying stage.
    pub fn check_present(&self, id: i64) -> Result<(), String> {
        let copy = self.dir(id).join("app");
        if real_dir(&self.root)? && real_dir(&self.dir(id))? && real_dir(&copy)? {
            Ok(())
        } else {
            Err(format!(
                "the copy {} is missing. Is its disk mounted?",
                copy.display()
            ))
        }
    }

    /// Can be cut anywhere and run again: `restored` is a complete copy not yet in
    /// place, and `failed` exists once the new version's data has been moved away.
    pub fn restore(&self, id: i64) -> Result<(), String> {
        let dir = self.dir(id);
        let (copy, restored, failed) = (dir.join("app"), dir.join("restored"), dir.join("failed"));
        self.check_present(id)?;
        self.clear_partial(&dir)?;
        if !exists(&failed)? {
            if !exists(&restored)? {
                self.copy(&copy, &dir, "restored")?;
            }
            if exists(&self.live)? {
                rename(&self.live, &failed)?;
            }
        }
        if exists(&restored)? {
            rename(&restored, &self.live)?;
        }
        sync(&dir)?;
        sync(&self.live)
    }

    /// Deletes the copies of these updates. `failed` stays: a version that people used
    /// before going back may have left work that is nowhere else.
    pub fn forget(&self, ids: &[i64]) -> Result<(), String> {
        for id in ids {
            let dir = self.dir(*id);
            if !real_dir(&self.root)? || !real_dir(&dir)? {
                continue;
            }
            let error = |e: std::io::Error| format!("{}: {e}", dir.display());
            for entry in fs::read_dir(&dir).map_err(error)? {
                let entry = entry.map_err(error)?;
                if entry.file_name() != "failed" {
                    fs::remove_dir_all(entry.path()).map_err(error)?;
                }
            }
            if !exists(&dir.join("failed"))? {
                fs::remove_dir(&dir).map_err(error)?;
            }
        }
        Ok(())
    }

    /// Room for the copy, for restoring it, and 2 GB for the new version.
    pub fn check_space(&self) -> Result<(), String> {
        make_private_dir(&self.root)?;
        let state = &self.root;
        let dev = |p: &Path| fs::metadata(p).map(|m| m.dev()).map_err(|e| e.to_string());
        if dev(&self.live)? != dev(state)? {
            return Err(format!(
                "{} is on another disk than {}; Odiseus cannot swap its folder safely",
                self.live.display(),
                state.display()
            ));
        }
        let minute = Duration::from_secs(600);
        let number = |out: String| -> Option<u64> {
            out.lines().last()?.split_whitespace().next()?.parse().ok()
        };
        let used = number(command(
            "du",
            &["-s", "-B1", "--", &self.live.to_string_lossy()],
            minute,
        )?)
        .ok_or("cannot measure the app's data")?;
        let free = number(command(
            "df",
            &["-B1", "--output=avail", "--", &state.to_string_lossy()],
            minute,
        )?)
        .ok_or("cannot measure the free space")?;
        let need = used.saturating_mul(2).saturating_add(2 << 30);
        if free < need {
            let gb = |b: u64| b as f64 / (1u64 << 30) as f64;
            return Err(format!(
                "not enough free space to copy the app's data first: {:.1} GB needed, {:.1} GB free",
                gb(need),
                gb(free)
            ));
        }
        Ok(())
    }
}

/// What a service would start with, from `docker compose config`, which includes the
/// user's override. The text holds secrets: never show it.
#[derive(Debug, PartialEq, Eq)]
struct Effective {
    image: String,
    /// The folder with the app's data.
    source: String,
    /// It publishes ports or leaves Odiseus's network (decision 0013).
    exposed: bool,
}

fn is_inside(target: &serde_json::Value, mount: &str) -> bool {
    target
        .as_str()
        .and_then(|t| t.strip_prefix(mount))
        .is_some_and(|rest| rest.starts_with('/') && rest.len() > 1)
}

fn effective(config: &str, service: &str, mount: &str) -> Option<Effective> {
    let v: serde_json::Value = serde_json::from_str(config).ok()?;
    let s = &v["services"][service];
    let volumes = s["volumes"].as_array()?;
    let volume = volumes.iter().find(|v| v["target"] == mount)?;
    // Data mounted deeper would not be in the folder.
    if volumes.iter().any(|v| is_inside(&v["target"], mount)) {
        return None;
    }
    let ports = s["ports"].as_array().is_some_and(|p| !p.is_empty());
    Some(Effective {
        image: s["image"].as_str()?.to_owned(),
        source: volume["source"].as_str()?.to_owned(),
        // The network of the VPN is Odiseus's own, for the downloads that are not open.
        exposed: ports
            || (!s["network_mode"].is_null()
                && s["network_mode"] != format!("service:{}", crate::protection::SERVICE)),
    })
}

fn check_mounted(service: &str, mount: &str, live: &Path) -> Result<(), String> {
    let format = "{{json .Mounts}}";
    let args = ["inspect", "-f", format, &compose::container(service)];
    let mounts = command("docker", &args, Duration::from_secs(30))?;
    let mounts: serde_json::Value = serde_json::from_str(&mounts).map_err(|e| e.to_string())?;
    let live = live.to_string_lossy();
    let ok = mounts.as_array().is_some_and(|m| {
        m.iter()
            .any(|m| m["Destination"] == mount && m["Source"] == *live)
            && !m.iter().any(|m| is_inside(&m["Destination"], mount))
    });
    if ok {
        Ok(())
    } else {
        Err(format!("`{service}` does not keep its data in {live}"))
    }
}

/// Every app must keep its data in the folder that a backup copies, both by the compose
/// files with the user's override and in the containers there are (`existing`).
pub fn check_data_folders(runner: &ServerRunner, existing: &[String]) -> Result<(), String> {
    let layout = runner.layout().ok_or("the odiseus user does not exist")?;
    let args = ["config", "--format", "json"];
    let o = runner.compose(&layout, &args, Duration::from_secs(60))?;
    if !o.ok() {
        return Err("Docker Compose does not accept compose.yaml with your override".into());
    }
    for s in runner
        .package
        .services
        .iter()
        .filter(|s| layout.is_saved(s))
    {
        let live = layout.apps().join(&s.name);
        let mount = compose::config_mount(&s.app);
        let found = effective(&o.stdout, &s.name, mount);
        if found.is_none_or(|f| Path::new(&f.source) != live) {
            return Err(format!(
                "compose.override.yaml keeps data of `{}` out of {}; the backup would not have it",
                s.name,
                live.display()
            ));
        }
        if existing.contains(&compose::container(&s.name)) {
            check_mounted(&s.name, mount, &live)?;
        }
    }
    Ok(())
}

/// The second copy is of the folders of the package, so the photos and the files must be there.
/// Gives the folders that are not used, and why.
pub fn check_own_folders(
    runner: &ServerRunner,
    existing: &[String],
) -> Result<Vec<(PathBuf, String)>, String> {
    let layout = runner.layout().ok_or("the odiseus user does not exist")?;
    let args = ["config", "--format", "json"];
    let o = runner.compose(&layout, &args, Duration::from_secs(60))?;
    if !o.ok() {
        return Err("Docker Compose does not accept compose.yaml with your override".into());
    }
    Ok(own_where(runner, &layout, &o.stdout, existing))
}

fn own_where(
    runner: &ServerRunner,
    layout: &Layout,
    config: &str,
    existing: &[String],
) -> Vec<(PathBuf, String)> {
    let mut wrong = Vec::new();
    for s in &runner.package.services {
        let Some(folder) = compose::own_folder(&runner.package, &s.app, layout) else {
            continue;
        };
        let mount = compose::own_mount(&s.app);
        let found = effective(config, &s.name, mount);
        if found.is_none_or(|f| Path::new(&f.source) != folder) {
            let why = format!(
                "compose.override.yaml keeps what `{}` saves out of {}; the copy would not have it",
                s.name,
                folder.display()
            );
            wrong.push((folder, why));
        } else if existing.contains(&compose::container(&s.name))
            && let Err(why) = check_mounted(&s.name, mount, &folder)
        {
            wrong.push((folder, why));
        }
    }
    wrong
}

/// Do these compose files give the app that image, and its data in `live`? `updated` is its
/// service, its app and the image. Whoever keeps its data starts with it, so it counts too.
fn files_say(
    config: &str,
    updated: (&str, &str, &str),
    keeper: &crate::package::Service,
    live: &Path,
) -> Result<(), String> {
    let (service, app, wanted) = updated;
    let mount = compose::config_mount(app);
    let found = effective(config, service, mount)
        .ok_or_else(|| format!("compose.override.yaml changes how {mount} is mounted"))?;
    if found.exposed {
        return Err(format!(
            "compose.override.yaml publishes ports of `{service}` or changes its network; only Caddy may publish ports"
        ));
    }
    if found.image != wanted {
        return Err(format!(
            "the compose files say {}, not {}",
            short_image(&found.image),
            short_image(wanted)
        ));
    }
    let mount = compose::config_mount(&keeper.app);
    let kept = effective(config, &keeper.name, mount)
        .ok_or_else(|| format!("compose.override.yaml changes how {mount} is mounted"))?;
    if Path::new(&kept.source) != live {
        return Err(format!(
            "compose.override.yaml moves this app's data out of {}; Odiseus would copy the wrong folder",
            live.display()
        ));
    }
    if keeper.name != service && (kept.exposed || kept.image != keeper.image) {
        return Err(format!(
            "compose.override.yaml changes the image, the ports or the network of `{}`, which this app needs. Take that out first",
            keeper.name
        ));
    }
    Ok(())
}

/// The real steps, on this server.
pub struct ServerHost {
    old: Arc<ServerRunner>,
    new: Arc<ServerRunner>,
    layout: Layout,
    request: Request,
    app: String,
    /// Whoever has its data: itself, or its database. They stop and start together.
    keeper: crate::package::Service,
    copies: Copies,
}

impl ServerHost {
    pub fn new(
        request: Request,
        old: Package,
        new: Package,
        base: Layout,
        secrets: Arc<SecretStore>,
        off: BTreeSet<String>,
    ) -> Result<Self, String> {
        let (uid, gid) = server::odiseus_ids().ok_or("the odiseus user does not exist")?;
        let app = new
            .services
            .iter()
            .find(|s| s.name == request.service)
            .map(|s| s.app.clone())
            .ok_or("unknown service")?;
        let keeper = crate::adapters::keeper(&app);
        let keeper = new.services.iter().find(|s| s.app == keeper);
        let keeper = keeper.ok_or("its database is not in this package")?.clone();
        let runner = |package: Package| {
            Arc::new(ServerRunner {
                package: Arc::new(package),
                base: base.clone(),
                secrets: Arc::clone(&secrets),
                // If Docker does not answer, do not take Caddy for stopped.
                caddy_running: AtomicBool::new(true),
                steps: None,
                off: off.clone(),
            })
        };
        Ok(ServerHost {
            old: runner(old),
            new: runner(new),
            copies: Copies {
                root: base.state().join("updates"),
                service: request.service.clone(),
                live: base.app_folder(&keeper),
            },
            layout: Layout {
                uid,
                gid,
                ..base.clone()
            },
            request,
            app,
            keeper,
        })
    }

    pub fn copies(&self) -> &Copies {
        &self.copies
    }

    /// In the order in which they start.
    fn together(&self) -> Vec<&str> {
        let mut names = vec![self.keeper.name.as_str()];
        if self.keeper.name != self.request.service {
            names.push(&self.request.service);
        }
        names
    }

    fn runner(&self, version: Version) -> &Arc<ServerRunner> {
        match version {
            Version::Old => &self.old,
            Version::New => &self.new,
        }
    }

    fn compose_text(&self, version: Version) -> String {
        compose::generate(&self.runner(version).package, &self.layout)
    }

    /// Error text from programs can carry secrets.
    fn clean<T>(&self, r: Result<T, String>) -> Result<T, String> {
        r.map_err(|e| self.old.secrets.redact(&e))
    }

    fn operations(
        &self,
        state: &State,
        version: Version,
    ) -> Result<Vec<&'static Operation>, String> {
        let manual = state
            .operations()
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter(|(_, r)| r.state == OpState::Manual)
            .map(|(id, _)| id)
            .collect();
        let plan = crate::plan::plan(&self.runner(version).package);
        relevant(&plan, &self.app, &manual)
    }

    /// The compose files, with the user's override, must give this version on the folder
    /// we copy. Otherwise the copy would not be the app's data.
    fn check_effective(&self, version: Version) -> Result<(), String> {
        let o = self.old.compose(
            &self.layout,
            &["config", "--format", "json"],
            Duration::from_secs(60),
        )?;
        if !o.ok() {
            return Err("Docker Compose does not accept compose.yaml with your override".into());
        }
        let image = match version {
            Version::Old => &self.request.old_image,
            Version::New => &self.request.new_image,
        };
        let updated = (
            self.request.service.as_str(),
            self.app.as_str(),
            image.as_str(),
        );
        if self.app == "qbittorrent" {
            let gate = self.layout.downloads;
            crate::protection::check_effective(&o.stdout, gate, &self.request.service)?;
        }
        files_say(&o.stdout, updated, &self.keeper, &self.copies.live)
    }

    /// The running container must use that folder too: the override may be newer than it.
    fn check_mounted(&self) -> Result<(), String> {
        let mount = compose::config_mount(&self.keeper.app);
        check_mounted(&self.keeper.name, mount, &self.copies.live)
    }

    /// Without its container, nothing can start the app on data being copied: not a
    /// restart policy, nor Docker coming back. `start` makes the container again.
    fn remove_container(&self) -> Result<(), String> {
        let services = self.together();
        let args = [&["rm", "-f"], &services[..]].concat();
        let limit = Duration::from_secs(60);
        let o = self.old.compose(&self.layout, &args, limit)?;
        if !o.ok() {
            return Err(format!("cannot remove the container: {}", o.stderr.trim()));
        }
        let left = command(
            "docker",
            &["ps", "-a", "--format", "{{.Names}}"],
            Duration::from_secs(30),
        )?;
        let ours = |l: &str| services.iter().any(|s| l == compose::container(s));
        if left.lines().any(ours) {
            return Err("the app's container is still there".into());
        }
        Ok(())
    }

    fn try_stop(&self) -> Result<(), String> {
        // The database last, so that nothing is left half said.
        for service in self.together().iter().rev() {
            let args = ["stop", "-t", "120", service];
            let limit = Duration::from_secs(300);
            let o = self.old.compose(&self.layout, &args, limit)?;
            if !o.ok() {
                return Err(format!("the app did not stop: {}", o.stderr.trim()));
            }
        }
        // Copying a database in use would give a broken copy: make sure.
        let names = self.together().into_iter().map(compose::container);
        let names: Vec<String> = names.collect();
        let running = command(
            "docker",
            &["ps", "--format", "{{.Names}}"],
            Duration::from_secs(30),
        )?;
        if running.lines().any(|l| names.iter().any(|n| n == l)) {
            return Err("the app is still running".into());
        }
        Ok(())
    }

    /// `docker compose` and `cp` commands of a killed Odiseus keep going, and could start
    /// or stop the app, or fill the disk, behind our back. Wait until there are none.
    fn wait_for_leftovers(&self) -> Result<(), String> {
        let pattern = format!(
            "-p odiseus -f {}|cp -a --reflink=auto -- {}/",
            self.layout.compose_file().display(),
            self.layout.root.display()
        );
        wait_until_gone(&pattern)
    }
}

impl Host for ServerHost {
    fn verify(
        &self,
        state: &State,
        version: Version,
        patience: Option<Duration>,
    ) -> Result<Vec<Verified>, String> {
        let runner = self.runner(version);
        let ops = self.operations(state, version)?;
        let secrets = Arc::clone(&runner.secrets);
        let runner: Arc<dyn Runner> = runner.clone();
        wait_correct(&runner, state, &ops, patience, &|s| secrets.redact(s))
    }

    fn before_resuming(&self, state: &State, update: &Update) -> Result<(), String> {
        self.operations(state, Version::Old)?;
        if update.stage != Stage::Copying {
            self.copies.check_present(update.id)?;
        }
        self.wait_for_leftovers()
    }

    fn check_copy(&self) -> Result<(), String> {
        self.clean(
            self.check_effective(Version::Old)
                .and_then(|()| self.check_mounted())
                .and_then(|()| self.copies.check_space()),
        )
    }

    fn pull(&self) -> Result<(), String> {
        // Pinned by digest: a local image is the right one, even with the registry down.
        let local = ["image", "inspect", "-f", "{{.Id}}", &self.request.new_image];
        if command("docker", &local, Duration::from_secs(30)).is_ok() {
            return Ok(());
        }
        self.clean(command(
            "docker",
            &["pull", "-q", &self.request.new_image],
            Duration::from_secs(1800),
        ))
        .map(drop)
    }

    fn stop(&self) -> Result<(), String> {
        self.clean(self.try_stop())
    }

    fn backup(&self, id: i64) -> Result<(), String> {
        self.clean(
            self.remove_container()
                .and_then(|()| self.copies.backup(id)),
        )
    }

    fn restore(&self, id: i64) -> Result<(), String> {
        self.clean(
            self.remove_container()
                .and_then(|()| self.copies.restore(id)),
        )
    }

    fn write_compose(&self, version: Version) -> Result<(), String> {
        let texts = [
            self.compose_text(Version::Old),
            self.compose_text(Version::New),
        ];
        let wanted = &texts[usize::from(version == Version::New)];
        server::swap_file(&self.layout.compose_file(), &texts, wanted)
    }

    fn start(&self, version: Version) -> Result<(), String> {
        self.clean(self.check_effective(version))?;
        let services = self.together();
        let args = [&["up", "-d", "--no-deps", "--quiet-pull"], &services[..]].concat();
        let limit = Duration::from_secs(960);
        let o = self.old.compose(&self.layout, &args, limit)?;
        if o.ok() {
            return Ok(());
        }
        let why = o.stderr.trim().lines().last().unwrap_or("").to_owned();
        Err(self
            .old
            .secrets
            .redact(&format!("the app did not start: {why}")))
    }

    fn forget(&self, ids: &[i64]) -> Result<(), String> {
        self.copies.forget(ids)
    }

    fn say(&self, what: &str) {
        println!("{what}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn multimedia() -> Package {
        crate::package::check(include_str!("../packages/multimedia/package.toml")).unwrap()
    }

    fn manual(ids: &[&str]) -> HashSet<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    fn ids(app: &str, m: &[&str]) -> Result<Vec<&'static str>, String> {
        relevant(&crate::plan::plan(&multimedia()), app, &manual(m))
            .map(|v| v.iter().map(|o| o.id).collect())
    }

    #[test]
    fn versions_are_read_from_real_tags() {
        for (image, want) in [
            ("a/radarr:6.4.4.10685-ls319@sha256:1", vec![6, 4, 4, 10685]),
            ("a/bazarr:v1.6.2-ls367@sha256:1", vec![1, 6, 2]),
            ("a/jellyfin:12.2ubu2604-ls53", vec![12, 2]),
            ("a/qbittorrent:5.2.4_v2.0.15-ls479", vec![5, 2, 4]),
            ("localhost:5000/x:latest", vec![]),
        ] {
            assert_eq!(app_version(image), want, "{image}");
        }
    }

    #[test]
    fn relevant_covers_the_app_and_both_directions_only() {
        let v = ids("radarr", &[]).unwrap();
        for id in [
            "host.compose_file",
            "host.caddy_ready",
            "radarr.start",
            "radarr.ready",
            "radarr.download_client.qbittorrent",
            "prowlarr.application.radarr",
            "bazarr.connect.radarr",
            "seerr.connect.radarr",
        ] {
            assert!(v.contains(&id), "{id}");
        }
        assert!(!v.contains(&"sonarr.ready"));
        assert!(!v.contains(&"jellyfin.library.movies"));
    }

    #[test]
    fn the_files_must_give_the_version_and_the_database_that_were_copied() {
        let config = |image: &str, db: &str, ports: &str| {
            format!(
                r#"{{"services":{{
                "radarr":{{"image":"{image}","volumes":[{{"target":"/config","source":"/s/radarr"}}]}},
                "immich":{{"image":"{image}","volumes":[{{"target":"/cache","source":"/s/cache"}}]}},
                "immich-db":{{"image":"{db}","ports":[{ports}],
                  "volumes":[{{"target":"/var/lib/postgresql/data","source":"/s/db"}}]}}}}}}"#
            )
        };
        let service = |name: &str| {
            let photos = include_str!("../packages/photos/package.toml");
            let photos = crate::package::check(photos).unwrap();
            let all = [multimedia().services, photos.services].concat();
            all.into_iter().find(|s| s.name == name).unwrap()
        };
        // One that keeps its own data, whose package already has the new image.
        let radarr = service("radarr");
        let live = Path::new("/s/radarr");
        for image in ["old", "new"] {
            let files = config(image, "", "");
            assert_eq!(
                files_say(&files, ("radarr", "radarr", image), &radarr, live),
                Ok(())
            );
        }
        let files = config("old", "", "");
        assert!(files_say(&files, ("radarr", "radarr", "new"), &radarr, live).is_err());
        assert!(
            files_say(
                &files,
                ("radarr", "radarr", "old"),
                &radarr,
                Path::new("/x")
            )
            .is_err()
        );
        // Immich starts its database too.
        let db = service("immich-db");
        let live = Path::new("/s/db");
        let immich = ("immich", "immich", "new");
        assert_eq!(
            files_say(&config("new", &db.image, ""), immich, &db, live),
            Ok(())
        );
        assert!(files_say(&config("new", "other", ""), immich, &db, live).is_err());
        let open = config("new", &db.image, r#"{"target":5432}"#);
        assert!(files_say(&open, immich, &db, live).is_err());
    }

    #[test]
    fn immich_and_its_database_answer_for_each_other() {
        let photos = crate::package::check(include_str!("../packages/photos/package.toml"));
        let plan = crate::plan::plan(&photos.unwrap());
        let of = |app: &str, m: &[&str]| -> Result<Vec<&str>, String> {
            relevant(&plan, app, &manual(m)).map(|v| v.iter().map(|o| o.id).collect())
        };
        assert!(of("immich", &[]).unwrap().contains(&"immich-db.start"));
        assert!(of("immich-db", &[]).unwrap().contains(&"immich.ready"));
        assert!(of("immich-ml", &[]).unwrap().contains(&"immich.ready"));
        // Nobody updates a database that is off.
        assert!(of("immich", &["immich-db.start"]).is_err());
    }

    #[test]
    fn what_a_server_does_without_does_not_hold_the_update_of_the_rest() {
        let new = crate::package::check(crate::package::official("photos").unwrap()).unwrap();
        let mut here = new.clone();
        crate::adapters::trim(&mut here, 5800);
        here.services.extend(multimedia().services);
        crate::adapters::trim(&mut here, 5800);
        assert!(crate::adapters::without_faces(&here));
        let dir = tempfile::tempdir().unwrap();
        let lock = crate::lock::acquire(&dir.path().join("lock")).unwrap();
        let mut state = State::open(&dir.path().join("odiseus.db"), &lock).unwrap();
        for s in &new.services {
            let image = match s.app.as_str() {
                "immich" | "immich-ml" => s.image.replace("v4.0.1", "v3.2.0"),
                _ => s.image.clone(),
            };
            state
                .add_service_use("photos", "0.0.9", &s.name, &s.app, &image)
                .unwrap();
        }
        let refused = |whole: &Package| prepare(&state, &new, None, whole, "immich").err();
        // What is asked later, about the steps of a real install, is not what is tried here.
        assert!(!refused(&here).unwrap_or_default().contains("also changes"));
        // With the finder here, its new version counts.
        let mut all = new.clone();
        all.services.extend(multimedia().services);
        assert!(refused(&all).unwrap().contains("immich-ml"));
    }

    #[test]
    fn a_package_with_several_changes_goes_one_app_at_a_time() {
        let text = include_str!("../packages/multimedia/package.toml");
        let target = multimedia();
        let old = |name: &str| {
            let new = target.services.iter().find(|s| s.name == name).unwrap();
            let tested = crate::adapters::ADAPTERS.iter().find(|a| a.app == name);
            let old = tested
                .unwrap()
                .tested_images
                .iter()
                .find(|i| **i != new.image);
            let old = old.expect("an older tested version").to_string();
            (name.to_owned(), old, new.image.clone())
        };
        let changes = [old("sonarr"), old("radarr")];
        let v = &target.version;
        let (one, one_text) = one_step(text, &target, "0.1.0", &changes).unwrap();
        assert_eq!(one.version.to_string(), format!("{v}-step.1"));
        let image = |p: &Package, n: &str| {
            let s = p.services.iter().find(|s| s.name == n).unwrap();
            s.image.clone()
        };
        assert_eq!(image(&one, "sonarr"), changes[0].2);
        assert_eq!(image(&one, "radarr"), changes[1].1);
        assert_eq!(crate::package::check(&one_text).unwrap(), one);
        let before = one.version.to_string();
        // Cut there, with another change found: the numbers go on.
        let (two, _) = one_step(text, &target, &before, &changes).unwrap();
        assert!(two.version > one.version && target.version > two.version);
        let (last, last_text) = one_step(text, &target, &before, &changes[1..]).unwrap();
        assert_eq!((last, last_text.as_str()), (target.clone(), text));
        // Steps of an older package do not count.
        let (again, _) = one_step(text, &target, "0.0.9-step.7", &changes).unwrap();
        assert_eq!(again.version, one.version);
    }

    #[test]
    fn an_app_that_is_off_does_not_hold_the_update_of_another() {
        let plan = crate::plan::plan(&multimedia());
        let ops = relevant(&plan, "radarr", &manual(&["sonarr.start"])).unwrap();
        let has = |id: &str| ops.iter().any(|o| o.id == id);
        assert!(has("host.caddy_config") && has("host.caddy_ready"));
        assert!(relevant(&plan, "sonarr", &manual(&["sonarr.start"])).is_err());
    }

    #[test]
    fn manual_mode_blocks_the_app_or_leaves_out_one_connection() {
        for id in [
            "host.user",
            "host.compose_file",
            "radarr.start",
            "radarr.env",
        ] {
            assert!(ids("radarr", &[id]).unwrap_err().contains(id));
        }
        let v = ids("radarr", &["bazarr.connect.radarr"]).unwrap();
        assert!(!v.contains(&"bazarr.connect.radarr"));
        assert!(v.contains(&"radarr.ready"));
        // Another app in manual mode leaves out only the connections that need it.
        let v = ids("radarr", &["qbittorrent.ready"]).unwrap();
        assert!(!v.contains(&"radarr.download_client.qbittorrent"));
        assert!(v.contains(&"seerr.connect.radarr"));
    }

    fn copies() -> (tempfile::TempDir, Copies) {
        let d = tempfile::tempdir().unwrap();
        let live = d.path().join("apps/radarr");
        fs::create_dir_all(live.join("logs")).unwrap();
        fs::create_dir_all(d.path().join("state")).unwrap();
        fs::write(live.join("radarr.db"), "old").unwrap();
        let c = Copies {
            root: d.path().join("state/updates"),
            service: "radarr".into(),
            live,
        };
        (d, c)
    }

    fn db(dir: &Path) -> String {
        fs::read_to_string(dir.join("radarr.db")).unwrap()
    }

    #[test]
    fn copy_and_restore_keep_both_sets_of_data() {
        use std::os::unix::fs::PermissionsExt;
        let (_d, c) = copies();
        fs::set_permissions(&c.live, fs::Permissions::from_mode(0o700)).unwrap();
        std::os::unix::fs::symlink("radarr.db", c.live.join("link")).unwrap();
        c.check_space().unwrap();
        c.backup(1).unwrap();
        assert_eq!(fs::metadata(c.dir(1)).unwrap().mode() & 0o777, 0o700);
        fs::write(c.live.join("radarr.db"), "migrated").unwrap();
        fs::write(c.live.join("new-file"), "").unwrap();
        c.restore(1).unwrap();
        assert_eq!(db(&c.live), "old");
        assert!(!c.live.join("new-file").exists());
        assert!(c.live.join("link").is_symlink());
        assert_eq!(fs::metadata(&c.live).unwrap().mode() & 0o777, 0o700);
        assert_eq!(db(&c.dir(1).join("failed")), "migrated");
        assert_eq!(db(&c.dir(1).join("app")), "old");
        // Running it again after the old app wrote something changes nothing.
        fs::write(c.live.join("radarr.db"), "old, used again").unwrap();
        c.restore(1).unwrap();
        assert_eq!(db(&c.live), "old, used again");
    }

    #[test]
    fn a_restore_cut_at_any_rename_finishes() {
        for cut in 0..3 {
            let (_d, c) = copies();
            c.backup(1).unwrap();
            fs::write(c.live.join("radarr.db"), "migrated").unwrap();
            let dir = c.dir(1);
            fs::create_dir_all(dir.join("partial-x/copy")).unwrap();
            if cut >= 1 {
                c.copy(&dir.join("app"), &dir, "restored").unwrap();
            }
            if cut >= 2 {
                fs::rename(&c.live, dir.join("failed")).unwrap();
            }
            c.restore(1).unwrap();
            assert!(!dir.join("partial-x").exists());
            assert_eq!(db(&c.live), "old", "cut {cut}");
            assert_eq!(db(&dir.join("failed")), "migrated", "cut {cut}");
        }
    }

    #[test]
    fn a_missing_copy_never_touches_the_live_data() {
        let (_d, c) = copies();
        assert!(c.restore(1).unwrap_err().contains("missing"));
        assert_eq!(db(&c.live), "old");
    }

    #[test]
    fn links_in_place_of_our_folders_are_refused_and_never_followed() {
        let (d, c) = copies();
        let media = d.path().join("media");
        fs::create_dir_all(media.join("films")).unwrap();
        c.backup(2).unwrap();
        std::os::unix::fs::symlink(&media, c.dir(1)).unwrap();
        assert!(c.forget(&[1]).is_err());
        assert!(c.backup(1).is_err());
        assert!(c.check_present(1).is_err());
        assert!(media.join("films").is_dir());
        c.check_present(2).unwrap();
    }

    #[test]
    fn data_left_by_a_version_people_used_is_never_deleted() {
        let (_d, c) = copies();
        c.backup(1).unwrap();
        fs::write(c.live.join("radarr.db"), "a film added since").unwrap();
        c.restore(1).unwrap();
        c.backup(2).unwrap();
        c.forget(&[1]).unwrap();
        assert_eq!(db(&c.dir(1).join("failed")), "a film added since");
        assert!(!c.dir(1).join("app").exists());
        c.forget(&[1]).unwrap();
    }

    #[test]
    fn effective_config_shows_an_override_that_moves_the_data() {
        let config = |volumes: &str| {
            format!(r#"{{"services":{{"radarr":{{"image":"r:2","volumes":[{volumes}]}}}}}}"#)
        };
        let data = r#"{"type":"bind","source":"/d","target":"/data"}"#;
        let own = r#"{"type":"bind","source":"/mine","target":"/config"}"#;
        assert_eq!(
            effective(&config(&format!("{data},{own}")), "radarr", "/config"),
            Some(Effective {
                image: "r:2".into(),
                source: "/mine".into(),
                exposed: false,
            })
        );
        for extra in [
            r#""ports":[{"target":7878,"published":"17878"}]"#,
            r#""network_mode":"host""#,
        ] {
            let text = config(own).replace(r#""image""#, &format!(r#"{extra},"image""#));
            assert!(effective(&text, "radarr", "/config").unwrap().exposed);
        }
        for (deeper, inside) in [("/config/metadata", true), ("/config2", false)] {
            let text = config(own).replacen(
                r#""volumes":["#,
                &format!(r#""volumes":[{{"target":"{deeper}","source":"/big"}},"#),
                1,
            );
            assert!(text.contains(deeper));
            assert_eq!(effective(&text, "radarr", "/config").is_none(), inside);
        }
        assert_eq!(effective(&config(data), "radarr", "/config"), None);
        assert_eq!(effective(&config(own), "sonarr", "/config"), None);
        assert_eq!(effective("not json", "radarr", "/config"), None);
    }

    #[test]
    fn copying_again_replaces_the_copy_and_forget_only_deletes_what_it_is_told() {
        let (_d, c) = copies();
        c.backup(1).unwrap();
        fs::write(c.live.join("radarr.db"), "newer").unwrap();
        c.backup(1).unwrap();
        assert_eq!(db(&c.dir(1).join("app")), "newer");
        c.backup(2).unwrap();
        c.forget(&[1, 7]).unwrap();
        assert!(!c.dir(1).exists());
        assert!(c.dir(2).join("app").exists());
        assert!(c.live.exists());
    }
}
