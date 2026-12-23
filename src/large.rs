//! The copy of the folders that cannot be downloaded again (spec: docs/specs/photo-backups.md).
//!
//! It follows each backup in the chosen folder, on its own: the first one can take hours, and
//! nothing else waits for it.

use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::compose::Layout;
use crate::lock;
use crate::package::Package;
use crate::saving::{self, Plan};
use crate::secrets::SecretStore;
use crate::system::{self, RunError};
use crate::vault::Vault;

/// The password of the copies, among the secrets of this server.
pub const PASSWORD: &str = "large-folders.password";
/// The one that runs. systemd starts no second one with the same name.
pub const UNIT: &str = "odiseus-large-folders";
const WEEK: u64 = 7 * 24 * 3600;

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
    /// When a part of it was last read again and was good.
    #[serde(default)]
    pub checked: u64,
    /// Why the last one did not end well.
    #[serde(default)]
    pub problem: Option<String>,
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
    args.extend(["backup", "folders"]);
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

/// Copies what is new in `folders`, and writes down how it went.
pub fn copy(
    base: &Layout,
    secrets: &SecretStore,
    folders: &[PathBuf],
    now: impl Fn() -> u64,
) -> Result<(), String> {
    let state = base.state();
    let _lock = lock::acquire(&state.join("large.lock"))
        .map_err(|_| "the folders are being copied already")?;
    let plan = saving::read(&state)?.ok_or("there is no key yet: sudo odiseus backup key")?;
    note(&plan, base, |l| {
        l.problem = Some("the last copy was cut before it ended. The next one carries on".into());
    })?;
    let result = have_restic().and_then(|()| run(&plan, base, secrets, folders, &now));
    let problem = result.as_ref().err().cloned();
    note(&plan, base, |l| l.problem = problem)?;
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
    let backup = plan.made.last().and_then(|m| m.file.file_name());
    let backup = backup.map(|n| n.to_string_lossy().into_owned());
    if used.is_some() || crate::vault::is_there(&to) {
        secrets
            .get(PASSWORD)
            .map_err(|e| format!("the password of the copies is lost: {e}"))?;
    } else {
        secrets.get_or_create(PASSWORD).map_err(|e| e.to_string())?;
    }
    let vault = Vault::new(&to, &password, &state.join("large-cache"));
    let id = vault.open(used)?;
    if known.recipient != plan.recipient {
        // Before the first photo goes in, there is a way to open it.
        vault.give_key(&id, &plan.recipient)?;
    }
    note(plan, base, |l| {
        l.id = id.clone();
        l.recipient = plan.recipient.clone();
    })?;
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
    note(plan, base, |l| {
        l.at = at;
        l.size = saved.total;
    })?;
    // A clock that was wrong does not put it off for ever.
    let week = known.checked > at || known.checked + WEEK <= at;
    if week {
        // Before anything is taken away.
        vault.check(at)?;
    }
    vault.forget_old(week)?;
    if week {
        note(plan, base, |l| l.checked = at)?;
    }
    Ok(())
}

/// Writes in the plan, if it still is about the same folder.
fn note(used: &Plan, base: &Layout, f: impl FnOnce(&mut Large)) -> Result<(), String> {
    saving::change(&base.state(), |plan| {
        if let Some(plan) = plan.as_mut().filter(|p| p.folder == used.folder) {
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
        let go = |at: u64| copy(&base, &secrets, std::slice::from_ref(&photos), || at);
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
        assert_eq!((first.at, first.checked), (10 * WEEK, 10 * WEEK));
        assert!(first.problem.is_none() && first.size == 7);
        let to = saving::read(&state).unwrap().unwrap().folder;
        let opened = crate::vault::password(&to, &key).unwrap();
        assert_eq!(opened.trim(), secrets.get(PASSWORD).unwrap().trim());

        // The next night only copies. A new key opens it too.
        let (other, recipient) = saving::new_key();
        saving::use_key(&state, &recipient).unwrap();
        go(10 * WEEK + 9).unwrap();
        assert_eq!((large().at, large().checked), (10 * WEEK + 9, 10 * WEEK));
        assert!(crate::vault::password(&to, &other).is_ok());

        // Without its password it is not made again.
        let file = base.secrets().join(PASSWORD);
        let text = fs::read(&file).unwrap();
        fs::remove_file(&file).unwrap();
        prepare(&secrets, &saving::read(&state).unwrap().unwrap()).unwrap();
        prepare(&secrets, &plan).unwrap();
        assert!(go(10 * WEEK + 20).unwrap_err().contains("is lost"));
        assert!(!file.exists() && large().problem.unwrap().contains("is lost"));
        assert_eq!(large().at, 10 * WEEK + 9);
        crate::names::put(&file, text, None).unwrap();

        // The photos are not there: nothing is copied, and nothing is forgotten.
        fs::rename(&photos, d.path().join("away")).unwrap();
        assert!(go(11 * WEEK).unwrap_err().contains("does not exist"));
        fs::rename(d.path().join("away"), &photos).unwrap();
        go(11 * WEEK).unwrap();
        assert_eq!((large().id, large().problem), (first.id, None));
    }
}
