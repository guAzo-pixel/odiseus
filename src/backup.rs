//! One file with everything needed to have the same apps elsewhere
//! (spec: backup-and-restore).
//!
//! Inside the file: `manifest.json`, `package/package.toml`, `apps/` and `secrets/`.

use std::fs;
use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt, lchown};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::package::{self, Package};
use crate::update::{
    COPY_LIMIT, command, exists, make_private_dir, real_dir, rename, sync, wait_until_gone,
};

const FORMAT: u32 = 1;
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
    /// Digest of every path, file and link in `PARTS`.
    pub digest: String,
}

/// Stopping and starting the apps, so tests can use a double.
pub trait Apps {
    /// Stops every running app and Caddy, remembering which ones first.
    fn stop(&self) -> Result<(), String>;
    fn none_running(&self) -> Result<(), String>;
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
    fn unpacked(&self) -> PathBuf {
        self.state().join("restore")
    }
    /// Exists while a restore is moving files into place: they are only copies.
    fn placing(&self) -> PathBuf {
        self.state().join("restore-placing")
    }
    /// The containers a backup stopped, one per line, until they run again.
    fn stopped(&self) -> PathBuf {
        self.state().join("stopped-for-backup")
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
    pub places: Places,
}

const MINUTES: Duration = Duration::from_secs(600);

impl Containers {
    fn running(&self) -> Result<Vec<String>, String> {
        let filter = "label=com.docker.compose.project=odiseus";
        let args = ["ps", "--filter", filter, "--format", "{{.Names}}"];
        let out = command("docker", &args, Duration::from_secs(30))?;
        Ok(out.lines().map(str::to_owned).collect())
    }

    fn remembered(&self) -> Result<Vec<String>, String> {
        let file = self.places.stopped();
        if !exists(&file)? {
            return Ok(Vec::new());
        }
        let text = fs::read_to_string(file).map_err(|e| e.to_string())?;
        Ok(text.lines().map(str::to_owned).collect())
    }

    /// Finishes what a killed backup left: call it before any other command.
    pub fn recover(&self) -> Result<(), String> {
        if !self.places.apps_left_stopped() {
            return Ok(());
        }
        println!("Starting the apps that an interrupted backup left stopped.");
        wait_until_gone("docker stop -t 120 |cp -a --reflink=auto -- ")?;
        self.start()
    }
}

impl Apps for Containers {
    fn stop(&self) -> Result<(), String> {
        let names = self.running()?;
        if names.is_empty() {
            return Ok(());
        }
        let file = self.places.stopped();
        fs::write(&file, names.join("\n")).map_err(|e| e.to_string())?;
        sync(&self.places.state())?;
        let mut args = vec!["stop", "-t", "120"];
        args.extend(names.iter().map(String::as_str));
        command("docker", &args, MINUTES).map(drop)
    }

    fn none_running(&self) -> Result<(), String> {
        match self.running()?.first() {
            Some(name) => Err(format!("{name} started during the copy")),
            None => Ok(()),
        }
    }

    fn start(&self) -> Result<(), String> {
        let names = self.remembered()?;
        if !names.is_empty() {
            let mut args = vec!["start"];
            args.extend(names.iter().map(String::as_str));
            command("docker", &args, MINUTES)?;
        }
        match fs::remove_file(self.places.stopped()) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }
}

/// Keeps the package that is installed, for `backup`.
pub fn save_package(places: &Places, from: &Path) -> Result<(), String> {
    let text = fs::read(from.join("package.toml")).map_err(|e| e.to_string())?;
    let dir = places.package_dir();
    make_private_dir(&dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(&dir).map_err(|e| e.to_string())?;
    std::io::Write::write_all(&mut tmp, &text).map_err(|e| e.to_string())?;
    tmp.as_file().sync_all().map_err(|e| e.to_string())?;
    tmp.persist(dir.join("package.toml"))
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn text(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Digest of a tree: names, kinds, link targets and contents, in a fixed order.
fn digest(root: &Path) -> Result<String, String> {
    fn walk(path: &Path, name: &[u8], h: &mut Sha256) -> Result<(), String> {
        let bad = |e: std::io::Error| format!("cannot read {}: {e}", path.display());
        let m = fs::symlink_metadata(path).map_err(bad)?;
        let mut entry = |kind: &[u8], data: &[u8]| {
            h.update(kind);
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
        } else if m.file_type().is_block_device() || m.file_type().is_char_device() {
            return Err(format!("{} is a device", path.display()));
        }
        // Sockets and pipes hold no data.
        Ok(())
    }
    let mut h = Sha256::new();
    for part in PARTS {
        walk(&root.join(part), part.as_bytes(), &mut h)?;
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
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

fn check_room(what: &[&Path], on: &Path) -> Result<(), String> {
    let (used, free) = size_and_free(what, on)?;
    let need = used.saturating_add(512 << 20);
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
}

/// Writes `<dest>/odiseus-backup-<created>.tar` and returns its path.
/// The second value says that the apps did not start again.
pub fn backup(
    places: &Places,
    apps: &dyn Apps,
    dest: &Path,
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
    let file = dest.join(format!("odiseus-backup-{}.tar", about.created));
    if exists(&file)? {
        return Err(format!("{} already exists", file.display()));
    }
    let (live_apps, live_secrets) = (places.apps(), places.secrets());
    let live = [live_apps.as_path(), live_secrets.as_path()];
    check_room(&live, &places.state())?;
    check_room(&live, &dest)?;

    // Copies that a killed run left. They hold secrets, so do not let them pile up.
    let state = fs::read_dir(places.state()).map_err(|e| e.to_string())?;
    for entry in state.filter_map(Result::ok) {
        if entry.file_name().to_string_lossy().starts_with("backup-") && entry.path().is_dir() {
            fs::remove_dir_all(entry.path()).map_err(|e| e.to_string())?;
        }
    }
    let staging = tempfile::Builder::new()
        .prefix("backup-")
        .tempdir_in(places.state())
        .map_err(|e| e.to_string())?;
    let to = staging.path();

    say("Stopping the apps for a moment to copy their data.");
    let copied = apps.stop().and_then(|()| {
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
        apps.none_running()
    });
    say("Starting the apps again.");
    let started = apps.start();
    if let Err(e) = copied {
        return Err(match started {
            Ok(()) => e,
            Err(s) => format!("{e}; and the apps did not start again: {s}"),
        });
    }

    say("Writing the file and checking it.");
    let manifest = Manifest {
        format: FORMAT,
        odiseus: env!("CARGO_PKG_VERSION").into(),
        created: about.created,
        uid: about.uid,
        gid: about.gid,
        manual: about.manual,
        digest: digest(to)?,
    };
    let json = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    fs::write(to.join("manifest.json"), json + "\n").map_err(|e| e.to_string())?;
    // Created with mode 600; deleted on any failure below.
    let partial = tempfile::Builder::new()
        .prefix(".odiseus-backup-")
        .suffix(".partial")
        .tempfile_in(&dest)
        .map_err(|e| format!("cannot write in {}: {e}", dest.display()))?;
    let (tar, from) = (text(partial.path()), text(to));
    let mut args = vec!["--numeric-owner", "-C", &from, "-cf", &tar, "manifest.json"];
    args.extend(PARTS);
    command("tar", &args, COPY_LIMIT)?;
    partial.as_file().sync_all().map_err(|e| e.to_string())?;
    command("tar", &["-C", &from, "-df", &tar], COPY_LIMIT)
        .map_err(|e| format!("the file does not match what was copied: {e}"))?;
    partial
        .persist_noclobber(&file)
        .map_err(|e| format!("cannot write {}: {}", file.display(), e.error))?;
    sync(&dest)?;
    Ok((file, started.err()))
}

/// Is there anything here that a restore would replace?
fn check_empty(places: &Places) -> Result<(), String> {
    for (dir, name) in [(places.apps(), "apps"), (places.secrets(), "secrets")] {
        if exists(&dir)? {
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
    pub package: Package,
}

/// Unpacks `file` beside and verifies it (R6, R7). `state` must exist.
pub fn unpack(places: &Places, file: &Path) -> Result<Unpacked, String> {
    if exists(&places.placing())? {
        // A restore was cut while moving: what is in place came from a backup, and no
        // app has used it yet, because every other command refuses to run. Start again.
        for name in [
            "odiseus.db",
            "odiseus.db-wal",
            "odiseus.db-shm",
            "odiseus.db-journal",
        ] {
            let file = places.state().join(name);
            if exists(&file)? {
                fs::remove_file(&file).map_err(|e| e.to_string())?;
            }
        }
        for dir in [places.apps(), places.secrets(), places.package_dir()] {
            if real_dir(&dir)? {
                fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
            }
        }
        sync(&places.root)?;
        fs::remove_file(places.placing()).map_err(|e| e.to_string())?;
    }
    check_empty(places)?;
    if !fs::metadata(file).is_ok_and(|m| m.is_file()) {
        return Err(format!("{} is not a file", file.display()));
    }
    check_room(&[file], &places.state())?;
    let to = places.unpacked();
    if real_dir(&to)? {
        fs::remove_dir_all(&to).map_err(|e| e.to_string())?;
    }
    make_private_dir(&to)?;
    let result = verify(file, &to);
    if result.is_err() {
        let _ = fs::remove_dir_all(&to);
    }
    result
}

fn verify(file: &Path, to: &Path) -> Result<Unpacked, String> {
    let not_ours = |e: String| format!("{} is not a complete Odiseus backup: {e}", file.display());
    let args = ["--numeric-owner", "-C", &text(to), "-xpf", &text(file)];
    command("tar", &args, COPY_LIMIT).map_err(not_ours)?;
    let json = fs::read_to_string(to.join("manifest.json"))
        .map_err(|_| not_ours("it has no manifest".into()))?;
    let format: serde_json::Value =
        serde_json::from_str(&json).map_err(|e| not_ours(e.to_string()))?;
    if format["format"] != FORMAT {
        return Err(format!(
            "this backup has format {}, and this Odiseus knows {FORMAT}. Use a newer Odiseus",
            format["format"]
        ));
    }
    let manifest: Manifest = serde_json::from_str(&json).map_err(|e| not_ours(e.to_string()))?;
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
    if digest(to)? != manifest.digest {
        return Err(not_ours("its contents are damaged".into()));
    }
    let package = package::check_dir(&to.join("package")).map_err(|problems| {
        let lines: Vec<String> = problems.iter().map(|p| p.to_string()).collect();
        format!(
            "the package in the backup does not work with this Odiseus: {}",
            lines.join("; ")
        )
    })?;
    Ok(Unpacked { manifest, package })
}

/// Gives the old server's `odiseus` files to this server's user. Links are not followed.
fn give(path: &Path, from: (u32, u32), to: (u32, u32)) -> Result<(), String> {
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
        if manifest.manual.iter().any(|m| m == id) {
            let aside = format!("{name}.from-backup");
            rename(&generated, &apps.join(&aside))?;
            kept.push(places.apps().join(aside));
        } else {
            fs::remove_file(&generated).map_err(|e| e.to_string())?;
        }
    }
    check_empty(places)?;
    sync(&from)?;
    fs::write(places.placing(), "").map_err(|e| e.to_string())?;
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
    let _ = fs::remove_dir_all(&from);
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    struct Fake {
        running: Cell<bool>,
        fail_stop: bool,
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
        fn none_running(&self) -> Result<(), String> {
            match self.running.get() {
                true => Err("an app started during the copy".into()),
                false => Ok(()),
            }
        }
        fn start(&self) -> Result<(), String> {
            self.log.borrow_mut().push("start");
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
        save_package(&p, Path::new("packages/multimedia")).unwrap();
        p
    }

    fn about(manual: &[&str]) -> About {
        let m = fs::metadata("/proc/self").unwrap();
        About {
            created: "20261222-120000".into(),
            uid: m.uid(),
            gid: m.gid(),
            manual: manual.iter().map(|s| s.to_string()).collect(),
        }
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
        let (file, warning) = backup(&p, &apps, &out, about(manual), &|_| {}).unwrap();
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
        let u = unpack(&new, &file).unwrap();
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
        assert!(package::check_dir(&new.package_dir()).is_ok());
        assert_eq!(names(&new.state()), ["package"]);
        // And now there is something here.
        assert!(unpack(&new, &file).unwrap_err().contains("already has"));
    }

    #[test]
    fn an_edited_compose_file_is_kept_aside() {
        let d = tempfile::tempdir().unwrap();
        let (_, file) = make(d.path(), &["host.compose_file"]);
        let new = server(&d.path().join("new"));
        let u = unpack(&new, &file).unwrap();
        let m = &u.manifest;
        let kept = place(&new, m, (m.uid, m.gid), || Ok(())).unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!(fs::read_to_string(&kept[0]).unwrap(), "generated");
        assert!(!new.apps().join("compose.yaml").exists());
    }

    #[test]
    fn a_failed_copy_starts_the_apps_and_leaves_no_file() {
        for (fail_stop, wakes_up) in [(true, false), (false, true)] {
            let d = tempfile::tempdir().unwrap();
            let p = installed(d.path());
            let out = d.path().join("usb");
            fs::create_dir_all(&out).unwrap();
            let apps = Fake {
                fail_stop,
                wakes_up,
                ..Fake::default()
            };
            assert!(backup(&p, &apps, &out, about(&[]), &|_| {}).is_err());
            assert_eq!(*apps.log.borrow(), ["stop", "start"]);
            assert!(names(&out).is_empty());
        }
    }

    #[test]
    fn a_backup_never_replaces_a_file_or_goes_inside_odiseus() {
        let d = tempfile::tempdir().unwrap();
        let (p, file) = make(d.path(), &[]);
        let before = fs::read(&file).unwrap();
        let apps = Fake::default();
        for dest in [file.parent().unwrap().to_owned(), p.apps(), p.state()] {
            assert!(backup(&p, &apps, &dest, about(&[]), &|_| {}).is_err());
        }
        assert!(apps.log.borrow().is_empty(), "nothing was stopped");
        assert_eq!(fs::read(&file).unwrap(), before);
    }

    #[test]
    fn damaged_cut_and_foreign_files_place_nothing() {
        let d = tempfile::tempdir().unwrap();
        let (_, file) = make(d.path(), &[]);
        let good = fs::read(&file).unwrap();
        let at = good.windows(5).position(|w| w == b"films").unwrap();
        let mut changed = good.clone();
        changed[at] = b'F';
        for bytes in [&changed[..], &good[..good.len() / 2], b"hello", b""] {
            fs::write(&file, bytes).unwrap();
            let new = server(&d.path().join("new"));
            assert!(unpack(&new, &file).is_err());
            assert!(names(&new.state()).is_empty());
            assert_eq!(names(&new.root), ["state"]);
        }
    }

    #[test]
    fn a_restore_cut_while_placing_starts_again() {
        let d = tempfile::tempdir().unwrap();
        let (_, file) = make(d.path(), &[]);
        let new = server(&d.path().join("new"));
        unpack(&new, &file).unwrap();
        fs::write(new.placing(), "").unwrap();
        rename(&new.unpacked().join("secrets"), &new.secrets()).unwrap();
        fs::write(new.state().join("odiseus.db"), "half").unwrap();
        assert!(new.check_no_cut_restore().is_err());
        let u = unpack(&new, &file).unwrap();
        assert!(!new.secrets().exists());
        assert!(!new.state().join("odiseus.db").exists());
        let m = &u.manifest;
        place(&new, m, (m.uid, m.gid), || Ok(())).unwrap();
        assert!(new.secrets().join("admin.password").exists());
        new.check_no_cut_restore().unwrap();
    }

    #[test]
    fn any_change_in_the_tree_changes_the_digest() {
        let d = tempfile::tempdir().unwrap();
        for p in PARTS {
            fs::create_dir(d.path().join(p)).unwrap();
        }
        let mut seen = vec![digest(d.path()).unwrap()];
        let apps = d.path().join("apps");
        let mut step = |f: &dyn Fn()| {
            f();
            let now = digest(d.path()).unwrap();
            assert!(!seen.contains(&now));
            seen.push(now);
        };
        step(&|| fs::write(apps.join("a"), "1").unwrap());
        step(&|| fs::write(apps.join("a"), "2").unwrap());
        step(&|| fs::rename(apps.join("a"), apps.join("b")).unwrap());
        step(&|| fs::create_dir(apps.join("c")).unwrap());
        step(&|| std::os::unix::fs::symlink("b", apps.join("l")).unwrap());
    }
}
