//! What was removed and whose data stays (spec: remove, R4 and R9).

use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::compose::Layout;
use crate::package::Package;

/// In the state folder. A backup takes it, with the data that it speaks of.
pub const FILE: &str = "removed.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Removed {
    pub name: String,
    /// Seconds since 1970.
    pub since: u64,
    /// The text of the package as it was: it says which folders and apps were its own.
    pub package: String,
    /// What was being deleted when it did not get to its end (R14). Until it does, the package
    /// is not added again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deleting: Vec<String>,
    /// A copy of its photos or files was asked for before deleting them (R11). Backups carry
    /// it, so that a restore from them looks for that copy.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub copy: bool,
    /// When that copy ended well. Until then every copy of the large folders takes them too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copied: Option<u64>,
    /// The id of the copies that `copied` is about: another disk does not have them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copied_in: Option<String>,
    /// The last copy that was asked for did not end well.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub failed: bool,
}

/// An error if it cannot be read: taking it for empty would forget whose data is there.
pub fn read(state: &Path) -> Result<Vec<Removed>, String> {
    let file = state.join(FILE);
    match fs::read(&file) {
        Ok(text) => {
            serde_json::from_slice(&text).map_err(|e| format!("{} is damaged: {e}", file.display()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("cannot read {}: {e}", file.display())),
    }
}

fn write(state: &Path, all: &[Removed]) -> Result<(), String> {
    let file = state.join(FILE);
    if all.is_empty() {
        return match fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("cannot remove {}: {e}", file.display()))
            }
            _ => Ok(()),
        };
    }
    let text = serde_json::to_vec_pretty(all).map_err(|e| e.to_string())?;
    crate::names::put(&file, text, None)
}

/// Writes down that `name` was removed. Said again, it keeps the first day.
pub fn add(state: &Path, one: Removed) -> Result<(), String> {
    let mut all = read(state)?;
    if all.iter().any(|r| r.name == one.name) {
        return Ok(());
    }
    all.push(one);
    all.sort_by(|a, b| a.name.cmp(&b.name));
    write(state, &all)
}

/// Changes what is written of `name`; None takes it off the list.
pub fn change(
    state: &Path,
    name: &str,
    to: impl FnOnce(Removed) -> Option<Removed>,
) -> Result<(), String> {
    let mut all = read(state)?;
    let Some(at) = all.iter().position(|r| r.name == name) else {
        return Ok(());
    };
    let one = all.remove(at);
    if let Some(one) = to(one) {
        all.insert(at, one);
    }
    write(state, &all)
}

/// These packages are here again, so their data is not of something removed.
pub fn forget(state: &Path, names: &[&str]) -> Result<(), String> {
    let mut all = read(state)?;
    let before = all.len();
    all.retain(|r| !names.contains(&r.name.as_str()));
    match all.len() == before {
        true => Ok(()),
        false => write(state, &all),
    }
}

/// Where the data of `gone` is, without what `rest` uses too.
pub fn places(l: &Layout, gone: &Package, rest: &Package) -> Vec<PathBuf> {
    let apps = gone.services.iter();
    let mine = apps.filter(|s| !rest.services.iter().any(|r| r.name == s.name));
    let settings = mine
        .filter(|s| l.is_saved(s))
        .map(|s| l.app_config(&s.name));
    let folders = gone.folders.iter();
    let folders = folders.filter(|f| !rest.folders.iter().any(|r| r.role == f.role));
    settings
        .chain(folders.map(|f| l.data_root.join(&f.default)))
        .collect()
}

/// What these folders take on their disks. A file with two names counts once, and a link is
/// not followed. What cannot be read is not counted.
pub fn size(places: &[PathBuf]) -> u64 {
    fn walk(path: &Path, seen: &mut HashSet<(u64, u64)>) -> u64 {
        let Ok(meta) = fs::symlink_metadata(path) else {
            return 0;
        };
        if !seen.insert((meta.dev(), meta.ino())) {
            return 0;
        }
        let mut total = meta.blocks() * 512;
        if meta.is_dir()
            && let Ok(inside) = fs::read_dir(path)
        {
            for entry in inside.flatten() {
                total += walk(&entry.path(), seen);
            }
        }
        total
    }
    let mut seen = HashSet::new();
    places.iter().map(|p| walk(p, &mut seen)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package;

    fn one(name: &str, since: u64) -> Removed {
        Removed {
            name: name.into(),
            since,
            package: String::new(),
            deleting: Vec::new(),
            copy: false,
            copied: None,
            copied_in: None,
            failed: false,
        }
    }

    #[test]
    fn what_was_removed_is_written_once_and_forgotten_when_it_is_back() {
        let d = tempfile::tempdir().unwrap();
        assert!(read(d.path()).unwrap().is_empty());
        add(d.path(), one("photos", 1)).unwrap();
        add(d.path(), one("files", 2)).unwrap();
        add(d.path(), one("photos", 3)).unwrap();
        let all = read(d.path()).unwrap();
        assert_eq!(all, [one("files", 2), one("photos", 1)]);
        forget(d.path(), &["photos", "multimedia"]).unwrap();
        assert_eq!(read(d.path()).unwrap(), [one("files", 2)]);
        forget(d.path(), &["files"]).unwrap();
        assert!(!d.path().join(FILE).exists());
        fs::write(d.path().join(FILE), "no").unwrap();
        assert!(read(d.path()).is_err());
        assert!(add(d.path(), one("x", 1)).is_err());
    }

    #[test]
    fn what_another_one_uses_is_not_its_data() {
        let get = |n| package::check(package::official(n).unwrap()).unwrap();
        let (photos, files) = (get("photos"), get("files"));
        let l = Layout::standard(0, 0, "Etc/UTC");
        let all = places(&l, &photos, &files);
        // The cache is made again, so it is not the person's data.
        assert_eq!(all, [l.app_config("immich-db"), l.data_root.join("photos")]);
        assert!(places(&l, &photos, &photos).is_empty());
    }

    #[test]
    fn a_file_with_two_names_counts_once_and_a_link_is_not_followed() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("a"), d.path().join("b"));
        fs::create_dir(&a).unwrap();
        fs::create_dir(&b).unwrap();
        fs::write(a.join("film"), vec![1; 1 << 20]).unwrap();
        let alone = size(std::slice::from_ref(&a));
        fs::hard_link(a.join("film"), b.join("film")).unwrap();
        std::os::unix::fs::symlink(&a, b.join("out")).unwrap();
        let both = size(&[a, b]);
        assert!(both >= alone && both < alone + (1 << 19), "{alone} {both}");
    }
}
