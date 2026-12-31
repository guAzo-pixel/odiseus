//! The data of what was removed: what there is, and deleting it (spec: remove, R9 to R15).
//!
//! It deletes people's data, so it is narrow: only the folders that Odiseus made for the
//! package, only what nothing installed uses, everything looked at before anything goes, and
//! the same words again finish what was cut.

use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;

use crate::compose::Layout;
use crate::package::Package;
use crate::removed::size;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// The photos, files, music or audiobooks, with the settings and databases that speak of
    /// them.
    Photos,
    Files,
    Music,
    Audiobooks,
    Movie,
    Series,
    /// What is left in the downloads.
    Downloads,
    /// Settings, accounts and lists of apps whose data is not of the person.
    Settings,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Item {
    /// What one says to delete it.
    pub id: String,
    pub kind: Kind,
    /// The name of the film or series.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub bytes: u64,
}

/// What deleting one item takes away.
struct What {
    item: Item,
    /// Gone with everything inside.
    whole: Vec<PathBuf>,
    /// Folders that stay, empty: Odiseus takes a data folder that disappears for a disk that
    /// is not there.
    emptied: Vec<PathBuf>,
    /// Where the same files may have a second name.
    downloads: Option<PathBuf>,
}

/// The apps of `gone` that `rest` does not have.
fn mine<'a>(gone: &'a Package, rest: &Package) -> Vec<&'a str> {
    let names = gone.services.iter().map(|s| s.name.as_str());
    names
        .filter(|n| !rest.services.iter().any(|r| r.name == *n))
        .collect()
}

fn entries(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let failed = |e: std::io::Error| format!("cannot read {}: {e}", folder.display());
    let listed = match fs::read_dir(folder) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        listed => listed.map_err(failed)?,
    };
    let mut all = listed
        .map(|e| e.map(|e| e.path()).map_err(failed))
        .collect::<Result<Vec<_>, _>>()?;
    all.sort();
    Ok(all)
}

/// Is there anything but empty folders in it?
fn holds_something(folder: &Path) -> Result<bool, String> {
    for inside in entries(folder)? {
        let folder = inside.symlink_metadata().is_ok_and(|m| m.is_dir());
        if !folder || holds_something(&inside)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Everything of `gone` that nothing of `rest` uses, and that is still there.
fn all(l: &Layout, gone: &Package, rest: &Package) -> Result<Vec<What>, String> {
    let apps = mine(gone, rest);
    let settings: Vec<PathBuf> = apps
        .iter()
        .flat_map(|a| [l.app_config(a), l.cache(a)])
        .filter(|p| p.symlink_metadata().is_ok())
        .collect();
    // A folder is free if no installed package has it, neither by its role nor inside it.
    let free = |path: &Path| {
        !rest.folders.iter().any(|r| {
            let other = l.data_root.join(&r.default);
            other.starts_with(path) || path.starts_with(&other)
        })
    };
    let folders: Vec<(&str, PathBuf)> = gone
        .folders
        .iter()
        .filter(|f| !rest.folders.iter().any(|r| r.role == f.role))
        .map(|f| (f.role.as_str(), l.data_root.join(&f.default)))
        .filter(|(_, path)| free(path))
        .collect();
    let downloads = folders.iter().find(|(role, _)| *role == "downloads");
    let downloads = downloads.map(|(_, path)| path.clone());
    let mut found = Vec::new();
    let mut with_data = false;
    for (role, folder) in &folders {
        let (kind, prefix) = match *role {
            "photos" => (Kind::Photos, "photos"),
            "files" => (Kind::Files, "files"),
            "media.music" => (Kind::Music, "music"),
            "media.audiobooks" => (Kind::Audiobooks, "audiobooks"),
            "media.movies" => (Kind::Movie, "movies"),
            "media.tv" => (Kind::Series, "tv"),
            _ => continue,
        };
        let inside = entries(folder)?;
        if matches!(
            kind,
            Kind::Photos | Kind::Files | Kind::Music | Kind::Audiobooks
        ) {
            // Its database speaks of these files: one without the other is broken.
            with_data = true;
            if inside.is_empty() && settings.is_empty() {
                continue;
            }
            let mut whole = settings.clone();
            whole.push(folder.clone());
            found.push(What {
                item: Item {
                    id: prefix.to_owned(),
                    kind,
                    name: None,
                    bytes: size(&whole),
                },
                whole: settings.clone(),
                emptied: vec![folder.clone()],
                downloads: None,
            });
            continue;
        }
        for path in inside {
            // A name that cannot be said cannot be chosen.
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            found.push(What {
                item: Item {
                    id: format!("{prefix}/{name}"),
                    kind,
                    name: Some(name.to_owned()),
                    bytes: size(std::slice::from_ref(&path)),
                },
                whole: vec![path],
                emptied: Vec::new(),
                downloads: downloads.clone(),
            });
        }
    }
    if let Some(folder) = downloads
        && holds_something(&folder)?
    {
        // What a film or series has too is counted there.
        let bytes = size(&entries(&folder)?);
        found.push(What {
            item: Item {
                id: "downloads".into(),
                kind: Kind::Downloads,
                name: None,
                bytes,
            },
            whole: Vec::new(),
            emptied: vec![folder],
            downloads: None,
        });
    }
    if !with_data && !settings.is_empty() {
        found.push(What {
            item: Item {
                id: "settings".into(),
                kind: Kind::Settings,
                name: None,
                bytes: size(&settings),
            },
            whole: settings,
            emptied: Vec::new(),
            downloads: None,
        });
    }
    Ok(found)
}

/// What can be deleted of `gone`, each with its size. None is chosen beforehand (R13).
pub fn items(l: &Layout, gone: &Package, rest: &Package) -> Result<Vec<Item>, String> {
    Ok(all(l, gone, rest)?.into_iter().map(|w| w.item).collect())
}

/// Where disks, or folders of other places, are mounted.
fn mounts() -> Result<Vec<PathBuf>, String> {
    let text = fs::read_to_string("/proc/self/mountinfo")
        .map_err(|e| format!("cannot know what is mounted: {e}"))?;
    Ok(mount_points(&text))
}

fn mount_points(mountinfo: &str) -> Vec<PathBuf> {
    let points = mountinfo.lines().filter_map(|l| l.split(' ').nth(4));
    // The kernel writes these four in octal.
    let plain = |p: &str| {
        p.replace("\\040", " ")
            .replace("\\011", "\t")
            .replace("\\012", "\n")
            .replace("\\134", "\\")
    };
    points.map(|p| PathBuf::from(plain(p))).collect()
}

/// Where a link leads, by its words only.
fn leads(link: &Path, target: &Path) -> PathBuf {
    let mut to = match target.is_absolute() {
        true => PathBuf::new(),
        false => link.parent().map(Path::to_owned).unwrap_or_default(),
    };
    for part in target.components() {
        match part {
            Component::ParentDir => {
                to.pop();
            }
            Component::CurDir => {}
            part => to.push(part),
        }
    }
    to
}

/// Nothing is deleted if `path`, which is below `anchor`, is reached by a link, has a link that
/// goes out of it, or has something mounted in it (R12).
fn check(anchor: &Path, path: &Path, mounted: &[PathBuf]) -> Result<(), String> {
    let out = |what: &Path| {
        format!(
            "{} is a link that goes out, so nothing was deleted",
            what.display()
        )
    };
    let Ok(below) = path.strip_prefix(anchor) else {
        return Err(out(path));
    };
    let Ok(meta) = path.symlink_metadata() else {
        return Ok(());
    };
    // A link that is itself the thing to delete goes as a link; its parents must be folders.
    let real = fs::canonicalize(anchor).map_err(|e| format!("{}: {e}", anchor.display()))?;
    let parent = below.parent().unwrap_or(Path::new(""));
    let holds = fs::canonicalize(anchor.join(parent)).map_err(|e| e.to_string())?;
    if holds != real.join(parent).components().collect::<PathBuf>() {
        return Err(out(&anchor.join(parent)));
    }
    if meta.is_symlink() {
        return Err(out(path));
    }
    let real = real.join(below);
    if let Some(m) = mounted.iter().find(|m| m.starts_with(&real)) {
        return Err(format!(
            "something is mounted in {}, so nothing was deleted",
            m.display()
        ));
    }
    let mut left = vec![path.to_owned()];
    while let Some(next) = left.pop() {
        let meta = next
            .symlink_metadata()
            .map_err(|e| format!("cannot read {}: {e}", next.display()))?;
        if meta.is_symlink() {
            let target = fs::read_link(&next).map_err(|e| e.to_string())?;
            if !leads(&next, &target).starts_with(path) {
                return Err(out(&next));
            }
        } else if meta.is_dir() {
            left.extend(entries(&next)?);
        }
    }
    Ok(())
}

/// Removes the second names that the files of `of` have inside `downloads`, and the folders
/// that are left empty by that.
fn unlink_twins(of: &Path, downloads: &Path) -> Result<(), String> {
    fn files(path: &Path, found: &mut Vec<(PathBuf, (u64, u64))>) -> Result<(), String> {
        let Ok(meta) = path.symlink_metadata() else {
            return Ok(());
        };
        if meta.is_dir() {
            for inside in entries(path)? {
                files(&inside, found)?;
            }
        } else if meta.is_file() {
            found.push((path.to_owned(), (meta.dev(), meta.ino())));
        }
        Ok(())
    }
    let (mut gone, mut there) = (Vec::new(), Vec::new());
    files(of, &mut gone)?;
    let gone: HashSet<(u64, u64)> = gone.into_iter().map(|(_, id)| id).collect();
    files(downloads, &mut there)?;
    for (path, _) in there.iter().filter(|(_, id)| gone.contains(id)) {
        remove(path)?;
        let mut folder = path.parent();
        while let Some(f) = folder.filter(|f| *f != downloads && f.starts_with(downloads)) {
            // It stops at the first one that is not empty.
            if fs::remove_dir(f).is_err() {
                break;
            }
            folder = f.parent();
        }
    }
    Ok(())
}

pub(crate) fn remove(path: &Path) -> Result<(), String> {
    let gone = match path.symlink_metadata() {
        Ok(m) if m.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(e) => Err(e),
    };
    match gone {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("cannot delete {}: {e}", path.display()))
        }
        _ => Ok(()),
    }
}

/// The apps whose settings and databases go with these items. Said by the words and not by
/// what is left, so that a deletion that was cut still has its records taken away.
pub fn apps_that_go(gone: &Package, rest: &Package, ids: &[String]) -> Vec<String> {
    let all = ["photos", "files", "music", "audiobooks", "settings"];
    match ids.iter().any(|i| all.contains(&i.as_str())) {
        true => mine(gone, rest).into_iter().map(str::to_owned).collect(),
        false => Vec::new(),
    }
}

/// The keys and passwords of apps whose databases are gone. The login is of all of them.
pub fn forget_secrets(l: &Layout, apps: &[String]) -> Result<(), String> {
    for path in entries(&l.secrets())? {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if apps.iter().any(|a| name.starts_with(&format!("{a}."))) {
            remove(&path)?;
        }
    }
    Ok(())
}

/// What Odiseus remembers of these apps out of their folders: the VPN of the downloads, the
/// account for the subtitles and the look of the player, whose record is `look`. Added again,
/// they begin as on the first day.
pub fn forget_choices(
    l: &Layout,
    gone: &Package,
    apps: &[String],
    look: &Path,
) -> Result<(), String> {
    let goes = |app: &str| {
        let mut all = gone.services.iter();
        all.any(|s| s.app == app && apps.contains(&s.name))
    };
    if goes("qbittorrent") {
        crate::downloads::forget(&l.state(), &l.secrets())?;
    }
    if goes("bazarr") {
        for name in crate::subtitles::SECRETS {
            remove(&l.secrets().join(name))?;
        }
    }
    if goes("jellyfin") {
        remove(look)?;
    }
    Ok(())
}

/// The copies that updates made of the settings and databases of these apps. They are whole
/// copies, so they go with them.
pub fn forget_copies(l: &Layout, apps: &[String]) -> Result<(), String> {
    let root = l.state().join("updates");
    let mounted = mounts()?;
    let mut copies = entries(&root)?;
    copies.retain(|path| {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        apps.iter().any(|a| {
            let id = name
                .strip_prefix(a.as_str())
                .and_then(|r| r.strip_prefix('-'));
            id.is_some_and(|i| !i.is_empty() && i.bytes().all(|b| b.is_ascii_digit()))
        })
    });
    for copy in &copies {
        let real = fs::canonicalize(copy).map_err(|e| format!("{}: {e}", copy.display()))?;
        if let Some(m) = mounted.iter().find(|m| m.starts_with(&real)) {
            return Err(format!("something is mounted in {}", m.display()));
        }
        remove(copy)?;
    }
    Ok(())
}

/// The data folders of `gone` that hold files of somebody else than `owner`: Odiseus did not
/// make them, as on a server where its list was brought back by a restore (R12).
pub fn not_ours(l: &Layout, gone: &Package, rest: &Package, owner: u32) -> Vec<PathBuf> {
    let folders = gone.folders.iter();
    let folders = folders.filter(|f| !rest.folders.iter().any(|r| r.role == f.role));
    let paths = folders.map(|f| l.data_root.join(&f.default));
    paths
        .filter(|p| crate::preflight::is_taken(p, Some(owner)))
        .collect()
}

/// Looks at all that the items `ids` would take away, and changes nothing (R12).
pub fn look(l: &Layout, gone: &Package, rest: &Package, ids: &[String]) -> Result<(), String> {
    chosen(l, gone, rest, ids).map(drop)
}

fn chosen(l: &Layout, gone: &Package, rest: &Package, ids: &[String]) -> Result<Vec<What>, String> {
    let mut there = all(l, gone, rest)?;
    there.retain(|w| ids.contains(&w.item.id));
    let mounted = mounts()?;
    let anchor = |p: &Path| match p.starts_with(&l.data_root) && !p.starts_with(l.apps()) {
        true => &l.data_root,
        false => &l.root,
    };
    for what in &there {
        let paths = what.whole.iter().chain(&what.emptied);
        for path in paths.chain(&what.downloads) {
            check(anchor(path), path, &mounted)?;
        }
    }
    Ok(there)
}

/// Deletes the items `ids`. All is looked at first, and if one thing is not right nothing goes.
/// One that is not there any more was deleted before, so the same words can be said again.
pub fn delete(l: &Layout, gone: &Package, rest: &Package, ids: &[String]) -> Result<(), String> {
    for what in chosen(l, gone, rest, ids)? {
        if let Some(downloads) = &what.downloads {
            // Before the film, or a cut would leave no way to know its other names.
            for path in &what.whole {
                unlink_twins(path, downloads)?;
            }
        }
        // The settings and databases go first: cut there, the files are whole.
        for path in &what.whole {
            remove(path)?;
        }
        for folder in &what.emptied {
            empty(folder)?;
        }
    }
    Ok(())
}

/// Leaves a folder with nothing. The one of what is half downloaded stays, as the data folders.
fn empty(folder: &Path) -> Result<(), String> {
    for inside in entries(folder)? {
        // A link is removed as a link, wherever it leads.
        let is_folder = inside.symlink_metadata().is_ok_and(|m| m.is_dir());
        match is_folder && inside.file_name().is_some_and(|n| n == "incomplete") {
            true => empty(&inside)?,
            false => remove(&inside)?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package;
    use std::os::unix::fs::symlink;

    fn official(name: &str) -> Package {
        package::check(package::official(name).unwrap()).unwrap()
    }

    fn none() -> Package {
        package::check(package::EMPTY).unwrap()
    }

    fn server() -> (tempfile::TempDir, Layout) {
        let d = tempfile::tempdir().unwrap();
        let mut l = Layout::standard(0, 0, "Etc/UTC");
        l.root = d.path().to_owned();
        l.data_root = d.path().join("data");
        (d, l)
    }

    fn put(path: PathBuf, text: &str) -> PathBuf {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    fn ids(items: &[Item]) -> Vec<&str> {
        items.iter().map(|i| i.id.as_str()).collect()
    }

    fn say(all: &[&str]) -> Vec<String> {
        all.iter().map(|a| (*a).to_owned()).collect()
    }

    #[test]
    fn photos_go_with_their_database_and_their_folder_stays() {
        let (_d, l) = server();
        let photo = put(l.data_root.join("photos/library/a.jpg"), "a");
        let db = put(l.app_config("immich-db").join("base/1"), "db");
        let other = put(l.data_root.join("files/mine.txt"), "mine");
        let (gone, rest) = (official("photos"), official("files"));
        assert_eq!(ids(&items(&l, &gone, &rest).unwrap()), ["photos"]);
        // Nothing that was not said.
        delete(&l, &gone, &rest, &say(&["settings", "files", "../files"])).unwrap();
        assert!(photo.exists() && db.exists());
        delete(&l, &gone, &rest, &say(&["photos"])).unwrap();
        assert!(!photo.exists() && !db.exists() && other.exists());
        assert!(l.data_root.join("photos").is_dir());
        let apps = apps_that_go(&gone, &rest, &say(&["photos"]));
        assert!(apps.contains(&"immich-db".to_owned()));
        let mine = put(l.secrets().join("immich-db.env"), "s");
        let login = put(l.secrets().join("admin.password"), "s");
        forget_secrets(&l, &apps).unwrap();
        assert!(!mine.exists() && login.exists());
        assert!(items(&l, &gone, &rest).unwrap().is_empty());
        // Said again, it is done.
        delete(&l, &gone, &rest, &say(&["photos"])).unwrap();
    }

    #[test]
    fn the_vpn_the_account_and_the_look_go_with_the_settings() {
        let (d, l) = server();
        let look = put(d.path().join("player.json"), "{}");
        let mine = [
            l.state().join("downloads.json"),
            l.state().join("downloads-health.json"),
            l.state().join("downloads-port.json"),
            l.secrets().join("downloads.private_key"),
            l.secrets().join("downloads.preshared_key"),
            l.secrets().join("downloads.conf"),
            l.secrets().join("downloads.rules"),
            l.secrets().join("opensubtitles.user"),
            l.secrets().join("opensubtitles.password"),
            look.clone(),
        ];
        mine.iter().for_each(|f| drop(put(f.clone(), "x")));
        let login = put(l.secrets().join("admin.password"), "s");
        let gone = official("multimedia");
        let forget = |rest: &Package, ids: &[&str]| {
            let apps = apps_that_go(&gone, rest, &say(ids));
            forget_choices(&l, &gone, &apps, &look).unwrap();
        };
        // Only with the settings, and only if nothing installed has those apps.
        forget(&none(), &["movies/One", "downloads"]);
        forget(&gone, &["settings"]);
        assert!(mine.iter().all(|f| f.exists()));
        forget(&none(), &["settings"]);
        assert!(!mine.iter().any(|f| f.exists()) && login.exists());
        // Said again, it is done.
        forget(&none(), &["settings"]);
    }

    #[test]
    fn films_are_named_one_by_one_and_their_download_goes_with_them() {
        let (_d, l) = server();
        let film = put(l.data_root.join("media/movies/One (2000)/one.mkv"), "one");
        let kept = put(l.data_root.join("media/movies/Two/two.mkv"), "two");
        let twin = l.data_root.join("torrents/movies/one/one.mkv");
        fs::create_dir_all(twin.parent().unwrap()).unwrap();
        fs::hard_link(&film, &twin).unwrap();
        let loose = put(l.data_root.join("torrents/other.iso"), "x");
        let conf = put(l.app_config("radarr").join("radarr.db"), "db");
        let gone = official("multimedia");
        let all = items(&l, &gone, &none()).unwrap();
        assert_eq!(
            ids(&all),
            ["movies/One (2000)", "movies/Two", "downloads", "settings"]
        );
        delete(&l, &gone, &none(), &say(&["movies/One (2000)"])).unwrap();
        assert!(!film.exists() && !twin.exists() && !twin.parent().unwrap().exists());
        assert!(kept.exists() && loose.exists() && conf.exists());
        let half = put(l.data_root.join("torrents/incomplete/part"), "x");
        delete(&l, &gone, &none(), &say(&["downloads", "settings"])).unwrap();
        assert!(!half.exists() && half.parent().unwrap().is_dir());
        assert!(kept.exists() && !loose.exists() && !conf.exists());
        assert_eq!(ids(&items(&l, &gone, &none()).unwrap()), ["movies/Two"]);
    }

    #[test]
    fn what_an_installed_package_uses_is_not_offered() {
        let (_d, l) = server();
        put(l.data_root.join("media/movies/One/one.mkv"), "one");
        put(l.app_config("radarr").join("radarr.db"), "db");
        let gone = official("multimedia");
        assert!(items(&l, &gone, &gone).unwrap().is_empty());
        let mut rest = official("files");
        rest.folders[0].default = "media".into();
        assert_eq!(ids(&items(&l, &gone, &rest).unwrap()), ["settings"]);
    }

    #[test]
    fn a_link_that_goes_out_stops_all_of_it() {
        let (d, l) = server();
        let outside = put(d.path().join("elsewhere/precious"), "p");
        let one = put(l.data_root.join("media/movies/One/one.mkv"), "one");
        let two = put(l.data_root.join("media/movies/Two/two.mkv"), "two");
        symlink(outside.parent().unwrap(), two.parent().unwrap().join("out")).unwrap();
        let gone = official("multimedia");
        let both = say(&["movies/One", "movies/Two"]);
        let said = delete(&l, &gone, &none(), &both).unwrap_err();
        assert!(said.contains("Two/out") && said.contains("nothing was deleted"));
        assert!(one.exists() && two.exists() && outside.exists());

        // Also a folder that is reached by a link.
        fs::remove_dir_all(l.data_root.join("media/movies")).unwrap();
        let real = put(d.path().join("moved/Film/f.mkv"), "f");
        symlink(d.path().join("moved"), l.data_root.join("media/movies")).unwrap();
        let said = delete(&l, &gone, &none(), &say(&["movies/Film"])).unwrap_err();
        assert!(said.contains("link"), "{said}");
        assert!(real.exists());

        // One that stays inside what goes is not in the way.
        fs::remove_file(l.data_root.join("media/movies")).unwrap();
        let film = put(l.data_root.join("media/movies/Three/t.mkv"), "t");
        symlink("t.mkv", film.parent().unwrap().join("again.mkv")).unwrap();
        delete(&l, &gone, &none(), &say(&["movies/Three"])).unwrap();
        assert!(!film.exists());
    }

    #[test]
    fn a_chain_of_links_never_empties_what_it_leads_to() {
        let (_d, l) = server();
        let photo = put(l.data_root.join("photos/precious.jpg"), "p");
        put(l.data_root.join("torrents/a"), "x");
        symlink(".", l.data_root.join("torrents/z")).unwrap();
        symlink("z/../photos", l.data_root.join("torrents/incomplete")).unwrap();
        let gone = official("multimedia");
        delete(&l, &gone, &official("photos"), &say(&["downloads"])).unwrap();
        assert!(photo.exists() && !l.data_root.join("torrents/incomplete").exists());
    }

    #[test]
    fn copies_of_updates_go_and_only_of_those_apps() {
        let (_d, l) = server();
        let mine = put(l.state().join("updates/immich-db-4/app/base"), "db");
        let other = put(l.state().join("updates/radarr-5/app/db"), "db");
        forget_copies(&l, &say(&["immich", "immich-db"])).unwrap();
        assert!(!mine.exists() && other.exists());
    }

    #[test]
    fn a_folder_of_somebody_else_is_said() {
        let (_d, l) = server();
        put(l.data_root.join("photos/theirs.jpg"), "p");
        let me = fs::metadata(&l.data_root).unwrap().uid();
        let gone = official("photos");
        assert!(not_ours(&l, &gone, &none(), me).is_empty());
        assert_eq!(
            not_ours(&l, &gone, &none(), me + 1),
            [l.data_root.join("photos")]
        );
    }

    #[test]
    fn something_mounted_inside_stops_it() {
        let (_d, l) = server();
        put(l.data_root.join("photos/a.jpg"), "a");
        let folder = l.data_root.join("photos");
        let inside = fs::canonicalize(&folder).unwrap().join("disk");
        let said = check(&l.data_root, &folder, std::slice::from_ref(&inside)).unwrap_err();
        assert!(said.contains("mounted"), "{said}");
        let line = "36 35 8:1 / /mnt/my\\040disk rw - ext4 /dev/sda1 rw";
        assert_eq!(mount_points(line), [PathBuf::from("/mnt/my disk")]);
    }
}
