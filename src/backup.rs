//! One file with everything needed to have the same apps elsewhere
//! (spec: backup-and-restore).
//!
//! Inside the file: `manifest.json`, `package/package.toml`, `apps/` and `secrets/`.

use std::cell::RefCell;
use std::fs;
use std::io::{Read, Seek, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt, lchown};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::installed;
use crate::package::Package;
use crate::removed::Removed;
use crate::saving;
use crate::system;
use crate::update::{
    COPY_LIMIT, command, exists, make_private_dir, real_dir, rename, sync, wait_until_gone,
};

/// In the state folder while a backup has the apps stopped.
pub const STOPPED_FOR_BACKUP: &str = "stopped-for-backup";
/// There while a restore puts things in place.
pub const RESTORE_PLACING: &str = "restore-placing";
const FORMAT: u32 = 1;
/// The one with `hidden`: an older Odiseus must say that it does not know it.
const FORMAT_HIDDEN: u32 = 2;
/// The one with `language`, for the same reason.
const FORMAT_LANGUAGE: u32 = 3;
/// The one with `removed`.
const FORMAT_REMOVED: u32 = 4;
/// The one with `downloads`: an older Odiseus would open them.
const FORMAT_DOWNLOADS: u32 = 5;
/// The one with `without_faces`, which an older Odiseus would not carry over.
const FORMAT_WITHOUT_FACES: u32 = 6;
/// Name of the file while it is being written.
const PARTIAL: (&str, &str) = (".odiseus-backup-", ".partial");
const PARTS: [&str; 3] = ["package", "apps", "secrets"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    pub odiseus: String,
    pub created: String,
    /// The `odiseus` user on the server the backup comes from.
    pub uid: u32,
    pub gid: u32,
    /// Operations in manual mode.
    pub manual: Vec<String>,
    /// Generated files that a person had edited: operation ids.
    pub edited: Vec<String>,
    /// What Odiseus had made inside the apps, so it is not made twice.
    pub made: Vec<Made>,
    /// Where the media was. It is not in the backup.
    pub data_root: String,
    /// Folders that packages which were removed left, out of reach of the apps. An older
    /// backup has none, and its digest must still be right.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<String>,
    /// What was removed and whose data stays.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<Removed>,
    /// The language chosen for films and series, as the state keeps it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// What was chosen for the downloads, as `downloads.json` keeps it. Its keys are with the
    /// secrets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub downloads: Option<String>,
    /// Odiseus turned the finding of faces off in the app of the photos, whose data says so.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub without_faces: bool,
    /// Digest of this manifest (with this field empty) and of everything in `PARTS`.
    pub digest: String,
}

/// A finished operation whose result lives in an app's data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Made {
    pub id: String,
    pub resource_id: Option<String>,
    pub fingerprint: Option<String>,
}

/// Is the result of this operation inside the backup? The others are about the server
/// or its containers, and the install does them again.
pub fn lives_in_app_data(id: &str) -> bool {
    let of_server = ["start", "ready", "env", "folders"];
    // Its password may be another one by now.
    if matches!(
        id,
        "opencloud.ready" | "navidrome.ready" | "audiobookshelf.ready" | "mealie.ready"
    ) {
        return true;
    }
    !id.starts_with("host.")
        && !id
            .rsplit('.')
            .next()
            .is_some_and(|w| of_server.contains(&w))
}

/// Stopping and starting the apps, so tests can use a double.
pub trait Apps {
    /// Stops every running app and Caddy, remembering which ones first.
    fn stop(&self) -> Result<(), String>;
    /// No app is running now, nor has run since `stop`.
    fn none_ran(&self) -> Result<(), String>;
    /// Starts the ones `stop` remembered, also from a killed run.
    fn start(&self) -> Result<(), String>;
}

/// Where Odiseus keeps things (decision 0016).
#[derive(Debug, Clone)]
pub struct Places {
    /// `/srv/odiseus`.
    pub root: PathBuf,
}

impl Places {
    fn apps(&self) -> PathBuf {
        self.root.join("apps")
    }
    fn secrets(&self) -> PathBuf {
        self.root.join("secrets")
    }
    fn state(&self) -> PathBuf {
        self.root.join("state")
    }
    /// Copy of the installed package, so later commands do not need its folder.
    pub fn package_dir(&self) -> PathBuf {
        self.state().join("package")
    }
    /// Copy of the package an update began with, to finish it or to go back.
    pub fn update_package_dir(&self) -> PathBuf {
        self.state().join("update-package")
    }
    /// The apps of a backup that was unpacked and is not in place yet.
    pub fn unpacked_apps(&self) -> PathBuf {
        self.unpacked().join("apps")
    }
    fn unpacked(&self) -> PathBuf {
        self.state().join("restore")
    }
    /// Exists while a restore is moving files into place: they are only copies.
    fn placing(&self) -> PathBuf {
        self.state().join(RESTORE_PLACING)
    }
    /// The containers a backup stopped, one per line, until they run again.
    fn stopped(&self) -> PathBuf {
        self.state().join(STOPPED_FOR_BACKUP)
    }

    /// Other commands must not run on a half-placed restore.
    pub fn check_no_cut_restore(&self) -> Result<(), String> {
        if exists(&self.placing())? {
            return Err(
                "a restore did not finish. Run `odiseus restore <file>` again first".into(),
            );
        }
        Ok(())
    }

    /// A backup was killed while the apps were stopped.
    pub fn apps_left_stopped(&self) -> bool {
        self.stopped().exists()
    }
}

/// The real apps: every container of Odiseus's Compose project.
pub struct Containers {
    places: Places,
    /// Every container and when it last started, as `stop` left them.
    at_rest: RefCell<Vec<String>>,
}

const MINUTES: Duration = Duration::from_secs(600);

impl Containers {
    pub fn new(places: Places) -> Self {
        Self {
            places,
            at_rest: RefCell::default(),
        }
    }

    fn list(&self, all: bool) -> Result<Vec<String>, String> {
        let filter = "label=com.docker.compose.project=odiseus";
        let mut args = vec!["ps", "--filter", filter, "--format", "{{.Names}}"];
        if all {
            args.push("-a");
        }
        let out = command("docker", &args, Duration::from_secs(30))?;
        Ok(out.lines().map(str::to_owned).collect())
    }

    pub fn running(&self) -> Result<Vec<String>, String> {
        self.list(false)
    }

    pub fn all(&self) -> Result<Vec<String>, String> {
        self.list(true)
    }

    fn starts(&self) -> Result<Vec<String>, String> {
        let names = self.list(true)?;
        if names.is_empty() {
            return Ok(Vec::new());
        }
        let format = "{{.Id}} {{.State.StartedAt}}";
        let mut args = vec!["inspect", "--type", "container", "-f", format];
        args.extend(names.iter().map(String::as_str));
        let out = command("docker", &args, Duration::from_secs(30))?;
        let mut lines: Vec<String> = out.lines().map(str::to_owned).collect();
        lines.sort();
        Ok(lines)
    }

    /// The containers a backup stopped. One that no longer exists is made again by
    /// `install`.
    fn remembered(&self) -> Result<Vec<String>, String> {
        let file = self.places.stopped();
        if !exists(&file)? {
            return Ok(Vec::new());
        }
        let text = fs::read_to_string(&file).map_err(|e| e.to_string())?;
        let all = self.list(true)?;
        Ok(text
            .lines()
            .filter(|n| all.iter().any(|a| a == n))
            .map(str::to_owned)
            .collect())
    }

    /// Writes down which ones have to run again, or that none has to.
    fn remember(&self, names: &[String]) -> Result<(), String> {
        let file = self.places.stopped();
        if names.is_empty() {
            return match fs::remove_file(&file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            };
        }
        crate::names::put(&file, names.join("\n"), None)
    }

    /// The user turns this one off or on, so nothing starts it later.
    pub fn leave_stopped(&self, name: &str) -> Result<(), String> {
        let mut names = self.remembered()?;
        names.retain(|n| n != name);
        self.remember(&names)
    }

    /// What was brought back in another way needs nothing more.
    pub fn forget_running(&self) -> Result<(), String> {
        if !self.places.apps_left_stopped() {
            return Ok(());
        }
        let running = self.running()?;
        let mut names = self.remembered()?;
        names.retain(|n| !running.contains(n));
        self.remember(&names)
    }

    /// Finishes what a killed backup left: call it before anything else. It says which apps did
    /// not start. An error is for one that may still be stopping: nothing can count on it.
    pub fn recover(&self) -> Result<Option<String>, String> {
        if !self.places.apps_left_stopped() {
            return Ok(None);
        }
        println!("Starting the apps that an interrupted backup left stopped.");
        wait_until_gone("docker stop -t 120 ")?;
        // Docker goes on stopping them after its client dies, so a `start` alone could find
        // one still running. Its leftover copy does no harm: it is thrown away.
        let names = self.remembered()?;
        let stop = |names: &[String]| {
            let mut args = vec!["stop", "-t", "120"];
            args.extend(names.iter().map(String::as_str));
            command("docker", &args, MINUTES)
        };
        let (mut stuck, mut why) = (Vec::new(), Vec::new());
        if !names.is_empty() && stop(&names).is_err() {
            // One that does not stop does not keep the others stopped.
            for name in names {
                if let Err(e) = stop(std::slice::from_ref(&name)) {
                    why.push(e);
                    stuck.push(name);
                }
            }
        }
        let not_started = self.start_all_but(&stuck)?;
        match stuck.is_empty() {
            true => Ok(not_started),
            false => Err(format!(
                "{} did not stop. {}",
                stuck.join(", "),
                why.join("; ")
            )),
        }
    }

    /// Starts what a backup stopped, and says which ones did not start. Those, and the ones in
    /// `not`, stay written down for the next time.
    fn start_all_but(&self, not: &[String]) -> Result<Option<String>, String> {
        if !exists(&self.places.stopped())? {
            return Ok(None);
        }
        // One by one: the one that cannot start does not keep the others stopped, and the next
        // time only that one is tried.
        let (kept, names): (Vec<_>, Vec<_>) = self
            .remembered()?
            .into_iter()
            .partition(|n| not.contains(n));
        let mut why = Vec::new();
        // The downloads join the network of the VPN's container, which has to run first.
        let mut names = names;
        names.sort_by_key(|n| n != &crate::compose::container(crate::protection::SERVICE));
        for name in &names {
            let started = crate::server::reconnect(name)
                .and_then(|()| command("docker", &["start", name], MINUTES));
            why.extend(started.err());
        }
        let running = self.running()?;
        let left: Vec<String> = names.into_iter().filter(|n| !running.contains(n)).collect();
        self.remember(&[left.clone(), kept].concat())?;
        Ok((!left.is_empty())
            .then(|| format!("{} did not start. {}", left.join(", "), why.join("; "))))
    }
}

impl Apps for Containers {
    fn stop(&self) -> Result<(), String> {
        let names = self.running()?;
        if !names.is_empty() {
            // With the ones that did not start after an earlier backup, if any.
            let mut again = self.remembered()?;
            again.retain(|n| !names.contains(n));
            again.extend(names.iter().cloned());
            self.remember(&again)?;
            let mut args = vec!["stop", "-t", "120"];
            args.extend(names.iter().map(String::as_str));
            command("docker", &args, MINUTES)?;
        }
        *self.at_rest.borrow_mut() = self.starts()?;
        Ok(())
    }

    fn none_ran(&self) -> Result<(), String> {
        if let Some(name) = self.running()?.first() {
            return Err(format!("{name} started during the copy"));
        }
        // Docker coming back can start one, and something else stop it again.
        if self.starts()? != *self.at_rest.borrow() {
            return Err("an app ran during the copy".into());
        }
        Ok(())
    }

    fn start(&self) -> Result<(), String> {
        self.start_all_but(&[])?.map_or(Ok(()), Err)
    }
}

/// Keeps a package in `dir`, one of the folders of `Places`, for later commands.
pub fn save_package(dir: &Path, text: &str) -> Result<(), String> {
    save_package_as(dir, "package.toml", text)
}

pub fn save_package_as(dir: &Path, name: &str, text: &str) -> Result<(), String> {
    make_private_dir(dir)?;
    // Beside: with anything else in it, the folder is not a package. An older Odiseus that was
    // killed may have left something.
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let cut = entry.file_name().to_string_lossy().starts_with(".tmp");
        if cut && entry.file_type().is_ok_and(|t| t.is_file()) {
            fs::remove_file(entry.path()).map_err(|e| e.to_string())?;
        }
    }
    let beside = dir.parent().ok_or("the package needs a folder")?;
    let mut tmp = tempfile::Builder::new()
        .prefix(".package-")
        .tempfile_in(beside)
        .map_err(|e| e.to_string())?;
    std::io::Write::write_all(&mut tmp, text.as_bytes()).map_err(|e| e.to_string())?;
    tmp.as_file().sync_all().map_err(|e| e.to_string())?;
    tmp.persist(dir.join(name)).map_err(|e| e.to_string())?;
    sync(dir)
}

fn text(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Digest of the manifest and the tree: names, kinds, owners, modes, link targets and
/// contents, in a fixed order.
fn digest(root: &Path, manifest: &Manifest) -> Result<String, String> {
    fn walk(path: &Path, name: &[u8], h: &mut Sha256) -> Result<(), String> {
        let bad = |e: std::io::Error| format!("cannot read {}: {e}", path.display());
        let m = fs::symlink_metadata(path).map_err(bad)?;
        let mut entry = |kind: &[u8], data: &[u8]| {
            h.update(kind);
            for n in [m.uid(), m.gid(), m.mode()] {
                h.update(n.to_le_bytes());
            }
            for part in [name, data] {
                h.update((part.len() as u64).to_le_bytes());
                h.update(part);
            }
        };
        if m.is_symlink() {
            let to = fs::read_link(path).map_err(bad)?;
            entry(b"l", to.as_os_str().as_bytes());
        } else if m.is_file() {
            let mut own = Sha256::new();
            let mut file = fs::File::open(path).map_err(bad)?;
            let mut buf = vec![0; 1 << 16];
            loop {
                match file.read(&mut buf).map_err(bad)? {
                    0 => break,
                    n => own.update(&buf[..n]),
                }
            }
            entry(b"f", &own.finalize());
        } else if m.is_dir() {
            entry(b"d", b"");
            let mut children: Vec<_> = fs::read_dir(path)
                .map_err(bad)?
                .map(|e| e.map(|e| e.file_name()))
                .collect::<Result<_, _>>()
                .map_err(bad)?;
            children.sort();
            for c in children {
                let mut child = name.to_vec();
                child.push(b'/');
                child.extend(c.as_bytes());
                walk(&path.join(&c), &child, h)?;
            }
        } else {
            return Err(format!("{} is not a file or a folder", path.display()));
        }
        Ok(())
    }
    let mut h = Sha256::new();
    let bare = Manifest {
        digest: String::new(),
        ..manifest.clone()
    };
    h.update(serde_json::to_vec(&bare).map_err(|e| e.to_string())?);
    for part in PARTS {
        walk(&root.join(part), part.as_bytes(), &mut h)?;
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Our own folders must be what they seem, because Odiseus writes there as root. Links
/// deeper inside an app's folder are the app's business and nothing here follows them.
fn check_no_links(apps: &Path, secrets: &Path, package: &Path) -> Result<(), String> {
    for dir in [apps, secrets, package, &apps.join("caddy")] {
        if !real_dir(dir)? {
            continue;
        }
        for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            if entry.file_type().map_err(|e| e.to_string())?.is_symlink() {
                return Err(format!(
                    "{} is a link, and Odiseus cannot back up or restore that",
                    entry.path().display()
                ));
            }
        }
    }
    Ok(())
}

/// Sockets and pipes hold no data: leave them out. Refuses what a restore would refuse.
fn tidy(path: &Path, remove: bool) -> Result<(), String> {
    use std::os::unix::fs::FileTypeExt;
    let bad = |e: std::io::Error| format!("{}: {e}", path.display());
    let m = fs::symlink_metadata(path).map_err(bad)?;
    if m.is_dir() {
        for entry in fs::read_dir(path).map_err(bad)? {
            tidy(&entry.map_err(bad)?.path(), remove)?;
        }
    } else if remove && (m.file_type().is_socket() || m.file_type().is_fifo()) {
        fs::remove_file(path).map_err(bad)?;
    } else if !m.is_file() && !m.is_symlink() {
        return Err(format!("{} is not a file or a folder", path.display()));
    } else if m.is_file() && m.mode() & 0o6000 != 0 {
        return Err(format!(
            "{} is a program that runs as another user; remove it",
            path.display()
        ));
    }
    Ok(())
}

fn size_and_free(what: &[&Path], on: &Path) -> Result<(u64, u64), String> {
    let number = |s: &str| s.split_whitespace().next()?.parse::<u64>().ok();
    let limit = Duration::from_secs(600);
    let mut used = 0;
    for p in what {
        let out = command("du", &["-s", "-B1", "--", &text(p)], limit)?;
        used += number(&out).ok_or("cannot measure the apps' data")?;
    }
    let out = command("df", &["-B1", "--output=avail", "--", &text(on)], limit)?;
    let free = out.lines().last().and_then(number);
    Ok((used, free.ok_or("cannot measure the free space")?))
}

fn check_room(what: &[&Path], on: &Path, copies: u64) -> Result<(), String> {
    let (used, free) = size_and_free(what, on)?;
    let need = used.saturating_mul(copies).saturating_add(512 << 20);
    if free < need {
        let gb = |b: u64| b as f64 / (1u64 << 30) as f64;
        return Err(format!(
            "not enough free space on {}: {:.1} GB needed, {:.1} GB free",
            on.display(),
            gb(need),
            gb(free)
        ));
    }
    Ok(())
}

/// What a backup says about itself, apart from the digest.
#[derive(Debug, Clone)]
pub struct About {
    pub created: String,
    pub uid: u32,
    pub gid: u32,
    pub manual: Vec<String>,
    pub edited: Vec<String>,
    pub made: Vec<Made>,
    pub data_root: String,
    pub hidden: Vec<String>,
    pub removed: Vec<Removed>,
    pub language: Option<String>,
    /// What Odiseus remembers of the look of the player, as its file says it.
    pub look: Option<String>,
    pub downloads: Option<String>,
}

/// Writes `<dest>/odiseus-backup-<created>.tar.age`, for the key of `recipient`, and returns
/// its path.
/// The second value says that the apps did not start again.
pub fn backup(
    places: &Places,
    apps: &dyn Apps,
    dest: &Path,
    recipient: &str,
    about: About,
    say: &dyn Fn(&str),
) -> Result<(PathBuf, Option<String>), String> {
    let dest = fs::canonicalize(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    if !real_dir(&dest)? {
        return Err(format!("{} does not exist", dest.display()));
    }
    let inside = [places.apps(), places.secrets(), places.state()];
    if inside.iter().any(|d| dest.starts_with(d)) {
        return Err("choose a folder outside Odiseus's own folders".into());
    }
    check_no_links(&places.apps(), &places.secrets(), &places.package_dir())?;
    let file = dest.join(format!("odiseus-backup-{}.tar.age", about.created));
    if exists(&file)? {
        return Err(format!("{} already exists", file.display()));
    }
    let (live_apps, live_secrets) = (places.apps(), places.secrets());
    let live = [live_apps.as_path(), live_secrets.as_path()];
    let device = |p: &Path| fs::metadata(p).map(|m| m.dev()).map_err(|e| e.to_string());
    if device(&places.state())? == device(&dest)? {
        // The copy and the file, while the apps are writing again.
        check_room(&live, &dest, 2)?;
    } else {
        check_room(&live, &places.state(), 1)?;
        check_room(&live, &dest, 1)?;
    }

    // What a killed run left. It holds secrets, so do not let it pile up.
    let entries = |dir: &Path| -> Result<Vec<fs::DirEntry>, String> {
        let all = fs::read_dir(dir).map_err(|e| e.to_string())?;
        all.map(|e| e.map_err(|e| e.to_string())).collect()
    };
    for entry in entries(&places.state())? {
        if entry.file_name().to_string_lossy().starts_with("backup-") && entry.path().is_dir() {
            wait_until_gone(&format!(
                "cp -a --reflink=auto -- {}/",
                places.root.display()
            ))?;
            fs::remove_dir_all(entry.path()).map_err(|e| e.to_string())?;
        }
    }
    for entry in entries(&dest)? {
        let name = entry.file_name().to_string_lossy().into_owned();
        let m = fs::symlink_metadata(entry.path()).map_err(|e| e.to_string())?;
        if name.starts_with(PARTIAL.0)
            && name.ends_with(PARTIAL.1)
            && m.is_file()
            && m.uid() == own_uid()?
        {
            fs::remove_file(entry.path()).map_err(|e| e.to_string())?;
        }
    }
    let staging = tempfile::Builder::new()
        .prefix("backup-")
        .tempdir_in(places.state())
        .map_err(|e| e.to_string())?;
    let to = staging.path();

    // `[2/4] copy: …`, as the steps of an install: the panel shows them.
    say("[1/4] pause: stopping the apps for a moment to copy their data");
    let copied = apps.stop().and_then(|()| {
        say("[2/4] copy: copying their data");
        for (from, name) in [
            (places.apps(), "apps"),
            (places.secrets(), "secrets"),
            (places.package_dir(), "package"),
        ] {
            let args = [
                "-a",
                "--reflink=auto",
                "--",
                &text(&from),
                &text(&to.join(name)),
            ];
            command("cp", &args, COPY_LIMIT)?;
        }
        // What the player had before Odiseus gave it a look, which would else be lost: its
        // theme comes back with its data. Beside the apps, so the format stays the same.
        let beside = to.join("apps").join(crate::player::BACKED);
        match &about.look {
            Some(look) => crate::names::put(&beside, look, None)?,
            // One that a restore left there.
            None if exists(&beside)? => fs::remove_file(&beside).map_err(|e| e.to_string())?,
            None => {}
        }
        apps.none_ran()
    });
    say("[3/4] wake: starting the apps again");
    let started = apps.start();
    if let Err(e) = &started {
        say(&format!(
            "WARNING: the apps did not start again: {e}. `odiseus install` tries again."
        ));
    }
    copied?;

    say("[4/4] write: writing the file and checking it");
    for part in PARTS {
        tidy(&to.join(part), true)?;
    }
    let without_faces = places.state().join(crate::server::FACES_OFF).exists();
    let mut manifest = Manifest {
        format: match (&about.downloads, &about.language, about.hidden.is_empty()) {
            _ if without_faces => FORMAT_WITHOUT_FACES,
            (Some(_), ..) => FORMAT_DOWNLOADS,
            _ if !about.removed.is_empty() => FORMAT_REMOVED,
            (None, Some(_), _) => FORMAT_LANGUAGE,
            (None, None, false) => FORMAT_HIDDEN,
            (None, None, true) => FORMAT,
        },
        odiseus: env!("CARGO_PKG_VERSION").into(),
        created: about.created,
        uid: about.uid,
        gid: about.gid,
        manual: about.manual,
        edited: about.edited,
        made: about.made,
        data_root: about.data_root,
        hidden: about.hidden,
        removed: about.removed,
        language: about.language,
        downloads: about.downloads,
        without_faces,
        digest: String::new(),
    };
    manifest.digest = digest(to, &manifest)?;
    let json = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    fs::write(to.join("manifest.json"), json + "\n").map_err(|e| e.to_string())?;
    // Created with mode 600; deleted on any failure below.
    let partial = tempfile::Builder::new()
        .prefix(PARTIAL.0)
        .suffix(PARTIAL.1)
        .tempfile_in(&dest)
        .map_err(|e| format!("cannot write in {}: {e}", dest.display()))?;
    let mine = partial.as_file().metadata().map_err(|e| e.to_string())?;
    if mine.uid() != own_uid()? || mine.mode() & 0o077 != 0 {
        say(&format!(
            "WARNING: {} cannot keep files private (a USB stick with a Windows format, for example). The backup is encrypted, but anybody could delete it.",
            dest.display()
        ));
    }
    // Through our own open file: whoever controls `dest` can change what its name means.
    let from = text(to);
    let mut args = vec!["--numeric-owner", "-C", &from, "-cf", "-", "manifest.json"];
    args.extend(PARTS);
    let mut out = std::io::BufWriter::new(partial.as_file());
    let witness = saving::encrypt(recipient, &mut out, |out| {
        tar(&args, None, Some(out)).map_err(|e| format!("cannot write the backup: {e}"))
    })?;
    out.flush().map_err(|e| e.to_string())?;
    drop(out);
    partial.as_file().sync_all().map_err(|e| e.to_string())?;
    let mut file_again = partial.as_file();
    file_again.rewind().map_err(|e| e.to_string())?;
    let mut again = saving::decrypt(file_again, saving::Key::Witness(&witness))?;
    tar(&["-C", &from, "-df", "-"], Some(&mut again), None)
        .map_err(|e| format!("the file does not match what was copied: {e}"))?;
    drop(again);
    partial
        .persist_noclobber(&file)
        .map_err(|e| format!("cannot write {}: {}", file.display(), e.error))?;
    let now = fs::symlink_metadata(&file).map_err(|e| e.to_string())?;
    if (now.dev(), now.ino()) != (mine.dev(), mine.ino()) {
        return Err(format!(
            "something replaced the backup in {} while it was written; use a folder only root can change",
            dest.display()
        ));
    }
    sync(&dest)?;
    Ok((file, started.err()))
}

/// `tar` with its file through a pipe.
fn tar(
    args: &[&str],
    input: Option<&mut dyn Read>,
    out: Option<&mut dyn Write>,
) -> Result<(), String> {
    let o = system::stream("tar", args, input, out, COPY_LIMIT).map_err(|e| e.to_string())?;
    match o.ok() {
        true => Ok(()),
        false => {
            let why = o.stderr.trim().lines().last().unwrap_or("").to_owned();
            Err(format!("tar failed: {why}"))
        }
    }
}

fn own_uid() -> Result<u32, String> {
    Ok(fs::metadata("/proc/self").map_err(|e| e.to_string())?.uid())
}

/// Only the way in to the panel is here: Caddy, without apps. A restore takes its place, so
/// anything that a person may have put there makes it something else.
pub fn only_the_door(places: &Places) -> bool {
    let only = |dir: PathBuf, known: &dyn Fn(&str, &Path) -> bool| match fs::read_dir(&dir) {
        Ok(mut all) => {
            all.all(|e| e.is_ok_and(|e| known(&e.file_name().to_string_lossy(), &e.path())))
        }
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    };
    installed::read(&places.package_dir()).is_ok_and(|all| {
        all.iter()
            .all(|(p, _)| p.name == installed::BASE && p.services.is_empty())
    }) && only(places.apps(), &|name, path| match name {
        "caddy" | "compose.yaml" | crate::large::OFF => true,
        "compose.override.yaml" => {
            fs::read_to_string(path).is_ok_and(|t| t == crate::server::EMPTY_OVERRIDE)
        }
        _ => false,
    }) && only(places.secrets(), &|name, _| {
        name == "admin.password" || crate::names::SECRETS.contains(&name)
    })
}

const DOOR: &str = "before-restore";
/// What a restore writes in `state` besides the database. The way in finds its own again.
const RECORDS: [&str; 8] = [
    RESTORED,
    crate::protection::FILE,
    "data-root",
    "data-root-mount",
    "data-root-device",
    "hidden-folders",
    crate::removed::FILE,
    crate::server::FACES_OFF,
];
const DATABASE: [&str; 4] = [
    "odiseus.db",
    "odiseus.db-wal",
    "odiseus.db-shm",
    "odiseus.db-journal",
];

/// What the way in is made of. Its package goes last: until then it is still the way in.
fn door_parts(places: &Places) -> Vec<PathBuf> {
    let mut all = vec![places.apps(), places.secrets()];
    all.extend(DATABASE.map(|name| places.state().join(name)));
    all.push(places.package_dir());
    all
}

/// Leaves this server without the way in, whose Caddy must be stopped.
fn set_door_aside(places: &Places) -> Result<(), String> {
    let aside = places.state().join(DOOR);
    make_private_dir(&aside)?;
    for from in door_parts(places).iter().filter(|p| p.exists()) {
        let to = aside.join(from.file_name().expect("it has a name"));
        if exists(&to)? {
            return Err(format!(
                "{} is there from before. Move it to another place",
                to.display()
            ));
        }
        rename(from, &to)?;
    }
    sync(&places.root)
}

/// Undoes a restore that did not get to its end: what it had put in place goes, and the way in
/// comes back. No app has used any of it, because every other command refuses to run. Is the way
/// in there now?
pub fn undo_cut(places: &Places) -> Result<bool, String> {
    let cut = exists(&places.placing())?;
    if cut {
        for name in DATABASE.iter().chain(&RECORDS) {
            let file = places.state().join(name);
            if exists(&file)? {
                fs::remove_file(&file).map_err(|e| e.to_string())?;
            }
        }
        // Only the very folders that restore was moving; anything else is not ours.
        let ours = fs::read_to_string(places.placing()).map_err(|e| e.to_string())?;
        for dir in [places.apps(), places.secrets(), places.package_dir()] {
            if real_dir(&dir)? && ours.lines().any(|l| identity(&dir).is_ok_and(|i| i == l)) {
                fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
            }
        }
        sync(&places.root)?;
        check_empty(places)?;
        // The way in is all aside, so from here on a cut does not come back to delete it.
        fs::remove_file(places.placing()).map_err(|e| e.to_string())?;
        sync(&places.state())?;
    }
    let aside = places.state().join(DOOR);
    // With apps in place it is only what a restore that ended had no time to delete.
    if real_dir(&aside)? && (cut || !exists(&places.package_dir())? || only_the_door(places)) {
        // The parts of a database are of the same one.
        let database = !exists(&places.state().join(DATABASE[0]))?;
        // From the last: the main file of the database goes away first and comes back when the
        // others are there.
        for to in door_parts(places).iter().rev() {
            let from = aside.join(to.file_name().expect("it has a name"));
            let part = DATABASE.iter().any(|name| from.ends_with(name));
            // Something may have made it again, with nothing in it.
            if exists(&from)? && to.is_dir() {
                let _ = fs::remove_dir(to);
            }
            if exists(&from)? && !exists(to)? && (database || !part) {
                rename(&from, to)?;
            }
        }
        // Only if nothing had to stay there.
        let _ = fs::remove_dir(&aside);
        sync(&places.root)?;
        sync(&places.state())?;
    }
    Ok(only_the_door(places))
}

/// The backup whose files are in place, until its apps run: doing the same again goes on.
const RESTORED: &str = "restored";

/// Is it this backup what is in place, with its install not finished?
pub fn is_in_place(places: &Places, file: &Path) -> bool {
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned());
    let apps = |all: Vec<installed::One>| all.iter().any(|(p, _)| !p.services.is_empty());
    !places.placing().exists()
        && installed::read(&places.package_dir()).is_ok_and(apps)
        && fs::read_to_string(places.state().join(RESTORED)).is_ok_and(|t| Some(t) == name)
}

pub fn note_in_place(places: &Places, file: &Path) -> Result<(), String> {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    crate::names::put(&places.state().join(RESTORED), name.as_bytes(), None)
}

/// Its apps run: nothing of the restore is needed.
pub fn forget_restore(places: &Places) {
    let _ = fs::remove_file(places.state().join(RESTORED));
    if !only_the_door(places) {
        let _ = fs::remove_dir_all(places.state().join(DOOR));
    }
}

/// Is there anything here that a restore would replace?
fn check_empty(places: &Places) -> Result<(), String> {
    for (dir, name) in [
        (places.apps(), "apps"),
        (places.secrets(), "secrets"),
        (places.package_dir(), "files"),
    ] {
        if real_dir(&dir)? {
            let mut entries = fs::read_dir(&dir).map_err(|e| e.to_string())?;
            if entries.next().is_some() {
                return Err(format!(
                    "this server already has Odiseus {name} in {}. Restore works only on a server without them",
                    dir.display()
                ));
            }
        }
    }
    if exists(&places.state().join("odiseus.db"))? {
        return Err(format!(
            "this server already has an Odiseus install in {}",
            places.root.display()
        ));
    }
    Ok(())
}

/// A backup that was unpacked and verified, but is not in place yet.
#[derive(Debug)]
pub struct Unpacked {
    pub manifest: Manifest,
    /// Everything on the old server, and the packages that it was made of.
    pub package: Package,
    pub packages: Vec<installed::One>,
}

/// Forgets an unpacked backup that will not be placed: it holds secrets.
pub fn discard(places: &Places) {
    let _ = fs::remove_dir_all(places.unpacked());
}

/// Which folder this is, whatever its name: it survives a rename.
fn identity(dir: &Path) -> Result<String, String> {
    let m = fs::symlink_metadata(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(format!("{}:{}", m.dev(), m.ino()))
}

/// Unpacks `file` beside and verifies it (R6, R7). `state` must exist. Files of v0.1 have no
/// key.
pub fn unpack(places: &Places, file: &Path, key: Option<&str>) -> Result<Unpacked, String> {
    if !undo_cut(places)? {
        check_empty(places)?;
    }
    if !fs::metadata(file).is_ok_and(|m| m.is_file()) {
        return Err(format!("{} is not a file", file.display()));
    }
    check_room(&[file], &places.state(), 1)?;
    let to = places.unpacked();
    if real_dir(&to)? {
        fs::remove_dir_all(&to).map_err(|e| e.to_string())?;
    }
    make_private_dir(&to)?;
    let result = verify(file, &to, key);
    if result.is_err() {
        let _ = fs::remove_dir_all(&to);
    }
    result
}

fn verify(file: &Path, to: &Path, key: Option<&str>) -> Result<Unpacked, String> {
    let not_ours = |e: String| format!("{} is not a complete Odiseus backup: {e}", file.display());
    let sealed = fs::File::open(file).map_err(|e| not_ours(e.to_string()))?;
    let mut opened: Box<dyn Read> = match key {
        Some(key) => Box::new(saving::decrypt(sealed, saving::Key::User(key))?),
        None => Box::new(sealed),
    };
    let args = ["--numeric-owner", "-C", &text(to), "-xpf", "-"];
    tar(&args, Some(&mut opened), None).map_err(not_ours)?;
    let json = fs::read_to_string(to.join("manifest.json"))
        .map_err(|_| not_ours("it has no manifest".into()))?;
    let format: serde_json::Value =
        serde_json::from_str(&json).map_err(|e| not_ours(e.to_string()))?;
    let known = [
        FORMAT,
        FORMAT_HIDDEN,
        FORMAT_LANGUAGE,
        FORMAT_REMOVED,
        FORMAT_DOWNLOADS,
        FORMAT_WITHOUT_FACES,
    ];
    if !known.iter().any(|f| format["format"] == *f) {
        return Err(format!(
            "this backup has format {}, and this Odiseus knows up to {FORMAT_WITHOUT_FACES}. Use a newer Odiseus",
            format["format"]
        ));
    }
    let manifest: Manifest = serde_json::from_str(&json).map_err(|e| not_ours(e.to_string()))?;
    // It becomes part of a file name.
    let date = |c: char| c.is_ascii_digit() || c == '-';
    if manifest.created.is_empty() || !manifest.created.chars().all(date) {
        return Err(not_ours("its date is not valid".into()));
    }
    for part in PARTS {
        if !real_dir(&to.join(part))? {
            return Err(not_ours(format!("`{part}` is missing")));
        }
    }
    let extra = fs::read_dir(to)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .find(|n| n != "manifest.json" && !PARTS.contains(&n.as_str()));
    if let Some(name) = extra {
        return Err(not_ours(format!("unexpected `{name}`")));
    }
    check_no_links(&to.join("apps"), &to.join("secrets"), &to.join("package")).map_err(not_ours)?;
    for part in PARTS {
        tidy(&to.join(part), false).map_err(not_ours)?;
    }
    if digest(to, &manifest)? != manifest.digest {
        return Err(not_ours("its contents are damaged".into()));
    }
    let packages = installed::read(&to.join("package"))
        .map_err(|e| format!("the package in the backup does not work with this Odiseus: {e}"))?;
    Ok(Unpacked {
        manifest,
        package: installed::together(&packages),
        packages,
    })
}

/// Gives the old server's `odiseus` files to this server's user. Links are not followed.
pub fn give(path: &Path, from: (u32, u32), to: (u32, u32)) -> Result<(), String> {
    let bad = |e: std::io::Error| format!("{}: {e}", path.display());
    let m = fs::symlink_metadata(path).map_err(bad)?;
    let new = |now: u32, from: u32, to: u32| (now == from && from != to).then_some(to);
    let (u, g) = (new(m.uid(), from.0, to.0), new(m.gid(), from.1, to.1));
    if u.is_some() || g.is_some() {
        lchown(path, u, g).map_err(bad)?;
        if !m.is_symlink() {
            // Changing the owner can clear mode bits.
            let mode = m.permissions().mode() & 0o7777;
            fs::set_permissions(path, fs::Permissions::from_mode(mode)).map_err(bad)?;
        }
    }
    if m.is_dir() {
        for entry in fs::read_dir(path).map_err(bad)? {
            give(&entry.map_err(bad)?.path(), from, to)?;
        }
    }
    Ok(())
}

/// Moves an unpacked backup into place. The generated files that describe the old server
/// are left for the install to write. `record` writes the state that goes with the files; a
/// cut before it ends starts again. Returns where the ones edited by hand were kept.
pub fn place(
    places: &Places,
    manifest: &Manifest,
    user: (u32, u32),
    record: impl FnOnce() -> Result<(), String>,
) -> Result<Vec<PathBuf>, String> {
    let from = places.unpacked();
    let apps = from.join("apps");
    give(&apps, (manifest.uid, manifest.gid), user)?;
    let mut kept = Vec::new();
    for (name, id) in [
        ("compose.yaml", "host.compose_file"),
        ("caddy/caddy.json", "host.caddy_config"),
    ] {
        let generated = apps.join(name);
        if !exists(&generated)? {
            continue;
        }
        if manifest
            .manual
            .iter()
            .chain(&manifest.edited)
            .any(|m| m == id)
        {
            let aside = format!("{name}.from-backup-{}", manifest.created);
            if exists(&apps.join(&aside))? {
                return Err(format!("{aside} is already in the backup"));
            }
            rename(&generated, &apps.join(&aside))?;
            kept.push(places.apps().join(aside));
        } else {
            fs::remove_file(&generated).map_err(|e| e.to_string())?;
        }
    }
    let door = only_the_door(places);
    if door {
        // The certificates of this server: asking for others takes long, and there is a limit.
        // And what its name lives on, which those of the old server are not.
        let mut mine = vec![(places.apps(), apps.clone(), "caddy/data")];
        mine.extend(crate::names::SECRETS.map(|s| (places.secrets(), from.join("secrets"), s)));
        for (of, to, name) in mine {
            let (mine, theirs) = (of.join(name), to.join(name));
            if !exists(&mine)? {
                continue;
            }
            if real_dir(&theirs)? {
                fs::remove_dir_all(&theirs).map_err(|e| e.to_string())?;
            }
            let folder = theirs.parent().expect("it is in a folder");
            fs::create_dir_all(folder).map_err(|e| e.to_string())?;
            command(
                "cp",
                &["-a", "--", &text(&mine), &text(&theirs)],
                COPY_LIMIT,
            )?;
        }
    }
    if door {
        set_door_aside(places)?;
    }
    check_empty(places)?;
    sync(&from)?;
    let ours: Vec<String> = PARTS
        .iter()
        .map(|p| identity(&from.join(p)))
        .collect::<Result<_, _>>()?;
    // Complete or absent: a half-written list would not recognise our own folders.
    let mut marker = tempfile::NamedTempFile::new_in(places.state()).map_err(|e| e.to_string())?;
    std::io::Write::write_all(&mut marker, ours.join("\n").as_bytes())
        .map_err(|e| e.to_string())?;
    marker.as_file().sync_all().map_err(|e| e.to_string())?;
    marker
        .persist(places.placing())
        .map_err(|e| e.to_string())?;
    sync(&places.state())?;
    for (name, to) in [
        ("secrets", places.secrets()),
        ("package", places.package_dir()),
        ("apps", places.apps()),
    ] {
        // Renaming a folder over an empty one is fine; over a full one it fails.
        rename(&from.join(name), &to)?;
    }
    record()?;
    sync(&places.root)?;
    fs::remove_file(places.placing()).map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(places.state().join(DOOR));
    sync(&places.state())?;
    let _ = fs::remove_dir_all(&from);
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[derive(Default)]
    struct Fake {
        running: Cell<bool>,
        fail_stop: bool,
        fail_start: bool,
        wakes_up: bool,
        log: RefCell<Vec<&'static str>>,
    }

    impl Apps for Fake {
        fn stop(&self) -> Result<(), String> {
            self.log.borrow_mut().push("stop");
            if self.fail_stop {
                return Err("will not stop".into());
            }
            self.running.set(self.wakes_up);
            Ok(())
        }
        fn none_ran(&self) -> Result<(), String> {
            match self.running.get() {
                true => Err("an app started during the copy".into()),
                false => Ok(()),
            }
        }
        fn start(&self) -> Result<(), String> {
            self.log.borrow_mut().push("start");
            if self.fail_start {
                return Err("will not start".into());
            }
            self.running.set(true);
            Ok(())
        }
    }

    fn server(d: &Path) -> Places {
        let p = Places {
            root: d.join("srv"),
        };
        fs::create_dir_all(p.state()).unwrap();
        p
    }

    fn installed(d: &Path) -> Places {
        let p = server(d);
        fs::create_dir_all(p.apps().join("radarr/logs")).unwrap();
        fs::create_dir_all(p.secrets()).unwrap();
        fs::write(p.apps().join("radarr/radarr.db"), "films").unwrap();
        fs::set_permissions(p.apps().join("radarr"), fs::Permissions::from_mode(0o700)).unwrap();
        std::os::unix::fs::symlink("radarr.db", p.apps().join("radarr/link")).unwrap();
        fs::write(p.apps().join("compose.yaml"), "generated").unwrap();
        fs::write(p.apps().join("compose.override.yaml"), "mine").unwrap();
        fs::write(p.secrets().join("admin.password"), "s3cret").unwrap();
        fs::write(p.state().join("odiseus.db"), "db").unwrap();
        save_package(
            &p.package_dir(),
            crate::package::official("multimedia").unwrap(),
        )
        .unwrap();
        p
    }

    fn about(manual: &[&str]) -> About {
        let m = fs::metadata("/proc/self").unwrap();
        About {
            created: "20261222-120000".into(),
            uid: m.uid(),
            gid: m.gid(),
            manual: manual.iter().map(|s| s.to_string()).collect(),
            edited: Vec::new(),
            made: Vec::new(),
            data_root: "/srv/odiseus/data".into(),
            hidden: vec![],
            removed: vec![],
            language: None,
            look: None,
            downloads: None,
        }
    }

    /// One for all the tests.
    fn keys() -> &'static (String, String) {
        static KEYS: std::sync::OnceLock<(String, String)> = std::sync::OnceLock::new();
        KEYS.get_or_init(saving::new_key)
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    fn make(d: &Path, manual: &[&str]) -> (Places, PathBuf) {
        let p = installed(&d.join("old"));
        let out = d.join("usb");
        fs::create_dir_all(&out).unwrap();
        let apps = Fake::default();
        let (file, warning) = backup(&p, &apps, &out, &keys().1, about(manual), &|_| {}).unwrap();
        assert_eq!(warning, None);
        assert_eq!(*apps.log.borrow(), ["stop", "start"]);
        (p, file)
    }

    #[test]
    fn a_backup_comes_back_the_same_on_an_empty_server() {
        let d = tempfile::tempdir().unwrap();
        let (old, file) = make(d.path(), &["radarr.login"]);
        assert_eq!(fs::metadata(&file).unwrap().mode() & 0o777, 0o600);
        assert_eq!(names(file.parent().unwrap()).len(), 1);
        assert!(!names(&old.state()).iter().any(|n| n.starts_with("backup-")));

        let new = server(&d.path().join("new"));
        let u = unpack(&new, &file, Some(&keys().0)).unwrap();
        assert_eq!(u.package.name, "multimedia");
        assert_eq!(u.manifest.manual, ["radarr.login"]);
        assert!(!new.apps().exists(), "only verified so far");
        let m = &u.manifest;
        assert!(
            place(&new, m, (m.uid, m.gid), || Ok(()))
                .unwrap()
                .is_empty()
        );
        let read = |p: PathBuf| fs::read_to_string(p).unwrap();
        assert_eq!(read(new.apps().join("radarr/link")), "films");
        assert_eq!(read(new.apps().join("compose.override.yaml")), "mine");
        assert_eq!(read(new.secrets().join("admin.password")), "s3cret");
        let mode = fs::metadata(new.apps().join("radarr")).unwrap().mode();
        assert_eq!(mode & 0o777, 0o700);
        assert!(
            !new.apps().join("compose.yaml").exists(),
            "install writes it"
        );
        assert!(installed::server(&new.package_dir()).is_ok());
        assert_eq!(names(&new.state()), ["package"]);
        // And now there is something here.
        assert!(
            unpack(&new, &file, Some(&keys().0))
                .unwrap_err()
                .contains("already has")
        );
    }

    #[test]
    fn files_edited_by_hand_are_kept_aside_in_manual_mode_or_not() {
        for (manual, edited) in [(true, false), (false, true)] {
            let d = tempfile::tempdir().unwrap();
            let p = installed(&d.path().join("old"));
            fs::write(p.apps().join("compose.yaml"), "my own").unwrap();
            let ids = |yes| {
                if yes {
                    vec!["host.compose_file".to_owned()]
                } else {
                    vec![]
                }
            };
            let about = About {
                manual: ids(manual),
                edited: ids(edited),
                ..about(&[])
            };
            let (file, _) =
                backup(&p, &Fake::default(), d.path(), &keys().1, about, &|_| {}).unwrap();
            let new = server(&d.path().join("new"));
            let u = unpack(&new, &file, Some(&keys().0)).unwrap();
            let m = &u.manifest;
            let kept = place(&new, m, (m.uid, m.gid), || Ok(())).unwrap();
            assert_eq!(kept.len(), 1);
            assert_eq!(fs::read_to_string(&kept[0]).unwrap(), "my own");
            assert!(!new.apps().join("compose.yaml").exists());
        }
    }

    #[test]
    fn a_failed_copy_starts_the_apps_and_leaves_no_file() {
        for (case, message) in [
            ("stop", "will not stop"),
            ("wakes", "started during"),
            ("cp", "cp failed"),
            ("start", "cp failed"),
        ] {
            let d = tempfile::tempdir().unwrap();
            let p = installed(d.path());
            let out = d.path().join("usb");
            fs::create_dir_all(&out).unwrap();
            if case == "cp" || case == "start" {
                fs::remove_dir_all(p.package_dir()).unwrap();
            }
            let apps = Fake {
                fail_stop: case == "stop",
                fail_start: case == "start",
                wakes_up: case == "wakes",
                ..Fake::default()
            };
            let said = RefCell::new(String::new());
            let e = backup(&p, &apps, &out, &keys().1, about(&[]), &|s| {
                *said.borrow_mut() += s
            })
            .unwrap_err();
            assert!(e.contains(message), "{e}");
            assert_eq!(*apps.log.borrow(), ["stop", "start"]);
            assert!(names(&out).is_empty());
            let warned = said.borrow().contains("did not start again");
            assert_eq!(warned, case == "start");
        }
    }

    #[test]
    fn links_in_place_of_our_folders_are_refused_before_stopping() {
        let d = tempfile::tempdir().unwrap();
        let p = installed(&d.path().join("old"));
        let away = d.path().join("away");
        rename(&p.apps().join("radarr"), &away).unwrap();
        std::os::unix::fs::symlink(&away, p.apps().join("radarr")).unwrap();
        let apps = Fake::default();
        assert!(backup(&p, &apps, d.path(), &keys().1, about(&[]), &|_| {}).is_err());
        assert!(apps.log.borrow().is_empty());
    }

    #[test]
    fn a_crafted_file_cannot_reach_outside() {
        let d = tempfile::tempdir().unwrap();
        let (_, file) = make(d.path(), &[]);
        let victim = d.path().join("victim");
        fs::create_dir(&victim).unwrap();
        fs::write(victim.join("caddy.json"), "precious").unwrap();
        for case in ["link", "setuid", "pipe", "date"] {
            let t = d.path().join(case);
            fs::create_dir(&t).unwrap();
            let sealed = fs::File::open(&file).unwrap();
            let mut opened = saving::decrypt(sealed, saving::Key::User(&keys().0)).unwrap();
            tar(&["-C", &text(&t), "-xpf", "-"], Some(&mut opened), None).unwrap();
            match case {
                "link" => std::os::unix::fs::symlink(&victim, t.join("apps/caddy")).unwrap(),
                "setuid" => {
                    let f = t.join("apps/radarr/radarr.db");
                    fs::set_permissions(f, fs::Permissions::from_mode(0o4755)).unwrap()
                }
                "date" => {}
                _ => drop(command("mkfifo", &[&text(&t.join("apps/p"))], COPY_LIMIT).unwrap()),
            }
            let json = fs::read_to_string(t.join("manifest.json")).unwrap();
            let mut m: Manifest = serde_json::from_str(&json).unwrap();
            if case == "date" {
                m.created = "/../../victim/x".into();
            }
            // As careful as an attacker would be.
            m.digest = digest(&t, &m).unwrap_or_default();
            fs::write(t.join("manifest.json"), serde_json::to_string(&m).unwrap()).unwrap();
            let bad = d.path().join(format!("{case}.tar"));
            let mut args = vec!["-C".to_owned(), text(&t), "-cf".into(), text(&bad)];
            args.push("manifest.json".into());
            args.extend(PARTS.map(str::to_owned));
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            command("tar", &args, COPY_LIMIT).unwrap();
            let new = server(&d.path().join(format!("new-{case}")));
            let e = unpack(&new, &bad, None).unwrap_err();
            assert!(!e.contains("damaged"), "refused for its contents: {e}");
            assert_eq!(names(&new.root), ["state"]);
        }
        assert!(victim.join("caddy.json").exists());
    }

    #[test]
    fn a_backup_never_replaces_a_file_or_goes_inside_odiseus() {
        let d = tempfile::tempdir().unwrap();
        let (p, file) = make(d.path(), &[]);
        let before = fs::read(&file).unwrap();
        let apps = Fake::default();
        // A cut run left this one, and this other is not ours.
        let left = file.with_file_name(".odiseus-backup-abc.partial");
        let other = file.with_file_name("notes.partial");
        fs::write(&left, "secrets").unwrap();
        fs::write(&other, "mine").unwrap();
        let later = About {
            created: "20261223-120000".into(),
            ..about(&[])
        };
        backup(&p, &apps, file.parent().unwrap(), &keys().1, later, &|_| {}).unwrap();
        assert!(!left.exists() && other.exists());
        apps.log.borrow_mut().clear();
        for dest in [file.parent().unwrap().to_owned(), p.apps(), p.state()] {
            assert!(backup(&p, &apps, &dest, &keys().1, about(&[]), &|_| {}).is_err());
        }
        assert!(apps.log.borrow().is_empty(), "nothing was stopped");
        assert_eq!(fs::read(&file).unwrap(), before);
    }

    #[test]
    fn damaged_cut_and_foreign_files_place_nothing() {
        let d = tempfile::tempdir().unwrap();
        let (_, file) = make(d.path(), &[]);
        let good = fs::read(&file).unwrap();
        assert!(!good.windows(5).any(|w| w == b"films"), "it is encrypted");
        let mut changed = good.clone();
        let at = good.len() - 5000;
        changed[at] ^= 1;
        // With the right key, but another content inside.
        let mut foreign = Vec::new();
        saving::encrypt(&keys().1, &mut foreign, |w| {
            w.write_all(b"hello").map_err(|e| e.to_string())
        })
        .unwrap();
        let new = server(&d.path().join("new"));
        let wrong = saving::new_key().0;
        let e = unpack(&new, &file, Some(&wrong)).unwrap_err();
        assert!(e.contains("does not open"), "{e}");
        for bytes in [
            &changed[..],
            &good[..good.len() / 2],
            &foreign,
            b"hello",
            b"",
        ] {
            fs::write(&file, bytes).unwrap();
            let new = server(&d.path().join("new"));
            assert!(unpack(&new, &file, Some(&keys().0)).is_err());
            assert!(names(&new.state()).is_empty());
            assert_eq!(names(&new.root), ["state"]);
        }
    }

    #[test]
    fn a_restore_cut_while_placing_starts_again() {
        let d = tempfile::tempdir().unwrap();
        let (_, file) = make(d.path(), &[]);
        let new = server(&d.path().join("new"));
        let u = unpack(&new, &file, Some(&keys().0)).unwrap();
        let m = &u.manifest;
        let db = new.state().join("odiseus.db");
        let cut = || {
            fs::write(&db, "half").unwrap();
            Err("cut".into())
        };
        assert!(place(&new, m, (m.uid, m.gid), cut).is_err());
        assert!(new.check_no_cut_restore().is_err());

        // Something else is now where the apps were: not ours to delete.
        let moved = d.path().join("moved");
        rename(&new.apps(), &moved).unwrap();
        fs::create_dir(new.apps()).unwrap();
        fs::write(new.apps().join("real"), "data").unwrap();
        assert!(
            unpack(&new, &file, Some(&keys().0))
                .unwrap_err()
                .contains("already has")
        );
        assert!(new.apps().join("real").exists());
        assert!(new.check_no_cut_restore().is_err());
        fs::remove_dir_all(new.apps()).unwrap();
        rename(&moved, &new.apps()).unwrap();

        let u = unpack(&new, &file, Some(&keys().0)).unwrap();
        assert!(!new.secrets().exists() && !new.apps().exists() && !db.exists());
        let m = &u.manifest;
        place(&new, m, (m.uid, m.gid), || Ok(())).unwrap();
        assert!(new.secrets().join("admin.password").exists());
        new.check_no_cut_restore().unwrap();
    }

    #[test]
    fn only_the_way_in_gives_its_place_and_its_certificates_stay() {
        let d = tempfile::tempdir().unwrap();
        let (_, file) = make(d.path(), &[]);
        let new = server(&d.path().join("new"));
        save_package(&new.package_dir(), crate::package::EMPTY).unwrap();
        fs::create_dir_all(new.apps().join("caddy/data/odiseus")).unwrap();
        fs::write(new.apps().join("caddy/data/odiseus/cert.pem"), "mine").unwrap();
        fs::create_dir(new.secrets()).unwrap();
        fs::write(new.secrets().join("admin.password"), "of the door").unwrap();
        fs::write(new.secrets().join("duckdns.token"), "of the name").unwrap();
        // What a person wrote is not thrown away.
        let mine = new.apps().join("compose.override.yaml");
        fs::write(&mine, "mine").unwrap();
        assert!(!only_the_door(&new) && unpack(&new, &file, Some(&keys().0)).is_err());
        fs::write(&mine, crate::server::EMPTY_OVERRIDE).unwrap();
        fs::create_dir(new.apps().join("radarr")).unwrap();
        assert!(!only_the_door(&new) && unpack(&new, &file, Some(&keys().0)).is_err());
        fs::remove_dir(new.apps().join("radarr")).unwrap();
        fs::write(new.state().join("odiseus.db"), "door").unwrap();
        fs::write(new.state().join("name.json"), "{}").unwrap();
        assert!(only_the_door(&new));
        let u = unpack(&new, &file, Some(&keys().0)).unwrap();
        // Until everything is unpacked, the way in is still there.
        assert!(only_the_door(&new) && new.state().join("odiseus.db").exists());
        let m = &u.manifest;
        let read = |p: PathBuf| fs::read_to_string(p).unwrap();
        let whole = || {
            assert!(only_the_door(&new));
            assert_eq!(read(new.secrets().join("admin.password")), "of the door");
            assert_eq!(read(new.state().join("odiseus.db")), "door");
            assert_eq!(read(new.apps().join("caddy/data/odiseus/cert.pem")), "mine");
        };
        let cut = || {
            note_in_place(&new, &file).unwrap();
            fs::write(new.state().join("data-root-device"), "7").unwrap();
            Err("cut".into())
        };
        assert!(place(&new, m, (m.uid, m.gid), cut).is_err());
        assert!(!only_the_door(&new) && undo_cut(&new).unwrap());
        assert!(!is_in_place(&new, &file) && !new.state().join("data-root-device").exists());
        whole();
        // Cut after each of the moves that set it aside.
        let aside = new.state().join(DOOR);
        fs::create_dir_all(&aside).unwrap();
        for part in door_parts(&new).iter().filter(|p| p.exists()) {
            rename(part, &aside.join(part.file_name().unwrap())).unwrap();
            // The service looks at the names meanwhile.
            fs::create_dir_all(new.secrets()).unwrap();
            assert!(undo_cut(&new).unwrap() && !aside.exists());
            whole();
            fs::create_dir_all(&aside).unwrap();
        }
        let u = unpack(&new, &file, Some(&keys().0)).unwrap();
        let m = &u.manifest;
        place(&new, m, (m.uid, m.gid), || note_in_place(&new, &file)).unwrap();
        assert!(is_in_place(&new, &file) && !is_in_place(&new, Path::new("/mnt/other")));
        forget_restore(&new);
        assert!(!is_in_place(&new, &file));
        assert_eq!(read(new.secrets().join("duckdns.token")), "of the name");
        assert_eq!(read(new.apps().join("caddy/data/odiseus/cert.pem")), "mine");
        assert_ne!(read(new.secrets().join("admin.password")), "of the door");
        assert!(new.state().join("name.json").exists() && !only_the_door(&new));
        assert!(!new.state().join(DOOR).exists());
        // It has apps now.
        assert!(unpack(&new, &file, Some(&keys().0)).is_err());
    }

    #[test]
    fn a_restore_leaves_an_unexpected_package_folder_alone() {
        let d = tempfile::tempdir().unwrap();
        let (_, file) = make(d.path(), &[]);
        let new = server(&d.path().join("new"));
        fs::create_dir(new.package_dir()).unwrap();
        fs::write(new.package_dir().join("x"), "mine").unwrap();
        for _ in 0..2 {
            assert!(unpack(&new, &file, Some(&keys().0)).is_err());
            assert!(new.package_dir().join("x").exists());
        }
    }

    #[test]
    fn only_what_is_in_the_apps_data_travels_as_done() {
        for id in [
            "radarr.download_client.qbittorrent",
            "radarr.login",
            "jellyfin.first_run",
        ] {
            assert!(lives_in_app_data(id), "{id}");
        }
        for id in [
            "host.layout",
            "radarr.start",
            "radarr.ready",
            "radarr.env",
            "radarr.folders",
        ] {
            assert!(!lives_in_app_data(id), "{id}");
        }
    }

    #[test]
    fn any_change_in_the_tree_changes_the_digest() {
        let d = tempfile::tempdir().unwrap();
        for p in PARTS {
            fs::create_dir(d.path().join(p)).unwrap();
        }
        let manifest = Manifest {
            format: FORMAT,
            odiseus: "0".into(),
            created: "now".into(),
            uid: 1,
            gid: 1,
            manual: vec!["radarr.login".into()],
            edited: vec![],
            made: vec![],
            data_root: "/d".into(),
            hidden: vec![],
            removed: vec![],
            language: None,
            downloads: None,
            without_faces: false,
            digest: String::new(),
        };
        let mut seen = vec![digest(d.path(), &manifest).unwrap()];
        // As the backups that were made before there was such a list.
        let json = serde_json::to_string(&manifest).unwrap();
        assert!(!json.contains("hidden"));
        assert!(!json.contains("language"));
        assert_eq!(serde_json::from_str::<Manifest>(&json).unwrap(), manifest);
        for change in [
            |m: &mut Manifest| m.manual[0] = "Radarr.login".into(),
            |m: &mut Manifest| m.uid = 2,
            |m: &mut Manifest| m.hidden = vec!["photos".into()],
            |m: &mut Manifest| m.language = Some("{}".into()),
            |m: &mut Manifest| {
                m.removed = vec![Removed {
                    name: "photos".into(),
                    since: 1,
                    package: String::new(),
                    deleting: Vec::new(),
                    copy: false,
                    copied: None,
                    copied_in: None,
                    failed: false,
                }]
            },
        ] {
            let mut m = manifest.clone();
            change(&mut m);
            seen.push(digest(d.path(), &m).unwrap());
        }
        let apps = d.path().join("apps");
        let mut step = |f: &dyn Fn()| {
            f();
            let now = digest(d.path(), &manifest).unwrap();
            assert!(!seen.contains(&now));
            seen.push(now);
        };
        step(&|| fs::write(apps.join("a"), "1").unwrap());
        step(&|| fs::write(apps.join("a"), "2").unwrap());
        step(&|| fs::set_permissions(apps.join("a"), fs::Permissions::from_mode(0o600)).unwrap());
        step(&|| fs::rename(apps.join("a"), apps.join("b")).unwrap());
        step(&|| fs::create_dir(apps.join("c")).unwrap());
        step(&|| std::os::unix::fs::symlink("b", apps.join("l")).unwrap());
    }
}
