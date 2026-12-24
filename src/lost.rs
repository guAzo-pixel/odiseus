//! Finds in the second copy what is not here any more, and hands over one file or folder of it
//! (spec: docs/specs/bring-one-back.md).

use std::collections::HashSet;
use std::io::{BufRead, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::compose::Layout;
use crate::large;
use crate::lock;
use crate::preflight::free_bytes;
use crate::service::write_json;
use crate::vault::{Copy, File, Vault};

/// Only root reads it. Here is the list, and the last thing that was asked for.
pub const DIR: &str = "/var/lib/odiseus/back";
const LIST: &str = "list";
const FILE: &str = "file";
const WHAT: &str = "what.json";
const LOCK: &str = "lock";
/// What was handed over stays to be downloaded for this long, and the list, for a day.
const FILE_LIFE: Duration = Duration::from_secs(3600);
const LIST_LIFE: Duration = Duration::from_secs(24 * 3600);
/// Left free on the disk of the system.
const MARGIN: u64 = 1 << 30;
/// How many the page gets at once.
const SHOWN: usize = 60;
/// With more files that cannot be read, it is the disk.
const MANY: usize = 100;
/// Folders that the apps keep for themselves.
const INSIDE: [&str; 4] = [".Trash", ".oc-nodes", ".oc-tmp", ".immich"];

/// A file that is in a copy and not here, or not like that.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lost {
    /// Inside the data folder, such as `files/users/<id>/letter.pdf`.
    pub path: PathBuf,
    /// The copy to take it from: the newest one that has it.
    pub copy: String,
    pub size: u64,
    /// When it was made or changed, in Unix seconds.
    pub at: i64,
    /// The same as `2026-12-24`, to look for it.
    pub day: String,
    /// There is a newer one with its name, here or in the copies.
    pub old: bool,
    /// Of whom it is, or the shared space.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<String>,
    /// What a person sees: where it was in that space. Photos have no name that says anything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The highest folder above it that is gone too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
}

/// What was handed over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Handed {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub copy: String,
    pub path: PathBuf,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Found {
    /// When the list was made. None: there is no list.
    pub at: Option<u64>,
    pub total: usize,
    pub items: Vec<Lost>,
}

/// How a file is here now: its size and when it changed. An error is not that it is gone.
type Here<'a> = &'a dyn Fn(&Path) -> Result<Option<(u64, i64)>, String>;

/// Compares the copies with what is here, one copy at a time and the newest first, and keeps only
/// what is missing: the lists of all of them do not fit in the memory of a small server.
struct Compare<'a> {
    here: Here<'a>,
    of: &'a dyn Fn(&Path) -> Option<String>,
    /// The folders that are copied, inside the data folder.
    kept: &'a [PathBuf],
    seen: HashSet<(PathBuf, u64, i64)>,
    gone: HashSet<PathBuf>,
    /// With the number of the copy, 0 for the newest.
    found: Vec<(usize, Lost)>,
}

impl Compare<'_> {
    fn file(&mut self, n: usize, copy: &Copy, f: &File) -> Result<(), String> {
        // The copy may be of a server that had its data in another place.
        let path = copy.paths.iter().find_map(|root| {
            let rest = f.path.strip_prefix(root).ok()?;
            let kept = self.kept.iter().find(|k| root.ends_with(k));
            let name = || root.file_name().map(PathBuf::from);
            Some(kept.cloned().or_else(name)?.join(rest))
        });
        let Some(path) = path else { return Ok(()) };
        let Some((space, name)) = person_sees(&path) else {
            return Ok(());
        };
        if !self.seen.insert((path.clone(), f.size, f.at)) {
            return Ok(());
        }
        let now = (self.here)(&path)?;
        if now == Some((f.size, f.at)) {
            return Ok(());
        }
        let mut folder = None;
        if name.is_some() && now.is_none() {
            for above in path.ancestors().skip(1) {
                if above == space || !above.starts_with(&space) || (self.here)(above)?.is_some() {
                    break;
                }
                folder = Some(above.to_owned());
            }
        }
        let old = now.is_some() || !self.gone.insert(path.clone());
        let lost = Lost {
            path,
            copy: copy.id.clone(),
            size: f.size,
            at: f.at,
            day: f.day.clone(),
            old,
            of: (self.of)(&space),
            name,
            folder,
        };
        self.found.push((n, lost));
        Ok(())
    }

    /// What went missing last is the first.
    fn end(mut self) -> Vec<Lost> {
        self.found
            .sort_by_key(|(n, l)| (*n, std::cmp::Reverse(l.at)));
        self.found.into_iter().map(|(_, l)| l).collect()
    }
}

/// The space where a file is and its name in it. None: it is of the app and not of a person.
fn person_sees(path: &Path) -> Option<(PathBuf, Option<String>)> {
    let parts: Vec<&str> = path.iter().map(|p| p.to_str()).collect::<Option<_>>()?;
    // restic writes so what is not text. Asking for it would not find it.
    if parts
        .iter()
        .any(|p| INSIDE.contains(p) || p.contains(|c: char| c == '\u{fffd}' || c.is_control()))
    {
        return None;
    }
    match parts[..] {
        ["files", "users" | "projects", _, _, ..] => {
            Some((parts[..3].iter().collect(), Some(parts[3..].join("/"))))
        }
        ["photos", "upload" | "library", _, _, ..] => Some((parts[..3].iter().collect(), None)),
        ["files" | "photos", ..] | [] | [_] => None,
        // Of a package that is not of Odiseus.
        _ => Some((parts[0].into(), Some(parts[1..].join("/")))),
    }
}

/// The name that OpenCloud keeps with a space.
fn name_of(folder: &Path) -> Option<String> {
    let mut text = vec![0; 256];
    let n = rustix::fs::getxattr(folder, "user.oc.space.name", &mut text[..]).ok()?;
    text.truncate(n);
    String::from_utf8(text).ok().filter(|t| !t.is_empty())
}

fn private(dir: &Path) -> Result<(), String> {
    use std::os::unix::fs::DirBuilderExt;
    let mut made = std::fs::DirBuilder::new();
    let made = made.recursive(true).mode(0o700).create(dir);
    made.map_err(|e| format!("{}: {e}", dir.display()))
}

/// One at a time, also from a terminal.
fn alone(dir: &Path) -> Result<lock::RunLock, String> {
    private(dir)?;
    lock::acquire(&dir.join(LOCK)).map_err(|e| match e {
        lock::LockError::Busy(_) => "something else is being looked for or taken out".into(),
        lock::LockError::Io(e) => e,
    })
}

/// Writes in `dir` the list of what is missing in the folders `kept` and says how many there are.
/// `there` says if the disk of the data is in its place: without it everything would seem deleted.
pub fn look(
    base: &Layout,
    kept: &[PathBuf],
    dir: &Path,
    there: &dyn Fn() -> Result<(), String>,
) -> Result<usize, String> {
    there()?;
    let vault = large::own_vault(base)?;
    let _alone = alone(dir)?;
    let broken = std::cell::Cell::new(0);
    let here = |path: &Path| {
        use std::io::ErrorKind::{NotADirectory, NotFound};
        use std::os::unix::fs::MetadataExt;
        let failed = match std::fs::symlink_metadata(base.data_root.join(path)) {
            Ok(m) => return Ok(Some((m.len(), m.mtime()))),
            Err(e) => e,
        };
        // One that cannot be read is lost too. Many are a disk that fails.
        if !matches!(failed.kind(), NotFound | NotADirectory) {
            broken.set(broken.get() + 1);
            if broken.get() > MANY {
                let root = base.data_root.display();
                return Err(format!("the disk with {root} fails: {failed}"));
            }
        }
        Ok(None)
    };
    let mut names = std::collections::HashMap::new();
    for kind in ["files/users", "files/projects"] {
        for d in std::fs::read_dir(base.data_root.join(kind))
            .into_iter()
            .flatten()
            .flatten()
        {
            if let Some(name) = name_of(&d.path()) {
                names.insert(Path::new(kind).join(d.file_name()), name);
            }
        }
    }
    let mut compare = Compare {
        here: &here,
        of: &|space| names.get(space).cloned(),
        kept,
        seen: HashSet::new(),
        gone: HashSet::new(),
        found: Vec::new(),
    };
    for (n, c) in large::list(base)?.iter().enumerate() {
        println!("Looking in the copy of {}", c.day());
        vault.files(c, None, &mut |f| compare.file(n, c, &f))?;
    }
    let found = compare.end();
    there()?;
    let failed = |e: std::io::Error| format!("{}: {e}", dir.display());
    let mut out = tempfile::NamedTempFile::new_in(dir).map_err(failed)?;
    {
        let mut out = std::io::BufWriter::new(&mut out);
        for l in &found {
            let line = serde_json::to_string(l).map_err(|e| e.to_string())?;
            writeln!(out, "{line}").map_err(failed)?;
        }
        out.flush().map_err(failed)?;
    }
    out.persist(dir.join(LIST)).map_err(|e| e.to_string())?;
    Ok(found.len())
}

/// Those of the list with all the words of `text`, what went missing last first, without the
/// first `skip`. Those that have a newer one, only if they are wanted.
pub fn search(dir: &Path, text: &str, old: bool, skip: usize) -> Result<Found, String> {
    let list = dir.join(LIST);
    let failed = |e: std::io::Error| format!("{}: {e}", list.display());
    let file = match std::fs::File::open(&list) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Found::default()),
        other => other.map_err(failed)?,
    };
    let at = file.metadata().and_then(|m| m.modified()).map_err(failed)?;
    let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
    let mut found = Found {
        at: at.duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs()),
        ..Default::default()
    };
    for line in std::io::BufReader::new(file).lines() {
        let line = line.map_err(failed)?;
        let Ok(l) = serde_json::from_str::<Lost>(&line) else {
            continue;
        };
        // Photos have no name, but they have a day.
        let name = [l.of.as_deref(), l.name.as_deref(), Some(&l.day)];
        let name = name.map(Option::unwrap_or_default).join("/").to_lowercase();
        if l.old && !old || !words.iter().all(|w| name.contains(w)) {
            continue;
        }
        found.total += 1;
        if found.total > skip && found.items.len() < SHOWN {
            found.items.push(l);
        }
    }
    Ok(found)
}

/// Is this a path that `look` could have written?
pub fn is_path(path: &str) -> bool {
    let clean = !path.starts_with('-') && !path.contains(|c: char| c.is_control());
    let mut parts = Path::new(path).components();
    clean && path.contains('/') && parts.all(|c| matches!(c, Component::Normal(_)))
}

/// Takes one file, or a folder as a zip, out of a copy and leaves it in `dir`.
pub fn hand(
    base: &Layout,
    dir: &Path,
    copy: &str,
    path: &Path,
    folder: bool,
) -> Result<Handed, String> {
    let vault = large::own_vault(base)?;
    let copies = vault.copies()?;
    let copy = copies.iter().find(|c| c.id == copy);
    let copy = copy.ok_or("that copy is not there any more: look again")?;
    // One at a time, or the disk of the system would fill.
    let _alone = alone(dir)?;
    forget(dir)?;
    take(&vault, copy, path, folder, dir)
}

fn take(
    vault: &Vault,
    copy: &Copy,
    path: &Path,
    folder: bool,
    dir: &Path,
) -> Result<Handed, String> {
    let from = large::in_copy(copy, path)
        .ok_or_else(|| format!("{} is not in that copy", path.display()))?;
    let (mut size, mut day, mut one) = (0u64, None, false);
    vault.files(copy, Some(&from), &mut |f| {
        size = size.saturating_add(f.size);
        one |= f.path == from;
        day = Some(f.day);
        Ok(())
    })?;
    let day = day.filter(|_| one != folder);
    let day = day.ok_or_else(|| format!("{} is not in that copy", path.display()))?;
    let free = free_bytes(dir);
    if free < size.saturating_add(MARGIN) {
        return Err(format!(
            "it takes {:.1} GB, the disk of the system has {:.1} GB free, and 1 GB has to stay free. In a terminal it can go to another disk: sudo odiseus copies get {} '{}' <new folder>",
            size as f64 / 1e9,
            free as f64 / 1e9,
            &copy.id[..8.min(copy.id.len())],
            path.display()
        ));
    }
    let to = dir.join(FILE);
    if let Err(e) = vault.dump(copy, &from, folder, &to) {
        let _ = std::fs::remove_file(&to);
        return Err(e);
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    let mut name = name.ok_or("it has no name")?;
    // Immich gives its files a long number. The day says more.
    if matches!(person_sees(path), Some((_, None))) && !folder {
        let end = name.rsplit_once('.').map_or("jpg", |(_, end)| end);
        let start: String = name.chars().take(4).collect();
        name = format!("{}-{start}.{end}", day);
    }
    let handed = Handed {
        // Only who saw the list can know it.
        id: webauthn_rs::prelude::Uuid::new_v4().to_string(),
        name: if folder { format!("{name}.zip") } else { name },
        size: std::fs::metadata(&to).map_err(|e| e.to_string())?.len(),
        copy: copy.id.clone(),
        path: path.to_owned(),
    };
    // The last: until it is there, nothing was handed over.
    write_json(&dir.join(WHAT), &handed)?;
    Ok(handed)
}

/// What there is to download now.
pub fn handed(dir: &Path) -> Option<Handed> {
    serde_json::from_slice(&std::fs::read(dir.join(WHAT)).ok()?).ok()
}

/// The file of `handed`, if it is still that one.
pub fn open(dir: &Path, id: &str) -> Option<(Handed, std::fs::File)> {
    let file = std::fs::File::open(dir.join(FILE)).ok()?;
    let what = handed(dir).filter(|h| h.id == id)?;
    let same = file.metadata().is_ok_and(|m| m.len() == what.size);
    same.then_some((what, file))
}

fn forget(dir: &Path) -> Result<(), String> {
    // In this order: what is told is always there.
    for name in [WHAT, FILE] {
        let path = dir.join(name);
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(format!("{}: {e}", path.display()));
            }
            _ => {}
        }
    }
    Ok(())
}

/// Takes away what nobody downloaded, and an old list. Not while a job may be writing them.
pub fn tidy(dir: &Path) {
    let old = |name: &str, life: Duration| {
        let at = std::fs::metadata(dir.join(name)).and_then(|m| m.modified());
        at.is_ok_and(|at| at.elapsed().is_ok_and(|e| e > life))
    };
    if old(FILE, FILE_LIFE) {
        let _ = forget(dir);
    }
    if old(LIST, LIST_LIFE) {
        let _ = std::fs::remove_file(dir.join(LIST));
    }
    // What was cut while it was being written.
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = f.file_name().to_string_lossy().into_owned();
        if name.starts_with(".tmp") && old(&name, LIST_LIFE) {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copy(id: &str, root: &str) -> Copy {
        let paths = [format!("{root}/files"), format!("{root}/photos")];
        serde_json::from_value(
            serde_json::json!({ "id": id, "time": "2026-12-24", "paths": paths }),
        )
        .unwrap()
    }

    fn file(path: &str, size: u64, at: i64) -> File {
        File {
            path: path.into(),
            size,
            at,
            day: "2026-12-24".into(),
        }
    }

    #[test]
    fn what_is_gone_is_found_once_and_in_the_newest_copy() {
        let new = vec![
            file("/d/files/users/u1/here.txt", 1, 10),
            file("/d/files/users/u1/changed.txt", 5, 50),
            file("/d/files/users/u1/Trip/2026/a.pdf", 7, 70),
            file("/d/files/users/u1/.oc-nodes/x/y.REV.1", 1, 1),
            file("/d/files/users/u1/.Trash/files/z.trashitem", 1, 1),
            file("/d/files/indexes/by-type/personal.mpk", 1, 1),
            file("/d/photos/upload/p1/ab/cd/ef.jpg", 9, 90),
            file("/d/photos/backups/db.sql.gz", 1, 1),
        ];
        let old = vec![
            file("/other/files/users/u1/Trip/2026/a.pdf", 7, 70),
            file("/other/files/users/u1/Trip/2026/a.pdf", 6, 60),
            file("/other/files/users/u1/here.txt", 1, 10),
            // Newer than others, but it went missing before.
            file("/other/photos/upload/p1/ab/cd/before.jpg", 3, 99),
        ];
        let copies = [(copy("new", "/d"), new), (copy("old", "/other"), old)];
        let here = |p: &Path| {
            Ok(match p.to_str().unwrap() {
                "files/users/u1/here.txt" => Some((1, 10)),
                "files/users/u1/changed.txt" => Some((6, 55)),
                "files/users/u1" | "photos/upload/p1" => Some((0, 0)),
                _ => None,
            })
        };
        let of = |space: &Path| (space == Path::new("files/users/u1")).then(|| "Ana".to_owned());
        let mut compare = Compare {
            here: &here,
            of: &of,
            kept: &["files".into(), "photos".into()],
            seen: HashSet::new(),
            gone: HashSet::new(),
            found: Vec::new(),
        };
        for (n, (c, files)) in copies.iter().enumerate() {
            for f in files {
                compare.file(n, c, f).unwrap();
            }
        }
        let found = compare.end();
        let short = |l: &Lost| {
            (
                l.path.to_str().unwrap().to_owned(),
                l.copy.clone(),
                l.size,
                l.old,
            )
        };
        let wanted = [
            ("photos/upload/p1/ab/cd/ef.jpg", "new", 9, false),
            ("files/users/u1/Trip/2026/a.pdf", "new", 7, false),
            ("files/users/u1/changed.txt", "new", 5, true),
            ("photos/upload/p1/ab/cd/before.jpg", "old", 3, false),
            ("files/users/u1/Trip/2026/a.pdf", "old", 6, true),
        ];
        let wanted = wanted.map(|(p, c, s, o)| (p.to_owned(), c.to_owned(), s, o));
        assert_eq!(found.iter().map(short).collect::<Vec<_>>(), wanted);
        assert_eq!(
            (&found[0].name, &found[0].of, &found[0].folder),
            (&None, &None, &None)
        );
        assert_eq!(found[1].name.as_deref(), Some("Trip/2026/a.pdf"));
        assert_eq!(found[1].of.as_deref(), Some("Ana"));
        assert_eq!(
            found[1].folder.as_deref(),
            Some(Path::new("files/users/u1/Trip"))
        );

        let d = tempfile::tempdir().unwrap();
        assert_eq!(search(d.path(), "", false, 0).unwrap(), Found::default());
        let lines = found
            .iter()
            .map(|l| serde_json::to_string(l).unwrap() + "\n");
        std::fs::write(d.path().join(LIST), lines.collect::<String>()).unwrap();
        let count = |text, old| search(d.path(), text, old, 0).unwrap().total;
        assert_eq!((count("", false), count("", true)), (3, 5));
        assert_eq!((count("ana TRIP", false), count("trip bob", false)), (1, 0));
        assert_eq!((count("2026-12", false), count("2025", false)), (3, 0));
        let rest = search(d.path(), "", false, 2).unwrap();
        assert_eq!((rest.total, rest.items.len()), (3, 1));
        assert_eq!(rest.items[0].copy, "old");
    }

    #[test]
    fn a_folder_inside_another_and_a_disk_that_fails() {
        let kept = ["docs/papers".into()];
        let one = file("/d/docs/papers/ana/a.txt", 1, 1);
        let c: Copy = serde_json::from_value(
            serde_json::json!({ "id": "c", "time": "2026-12-24", "paths": ["/d/docs/papers"] }),
        )
        .unwrap();
        let ask = |here: Here| {
            let mut compare = Compare {
                here,
                of: &|_| None,
                kept: &kept,
                seen: HashSet::new(),
                gone: HashSet::new(),
                found: Vec::new(),
            };
            compare.file(0, &c, &one).map(|()| compare.end())
        };
        let found = ask(&|_| Ok(None)).unwrap();
        assert_eq!(found[0].path, Path::new("docs/papers/ana/a.txt"));
        assert_eq!(ask(&|_| Err("broken".into())), Err("broken".into()));
    }

    #[test]
    fn only_a_clean_path_is_asked_for() {
        for good in ["files/users/u/a.txt", "files/users/u/Mis cosas/ñ [1]*.txt"] {
            assert!(is_path(good), "{good}");
        }
        for bad in [
            "/etc/shadow",
            "files/../secrets",
            "-x/y",
            "files",
            "",
            "a/b\nc",
            "./a/b",
        ] {
            assert!(!is_path(bad), "{bad}");
        }
    }

    #[test]
    fn what_was_handed_over_does_not_stay() {
        let d = tempfile::tempdir().unwrap();
        let what = Handed {
            id: "7".into(),
            name: "a".into(),
            size: 3,
            copy: "c".into(),
            path: "files/a".into(),
        };
        write_json(&d.path().join(WHAT), &what).unwrap();
        assert!(open(d.path(), "7").is_none(), "without its file");
        std::fs::write(d.path().join(FILE), "abc").unwrap();
        assert!(open(d.path(), "7").is_some() && open(d.path(), "8").is_none());
        tidy(d.path());
        assert!(handed(d.path()).is_some(), "it is new");
        let old = std::time::SystemTime::now() - 2 * FILE_LIFE;
        let file = std::fs::File::options()
            .write(true)
            .open(d.path().join(FILE));
        file.unwrap().set_modified(old).unwrap();
        tidy(d.path());
        assert!(handed(d.path()).is_none() && !d.path().join(FILE).exists());
    }
}
