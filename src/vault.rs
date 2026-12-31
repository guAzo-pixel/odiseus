//! Copies of large folders, with only what is new (spec: docs/specs/photo-backups.md).
//!
//! A restic repository beside the encrypted backups. Its password is made by this server and
//! kept with its secrets. `KEY` holds the same password, encrypted for the user's key, so that
//! key opens the repository on any other machine.

use std::fs;
use std::io::Read;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::preflight::free_bytes;
use crate::saving;
use crate::system::{self, Output};
use crate::update::{exists, make_private_dir, real_dir, rename, sync};

/// The repository, in the folder of the backups.
pub const REPO: &str = "large-folders";
/// Its password, for the user's key.
const KEY: &str = "large-folders-key.age";
/// Every copy says that it is of this machine, whatever its name is now.
const HOST: &str = "odiseus";
/// A copy is born with the first one, and gets the second when it is known to have it all.
const PARTIAL: &str = "partial";
const WHOLE: &str = "whole";
/// All of the repository is read in this many parts, one a week (R7).
const PARTS: u64 = 13;
/// The first copy can take many hours.
const LONG: Duration = Duration::from_secs(36 * 3600);
/// To take something out, or to go through a whole copy. Nothing else can be asked for in the panel
/// until it ends.
const WALK: Duration = Duration::from_secs(2 * 3600);
const SHORT: Duration = Duration::from_secs(10 * 60);

/// What restic answers when some file could not be read.
const NOT_ALL_READ: i32 = 3;

pub struct Vault {
    folder: PathBuf,
    password: PathBuf,
    cache: PathBuf,
}

/// One copy, as restic lists it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Copy {
    pub id: String,
    pub time: String,
    pub paths: Vec<PathBuf>,
    #[serde(default)]
    tags: Vec<String>,
    /// The id that it had before its tag changed.
    #[serde(default)]
    original: Option<String>,
    /// Older versions of restic do not write it.
    #[serde(default)]
    summary: Option<Summary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct Summary {
    total_bytes_processed: u64,
}

impl Copy {
    /// Is everything in it? If not, some file could not be read, or it was cut.
    pub fn whole(&self) -> bool {
        self.tags.iter().any(|t| t == WHOLE)
    }

    /// `2026-12-23 04:05`, in the time of the server that made it.
    pub fn day(&self) -> String {
        self.time.replace('T', " ").chars().take(16).collect()
    }

    /// Bytes of the files in it. Nothing if it is not known.
    pub fn size(&self) -> u64 {
        self.summary.as_ref().map_or(0, |s| s.total_bytes_processed)
    }

    /// Is there room for all of it in the disk of this folder?
    pub fn fits(&self, to: &Path) -> Result<(), String> {
        fits(self.size(), to)
    }

    /// Was it made right after this backup of the apps?
    pub fn follows(&self, backup: &str) -> bool {
        self.tags.contains(&after(backup))
    }
}

/// A file as it is in a copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub path: PathBuf,
    pub size: u64,
    /// When it changed, in Unix seconds.
    pub at: i64,
    /// The same as `2026-12-24`.
    pub day: String,
}

/// Unix seconds of `2026-12-24T03:01:02.123+01:00`.
fn seconds(date: &str) -> Option<i64> {
    let local = crate::tunnel::seconds(date)?;
    let zone = date
        .get(19..)?
        .trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let ahead = match zone {
        "Z" => 0,
        _ => {
            let part = |a, z| zone.get(a..z)?.parse::<i64>().ok();
            let ahead = part(1, 3)? * 3600 + part(4, 6)? * 60;
            if zone.starts_with('-') { -ahead } else { ahead }
        }
    };
    Some(local - ahead)
}

/// Is there room for so many bytes in the disk of this folder?
pub fn fits(needed: u64, to: &Path) -> Result<(), String> {
    let free = free_bytes(to);
    if free >= needed {
        return Ok(());
    }
    let gb = |n: u64| n as f64 / 1e9;
    Err(format!(
        "that copy takes {:.1} GB, and the disk of {} has {:.1} GB free",
        gb(needed),
        to.display(),
        gb(free)
    ))
}

/// Takes away what a run that was cut left beside `to`: it all is still in the copy.
pub fn clear_cut(to: &Path) -> Result<(), String> {
    let beside = beside(to).ok_or_else(|| format!("{} is not a folder", to.display()))?;
    if exists(&beside)? {
        fs::remove_dir_all(&beside).map_err(|e| format!("{}: {e}", beside.display()))?;
    }
    Ok(())
}

/// Where a folder is while it comes.
fn beside(to: &Path) -> Option<PathBuf> {
    let mut name = std::ffi::OsString::from(".odiseus-bringing-");
    name.push(to.file_name()?);
    Some(to.parent()?.join(name))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub id: String,
    /// Bytes in the folders, and how many of them were new.
    pub total: u64,
    pub added: u64,
    /// Files that could not be read, so they are not in this copy.
    pub unread: Vec<String>,
}

/// The tag that ties a copy to the backup of the apps made just before.
fn after(backup: &str) -> String {
    // A comma would make two tags.
    format!("after-{}", backup.replace(',', "_"))
}

/// How a folder came back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Back {
    All,
    /// The copy is damaged. What could be read is in `folder`, beside the place where it goes,
    /// and `lost` says what is not right in it.
    Some {
        folder: PathBuf,
        lost: Vec<String>,
    },
    /// It was stopped before the end, and nobody knows what is missing in `folder`.
    Cut {
        folder: PathBuf,
        why: String,
    },
}

impl Vault {
    /// `folder` is the one of the backups, already known to be on its disk. `password` is the
    /// file with the password, and `cache` a private folder of this server.
    pub fn new(folder: &Path, password: &Path, cache: &Path) -> Self {
        Vault {
            folder: folder.into(),
            password: password.into(),
            cache: cache.into(),
        }
    }

    fn repo(&self) -> PathBuf {
        self.folder.join(REPO)
    }

    fn restic(&self, args: &[&str], limit: Duration) -> Result<Output, String> {
        self.restic_in(&self.repo(), args, limit)
    }

    fn restic_in(&self, repo: &Path, args: &[&str], limit: Duration) -> Result<Output, String> {
        let all = self.command(repo, "--quiet", args);
        let all: Vec<&str> = all.iter().map(String::as_str).collect();
        system::run("setpriv", &all, None, limit).map_err(|e| e.to_string())
    }

    fn command(&self, repo: &Path, how: &str, args: &[&str]) -> Vec<String> {
        let text = |p: &Path| p.to_string_lossy().into_owned();
        let (repo, password, cache) = (text(repo), text(&self.password), text(&self.cache));
        // If Odiseus is killed, it does not go on writing on its own.
        let mut all = vec!["--pdeathsig", "KILL", "env", "RESTIC_PROGRESS_FPS=0.2"];
        all.extend(["restic", "--repo", &repo, "--password-file", &password]);
        all.extend(["--cache-dir", &cache, how]);
        all.extend(args);
        all.into_iter().map(str::to_owned).collect()
    }

    fn good(&self, args: &[&str], limit: Duration) -> Result<String, String> {
        self.good_in(&self.repo(), args, limit)
    }

    fn good_in(&self, repo: &Path, args: &[&str], limit: Duration) -> Result<String, String> {
        let o = self.restic_in(repo, args, limit)?;
        match o.ok() {
            true => Ok(o.stdout),
            false => Err(why(&o)),
        }
    }

    /// Opens the repository and gives its id. It is made only if `known`, the id of the one
    /// used before, is nothing: another one in its place would hide that the copies are gone.
    pub fn open(&self, known: Option<&str>) -> Result<String, String> {
        let repo = self.repo();
        let there = real_dir(&repo)?;
        if !there || !exists(&repo.join("config"))? {
            if known.is_some() {
                return Err(format!(
                    "the copies of your files are not in {} any more",
                    repo.display()
                ));
            }
            if there && !is_empty(&repo)? {
                return Err(format!(
                    "{} is damaged: it has files but not its settings",
                    repo.display()
                ));
            }
            self.make()?;
        }
        self.check_place()?;
        #[derive(Deserialize)]
        struct Config {
            id: String,
        }
        let text = self.good(&["cat", "config", "--no-lock"], SHORT)?;
        let config: Config = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        if known.is_some_and(|k| k != config.id) {
            return Err(format!(
                "{} is not the one that this server used before",
                repo.display()
            ));
        }
        Ok(config.id)
    }

    /// Made aside and then put in its place, so a cut never leaves half of one.
    fn make(&self) -> Result<(), String> {
        let new = self.folder.join(format!("{REPO}.new"));
        if exists(&new)? {
            // Only from a run that was cut here: nothing is ever copied into it.
            fs::remove_dir_all(&new).map_err(|e| format!("{}: {e}", new.display()))?;
        }
        make_private_dir(&new)?;
        self.good_in(&new, &["init"], SHORT)?;
        rename(&new, &self.repo())?;
        sync(&self.folder)
    }

    /// A link inside, or another disk mounted there, would take the copies somewhere else.
    fn check_place(&self) -> Result<(), String> {
        let info = |p: &Path| fs::symlink_metadata(p).map_err(|e| format!("{}: {e}", p.display()));
        let disk = info(&self.folder)?.dev();
        let repo = self.repo();
        let mut all = vec![repo.clone()];
        for dir in [&repo, &repo.join("data")] {
            for e in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
                all.push(e.map_err(|e| e.to_string())?.path());
            }
        }
        for path in all {
            let m = info(&path)?;
            if m.is_symlink() || m.dev() != disk {
                return Err(format!(
                    "{} is not on the disk of the backups",
                    path.display()
                ));
            }
        }
        Ok(())
    }

    /// Leaves the password beside the repository, for the user's key. `id` is the one that
    /// `open` gave: a password that does not open it must not take the place of a good one.
    pub fn give_key(&self, id: &str, recipient: &str) -> Result<(), String> {
        let read = || fs::read(&self.password).map_err(|e| e.to_string());
        let password = read()?;
        self.open(Some(id))?;
        if read()? != password {
            return Err("the password of the copies changed meanwhile".into());
        }
        let mut out = Vec::new();
        let witness = saving::encrypt(recipient, &mut out, |to| {
            to.write_all(&password).map_err(|e| e.to_string())
        })?;
        let mut again = Vec::new();
        saving::decrypt(&*out, saving::Key::Witness(&witness))?
            .read_to_end(&mut again)
            .map_err(|e| e.to_string())?;
        if again != password {
            return Err("the key of the copies was not written well".into());
        }
        crate::names::put(&self.folder.join(KEY), out, None)
    }

    /// Copies what is new in `folders`. A run that was cut before is carried on. `backup` is
    /// the name of the backup of the apps that goes with it. `tell` hears how much is done.
    pub fn save(
        &self,
        folders: &[PathBuf],
        backup: Option<&str>,
        tell: &mut dyn FnMut(Progress),
    ) -> Result<Saved, String> {
        for f in folders {
            // An empty place where a disk should be is for the caller to see.
            if !f.is_absolute() || !real_dir(f)? {
                return Err(format!("{} does not exist", f.display()));
            }
        }
        if folders.is_empty() {
            return Err("there is nothing to copy".into());
        }
        self.check_place()?;
        self.unlock()?;
        // A song or a book that is on its way in is not one yet.
        let coming = format!("{}*", crate::library::COMING);
        let mut args = vec!["--host", HOST, "--tag", PARTIAL, "--exclude", &coming];
        let tag = backup.map(after);
        if let Some(tag) = &tag {
            args.extend(["--tag", tag]);
        }
        args.push("--");
        let names: Vec<_> = folders.iter().map(|f| f.to_string_lossy()).collect();
        args.extend(names.iter().map(|f| &**f));
        let all = self.command(&self.repo(), "backup", &[&["--json"], &args[..]].concat());
        let all: Vec<&str> = all.iter().map(String::as_str).collect();
        let mut said = Said {
            line: Vec::new(),
            kept: String::new(),
            tell,
        };
        let mut o = system::stream("setpriv", &all, None, Some(&mut said), LONG)
            .map_err(|e| e.to_string())?;
        o.stdout = said.kept;
        if !o.ok() && o.status != NOT_ALL_READ {
            return Err(why(&o));
        }
        let mut saved = saved(&o).ok_or("restic did not say what it copied")?;
        let made = self.copies()?;
        let made = made.iter().find(|c| c.id == saved.id);
        let made = made.ok_or("the copy that was just made is not there")?;
        // One that goes away at the last moment is left out with only a warning.
        for f in folders.iter().filter(|f| !made.paths.contains(f)) {
            saved.unread.push(f.display().to_string());
        }
        if saved.unread.is_empty() {
            let args = ["tag", "--remove", PARTIAL, "--add", WHOLE, &saved.id];
            self.good(&args, SHORT)?;
            // With its tag, it has another id.
            let all = self.copies()?;
            let whole = all
                .iter()
                .find(|c| c.whole() && c.original.as_ref() == Some(&saved.id))
                .ok_or("the copy that was just made is not there")?;
            saved.id = whole.id.clone();
        }
        Ok(saved)
    }

    /// Takes away the copies that are too old: one a day stays for a week, one a week for a
    /// month, one a month for a year. The ones that lack something are counted apart, and never
    /// take the place of a whole one. The ones that go with `backups` stay. `space` also gives
    /// the room of the rest back, which is slow.
    pub fn forget_old(&self, space: bool, backups: &[&str]) -> Result<(), String> {
        self.unlock()?;
        // Each set of folders on its own, which is what restic does if nothing is said.
        let of = ["forget", "--host", HOST, "--tag"];
        let kept: Vec<String> = backups.iter().map(|b| after(b)).collect();
        for tag in [WHOLE, PARTIAL] {
            let mut args = [&of[..], &[tag, "--keep-daily", "7"]].concat();
            args.extend(["--keep-weekly", "5", "--keep-monthly", "12"]);
            for kept in &kept {
                args.extend(["--keep-tag", kept]);
            }
            self.good(&args, SHORT)?;
        }
        match space {
            true => self.good(&["prune"], LONG).map(drop),
            false => Ok(()),
        }
    }

    /// Reads again one part of the copies, and says if it is damaged. An error is that it could
    /// not be known. Thirteen parts in a row are all of them.
    pub fn check(&self, part: u64) -> Result<Option<String>, String> {
        self.check_part(&format!("{}/{PARTS}", part % PARTS + 1))
    }

    /// Is the password there for the user's key?
    pub fn has_key(&self) -> bool {
        self.folder.join(KEY).exists()
    }

    fn check_part(&self, part: &str) -> Result<Option<String>, String> {
        self.unlock()?;
        let part = format!("--read-data-subset={part}");
        let o = self.restic(&["check", &part], LONG)?;
        match o.ok() {
            true => Ok(None),
            // What it says after reading them, and not when it could not.
            false if o.stderr.contains("repository contains errors") => Ok(Some(why(&o))),
            false => Err(format!("could not check the copies: {}", why(&o))),
        }
    }

    /// Oldest first.
    pub fn copies(&self) -> Result<Vec<Copy>, String> {
        let text = self.good(&["snapshots", "--json", "--no-lock", "--host", HOST], SHORT)?;
        let mut all: Vec<Copy> = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        all.sort_by(|a, b| a.time.cmp(&b.time));
        Ok(all)
    }

    /// The files of a copy, all or only what is in `below`, one at a time: they can be hundreds
    /// of thousands.
    pub fn files(
        &self,
        copy: &Copy,
        below: Option<&Path>,
        each: &mut dyn FnMut(File) -> Result<(), String>,
    ) -> Result<(), String> {
        // It also waits for `each`, which may look at a slow disk.
        let limit = if below.is_some() { SHORT } else { WALK };
        #[derive(Deserialize)]
        struct Node {
            path: PathBuf,
            r#type: String,
            #[serde(default)]
            size: u64,
            mtime: String,
        }
        let below = below.map(|p| p.to_string_lossy().into_owned());
        let mut args = vec!["ls", "--json", "--no-lock"];
        if below.is_some() {
            args.push("--recursive");
        }
        args.push(&copy.id);
        args.extend(below.as_deref());
        let mut wrong = None;
        let mut lines = Lines {
            rest: Vec::new(),
            each: |line: &[u8]| {
                let Ok(n) = serde_json::from_slice::<Node>(line) else {
                    return Ok(());
                };
                if n.r#type != "file" {
                    return Ok(());
                }
                each(File {
                    at: seconds(&n.mtime).unwrap_or_default(),
                    day: n.mtime.chars().take(10).collect(),
                    path: n.path,
                    size: n.size,
                })
                .map_err(|e| {
                    wrong = Some(e);
                    std::io::Error::other("stopped")
                })
            },
        };
        let all = self.command(&self.repo(), "--quiet", &args);
        let all: Vec<&str> = all.iter().map(String::as_str).collect();
        let o = system::stream("setpriv", &all, None, Some(&mut lines), limit);
        if let Some(e) = wrong {
            return Err(e);
        }
        let o = o.map_err(|e| e.to_string())?;
        match o.ok() {
            true => Ok(()),
            false => Err(format!("could not look in that copy: {}", why(&o))),
        }
    }

    /// Writes one file of a copy in `to`, or a folder as a zip. What it reads is compared with
    /// what was saved: if it is damaged it fails.
    pub fn dump(&self, copy: &Copy, what: &Path, folder: bool, to: &Path) -> Result<(), String> {
        let gone = || format!("{} is not a file or a folder", what.display());
        let above = what.parent().ok_or_else(gone)?.to_string_lossy();
        let name = what.file_name().ok_or_else(gone)?.to_string_lossy();
        // From the folder above, so that the zip begins with its name and not with where it was.
        let (copy, what) = (format!("{}:{above}", copy.id), format!("/{name}"));
        let to = to.to_string_lossy();
        let mut args = vec!["dump", "--no-lock", "--target", &to];
        if folder {
            args.extend(["--archive", "zip"]);
        }
        args.extend([copy.as_str(), &what]);
        self.good(&args, WALK).map(drop)
    }

    /// Is this path of a copy a file? Nothing if it is not there.
    pub fn is_file(&self, copy: &Copy, path: &Path) -> Result<Option<bool>, String> {
        #[derive(Deserialize)]
        struct Node {
            path: PathBuf,
            r#type: String,
        }
        let name = path.to_string_lossy();
        let args = ["ls", "--json", "--no-lock", &copy.id, &name];
        let o = self.restic(&args, SHORT)?;
        let mut nodes = o.stdout.lines().flat_map(serde_json::from_str::<Node>);
        match nodes.find(|n| n.path == path) {
            None if !o.ok() => Err(format!("could not look in that copy: {}", why(&o))),
            found => Ok(found.map(|n| n.r#type != "dir")),
        }
    }

    /// Brings `from`, a folder as it was in `copy`, to `to`, which must be empty or not exist.
    /// It is all read again and compared beside, and only then takes its name. Nothing is
    /// written on the disk of the copies, which may be failing. With `only`, just that file of
    /// `from`. `settle` is for what has to be done with it before it takes its name.
    pub fn bring_back(
        &self,
        copy: &Copy,
        from: &Path,
        only: Option<&str>,
        to: &Path,
        settle: &dyn Fn(&Path) -> Result<(), String>,
    ) -> Result<Back, String> {
        if !copy.paths.iter().any(|p| from.starts_with(p)) {
            return Err(format!("{} is not in that copy", from.display()));
        }
        let bad = || format!("{} is not a full path to a folder", to.display());
        let (Some(parent), Some(name)) = (to.parent(), to.file_name()) else {
            return Err(bad());
        };
        if !to.is_absolute() || to.components().any(|c| c == Component::ParentDir) {
            return Err(bad());
        }
        if !real_dir(parent)? {
            return Err(format!("{} does not exist", parent.display()));
        }
        let not_empty = || {
            format!(
                "{} is not empty, and nothing in it is replaced",
                to.display()
            )
        };
        if exists(to)? && (!real_dir(to)? || !is_empty(to)?) {
            return Err(not_empty());
        }
        let disk = |p: &Path| fs::metadata(p).map(|m| m.dev()).map_err(|e| e.to_string());
        if exists(to)? && disk(to)? != disk(parent)? {
            return Err(format!(
                "a disk is mounted in {} itself: choose a folder inside it",
                to.display()
            ));
        }
        let of_folder = self.of_folder(copy, from);
        clear_cut(to)?;
        let beside = beside(to).ok_or_else(bad)?;
        let whole = only.is_none() && copy.paths == [from];
        if whole {
            copy.fits(parent)?;
        }
        make_private_dir(&beside)?;
        let what = format!("{}:{}", copy.id, from.display());
        let target = beside.to_string_lossy();
        let mut args = vec![
            "restore",
            &what,
            "--verify",
            "--no-lock",
            "--target",
            &target,
        ];
        let only = only.map(|name| format!("/{}", literal(name)));
        if let Some(name) = &only {
            args.extend(["--include", name]);
        }
        // One that took too long, on a disk that is failing, also brought something.
        let failed = |stderr| Output {
            status: -1,
            stdout: String::new(),
            stderr,
        };
        let o = self.restic(&args, LONG).unwrap_or_else(failed);
        if !o.ok() && o.stderr.contains("no space left on device") {
            // Nothing is wrong with the copy, and this would keep the disk full.
            fs::remove_dir_all(&beside).map_err(|e| format!("{}: {e}", beside.display()))?;
            return Err(format!("the disk of {} is full", parent.display()));
        }
        if !o.ok() && is_empty(&beside)? {
            let _ = fs::remove_dir(&beside);
            return Err(why(&o));
        }
        if let Some([uid, gid, mode]) = of_folder {
            let failed = |e: std::io::Error| format!("{}: {e}", beside.display());
            std::os::unix::fs::chown(&beside, Some(uid), Some(gid)).map_err(failed)?;
            fs::set_permissions(&beside, fs::Permissions::from_mode(mode)).map_err(failed)?;
        }
        if !o.ok() || of_folder.is_none() {
            // Most of it may be good, and it may be the last time that this disk is read.
            let mut n = 1;
            let folder = loop {
                let folder = parent.join(format!("{}-incomplete-{n}", name.to_string_lossy()));
                if !exists(&folder)? {
                    break folder;
                }
                n += 1;
            };
            rename(&beside, &folder)?;
            let lost = match o.ok() {
                true => vec!["who may see the folder itself".into()],
                false => lost(&o),
            };
            if o.status < 0 || lost.is_empty() {
                let why = why(&o);
                return Ok(Back::Cut { folder, why });
            }
            settle(&folder)
                .map_err(|e| format!("{e}. What came back is in {}", folder.display()))?;
            return Ok(Back::Some { folder, lost });
        }
        settle(&beside)?;
        // The system refuses this if somebody put something there meanwhile.
        fs::rename(&beside, to).map_err(|e| format!("{}: {e}", not_empty()))?;
        sync(parent)?;
        Ok(Back::All)
    }

    /// User, group and mode of a folder of a copy: restic only restores those of what is inside.
    /// Nothing if the copy is damaged there, which must not stop a restore.
    fn of_folder(&self, copy: &Copy, path: &Path) -> Option<[u32; 3]> {
        #[derive(Deserialize)]
        struct Node {
            path: PathBuf,
            r#type: String,
            uid: u32,
            gid: u32,
            /// As Go writes it: the lowest nine bits are the usual ones.
            mode: u32,
        }
        const SET_GROUP: u32 = 1 << 22;
        let name = path.to_string_lossy();
        let args = ["ls", "--json", "--no-lock", &copy.id, &name];
        let o = self.restic(&args, SHORT).ok()?;
        let nodes = o.stdout.lines().flat_map(serde_json::from_str::<Node>);
        let mut nodes = nodes.filter(|n| n.path == path && n.r#type == "dir");
        nodes.next().map(|n| {
            let group = if n.mode & SET_GROUP != 0 { 0o2000 } else { 0 };
            [n.uid, n.gid, n.mode & 0o777 | group]
        })
    }

    /// A run that was killed leaves its lock. The caller holds the one of Odiseus, so no other
    /// run of this server is alive, and restic leaves alone those that look alive.
    fn unlock(&self) -> Result<(), String> {
        self.good(&["unlock"], SHORT).map(drop)
    }
}

/// The password of the copies in `folder`, opened with the user's key.
pub fn password(folder: &Path, key: &str) -> Result<String, String> {
    let path = folder.join(KEY);
    let file = fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut text = String::new();
    saving::decrypt(file, saving::Key::User(key))?
        .take(4096)
        .read_to_string(&mut text)
        .map_err(|e| format!("{} is damaged: {e}", path.display()))?;
    Ok(text)
}

/// Are there copies in this folder?
pub fn is_there(folder: &Path) -> bool {
    folder.join(REPO).join("config").exists()
}

/// A name for restic's patterns, where these mean something else.
fn literal(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if matches!(c, '*' | '?' | '[' | ']' | '\\' | '$') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

pub(crate) fn is_empty(dir: &Path) -> Result<bool, String> {
    let mut inside = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    match inside.next() {
        None => Ok(true),
        Some(Ok(_)) => Ok(false),
        Some(Err(e)) => Err(format!("{}: {e}", dir.display())),
    }
}

/// Gives each whole line of what is written in it.
struct Lines<F> {
    rest: Vec<u8>,
    each: F,
}

impl<F: FnMut(&[u8]) -> std::io::Result<()>> std::io::Write for Lines<F> {
    fn write(&mut self, piece: &[u8]) -> std::io::Result<usize> {
        self.rest.extend_from_slice(piece);
        let mut from = 0;
        while let Some(n) = self.rest[from..].iter().position(|b| *b == b'\n') {
            (self.each)(&self.rest[from..from + n])?;
            from += n + 1;
        }
        self.rest.drain(..from);
        Ok(piece.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// What restic says went wrong, in one line.
fn why(o: &Output) -> String {
    #[derive(Deserialize)]
    struct Exit {
        message: String,
    }
    let last = |text: &str| {
        let line = text.lines().rev().find(|l| !l.trim().is_empty())?.trim();
        let exit = serde_json::from_str::<Exit>(line).map(|e| e.message);
        Some(exit.unwrap_or_else(|_| line.to_owned()))
    };
    match o.status {
        10 => "the copies are not there".into(),
        12 => "the password of this server does not open these copies".into(),
        _ if o.stderr.contains("no space left on device") => {
            "the disk of the backups is full".into()
        }
        n => last(&o.stderr).unwrap_or_else(|| format!("restic ended with {n}")),
    }
}

/// The files that a restore could not bring back well, if it says which.
fn lost(o: &Output) -> Vec<String> {
    let mut lost: Vec<String> = o
        .stderr
        .lines()
        .filter_map(|l| l.strip_prefix("ignoring error for "))
        .map(|l| l.split(": ").next().unwrap_or(l).to_owned())
        .collect();
    lost.dedup();
    lost
}

/// How much of a copy is done, in bytes. The total grows while restic is still looking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
    /// All is in the copy, and what is left is to check it.
    #[serde(default)]
    pub copied: bool,
    /// Somebody runs it in a terminal, so it cannot be stopped from the panel.
    #[serde(default)]
    pub by_hand: bool,
}

/// What restic says while it copies, for hours: only its progress is not kept.
struct Said<'a> {
    line: Vec<u8>,
    kept: String,
    tell: &'a mut dyn FnMut(Progress),
}

impl std::io::Write for Said<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        for b in bytes {
            self.line.push(*b);
            if *b != b'\n' {
                continue;
            }
            let line = String::from_utf8_lossy(&self.line).into_owned();
            self.line.clear();
            match serde_json::from_str::<serde_json::Value>(&line) {
                Ok(v) if v["message_type"] == "status" => (self.tell)(Progress {
                    done: v["bytes_done"].as_u64().unwrap_or(0),
                    total: v["total_bytes"].as_u64().unwrap_or(0),
                    ..Default::default()
                }),
                _ => self.kept.push_str(&line),
            }
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn saved(o: &Output) -> Option<Saved> {
    let lines = o.stdout.lines().chain(o.stderr.lines());
    let all: Vec<serde_json::Value> = lines.flat_map(serde_json::from_str).collect();
    let of = |kind: &str| {
        let kind = kind.to_owned();
        all.iter().filter(move |v| v["message_type"] == *kind)
    };
    let end = of("summary").next_back()?;
    let mut unread: Vec<String> = of("error")
        .map(|v| v["item"].as_str().unwrap_or("a file").to_owned())
        .collect();
    if unread.is_empty() && !o.ok() {
        unread.push("a file".into());
    }
    Some(Saved {
        id: end["snapshot_id"].as_str()?.to_owned(),
        total: end["total_bytes_processed"].as_u64()?,
        // Older ones only say how much it was before compression.
        added: end["data_added_packed"]
            .as_u64()
            .or(end["data_added"].as_u64())?,
        unread,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A vault, with a folder of photos to copy. These tests need restic.
    struct Try {
        dir: tempfile::TempDir,
        photos: PathBuf,
        vault: Vault,
    }

    fn vault() -> Try {
        let dir = tempfile::tempdir().unwrap();
        let at = |n: &str| dir.path().join(n);
        let photos = at("photos");
        fs::create_dir_all(photos.join("2026")).unwrap();
        fs::set_permissions(&photos, fs::Permissions::from_mode(0o2750)).unwrap();
        fs::create_dir(at("disk")).unwrap();
        fs::write(at("password"), "of-the-server").unwrap();
        for i in 0..4 {
            write(&photos, i, i as u8);
        }
        let vault = Vault::new(&at("disk"), &at("password"), &at("cache"));
        Try { dir, photos, vault }
    }

    fn write(photos: &Path, i: usize, with: u8) {
        // Not all the same, or restic would store one.
        let bytes: Vec<u8> = (0..200_000u32)
            .map(|n| (n.wrapping_mul(2_654_435_761) >> 13) as u8 ^ with)
            .collect();
        fs::write(photos.join(format!("2026/{i}.jpg")), bytes).unwrap();
    }

    fn files(of: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut left = vec![of.to_path_buf()];
        while let Some(dir) = left.pop() {
            for e in fs::read_dir(dir).unwrap() {
                let path = e.unwrap().path();
                match path.is_dir() {
                    true => left.push(path),
                    false => found.push(path),
                }
            }
        }
        found
    }

    #[test]
    fn its_progress_is_told_and_the_rest_is_kept() {
        use std::io::Write;
        let mut told = Vec::new();
        let mut said = Said {
            line: Vec::new(),
            kept: String::new(),
            tell: &mut |p| told.push(p),
        };
        let first = r#"{"message_type":"status","percent_done":0,"total_files":1}"#;
        let then = r#"{"message_type":"status","total_bytes":9,"bytes_done":4}"#;
        let end = r#"{"message_type":"summary","snapshot_id":"a"}"#;
        // Cut anywhere.
        for part in format!("{first}\n{then}\n{end}\n").as_bytes().chunks(7) {
            said.write_all(part).unwrap();
        }
        assert_eq!(said.kept, format!("{end}\n"));
        let of = |done, total| Progress {
            done,
            total,
            ..Default::default()
        };
        assert_eq!(told, [of(0, 0), of(4, 9)]);
    }

    #[test]
    fn only_what_is_new_is_copied_and_all_comes_back() {
        let t = vault();
        let id = t.vault.open(None).unwrap();
        assert_eq!(t.vault.open(Some(&id)).unwrap(), id);
        let folders = [t.photos.clone()];
        let first = t.vault.save(&folders, None, &mut |_| {}).unwrap();
        assert!(first.total == 800_000 && first.unread.is_empty());
        write(&t.photos, 4, 4);
        fs::remove_file(t.photos.join("2026/0.jpg")).unwrap();
        let second = t.vault.save(&folders, None, &mut |_| {}).unwrap();
        assert!(second.added < first.added / 2, "{second:?} {first:?}");
        // The one of a backup stays although there is a newer one that day.
        let paired = t
            .vault
            .save(&folders, Some("b,1.age"), &mut |_| {})
            .unwrap()
            .id;
        let last = t.vault.save(&folders, None, &mut |_| {}).unwrap();
        let is_there = || t.vault.copies().unwrap().iter().any(|c| c.id == paired);
        t.vault
            .forget_old(false, &["b,1.age", "other.age"])
            .unwrap();
        assert!(is_there());
        t.vault.forget_old(true, &[]).unwrap();
        assert!(!is_there());
        assert_eq!(t.vault.check_part("1/1"), Ok(None));

        // While there are few, restic also keeps the oldest one.
        let copies = t.vault.copies().unwrap();
        let ids: Vec<_> = copies.iter().map(|c| &c.id).collect();
        assert_eq!(ids, [&first.id, &last.id]);
        // One file, and a folder as a zip.
        let year = t.photos.join("2026");
        let listed = |below: Option<&Path>| {
            let mut all = Vec::new();
            let mut each = |f| {
                all.push(f);
                Ok(())
            };
            t.vault.files(&copies[0], below, &mut each).unwrap();
            all
        };
        let all = listed(None);
        let stop = &mut |_| Err("enough".to_owned());
        assert_eq!(
            t.vault.files(&copies[0], None, stop),
            Err("enough".to_owned())
        );
        let first = all.iter().find(|f| f.path == year.join("0.jpg")).unwrap();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        assert!(now.unwrap().as_secs().abs_diff(first.at as u64) < 3600);
        let below = listed(Some(&year));
        assert_eq!(below.len(), all.len());
        let one = listed(Some(&first.path));
        assert_eq!(one, vec![first.clone()]);
        let out = t.dir.path().join("out");
        t.vault.dump(&copies[0], &first.path, false, &out).unwrap();
        assert_eq!(fs::metadata(&out).unwrap().len(), first.size);
        t.vault.dump(&copies[0], &year, true, &out).unwrap();
        let zip = fs::read(&out).unwrap();
        // The name of the first entry.
        assert!(zip.starts_with(b"PK") && zip[30..].starts_with(b"2026/"));
        assert!(
            t.vault
                .dump(&copies[0], &year.join("no"), false, &out)
                .is_err()
        );
        assert_eq!(seconds("2027-01-15T09:30:00.5+01:30"), Some(1_800_000_000));
        assert_eq!(seconds("2027-01-15T06:00:00-02:00"), Some(1_800_000_000));

        // The photo that was deleted can still be brought back, on its own day.
        let old = t.dir.path().join("old");
        t.vault
            .bring_back(&copies[0], &t.photos, None, &old, &|_| Ok(()))
            .unwrap();
        assert!(old.join("2026/0.jpg").exists());
        let copies = &copies[1..];
        let to = t.dir.path().join("back");
        // One that was cut before.
        fs::create_dir_all(t.dir.path().join(".odiseus-bringing-back/x")).unwrap();
        let back = t
            .vault
            .bring_back(&copies[0], &t.photos, None, &to, &|_| Ok(()))
            .unwrap();
        assert_eq!(back, Back::All);
        assert_eq!(fs::metadata(&to).unwrap().mode() & 0o7777, 0o2750);
        assert_eq!(files(&to).len(), 4);
        for f in files(&to) {
            let same = t.photos.join(f.strip_prefix(&to).unwrap());
            assert_eq!(fs::read(&f).unwrap(), fs::read(same).unwrap());
        }
        // Only one, whose name is also a pattern.
        let odd = t.photos.join("2026/a[1]*$x.jpg");
        fs::write(&odd, "odd").unwrap();
        t.vault.save(&folders, None, &mut |_| {}).unwrap();
        let last = t.vault.copies().unwrap().pop().unwrap();
        assert_eq!(t.vault.is_file(&last, &odd), Ok(Some(true)));
        assert_eq!(
            t.vault.is_file(&last, &t.photos.join("2026")),
            Ok(Some(false))
        );
        assert_eq!(t.vault.is_file(&last, &t.photos.join("none")), Ok(None));
        let one = t.dir.path().join("one");
        let year = t.photos.join("2026");
        let name = Some("a[1]*$x.jpg");
        let back = t.vault.bring_back(&last, &year, name, &one, &|_| Ok(()));
        assert_eq!(back.unwrap(), Back::All);
        assert_eq!(files(&one), [one.join("a[1]*$x.jpg")]);

        // More than what fits.
        let mut huge = last.clone();
        huge.summary.as_mut().unwrap().total_bytes_processed = u64::MAX;
        let big = t.dir.path().join("big");
        let e = t
            .vault
            .bring_back(&huge, &t.photos, None, &big, &|_| Ok(()));
        assert!(e.unwrap_err().contains("free") && !big.exists());

        // Never over something, whatever way it is written.
        let around = t.dir.path().join("missing/../back");
        assert!(
            t.vault
                .bring_back(&copies[0], &t.photos, None, &around, &|_| Ok(()))
                .is_err()
        );
        let e = t
            .vault
            .bring_back(&copies[0], &t.photos, None, &to, &|_| Ok(()))
            .unwrap_err();
        assert!(e.contains("not empty"), "{e}");
        let e = t
            .vault
            .bring_back(&copies[0], Path::new("/etc"), None, &to, &|_| Ok(()));
        assert!(e.unwrap_err().contains("not in that copy"));
    }

    #[test]
    fn the_key_of_the_user_opens_the_copies_elsewhere() {
        let t = vault();
        let id = t.vault.open(None).unwrap();
        t.vault
            .save(std::slice::from_ref(&t.photos), None, &mut |_| {})
            .unwrap();
        let (key, recipient) = saving::new_key();
        t.vault.give_key(&id, &recipient).unwrap();
        let disk = t.dir.path().join("disk");
        assert!(password(&disk, &saving::new_key().0).is_err());

        // A spoiled password does not take the place of the good one.
        let own = t.dir.path().join("password");
        fs::write(&own, "of-the").unwrap();
        assert!(t.vault.give_key(&id, &recipient).is_err());
        assert_eq!(password(&disk, &key).unwrap(), "of-the-server");

        let other = t.dir.path().join("other");
        fs::write(&other, password(&disk, &key).unwrap()).unwrap();
        let there = Vault::new(&disk, &other, &t.dir.path().join("cache2"));
        assert_eq!(there.open(Some(&id)).unwrap(), id);
        assert_eq!(there.copies().unwrap().len(), 1);
        fs::write(&other, "not this").unwrap();
        assert!(there.open(None).unwrap_err().contains("does not open"));
    }

    #[test]
    fn copies_that_are_gone_or_of_another_are_not_made_again() {
        let t = vault();
        let id = t.vault.open(None).unwrap();
        assert!(
            t.vault
                .open(Some("other"))
                .unwrap_err()
                .contains("not the one")
        );
        t.vault
            .save(std::slice::from_ref(&t.photos), None, &mut |_| {})
            .unwrap();
        let repo = t.dir.path().join("disk").join(REPO);
        let config = fs::read(repo.join("config")).unwrap();
        fs::remove_file(repo.join("config")).unwrap();
        assert!(t.vault.open(None).unwrap_err().contains("damaged"));
        fs::write(repo.join("config"), config).unwrap();
        assert!(t.vault.open(Some(&id)).is_ok());
        // Half of one that was being made is not used.
        fs::create_dir(t.dir.path().join("disk").join(format!("{REPO}.new"))).unwrap();
        fs::rename(&repo, t.dir.path().join("away")).unwrap();
        assert!(t.vault.open(Some(&id)).unwrap_err().contains("any more"));
        assert!(!repo.exists());
        t.vault.open(None).unwrap();

        // The photos would go to the other end of the link.
        let data = repo.join("data");
        fs::rename(&data, t.dir.path().join("data")).unwrap();
        std::os::unix::fs::symlink(t.dir.path().join("data"), &data).unwrap();
        assert!(t.vault.open(None).unwrap_err().contains("not on the disk"));
    }

    #[test]
    fn a_copy_that_lacks_something_never_takes_a_whole_one_away() {
        let t = vault();
        t.vault.open(None).unwrap();
        let folders = std::slice::from_ref(&t.photos);
        let whole = t.vault.save(folders, None, &mut |_| {}).unwrap();
        // As one that was cut, or could not read a file.
        let photos = t.photos.to_string_lossy();
        for i in 0..3 {
            write(&t.photos, 10 + i, i as u8);
            let args = ["backup", "--host", HOST, "--tag", PARTIAL, &photos];
            t.vault.good(&args, SHORT).unwrap();
        }
        t.vault.forget_old(false, &[]).unwrap();
        let copies = t.vault.copies().unwrap();
        assert!(copies[0].id == whole.id && copies[0].whole());
        // The last of the day, and the oldest while there are few.
        assert_eq!(copies.iter().filter(|c| !c.whole()).count(), 2);

        // Another set of folders does not count against this one.
        let more = t.dir.path().join("more");
        fs::create_dir(&more).unwrap();
        t.vault
            .save(&[t.photos.clone(), more], Some("b.age"), &mut |_| {})
            .unwrap();
        t.vault.save(folders, None, &mut |_| {}).unwrap();
        t.vault.forget_old(false, &[]).unwrap();
        let copies = t.vault.copies().unwrap();
        let both: Vec<_> = copies.iter().filter(|c| c.paths.len() == 2).collect();
        assert!(both.len() == 1 && both[0].whole() && both[0].follows("b.age"));
        assert!(!copies.iter().any(|c| c.follows("other.age")));
    }

    #[test]
    fn damage_is_found_by_reading() {
        let t = vault();
        t.vault.open(None).unwrap();
        t.vault
            .save(std::slice::from_ref(&t.photos), None, &mut |_| {})
            .unwrap();
        let data = t.dir.path().join("disk").join(REPO).join("data");
        let big = files(&data)
            .into_iter()
            .max_by_key(|f| f.metadata().unwrap().len())
            .unwrap();
        let mut bytes = fs::read(&big).unwrap();
        bytes[1000] ^= 1;
        fs::remove_file(&big).unwrap();
        fs::write(&big, bytes).unwrap();
        assert!(t.vault.check_part("1/1").unwrap().is_some());
        // Not being able to look is another thing.
        fs::rename(t.vault.folder.join(REPO), t.dir.path().join("off")).unwrap();
        assert!(t.vault.check_part("1/1").is_err());
        fs::rename(t.dir.path().join("off"), t.vault.folder.join(REPO)).unwrap();

        // The rest comes back all the same, twice if it is asked twice, and never as if it
        // were whole.
        let copy = &t.vault.copies().unwrap()[0];
        let to = t.dir.path().join("back");
        for n in 1..3 {
            let back = t
                .vault
                .bring_back(copy, &t.photos, None, &to, &|_| Ok(()))
                .unwrap();
            let Back::Some { folder, lost } = back else {
                panic!("it is not whole");
            };
            assert_eq!(folder, t.dir.path().join(format!("back-incomplete-{n}")));
            assert!(!lost.is_empty() && lost.iter().all(|l| l.starts_with("/2026/")));
            let good = files(&t.photos).into_iter().filter(|f| {
                let name = f.strip_prefix(&t.photos).unwrap().to_string_lossy();
                !lost.contains(&format!("/{name}"))
            });
            let good: Vec<_> = good.collect();
            assert_eq!(good.len(), 4 - lost.len());
            for f in good {
                let same = folder.join(f.strip_prefix(&t.photos).unwrap());
                assert_eq!(fs::read(f).unwrap(), fs::read(same).unwrap());
            }
            assert!(!to.exists());
        }
    }

    #[test]
    fn a_damaged_list_of_one_folder_does_not_keep_the_others() {
        let t = vault();
        t.vault.open(None).unwrap();
        let folders = std::slice::from_ref(&t.photos);
        t.vault.save(folders, None, &mut |_| {}).unwrap();
        let data = t.dir.path().join("disk").join(REPO).join("data");
        // The list of 2026 is here. The one of the next year goes to another file.
        let list = files(&data)
            .into_iter()
            .min_by_key(|f| f.metadata().unwrap().len())
            .unwrap();
        fs::create_dir(t.photos.join("2027")).unwrap();
        fs::write(t.photos.join("2027/new.jpg"), "a new photo").unwrap();
        t.vault.save(folders, None, &mut |_| {}).unwrap();
        let size = fs::metadata(&list).unwrap().len();
        fs::remove_file(&list).unwrap();
        fs::write(&list, vec![7; size as usize]).unwrap();

        // On another machine, that remembers nothing.
        let at = |n: &str| t.dir.path().join(n);
        let there = Vault::new(&at("disk"), &at("password"), &at("cache2"));
        let copies = there.copies().unwrap();
        let back = there.bring_back(
            copies.last().unwrap(),
            &t.photos,
            None,
            &at("back"),
            &|_| Ok(()),
        );
        let Back::Some { folder, lost } = back.unwrap() else {
            panic!("it is not whole");
        };
        let photo = fs::read(folder.join("2027/new.jpg")).unwrap();
        assert!(photo == b"a new photo" && !lost.is_empty());
    }

    #[test]
    fn a_file_that_cannot_be_read_is_told() {
        let line = |s: &str| format!("{s}\n");
        let end = r#"{"message_type":"summary","total_bytes_processed":5,"data_added_packed":3,"snapshot_id":"ab"}"#;
        let bad =
            r#"{"message_type":"error","error":{"message":"x"},"during":"archival","item":"/p/u"}"#;
        let mut o = Output {
            status: 0,
            stdout: line(end),
            stderr: String::new(),
        };
        assert!(saved(&o).unwrap().unread.is_empty());
        o.status = NOT_ALL_READ;
        assert_eq!(saved(&o).unwrap().unread, ["a file"]);
        o.stderr = line(bad);
        assert_eq!(saved(&o).unwrap().unread, ["/p/u"]);
        o.stdout.clear();
        assert!(saved(&o).is_none());
    }
}
