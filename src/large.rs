//! The copy of the folders that cannot be downloaded again (spec: docs/specs/photo-backups.md).
//!
//! It follows each backup in the chosen folder, on its own: the first one can take hours, and
//! nothing else waits for it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::compose::Layout;
use crate::lock;
use crate::package::Package;
use crate::preflight;
use crate::saving::{self, Plan};
use crate::secrets::SecretStore;
use crate::system::{self, RunError};
use crate::vault::Vault;

/// The password of the copies, among the secrets of this server.
pub const PASSWORD: &str = "large-folders.password";
/// The one that runs. systemd starts no second one with the same name.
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

/// The folders of the package that need these copies.
pub fn folders(base: &Layout, pkg: &Package) -> Vec<PathBuf> {
    let kept = pkg.folders.iter().filter(|f| f.is_kept());
    kept.map(|f| base.data_root.join(f.default.trim_end_matches('/')))
        .collect()
}

/// Starts it on its own, so that it goes on when the terminal closes.
pub fn start(program: &str) -> Result<(), String> {
    let unit = format!("--unit={UNIT}");
    let mut args = vec!["--quiet", "--collect", &unit];
    args.extend(["--description=Odiseus: copy of the large folders"]);
    // Whoever uses the server goes first.
    args.extend(["--property=Type=exec", "--property=IOSchedulingClass=idle"]);
    args.extend(["--nice=10", "--setenv=HOME=/root", program]);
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
    let args = ["install", "-y", "-q", "--no-install-recommends", "restic"];
    let o = system::run("apt-get", &args, None, long).map_err(|e| e.to_string())?;
    match o.ok() {
        true => Ok(()),
        false => Err(format!(
            "restic, which makes the copies, could not be installed: {}",
            o.stderr.lines().last().unwrap_or("")
        )),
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

/// Copies what is new in `folders`, and writes down how it went. `ready` is what the caller
/// saw before, so that it is written down too.
pub fn copy(
    base: &Layout,
    secrets: &SecretStore,
    folders: &[PathBuf],
    ready: Result<(), String>,
    now: impl Fn() -> u64,
) -> Result<(), String> {
    let state = base.state();
    let _lock = lock::acquire(&state.join("large.lock"))
        .map_err(|_| "the folders are being copied already")?;
    let plan = saving::read(&state)?.ok_or("there is no key yet: sudo odiseus backup key")?;
    let begun = now();
    note(&plan.folder, base, |l| {
        l.tried = begun;
        l.problem = Some("the last one was cut before it ended. The next one carries on".into());
    })?;
    let result = ready
        .and_then(|()| have_restic())
        .and_then(|()| run(&plan, base, secrets, folders, &now));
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
    let sources = sources(folders, &known.sources)?;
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
        l.sources = sources;
        l.damaged = last.damaged;
    })?;
    // Hours later there may be photos that were deleted meanwhile, and that backup names them.
    let fresh = known
        .owed
        .clone()
        .filter(|o| o.since.abs_diff(now()) < FRESH);
    let backup = fresh.and_then(|o| o.backup);
    let saved = vault.save(folders, backup.as_deref())?;
    if !saved.unread.is_empty() {
        let some: Vec<&str> = saved.unread.iter().take(3).map(String::as_str).collect();
        return Err(format!(
            "{} could not be read, such as {}. The rest was copied",
            match saved.unread.len() {
                1 => "1 file".to_owned(),
                n => format!("{n} files"),
            },
            some.join(", ")
        ));
    }
    let at = now();
    note(&plan.folder, base, |l| {
        l.at = at;
        l.size = saved.total;
    })?;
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
    let pairs: Vec<&str> = [&backup, &known.pair]
        .into_iter()
        .flatten()
        .map(String::as_str)
        .collect();
    vault.forget_old(week, &pairs)?;
    if read {
        let part = last.part + 1;
        let damaged = false;
        checked(base, &id, Checked { at, part, damaged })?;
        note(&plan.folder, base, |l| l.damaged = false)?;
    }
    settled(backup)
}

fn checked(base: &Layout, id: &str, how: Checked) -> Result<(), String> {
    saving::change(&base.state(), |plan| {
        if let Some(plan) = plan {
            plan.checks.insert(id.to_owned(), how);
        }
        Ok(())
    })
}

/// The disk of each folder now. An empty folder, below a disk that is away or in another one,
/// would be copied as if the photos had been deleted.
fn sources(
    folders: &[PathBuf],
    before: &BTreeMap<PathBuf, Disk>,
) -> Result<BTreeMap<PathBuf, Disk>, String> {
    let mut now = BTreeMap::new();
    for f in folders {
        if !f.exists() {
            return Err(format!("{} does not exist", f.display()));
        }
        let disk = disk_of(f)?;
        if before.get(f).is_some_and(|b| *b != disk) {
            return Err(format!(
                "the disk of {} is not the one of the last copy: it may not be mounted. If you moved your photos to another one: sudo odiseus photos moved",
                f.display()
            ));
        }
        now.insert(f.clone(), disk);
    }
    Ok(now)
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
    use super::*;
    use crate::saving::Every;
    use std::fs;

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
                Ok(()),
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
    }
}
