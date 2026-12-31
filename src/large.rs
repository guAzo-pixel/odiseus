//! The copy of the folders that cannot be downloaded again (spec: docs/specs/photo-backups.md).
//!
//! It follows each backup in the chosen folder, on its own: the first one can take hours, and
//! nothing else waits for it.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::compose::Layout;
use crate::lock;
use crate::names;
use crate::package::Package;
use crate::preflight;
use crate::saving::{self, Plan};
use crate::secrets::SecretStore;
use crate::system::{self, RunError};
use crate::update::{exists, real_dir};
use crate::vault::{self, Back, Copy, Progress, Vault, is_empty};

/// The password of the copies, among the secrets of this server.
pub const PASSWORD: &str = "large-folders.password";
/// The one that runs. systemd starts no second one with the same name.
/// How much is done, while one runs.
const PROGRESS: &str = "large-progress.json";
pub const UNIT: &str = "odiseus-large-folders";
const DAY: u64 = 24 * 3600;
const WEEK: u64 = 7 * DAY;
/// A copy that begins later than this after a backup of the apps does not go with it.
const FRESH: u64 = 15 * 60;

/// What is known of the copies, in `backup.json`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Large {
    /// Of the repository.
    pub id: String,
    /// The key of the user that opens it.
    #[serde(default)]
    pub recipient: String,
    /// When the last whole copy ended.
    #[serde(default)]
    pub at: u64,
    /// Bytes in the folders then.
    #[serde(default)]
    pub size: u64,
    /// The last part that was read again is not good (see `Checked`).
    #[serde(default)]
    pub damaged: bool,
    /// The backup of the apps that goes with the last whole copy. It is not deleted.
    #[serde(default)]
    pub pair: Option<String>,
    /// The disk of each folder.
    #[serde(default)]
    pub sources: BTreeMap<PathBuf, Disk>,
    /// A copy that has to be made, written down with the backup that asks for it.
    #[serde(default)]
    pub owed: Option<Owed>,
    /// When the last one began.
    #[serde(default)]
    pub tried: u64,
    /// Why the last one did not end well.
    #[serde(default)]
    pub problem: Option<String>,
}

/// Which one it is, besides where it is mounted: an empty one may be in its place.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Disk {
    pub mount: String,
    pub id: String,
}

/// The weekly reading of one repository. Who takes turns with two disks has two.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Checked {
    /// When a part of it was last read again and was good.
    pub at: u64,
    /// The part that is read next. It stays the same while it is damaged.
    pub part: u64,
    pub damaged: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Owed {
    pub since: u64,
    /// The name of the backup of the apps, if it was made.
    pub backup: Option<String>,
}

impl Large {
    pub fn owe(&mut self, backup: Option<String>, since: u64) {
        self.owed = Some(Owed { since, backup });
        self.problem = Some("it is still to be made".into());
    }
}

/// In the folder of the apps, so that it goes in the backup and comes back with them: the
/// roles whose folders were chosen to be left out of these copies (small-catalog, R14).
pub const OFF: &str = "second-copy.off";

pub fn left_out(apps: &Path) -> BTreeSet<String> {
    let text = std::fs::read_to_string(apps.join(OFF)).unwrap_or_default();
    text.lines().map(str::to_owned).collect()
}

/// The only ones that can be left out: photos and files always go (photo-backups).
pub const OPTIONAL: [&str; 2] = ["media.music", "media.audiobooks"];

pub fn can_leave_out(pkg: &Package) -> bool {
    let mut folders = pkg.folders.iter();
    folders.any(|f| OPTIONAL.contains(&f.role.as_str()))
}

/// Puts the folders of `pkg` in these copies, or leaves them out.
pub fn keep_in_copies(apps: &Path, pkg: &Package, keep: bool) -> Result<(), String> {
    let mut off = left_out(apps);
    for f in &pkg.folders {
        if !OPTIONAL.contains(&f.role.as_str()) {
            continue;
        }
        match keep {
            true => off.remove(&f.role),
            false => off.insert(f.role.clone()),
        };
    }
    let file = apps.join(OFF);
    let said = |e: std::io::Error| format!("cannot write {}: {e}", file.display());
    if off.is_empty() {
        return match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(said(e)),
            _ => Ok(()),
        };
    }
    std::fs::create_dir_all(apps).map_err(said)?;
    let text: String = off.iter().map(|role| format!("{role}\n")).collect();
    crate::names::put(&file, &text, None)
}

/// The package without the folders of the roles that are left out.
pub fn without(pkg: &Package, off: &BTreeSet<String>) -> Package {
    let mut kept = pkg.clone();
    kept.folders.retain(|f| !off.contains(&f.role));
    kept
}

/// The folders of the package that need these copies.
pub fn folders(base: &Layout, pkg: &Package) -> Vec<PathBuf> {
    all_folders(base, &without(pkg, &left_out(&base.apps())))
}

/// Also the ones left out: who asks for a copy of one of them gets it.
pub fn all_folders(base: &Layout, pkg: &Package) -> Vec<PathBuf> {
    let kept = pkg.folders.iter().filter(|f| f.is_kept());
    kept.map(|f| base.data_root.join(f.default.trim_end_matches('/')))
        .collect()
}

/// Says that it was started here, and not in a terminal.
const ALONE: &str = "--setenv=ODISEUS_ALONE=1";

/// Starts it on its own, so that it goes on when the terminal closes.
pub fn start(program: &str) -> Result<(), String> {
    let unit = format!("--unit={UNIT}");
    let mut args = vec!["--quiet", "--collect", &unit];
    args.extend(["--description=Odiseus: copy of the large folders"]);
    // Whoever uses the server goes first.
    args.extend(["--property=Type=exec", "--property=IOSchedulingClass=idle"]);
    args.extend(["--nice=10", "--setenv=HOME=/root", ALONE, program]);
    args.extend(["photos", "copy"]);
    let o = system::run("systemd-run", &args, None, Duration::from_secs(20))
        .map_err(|e| e.to_string())?;
    match o.ok() || is_running() {
        true => Ok(()),
        false => Err(o.stderr.trim().to_owned()),
    }
}

pub fn is_running() -> bool {
    let args = ["is-active", "--quiet", UNIT];
    system::run("systemctl", &args, None, Duration::from_secs(10)).is_ok_and(|o| o.ok())
}

/// The program that makes the copies comes from Ubuntu.
fn have_restic() -> Result<(), String> {
    let there = || system::run("restic", &["version"], None, Duration::from_secs(20));
    match there() {
        Err(RunError::NotFound(_)) => {}
        Err(e) => return Err(e.to_string()),
        Ok(_) => return Ok(()),
    }
    let long = Duration::from_secs(900);
    // Its failure may be of another source: what matters is the next one.
    let _ = system::run("apt-get", &["update", "-q"], None, long);
    // On its own: stopping the copy in the middle of this would leave the packages of the
    // whole server half installed.
    let args = ["--quiet", "--wait", "--collect"];
    let apt = ["--setenv=DEBIAN_FRONTEND=noninteractive", "apt-get"];
    let what = ["install", "-y", "-q", "--no-install-recommends", "restic"];
    let args = [&args[..], &apt[..], &what[..]].concat();
    let o = system::run("systemd-run", &args, None, long).map_err(|e| e.to_string())?;
    match o.ok() {
        true => Ok(()),
        false => Err(
            "restic, which makes the copies, could not be installed. This says why: sudo apt install restic"
                .into(),
        ),
    }
}

/// Makes the password before the backup of the apps, so that every backup has the one of its
/// photos. Not if there may be copies already: they have theirs.
pub fn prepare(secrets: &SecretStore, plan: &Plan) -> Result<(), String> {
    if plan.large.as_ref().is_some_and(|l| !l.id.is_empty()) {
        return Ok(());
    }
    if crate::vault::is_there(&saving::folder(plan)?) {
        return Ok(());
    }
    secrets
        .get_or_create(PASSWORD)
        .map(drop)
        .map_err(|e| e.to_string())
}

/// How much is done of the one that runs now, if any does.
pub fn progress(state: &Path) -> Option<Progress> {
    if !lock::is_busy(&state.join("large.lock")) {
        return None;
    }
    let text = std::fs::read_to_string(state.join(PROGRESS)).unwrap_or_default();
    Some(serde_json::from_str(&text).unwrap_or_default())
}

/// For the panel. It is not worth failing for it.
fn tell(state: &Path, mut p: Progress) {
    p.by_hand = std::env::var_os("ODISEUS_ALONE").is_none();
    let text = serde_json::to_string(&p).unwrap_or_default();
    let _ = names::put(&state.join(PROGRESS), text, None);
}

/// The user cuts it. The next backup carries on.
pub fn stop(base: &Layout) -> Result<(), String> {
    if !is_running() {
        return Err(match progress(&base.state()) {
            Some(_) => "this copy was started in a terminal: stop it there, with Ctrl+C",
            None => "no second copy of your things is running",
        }
        .into());
    }
    let o = system::run("systemctl", &["stop", UNIT], None, Duration::from_secs(120))
        .map_err(|e| e.to_string())?;
    if !o.ok() {
        return Err(o.stderr.trim().to_owned());
    }
    let plan = saving::read(&base.state())?.unwrap_or_default();
    note(&plan.folder, base, stopped)
}

/// There is no folder left that needs a copy: nothing is owed, and nothing is wrong.
pub fn nothing_to_copy(base: &Layout) -> Result<(), String> {
    saving::change(&base.state(), |plan| {
        if let Some(l) = plan.as_mut().and_then(|p| p.large.as_mut()) {
            (l.owed, l.problem) = (None, None);
        }
        Ok(())
    })
}

fn stopped(l: &mut Large) {
    // It may have ended just before.
    if l.problem.is_some() {
        l.owed = None;
        l.problem = Some("you stopped the last one. The next backup carries on".into());
    }
}

/// A folder that cannot be copied now, and why.
pub type Wrong = (PathBuf, String);

/// Copies what is new in `folders`, and writes down how it went. `ready` is what the caller
/// saw before, so that it is written down too: nothing can be copied, or not these folders. The
/// others are, but it does not count as done.
pub fn copy(
    base: &Layout,
    secrets: &SecretStore,
    folders: &[PathBuf],
    ready: Result<Vec<(PathBuf, String)>, String>,
    now: impl Fn() -> u64,
) -> Result<(), String> {
    let state = base.state();
    // Whoever only looks at the lock holds it for an instant.
    let mut tries = 0;
    let _lock = loop {
        match lock::acquire(&state.join("large.lock")) {
            Ok(l) => break l,
            Err(_) if tries < 10 => std::thread::sleep(Duration::from_millis(100)),
            Err(_) => return Err("the folders are being copied already".into()),
        }
        tries += 1;
    };
    let plan = saving::read(&state)?.ok_or("there is no key yet: sudo odiseus backup key")?;
    tell(&state, Progress::default());
    let begun = now();
    note(&plan.folder, base, |l| {
        l.tried = begun;
        l.problem = Some("the last one was cut before it ended. The next one carries on".into());
    })?;
    let result = ready
        .and_then(|wrong| have_restic().map(|()| wrong))
        .and_then(|wrong| run(&plan, base, secrets, folders, wrong, &now));
    let _ = std::fs::remove_file(state.join(PROGRESS));
    let problem = result.as_ref().err().cloned();
    note(&plan.folder, base, |l| {
        l.problem = problem;
        // Another backup asked for one more meanwhile.
        if l.problem.is_none() && l.owed.is_some() {
            l.problem = Some("it is still to be made".into());
        }
    })?;
    result
}

fn run(
    plan: &Plan,
    base: &Layout,
    secrets: &SecretStore,
    folders: &[PathBuf],
    mut wrong: Vec<(PathBuf, String)>,
    now: &dyn Fn() -> u64,
) -> Result<(), String> {
    let state = base.state();
    let to = saving::folder(plan)?;
    if let Some(f) = folders.iter().find(|f| to.starts_with(f)) {
        return Err(format!(
            "the backups are inside {}, which is what has to be copied: choose another place",
            f.display()
        ));
    }
    let known = plan.large.clone().unwrap_or_default();
    let used = Some(known.id.as_str()).filter(|i| !i.is_empty());
    // Making it again would leave the copies that there are without their password.
    let password = base.secrets().join(PASSWORD);
    let good = |wrong: &[(PathBuf, String)]| -> Vec<PathBuf> {
        let is_wrong = |f: &PathBuf| wrong.iter().any(|(w, _)| w == f);
        folders.iter().filter(|f| !is_wrong(f)).cloned().collect()
    };
    let (sources, away) = sources(&good(&wrong), &known.sources)?;
    wrong.extend(away);
    let folders = good(&wrong);
    let whys: Vec<&str> = wrong.iter().map(|(_, why)| why.as_str()).collect();
    let whys = whys.join(". ");
    if folders.is_empty() {
        return Err(whys);
    }
    if used.is_some() || crate::vault::is_there(&to) {
        secrets
            .get(PASSWORD)
            .map_err(|e| format!("the password of the copies is lost: {e}"))?;
    } else {
        secrets.get_or_create(PASSWORD).map_err(|e| e.to_string())?;
    }
    let vault = Vault::new(&to, &password, &state.join("large-cache"));
    let id = vault.open(used)?;
    let begun = now();
    let last = plan.checks.get(&id).cloned().unwrap_or_default();
    // A bit less, or some weeks it would be the night after. And a clock that was wrong does
    // not put it off for ever.
    let week = last.at > begun || last.at + WEEK - DAY / 2 <= begun;
    if known.recipient != plan.recipient || week || !vault.has_key() {
        // Before the first photo goes in, there is a way to open it.
        vault.give_key(&id, &plan.recipient)?;
    }
    note(&plan.folder, base, |l| {
        l.id = id.clone();
        l.recipient = plan.recipient.clone();
        // What is known of the others is what will tell when they are right again.
        l.sources.extend(sources);
        l.damaged = last.damaged;
    })?;
    // Hours later there may be photos that were deleted meanwhile, and that backup names them.
    let fresh = known
        .owed
        .clone()
        .filter(|o| o.since.abs_diff(now()) < FRESH);
    // Nor does one that lacks a folder.
    let backup = fresh.filter(|_| wrong.is_empty()).and_then(|o| o.backup);
    let saved = {
        let mut tell = |p: Progress| tell(&state, p);
        vault.save(&folders, backup.as_deref(), &mut tell)
    }?;
    // From here on it only checks and puts in order what there is.
    tell(
        &state,
        Progress {
            copied: true,
            ..Default::default()
        },
    );
    if !saved.unread.is_empty() {
        return Err(format!(
            "{} could not be read, such as {}. The rest was copied",
            match saved.unread.len() {
                1 => "1 file".to_owned(),
                n => format!("{n} files"),
            },
            some(&saved.unread)
        ));
    }
    let at = now();
    if wrong.is_empty() {
        note(&plan.folder, base, |l| {
            l.at = at;
            l.size = saved.total;
        })?;
    }
    // Until here it is still asked for, or a cut would leave the rest for another day.
    let settled = |pair: Option<String>| {
        note(&plan.folder, base, |l| {
            // Unless another backup asked for one more meanwhile.
            if l.owed == known.owed {
                l.owed = None;
            }
            if pair.is_some() {
                l.pair = pair;
            }
        })
    };
    let read = week || last.damaged;
    if read && let Some(why) = vault.check(last.part)? {
        checked(
            base,
            &id,
            Checked {
                damaged: true,
                ..last
            },
        )?;
        note(&plan.folder, base, |l| l.damaged = true)?;
        // Trying again in two hours changes nothing.
        settled(None)?;
        // And nothing is taken away.
        return Err(format!("part of the copies is damaged: {why}"));
    }
    // Both, the one before and this: a cut here leaves the one before as the good one.
    // And the ones that are kept for what was removed, or deleted and added again, their photos
    // would be thinned away.
    let held = saving::read(&base.state())?.unwrap_or_default().held;
    let pairs: Vec<&str> = [&backup, &known.pair]
        .into_iter()
        .flatten()
        .chain(held.values())
        .map(String::as_str)
        .collect();
    vault.forget_old(week, &pairs)?;
    if read {
        let part = last.part + 1;
        let damaged = false;
        checked(base, &id, Checked { at, part, damaged })?;
        note(&plan.folder, base, |l| l.damaged = false)?;
    }
    // Trying again in two hours would only copy the same: the next backup asks for it.
    settled(backup)?;
    match wrong.is_empty() {
        true => Ok(()),
        false => Err(format!("{whys}. The rest was copied")),
    }
}

fn checked(base: &Layout, id: &str, how: Checked) -> Result<(), String> {
    saving::change(&base.state(), |plan| {
        if let Some(plan) = plan {
            plan.checks.insert(id.to_owned(), how);
        }
        Ok(())
    })
}

/// The disk of each folder now, and the folders that are not right. An empty folder, below a disk
/// that is away or in another one, would be copied as if the photos had been deleted.
fn sources(
    folders: &[PathBuf],
    before: &BTreeMap<PathBuf, Disk>,
) -> Result<(BTreeMap<PathBuf, Disk>, Vec<Wrong>), String> {
    let mut now = BTreeMap::new();
    let mut wrong = Vec::new();
    for f in folders {
        if !f.exists() {
            wrong.push((f.clone(), format!("{} does not exist", f.display())));
            continue;
        }
        let disk = disk_of(f)?;
        if before.get(f).is_some_and(|b| *b != disk) {
            let why = format!(
                "the disk of {} is not the one of the last copy: it may not be mounted. If you moved them to another one: sudo odiseus copies moved",
                f.display()
            );
            wrong.push((f.clone(), why));
            continue;
        }
        now.insert(f.clone(), disk);
    }
    Ok((now, wrong))
}

fn disk_of(folder: &Path) -> Result<Disk, String> {
    let path = folder.to_string_lossy();
    // Without a UUID, as in a network folder, what it is mounted from.
    for id in ["UUID", "SOURCE"] {
        let args = ["-n", "-r", "-o", id, "-T", &path];
        let o = system::run("findmnt", &args, None, Duration::from_secs(20))
            .map_err(|e| e.to_string())?;
        if let Some(id) = o
            .stdout
            .lines()
            .last()
            .filter(|l| o.ok() && !l.trim().is_empty())
        {
            let mount = preflight::mount_of(folder).ok_or("cannot see which disks are mounted")?;
            return Ok(Disk {
                mount: mount.to_string_lossy().into_owned(),
                id: id.trim().to_owned(),
            });
        }
    }
    Err(format!("cannot see which disk has {path}"))
}

/// The user says that the folders are on another disk now.
pub fn moved(base: &Layout) -> Result<(), String> {
    let plan = saving::read(&base.state())?.unwrap_or_default();
    note(&plan.folder, base, |l| l.sources.clear())
}

/// The folders of a backup of the apps, on another server.
pub struct Moved<'a> {
    /// The backup, beside which the copies are.
    pub file: &'a Path,
    /// Where the old server had its data folder.
    pub old_root: &'a Path,
    pub old_user: (u32, u32),
    pub new_user: (u32, u32),
}

/// The folders that a restore brought back, so that the second try knows its own.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
struct Brought {
    backup: String,
    /// Each one's number in its disk, and when it was made. They do not change with its name.
    folders: BTreeMap<PathBuf, (u64, u64)>,
}

/// Brings back the photos that go with a backup, before the apps that name them. It never adds
/// to a folder that has something else.
pub fn bring_all(
    base: &Layout,
    pkg: &Package,
    moved: &Moved,
    key: &str,
    say: &dyn Fn(&str),
) -> Result<(), String> {
    let from = std::fs::canonicalize(moved.file).map_err(|e| e.to_string())?;
    let name = from.file_name().unwrap_or_default().to_string_lossy();
    let record = base.state().join("photos-brought.json");
    let text = std::fs::read_to_string(&record).unwrap_or_default();
    let mut brought: Brought = serde_json::from_str(&text).unwrap_or_default();
    if brought.backup != name {
        brought = Brought {
            backup: name.clone().into_owned(),
            ..Default::default()
        };
    }
    let mut wanted = Vec::new();
    for f in pkg.folders.iter().filter(|f| f.is_kept()) {
        let folder = f.default.trim_end_matches('/');
        let to = base.data_root.join(folder);
        if exists(&to)? && !is_empty(&to)? && brought.folders.get(&to) == Some(&number(&to)?) {
            say(&format!("{} is back already.", to.display()));
            continue;
        }
        if exists(&to)? && preflight::mount_of(&to).as_deref() == Some(&to) {
            return Err(format!(
                "a disk is mounted in {} itself, and it has to be in the folder above. Unmount it, or mount it in another place and choose that with --data-root",
                to.display()
            ));
        }
        if exists(&to)? && !is_empty(&to)? {
            return Err(format!(
                "{} already has files, and nothing is mixed with them. Move them to another place and run this again. Or, to go on with what there is: --without-copies",
                to.display()
            ));
        }
        wanted.push((moved.old_root.join(folder), to));
    }
    if wanted.is_empty() {
        return Ok(());
    }
    let beside = from.parent().ok_or("the backup is not in a folder")?;
    if !vault::is_there(beside) {
        return Err(format!(
            "the copies of your photos and files are not beside {}. Use the file in the folder where Odiseus wrote it, on the disk of the backups. To go on without them: --without-copies",
            moved.file.display()
        ));
    }
    have_restic()?;
    // It opens every photo, so it is only here while this lasts.
    let of = "bringing-photos-";
    for old in std::fs::read_dir(base.state())
        .map_err(|e| e.to_string())?
        .flatten()
    {
        // One that was cut.
        if old.file_name().to_string_lossy().starts_with(of) {
            std::fs::remove_dir_all(old.path()).map_err(|e| e.to_string())?;
        }
    }
    let private = tempfile::Builder::new()
        .prefix(of)
        .tempdir_in(base.state())
        .map_err(|e| e.to_string())?;
    let password = private.path().join("password");
    let opened = vault::password(beside, key).map_err(|e| {
        format!("the copies of your photos and files did not open: {e}. If you changed your key, they open with the last one: use a backup made after that")
    })?;
    names::put(&password, opened, None)?;
    let vault = Vault::new(beside, &password, &private.path().join("cache"));
    let copies = vault.copies()?;
    // All of them before any: one that never had a copy, as those of a package that was added the
    // last day, does not keep the others from coming.
    let mut chosen = Vec::new();
    let mut none = Vec::new();
    for (from, to) in wanted {
        match choose(&copies, &from, &name) {
            Some(copy) => chosen.push((copy, from, to)),
            None => none.push(from.display().to_string()),
        }
    }
    let none = none.join(" or ");
    // The rest may have come before, in a run that was cut.
    if chosen.is_empty() && brought.folders.is_empty() {
        return Err(format!(
            "there is no copy of {none}. To go on without it: --without-copies"
        ));
    }
    if !none.is_empty() {
        say(&format!(
            "NOTE: there is NO COPY of {none}: what was in it does not come back. The rest does."
        ));
    }
    for (_, _, to) in &chosen {
        vault::clear_cut(to)?;
    }
    // The size is of a copy with all of its folders, so it says something if all of them come.
    let comes = |c: &Copy, f: &PathBuf| {
        let mut all = chosen.iter();
        all.any(|(copy, from, _)| copy.id == c.id && from == f)
    };
    let whole = chosen.iter().map(|(copy, _, _)| *copy);
    let whole = whole.filter(|c| c.paths.iter().all(|f| comes(c, f)));
    let sizes: BTreeMap<&str, u64> = whole.map(|c| (c.id.as_str(), c.size())).collect();
    if !sizes.is_empty() {
        vault::fits(sizes.values().sum(), &base.data_root)?;
    }
    for (copy, from, to) in chosen {
        if !copy.follows(&name) {
            say(
                "NOTE: the copy of the same night as this backup is not there. The newest one is used: some photos or files may not be shown by the app, or be missing in it.",
            );
        }
        if !copy.whole() {
            say("NOTE: that copy lacks some file that could not be read then.");
        }
        say(&format!(
            "Bringing back {}, as it was on {}. It can take hours.",
            to.display(),
            copy.day()
        ));
        make_way(&base.data_root, &to, moved.new_user)?;
        brought.folders.remove(&to);
        let settle = |dir: &Path| {
            crate::backup::give(dir, moved.old_user, moved.new_user)?;
            let m = std::fs::metadata(dir).map_err(|e| e.to_string())?;
            if m.uid() == 0 && moved.new_user.0 != 0 {
                // The copy does not say of whom it was.
                own(dir, moved.new_user)?;
            }
            // Before it takes its name: a cut after that finds it here.
            let mut now = brought.clone();
            now.folders.insert(to.clone(), number(dir)?);
            let text = serde_json::to_string(&now).map_err(|e| e.to_string())?;
            names::put(&record, text, None)
        };
        match vault.bring_back(copy, &from, None, &to, &settle)? {
            Back::All => {
                brought.folders.insert(to.clone(), number(&to)?);
            }
            Back::Cut { folder, why } => {
                return Err(format!(
                    "bringing back {} was stopped before the end: {why}. Run the same command again. What came until then is in {}: delete it when you have the rest, or before if there is no room for both",
                    to.display(),
                    folder.display()
                ));
            }
            Back::Some { folder, lost } => {
                return Err(format!(
                    "not all of {} came back. What did is in {}, and {} files are wrong or missing, such as {}. To go on with what there is, rename that folder to {} and run the same command again",
                    to.display(),
                    folder.display(),
                    lost.len(),
                    some(&lost),
                    to.display()
                ));
            }
        }
    }
    Ok(())
}

/// The first one after the backup: the app names what was there then. If it is gone, the newest.
fn choose<'a>(copies: &'a [Copy], folder: &Path, backup: &str) -> Option<&'a Copy> {
    let of = |whole| {
        let has = move |c: &&Copy| c.paths.iter().any(|p| p == folder) && c.whole() == whole;
        copies.iter().filter(has)
    };
    let mut same = of(true).chain(of(false)).filter(|c| c.follows(backup));
    same.next()
        .or_else(|| of(true).next_back().or(of(false).next_back()))
}

fn number(folder: &Path) -> Result<(u64, u64), String> {
    let bad = |e: std::io::Error| format!("{}: {e}", folder.display());
    let m = std::fs::metadata(folder).map_err(bad)?;
    let made = m
        .created()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    Ok((m.ino(), made.map_or(0, |t| t.as_nanos() as u64)))
}

fn own(dir: &Path, user: (u32, u32)) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let bad = |e: std::io::Error| format!("{}: {e}", dir.display());
    std::os::unix::fs::chown(dir, Some(user.0), Some(user.1)).map_err(bad)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o775)).map_err(bad)
}

/// The folders above `to`, as an install makes them.
fn make_way(root: &Path, to: &Path, user: (u32, u32)) -> Result<(), String> {
    let above = to.ancestors().skip(1).take_while(|p| p.starts_with(root));
    let above: Vec<&Path> = above.collect();
    for dir in above.into_iter().rev() {
        if real_dir(dir)? {
            continue;
        }
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        own(dir, user)?;
    }
    Ok(())
}

/// The vault of this server, as its last copy left it.
pub(crate) fn own_vault(base: &Layout) -> Result<Vault, String> {
    let plan = saving::read(&base.state())?.unwrap_or_default();
    let known = plan.large.as_ref().map(|l| l.id.clone());
    let id = known
        .filter(|i| !i.is_empty())
        .ok_or("there is no second copy of your things yet: sudo odiseus backup now")?;
    let vault = Vault::new(
        &saving::folder(&plan)?,
        &base.secrets().join(PASSWORD),
        &base.state().join("large-cache"),
    );
    vault.open(Some(&id))?;
    Ok(vault)
}

/// The copies that there are, newest first.
pub fn list(base: &Layout) -> Result<Vec<Copy>, String> {
    let mut all = own_vault(base)?.copies()?;
    all.reverse();
    Ok(all)
}

/// Where a path, as the user sees it inside the data folder, is in a copy. It may be of a server
/// that had it in another place.
pub(crate) fn in_copy(copy: &Copy, what: &Path) -> Option<PathBuf> {
    copy.paths.iter().find_map(|folder| {
        let mut starts = what.ancestors().filter(|s| *s != Path::new(""));
        let start = starts.find(|s| s.is_relative() && folder.ends_with(s))?;
        Some(folder.join(what.strip_prefix(start).ok()?))
    })
}

/// Brings one folder or one photo of a given copy to a new folder, beside the present ones.
pub fn bring_one(base: &Layout, id: &str, what: &Path, to: &Path) -> Result<Back, String> {
    let vault = own_vault(base)?;
    let copies = vault.copies()?;
    let mut found = copies
        .iter()
        .filter(|c| !id.is_empty() && c.id.starts_with(id));
    let copy = match (found.next(), found.next()) {
        (Some(copy), None) => copy,
        (None, _) => return Err(format!("there is no copy {id}. See: sudo odiseus copies")),
        _ => {
            return Err(format!(
                "{id} is the start of several copies: write more of it"
            ));
        }
    };
    let what = in_copy(copy, what).unwrap_or_else(|| base.data_root.join(what));
    let file = vault
        .is_file(copy, &what)?
        .ok_or_else(|| format!("{} is not in that copy", what.display()))?;
    let (Some(parent), Some(name)) = (what.parent(), what.file_name()) else {
        return Err(format!("{} is not a file or a folder", what.display()));
    };
    let name = name.to_string_lossy();
    let nothing = |_: &Path| Ok(());
    match file {
        true => vault.bring_back(copy, parent, Some(&name), to, &nothing),
        false => vault.bring_back(copy, &what, None, to, &nothing),
    }
}

/// Three of them, to know what it is about.
pub fn some(all: &[String]) -> String {
    let three: Vec<&str> = all.iter().take(3).map(String::as_str).collect();
    three.join(", ")
}

/// Writes in the plan, if it still is about the same folder.
fn note(folder: &Path, base: &Layout, f: impl FnOnce(&mut Large)) -> Result<(), String> {
    saving::change(&base.state(), |plan| {
        if let Some(plan) = plan.as_mut().filter(|p| p.folder == folder) {
            f(plan.large.get_or_insert_default());
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_is_left_out_of_the_copies_is_not_copied_until_chosen_again() {
        let d = tempfile::tempdir().unwrap();
        let apps = d.path().join("apps");
        let music = crate::package::official("music").unwrap();
        let music = crate::package::check(music).unwrap();
        keep_in_copies(&apps, &music, false).unwrap();
        assert_eq!(left_out(&apps), BTreeSet::from(["media.music".to_owned()]));
        assert!(
            without(&music, &left_out(&apps))
                .folders
                .iter()
                .all(|f| !f.is_kept())
        );
        // Photos always go.
        let photos = crate::package::official("photos").unwrap();
        let photos = crate::package::check(photos).unwrap();
        keep_in_copies(&apps, &photos, false).unwrap();
        assert!(!left_out(&apps).contains("photos"));
        keep_in_copies(&apps, &music, true).unwrap();
        assert!(left_out(&apps).is_empty());
        assert!(!apps.join(OFF).exists());
    }

    use super::*;
    use crate::saving::Every;
    use std::fs;

    #[test]
    fn what_the_user_stops_waits_for_the_next_backup() {
        let mut l = Large::default();
        stopped(&mut l);
        assert_eq!(l.problem, None, "it had ended well just before");
        l.owe(None, 1);
        l.damaged = true;
        stopped(&mut l);
        assert!(l.owed.is_none() && l.problem.unwrap().contains("next backup"));
        assert!(l.damaged, "that is still true");
    }

    #[test]
    fn a_night_and_the_next_ones() {
        let d = tempfile::tempdir().unwrap();
        let mut base = Layout::standard(0, 0, "Etc/UTC");
        base.root = d.path().join("srv");
        base.data_root = d.path().join("data");
        let photos = base.data_root.join("photos");
        for dir in [&base.state(), &photos] {
            fs::create_dir_all(dir).unwrap();
        }
        fs::write(photos.join("a.jpg"), "a photo").unwrap();
        let me = std::os::unix::fs::MetadataExt::uid(&fs::metadata(&photos).unwrap());
        let secrets = SecretStore::open(&base.secrets(), me).unwrap();
        let state = base.state();
        let go = |at: u64| {
            copy(
                &base,
                &secrets,
                std::slice::from_ref(&photos),
                Ok(Vec::new()),
                || at,
            )
        };
        let large = || saving::read(&state).unwrap().unwrap().large.unwrap();
        assert!(go(1).unwrap_err().contains("key"));

        let (key, recipient) = saving::new_key();
        saving::use_key(&state, &recipient).unwrap();
        saving::schedule(&state, &base.root, None, Every::Day, 1).unwrap();
        let plan = saving::read(&state).unwrap().unwrap();
        prepare(&secrets, &plan).unwrap();
        let before = secrets.get(PASSWORD).unwrap();
        go(10 * WEEK).unwrap();
        assert_eq!(secrets.get(PASSWORD).unwrap(), before);
        let first = large();
        let checks = || saving::read(&state).unwrap().unwrap().checks;
        let id = first.id.clone();
        let check = || checks()[&id].clone();
        let good = |at, part| Checked {
            at,
            part,
            damaged: false,
        };
        // A command that another test is starting holds a copy of the lock until it runs, so
        // the lock can outlive its owner for an instant.
        let free = |_: &u32| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            progress(&state).is_none()
        };
        assert!((0..500u32).any(|n| free(&n)), "the lock was never let go");
        let held = lock::acquire(&state.join("large.lock")).unwrap();
        let half = Progress {
            done: 1,
            total: 2,
            ..Default::default()
        };
        assert_eq!(progress(&state), Some(Progress::default()));
        names::put(
            &state.join(PROGRESS),
            serde_json::to_string(&half).unwrap(),
            None,
        )
        .unwrap();
        assert_eq!(progress(&state), Some(half));
        drop(held);
        assert_eq!((first.at, check()), (10 * WEEK, good(10 * WEEK, 1)));
        assert!(first.problem.is_none() && first.size == 7);
        let to = saving::read(&state).unwrap().unwrap().folder;
        let opened = crate::vault::password(&to, &key).unwrap();
        assert_eq!(opened.trim(), secrets.get(PASSWORD).unwrap().trim());

        // The backup of the apps asks for one. If it cannot be made, it is still asked for.
        let used = saving::read(&state).unwrap().unwrap();
        saving::ended(&state, &used, Err("no room"), None, true, 10 * WEEK + 5).unwrap();
        assert!(large().owed.is_some() && large().problem.is_some());
        let e = copy(&base, &secrets, &[], Err("no disk".into()), || 1);
        assert_eq!(e.unwrap_err(), "no disk");
        assert!(large().owed.is_some() && large().problem.unwrap() == "no disk");
        // Its key was deleted.
        fs::remove_file(to.join("large-folders-key.age")).unwrap();

        // The next night only copies. A new key opens it too.
        let (other, recipient) = saving::new_key();
        saving::use_key(&state, &recipient).unwrap();
        go(10 * WEEK + 9).unwrap();
        assert_eq!((large().at, check()), (10 * WEEK + 9, good(10 * WEEK, 1)));
        assert!(crate::vault::password(&to, &other).is_ok() && large().owed.is_none());

        // Its disk is away, and below there is an empty folder.
        saving::change(&state, |p| {
            let large = p.as_mut().unwrap().large.as_mut().unwrap();
            let disk = large.sources.get_mut(&photos).unwrap();
            // The same place, and another disk in it.
            disk.id = "another".into();
            Ok(())
        })
        .unwrap();
        assert!(go(10 * WEEK + 12).unwrap_err().contains("not be mounted"));
        moved(&base).unwrap();

        // It goes with the backup of the apps just before, and not with an older one.
        let owe = |name: &str, since| {
            saving::change(&state, |p| {
                let large = p.as_mut().unwrap().large.as_mut().unwrap();
                large.owe(Some(name.into()), since);
                Ok(())
            })
            .unwrap();
        };
        owe("one.age", 10 * WEEK);
        go(10 * WEEK + 10).unwrap();
        assert_eq!(
            (large().pair.as_deref(), large().owed),
            (Some("one.age"), None)
        );
        owe("two.age", 10 * WEEK - FRESH);
        go(10 * WEEK + 13).unwrap();
        assert_eq!(
            (large().pair.as_deref(), large().owed),
            (Some("one.age"), None)
        );

        // Without its password it is not made again.
        let file = base.secrets().join(PASSWORD);
        let text = fs::read(&file).unwrap();
        fs::remove_file(&file).unwrap();
        prepare(&secrets, &saving::read(&state).unwrap().unwrap()).unwrap();
        prepare(&secrets, &plan).unwrap();
        assert!(go(10 * WEEK + 20).unwrap_err().contains("is lost"));
        assert!(!file.exists() && large().problem.unwrap().contains("is lost"));
        assert_eq!(large().at, 10 * WEEK + 13);
        crate::names::put(&file, text, None).unwrap();

        // The photos are not there: nothing is copied, and nothing is forgotten.
        fs::rename(&photos, d.path().join("away")).unwrap();
        assert!(go(11 * WEEK).unwrap_err().contains("does not exist"));
        fs::rename(d.path().join("away"), &photos).unwrap();
        go(11 * WEEK).unwrap();
        assert_eq!((large().id, large().problem), (first.id, None));
        assert_eq!(check(), good(11 * WEEK, 2));

        // Damage is told until that very part is good.
        let data = to.join("large-folders/data");
        let mut packs = Vec::new();
        for dir in fs::read_dir(&data).unwrap() {
            packs.extend(fs::read_dir(dir.unwrap().path()).unwrap());
        }
        let packs: Vec<_> = packs.into_iter().map(|p| p.unwrap().path()).collect();
        let bytes: Vec<_> = packs.iter().map(|p| fs::read(p).unwrap()).collect();
        for (p, bytes) in packs.iter().zip(&bytes) {
            fs::remove_file(p).unwrap();
            fs::write(p, vec![0; bytes.len()]).unwrap();
        }
        saving::change(&state, |p| {
            let check = p.as_mut().unwrap().checks.get_mut(&id).unwrap();
            // The part of the first pack: restic goes by the start of its name.
            let name = packs[0].file_name().unwrap().to_string_lossy().into_owned();
            check.part = u64::from_str_radix(&name[..2], 16).unwrap() % 13;
            check.at = 0;
            Ok(())
        })
        .unwrap();
        let part = check().part;
        owe("bad.age", 12 * WEEK);
        for night in 1..3 {
            let e = go(12 * WEEK + night).unwrap_err();
            assert!(e.contains("damaged"), "{e}");
            assert!(large().damaged && check().damaged && check().part == part);
            assert_eq!(large().pair.as_deref(), Some("one.age"));
            assert!(large().owed.is_none());
        }
        for (p, bytes) in packs.iter().zip(&bytes) {
            fs::write(p, bytes).unwrap();
        }
        // Another disk meanwhile does not make it forget.
        let elsewhere = d.path().join("elsewhere");
        let change = |to: &Path| {
            saving::change(&state, |p| {
                let plan = p.as_mut().unwrap();
                plan.folder = to.to_owned();
                plan.large = None;
                Ok(())
            })
            .unwrap();
        };
        fs::create_dir(&elsewhere).unwrap();
        change(&elsewhere);
        go(12 * WEEK + 4).unwrap();
        assert!(!large().damaged && large().id != id && check().damaged);
        change(&to);
        go(12 * WEEK + 5).unwrap();
        assert!(!large().damaged && large().problem.is_none());
        assert_eq!(check(), good(12 * WEEK + 5, part + 1));

        // One photo, beside the ones that there are.
        let copies = list(&base).unwrap();
        let new = d.path().join("one");
        let what = Path::new("photos/a.jpg");
        let back = bring_one(&base, &copies[0].id[..8], what, &new).unwrap();
        assert_eq!(back, Back::All);
        assert_eq!(fs::read(new.join("a.jpg")).unwrap(), b"a photo");
        assert!(bring_one(&base, "zz", what, &new).is_err());
        // Also if the data was in another place when it was made.
        let mut elsewhere = base.clone();
        elsewhere.data_root = d.path().join("data3");
        let new2 = d.path().join("one2");
        bring_one(&elsewhere, &copies[0].id, what, &new2).unwrap();
        assert!(new2.join("a.jpg").exists());
        assert!(bring_one(&base, "", what, &new).is_err());

        // With a second folder that is not right, the first one is copied all the same. It is
        // told, and does not count as the copy that goes with a backup.
        let files = base.data_root.join("files");
        let two = [files.clone(), photos.clone()];
        let both = |at: u64, wrong| copy(&base, &secrets, &two, Ok(wrong), || at);
        owe("three.age", 13 * WEEK);
        let at = large().at;
        let e = both(13 * WEEK, Vec::new()).unwrap_err();
        assert!(e.contains("files does not exist. The rest"), "{e}");
        assert!(!copies.contains(&list(&base).unwrap()[0]));
        assert_eq!(list(&base).unwrap()[0].paths, vec![photos.clone()]);
        assert!(large().at == at && large().owed.is_none());
        assert_ne!(large().pair.as_deref(), Some("three.age"));
        fs::create_dir(&files).unwrap();
        let moved_away = vec![(files.clone(), "it is in another place".to_owned())];
        assert!(
            both(13 * WEEK + 1, moved_away)
                .unwrap_err()
                .contains("another place")
        );
        // It was put in order all the same: the week is the one of that copy.
        assert_eq!(check().at, 13 * WEEK);
        owe("three.age", 13 * WEEK);
        both(13 * WEEK + 2, Vec::new()).unwrap();
        assert_eq!(large().pair.as_deref(), Some("three.age"));
        assert_eq!(list(&base).unwrap()[0].paths, two);

        // Another server, with its data in another place, and the disk of the backups.
        let pkg = crate::package::Package {
            name: "p".into(),
            version: semver::Version::new(1, 0, 0),
            description: String::new(),
            services: Vec::new(),
            folders: vec![crate::package::Folder {
                role: "photos".into(),
                default: "photos".into(),
            }],
            connections: Vec::new(),
        };
        let mut there = base.clone();
        there.root = d.path().join("srv2");
        there.data_root = d.path().join("data2/deep");
        fs::create_dir_all(there.state()).unwrap();
        let file = to.join("odiseus-backup-1.tar.age");
        fs::write(&file, "apps").unwrap();
        let gid = std::os::unix::fs::MetadataExt::gid(&fs::metadata(&photos).unwrap());
        let moved = |file| Moved {
            file,
            old_root: &base.data_root,
            old_user: (me, gid),
            new_user: (me, gid),
        };
        let bring = |file, key| bring_all(&there, &pkg, &moved(file), key, &|_| {});
        // The file alone is not enough, and says so.
        let alone = d.path().join("alone.age");
        fs::write(&alone, "apps").unwrap();
        assert!(
            bring(&alone, &other)
                .unwrap_err()
                .contains("--without-copies")
        );
        assert!(bring(&file, &key).is_err(), "it was for the first key");
        bring(&file, &other).unwrap();
        let photo = there.data_root.join("photos/a.jpg");
        assert_eq!(fs::read(&photo).unwrap(), b"a photo");
        // Again: what is there stays. And the password does not, also if it was cut.
        fs::create_dir(there.state().join("bringing-photos-x")).unwrap();
        fs::remove_dir_all(there.data_root.join("photos")).unwrap();
        bring(&file, &other).unwrap();
        assert_eq!(fs::read(&photo).unwrap(), b"a photo");
        fs::write(&photo, "newer").unwrap();
        bring(&file, &other).unwrap();
        assert_eq!(fs::read(&photo).unwrap(), b"newer");
        assert_eq!(fs::read_dir(there.state()).unwrap().count(), 1);
        // Files of somebody else are neither mixed nor taken for the photos.
        let photos = there.data_root.join("photos");
        fs::rename(&photos, d.path().join("moved")).unwrap();
        fs::create_dir(&photos).unwrap();
        fs::write(photos.join("b.jpg"), "other").unwrap();
        let e = bring(&file, &other).unwrap_err();
        assert!(e.contains("already has files"), "{e}");
        // The same folder with its name back is known.
        fs::remove_dir_all(&photos).unwrap();
        fs::rename(d.path().join("moved"), &photos).unwrap();
        bring(&file, &other).unwrap();
        // A folder that never had a copy does not keep the photos from coming.
        let mut more = pkg.clone();
        more.folders.insert(
            0,
            crate::package::Folder {
                role: "files".into(),
                default: "never".into(),
            },
        );
        fs::remove_dir_all(&photos).unwrap();
        let said = std::cell::RefCell::new(String::new());
        let hear = |s: &str| said.borrow_mut().push_str(s);
        bring_all(&there, &more, &moved(&file), &other, &hear).unwrap();
        assert!(said.borrow().contains("NO COPY") && photo.exists());
        // Again, as after a cut: the photos are here, and the other one is still told.
        said.borrow_mut().clear();
        bring_all(&there, &more, &moved(&file), &other, &hear).unwrap();
        assert!(said.borrow().contains("NO COPY"));
        let another = to.join("odiseus-backup-2.tar.age");
        fs::write(&another, "apps").unwrap();
        assert!(bring(&another, &other).is_err(), "it is of another backup");
    }
}
