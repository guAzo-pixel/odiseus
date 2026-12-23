//! Copies of large folders, with only what is new (spec: docs/specs/photo-backups.md).
//!
//! A restic repository beside the encrypted backups. Its password is made by this server and
//! kept with its secrets. `KEY` holds the same password, encrypted for the user's key, so that
//! key opens the repository on any other machine.

use std::fs;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;

use crate::saving;
use crate::system::{self, Output};
use crate::update::{make_private_dir, real_dir};

/// The repository, in the folder of the backups.
const REPO: &str = "large-folders";
/// Its password, for the user's key.
const KEY: &str = "large-folders-key.age";
/// Every copy says that it is of this machine, whatever its name is now.
const HOST: &str = "odiseus";
/// All of the repository is read in this many weeks (R7).
const PARTS: u64 = 13;
/// The first copy can take many hours.
const LONG: Duration = Duration::from_secs(36 * 3600);
const SHORT: Duration = Duration::from_secs(10 * 60);
const WEEK: u64 = 7 * 24 * 3600;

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
        let text = |p: &Path| p.to_string_lossy().into_owned();
        let (repo, password, cache) = (text(&self.repo()), text(&self.password), text(&self.cache));
        let mut all = vec!["--repo", &repo, "--password-file", &password];
        all.extend(["--cache-dir", &cache, "--quiet"]);
        all.extend(args);
        system::run("restic", &all, None, limit).map_err(|e| e.to_string())
    }

    fn good(&self, args: &[&str], limit: Duration) -> Result<String, String> {
        let o = self.restic(args, limit)?;
        match o.ok() {
            true => Ok(o.stdout),
            false => Err(why(&o)),
        }
    }

    /// Opens the repository and gives its id. It is made only if `known`, the id of the one
    /// used before, is nothing: another one in its place would hide that the copies are gone.
    pub fn open(&self, known: Option<&str>) -> Result<String, String> {
        let repo = self.repo();
        if !real_dir(&repo)? || !repo.join("config").exists() {
            if known.is_some() {
                return Err(format!(
                    "the copies of your files are not in {} any more",
                    repo.display()
                ));
            }
            if has_data(&repo) {
                return Err(format!(
                    "{} is damaged: it has copies but not its settings",
                    repo.display()
                ));
            }
            make_private_dir(&repo)?;
            self.good(&["init"], SHORT)?;
        }
        #[derive(Deserialize)]
        struct Config {
            id: String,
        }
        let text = self.good(&["cat", "config"], SHORT)?;
        let config: Config = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        if known.is_some_and(|k| k != config.id) {
            return Err(format!(
                "{} is not the one that this server used before",
                repo.display()
            ));
        }
        Ok(config.id)
    }

    /// Leaves the password beside the repository, for the user's key.
    pub fn give_key(&self, recipient: &str) -> Result<(), String> {
        let password = fs::read(&self.password).map_err(|e| e.to_string())?;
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

    /// Copies what is new in `folders`. A run that was cut before is carried on.
    pub fn save(&self, folders: &[PathBuf]) -> Result<Saved, String> {
        for f in folders {
            // An empty place where a disk should be is for the caller to see.
            if !f.is_absolute() || !real_dir(f)? {
                return Err(format!("{} does not exist", f.display()));
            }
        }
        if folders.is_empty() {
            return Err("there is nothing to copy".into());
        }
        self.unlock()?;
        let mut args = vec!["backup", "--json", "--host", HOST, "--"];
        let folders: Vec<_> = folders.iter().map(|f| f.to_string_lossy()).collect();
        args.extend(folders.iter().map(|f| &**f));
        let o = self.restic(&args, LONG)?;
        if !o.ok() && o.status != NOT_ALL_READ {
            return Err(why(&o));
        }
        saved(&o).ok_or_else(|| "restic did not say what it copied".into())
    }

    /// Takes away the copies that are too old: one a day stays for a week, one a week for a
    /// month, one a month for a year. `space` also gives their room back, which is slow.
    pub fn forget_old(&self, space: bool) -> Result<(), String> {
        self.unlock()?;
        let mut args = vec!["forget", "--host", HOST, "--group-by", "host"];
        args.extend(["--keep-daily", "7", "--keep-weekly", "5"]);
        args.extend(["--keep-monthly", "12"]);
        if space {
            args.push("--prune");
        }
        self.good(&args, LONG).map(drop)
    }

    /// Reads again the part of the copies that belongs to this week.
    pub fn check(&self, now: u64) -> Result<(), String> {
        self.check_part(&part(now))
    }

    fn check_part(&self, part: &str) -> Result<(), String> {
        self.unlock()?;
        let part = format!("--read-data-subset={part}");
        let o = self.restic(&["check", &part], LONG)?;
        match o.ok() {
            true => Ok(()),
            false => Err(format!("the copies of your files are damaged: {}", why(&o))),
        }
    }

    /// Oldest first.
    pub fn copies(&self) -> Result<Vec<Copy>, String> {
        let text = self.good(&["snapshots", "--json", "--no-lock", "--host", HOST], SHORT)?;
        let mut all: Vec<Copy> = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        all.sort_by(|a, b| a.time.cmp(&b.time));
        Ok(all)
    }

    /// Brings `from`, a folder as it was in `copy`, into `to`, which must be empty or not
    /// exist. Every file is read again and compared.
    pub fn bring_back(&self, copy: &Copy, from: &Path, to: &Path) -> Result<(), String> {
        if !copy.paths.iter().any(|p| from.starts_with(p)) {
            return Err(format!("{} is not in that copy", from.display()));
        }
        if fs::symlink_metadata(to).is_ok() {
            let mut inside = fs::read_dir(to).map_err(|e| format!("{}: {e}", to.display()))?;
            if !real_dir(to)? || inside.next().is_some() {
                return Err(format!(
                    "{} is not empty, and nothing in it is replaced",
                    to.display()
                ));
            }
        }
        self.unlock()?;
        let what = format!("{}:{}", copy.id, from.display());
        let args = [
            "restore",
            &what,
            "--verify",
            "--target",
            &to.to_string_lossy(),
        ];
        self.good(&args, LONG).map(drop)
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

fn part(now: u64) -> String {
    format!("{}/{PARTS}", now / WEEK % PARTS + 1)
}

fn has_data(repo: &Path) -> bool {
    let mut left = vec![repo.join("snapshots"), repo.join("data")];
    while let Some(dir) = left.pop() {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            match fs::symlink_metadata(e.path()) {
                Ok(m) if m.is_dir() => left.push(e.path()),
                Ok(m) if m.size() == 0 => {}
                _ => return true,
            }
        }
    }
    false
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
        added: end["data_added_packed"].as_u64()?,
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
    fn only_what_is_new_is_copied_and_all_comes_back() {
        let t = vault();
        let id = t.vault.open(None).unwrap();
        assert_eq!(t.vault.open(Some(&id)).unwrap(), id);
        let folders = [t.photos.clone()];
        let first = t.vault.save(&folders).unwrap();
        assert!(first.total == 800_000 && first.unread.is_empty());
        write(&t.photos, 4, 4);
        fs::remove_file(t.photos.join("2026/0.jpg")).unwrap();
        let second = t.vault.save(&folders).unwrap();
        assert!(second.added < first.added / 2, "{second:?} {first:?}");
        t.vault.forget_old(true).unwrap();
        t.vault.check_part("1/1").unwrap();

        // While there are few, restic also keeps the oldest one.
        let copies = t.vault.copies().unwrap();
        let ids: Vec<_> = copies.iter().map(|c| &c.id).collect();
        assert_eq!(ids, [&first.id, &second.id]);
        // The photo that was deleted can still be brought back, on its own day.
        let old = t.dir.path().join("old");
        t.vault.bring_back(&copies[0], &t.photos, &old).unwrap();
        assert!(old.join("2026/0.jpg").exists());
        let copies = &copies[1..];
        let to = t.dir.path().join("back");
        t.vault.bring_back(&copies[0], &t.photos, &to).unwrap();
        assert_eq!(files(&to).len(), 4);
        for f in files(&to) {
            let same = t.photos.join(f.strip_prefix(&to).unwrap());
            assert_eq!(fs::read(&f).unwrap(), fs::read(same).unwrap());
        }
        // Never over something.
        let e = t.vault.bring_back(&copies[0], &t.photos, &to).unwrap_err();
        assert!(e.contains("not empty"), "{e}");
        let e = t.vault.bring_back(&copies[0], Path::new("/etc"), &to);
        assert!(e.unwrap_err().contains("not in that copy"));
    }

    #[test]
    fn the_key_of_the_user_opens_the_copies_elsewhere() {
        let t = vault();
        let id = t.vault.open(None).unwrap();
        t.vault.save(std::slice::from_ref(&t.photos)).unwrap();
        let (key, recipient) = saving::new_key();
        t.vault.give_key(&recipient).unwrap();
        let disk = t.dir.path().join("disk");
        assert!(password(&disk, &saving::new_key().0).is_err());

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
        t.vault.save(std::slice::from_ref(&t.photos)).unwrap();
        let repo = t.dir.path().join("disk").join(REPO);
        let config = fs::read(repo.join("config")).unwrap();
        fs::remove_file(repo.join("config")).unwrap();
        assert!(t.vault.open(None).unwrap_err().contains("damaged"));
        fs::write(repo.join("config"), config).unwrap();
        assert!(t.vault.open(Some(&id)).is_ok());
        fs::rename(&repo, t.dir.path().join("away")).unwrap();
        assert!(t.vault.open(Some(&id)).unwrap_err().contains("any more"));
        assert!(!repo.exists());
    }

    #[test]
    fn damage_is_found_by_reading() {
        let t = vault();
        t.vault.open(None).unwrap();
        t.vault.save(std::slice::from_ref(&t.photos)).unwrap();
        let data = t.dir.path().join("disk").join(REPO).join("data");
        let big = files(&data)
            .into_iter()
            .max_by_key(|f| f.metadata().unwrap().len())
            .unwrap();
        let mut bytes = fs::read(&big).unwrap();
        bytes[1000] ^= 1;
        fs::remove_file(&big).unwrap();
        fs::write(&big, bytes).unwrap();
        let e = t.vault.check_part("1/1").unwrap_err();
        assert!(e.contains("damaged"), "{e}");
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

    #[test]
    fn each_week_reads_another_part() {
        let parts: std::collections::HashSet<_> = (0..PARTS).map(|w| part(w * WEEK)).collect();
        assert_eq!(parts.len(), PARTS as usize);
        assert!(parts.contains("1/13") && parts.contains("13/13"));
    }
}
