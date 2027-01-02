//! Checks before the installer changes anything (spec: installer, R1 and R2).
//!
//! `gather` reads the machine; `decide` is pure, so every rule is tested without root.

use std::collections::BTreeMap;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::{compose, others, system};

/// What preflight needs to know about the machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub is_root: bool,
    /// `ID` and `VERSION_ID` from /etc/os-release.
    pub os_id: String,
    pub os_version: String,
    pub arch: String,
    /// Port -> program listening on it, for TCP ports in use.
    pub ports_in_use: BTreeMap<u16, String>,
    pub data_root: PathBuf,
    /// The data root was given with `--data-root`.
    pub data_root_given: bool,
    pub data_root_is_symlink: bool,
    /// None when the path does not exist yet.
    pub data_root_is_dir: Option<bool>,
    pub data_root_is_mount: bool,
    /// Free bytes on the filesystem that will hold the data root.
    pub free_bytes: u64,
    /// The data root's device id now, and the one recorded at first install.
    pub device_now: Option<u64>,
    pub device_recorded: Option<u64>,
    /// An install finished here once.
    pub installed: bool,
    /// `docker compose version` output, if Docker is installed.
    pub docker_installed: bool,
    pub compose_version: Option<(u32, u32)>,
    /// Another Odiseus run holds the lock.
    pub lock_busy: bool,
    /// The memory of this machine, and what all its apps need, in MB. Zero is not known.
    pub memory: u64,
    pub memory_needed: u64,
    /// They fit because they do without finding faces in the photos.
    pub without_faces: bool,
    /// A new app that only opens by a name, on a server without one.
    pub needs_name: Option<String>,
    /// New apps write hidden attributes in their files, and the disk of the data refuses them.
    pub loses_attributes: bool,
    /// A folder that a new app would have for itself, with files of somebody else.
    pub taken: Option<PathBuf>,
    /// It would fit if the packages that are here were not.
    pub fits_alone: bool,
}

pub const MIN_FREE: u64 = 10 * 1024 * 1024 * 1024;
/// To start or repair what is already installed.
pub const MIN_FREE_INSTALLED: u64 = 1024 * 1024 * 1024;
/// File in the state folder that says that an install finished here once.
pub const INSTALLED: &str = "installed";
pub const MIN_COMPOSE: (u32, u32) = (2, 20);

/// The size with which a machine of this memory is sold: the system sees a bit less.
pub fn sold_as(mb: u64) -> u64 {
    [1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64]
        .into_iter()
        .find(|gb| mb <= gb * 1024)
        .unwrap_or(mb / 1024)
}

/// The machine to buy for apps that need this memory. Those of 3 and 6 GB are hard to find.
pub fn machine_for(mb: u64) -> u64 {
    match sold_as(mb) {
        3 => 4,
        6 => 8,
        gb => gb,
    }
}

/// The memory of this machine, in MB.
pub fn memory() -> u64 {
    let text = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    memory_in(&text).unwrap_or(0)
}

fn memory_in(meminfo: &str) -> Option<u64> {
    let line = meminfo.lines().find_map(|l| l.strip_prefix("MemTotal:"))?;
    let kb: u64 = line.split_whitespace().next()?.parse().ok()?;
    Some(kb / 1024)
}

/// Do apps that need `needed` work in a machine with `memory`? By the sizes that the person is
/// told, or a machine of 4 GB whose graphics take a part would need "one with 4 GB".
pub fn fits(memory: u64, needed: u64) -> bool {
    memory == 0 || needed == 0 || machine_for(needed) <= sold_as(memory)
}

impl Facts {
    pub fn min_free(&self) -> u64 {
        if self.installed {
            MIN_FREE_INSTALLED
        } else {
            MIN_FREE
        }
    }
}

/// Another disk where the films can go.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Disk {
    pub path: String,
    pub free: u64,
}

/// The disks that somebody mounted where people do, and that can be written.
pub fn other_disks() -> Vec<Disk> {
    let text = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
    let mut disks: Vec<Disk> = mounted_disks(&text)
        .into_iter()
        .map(|path| Disk {
            free: free_bytes(Path::new(&path)),
            path,
        })
        .collect();
    disks.sort_by(|a, b| a.path.cmp(&b.path));
    disks
}

/// Where the disk that holds `path` is mounted. If `path` is not there yet, the one of the
/// folder where it would be.
pub fn mount_of(path: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
    let there = path
        .ancestors()
        .find_map(|p| std::fs::canonicalize(p).ok())?;
    mount_in(&text, &there)
}

fn mount_in(mountinfo: &str, path: &Path) -> Option<PathBuf> {
    // Four characters come escaped.
    let plain = |p: &str| {
        let p = p.replace("\\040", " ").replace("\\011", "\t");
        PathBuf::from(p.replace("\\012", "\n").replace("\\134", "\\"))
    };
    let mounts = mountinfo.lines().filter_map(|l| l.split(' ').nth(4));
    let holding = mounts.map(plain).filter(|m| path.starts_with(m));
    holding.max_by_key(|m| m.components().count())
}

/// `36 35 8:17 / /mnt/media rw,relatime shared:1 - ext4 /dev/sdb1 rw`. Paths with odd
/// characters come escaped, and are left out.
fn mounted_disks(mountinfo: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in mountinfo.lines() {
        let Some((mount, device)) = line.split_once(" - ") else {
            continue;
        };
        let mount: Vec<&str> = mount.split(' ').collect();
        let device: Vec<&str> = device.split(' ').collect();
        // How the disk itself is, at the end: the service sees every mount as read-only.
        let (Some(root), Some(path), Some(how)) = (mount.get(3), mount.get(4), device.get(2))
        else {
            continue;
        };
        let place = ["/mnt/", "/media/", "/srv/"];
        let good = *root == "/"
            && place.iter().any(|p| path.starts_with(p))
            && how.split(',').any(|o| o == "rw")
            && device.get(1).is_some_and(|d| d.starts_with("/dev/"))
            && matches!(device.first(), Some(&"ext4" | &"xfs" | &"btrfs"))
            && !path.contains('\\')
            && !of_odiseus(Path::new(path));
        if good && !found.iter().any(|f| f == path) {
            found.push((*path).to_owned());
        }
    }
    found
}

/// The apps see the whole data folder, and nothing else of Odiseus may be in it.
fn of_odiseus(path: &Path) -> bool {
    path.starts_with("/srv/odiseus") && path != Path::new("/srv/odiseus/data")
}

/// Every reason not to go ahead, each with what to do. Empty means go.
pub fn decide(f: &Facts, ports_needed: &[u16]) -> Vec<String> {
    let mut p = Vec::new();
    if !f.is_root {
        p.push("Odiseus must run as root. Run it again with sudo.".to_owned());
    }
    if f.os_id != "ubuntu" || f.os_version != "26.04" {
        p.push(format!(
            "This version of Odiseus supports Ubuntu Server 26.04 only; this machine is {} {}.",
            f.os_id, f.os_version
        ));
    }
    if f.arch != "x86_64" {
        p.push(format!(
            "This version of Odiseus supports amd64 (x86_64) only; this machine is {}.",
            f.arch
        ));
    }
    for port in ports_needed {
        if let Some(prog) = f.ports_in_use.get(port) {
            p.push(format!(
                "Port {port} is already used by {prog}. Stop it or move it to another port, then run Odiseus again."
            ));
        }
    }
    let root = f.data_root.display();
    if f.data_root_given && of_odiseus(&f.data_root) {
        p.push(format!(
            "{root} is where Odiseus keeps its own files. Choose another disk."
        ));
    }
    if f.data_root_is_symlink {
        p.push(format!("The data folder {root} is a symbolic link. Point Odiseus at the real folder with --data-root."));
    }
    if f.data_root_is_dir == Some(false) {
        p.push(format!("{root} exists but is not a folder."));
    }
    if f.data_root_given && !f.data_root_is_mount {
        p.push(format!(
            "{root} is not a mounted disk. Mount the disk first (check /etc/fstab), or leave out --data-root."
        ));
    }
    if f.device_recorded.is_some() && f.device_now.is_none() {
        p.push(format!(
            "The data folder {root} is gone. Is its disk mounted? Odiseus will not create it again on another disk."
        ));
    }
    if f.lock_busy {
        p.push(format!(
            "Another {}. Wait for it to finish.",
            crate::lock::BUSY
        ));
    }
    if let (Some(now), Some(rec)) = (f.device_now, f.device_recorded)
        && now != rec
    {
        p.push(format!(
            "The data folder {root} is not on the disk Odiseus installed to. Is the disk mounted?"
        ));
    }
    if !fits(f.memory, f.memory_needed) && !f.without_faces {
        p.push(format!(
            "This machine has {} GB of memory, and all its apps need one with {} GB. {}dd memory to the machine.",
            sold_as(f.memory),
            machine_for(f.memory_needed),
            match f.fits_alone {
                true => "Remove another package first (sudo odiseus remove <package>), or a",
                false => "A",
            }
        ));
    }
    if let Some(app) = &f.needs_name {
        p.push(format!(
            "`{app}` opens only by a name with HTTPS, and this server has none. Give it one first, for example a free one of duckdns.org: sudo odiseus name set <name>.duckdns.org"
        ));
    }
    if f.loses_attributes {
        p.push(format!(
            "The disk of {root} cannot keep the extended attributes of a file, and the app would lose whose each file is. It has to be a disk with ext4, xfs or btrfs."
        ));
    }
    if let Some(folder) = &f.taken {
        p.push(format!(
            "{0} already has files, and the app needs that folder for itself. If they are of an Odiseus that you had before, restore its backup instead. If not, give the folder another name first, for example: sudo mv {0} {0}-mine",
            folder.display()
        ));
    }
    let min_free = f.min_free();
    if f.free_bytes < min_free {
        p.push(format!(
            "Only {} GB free for {root}; Odiseus needs at least {} GB.",
            f.free_bytes / 1024 / 1024 / 1024,
            min_free / 1024 / 1024 / 1024
        ));
    }
    if f.docker_installed {
        match f.compose_version {
            None => p.push("Docker is installed but its Compose plugin is missing. Install it with: apt install docker-compose-v2".to_owned()),
            Some(v) if v < MIN_COMPOSE => p.push(format!(
                "Docker Compose {}.{} is too old; Odiseus needs {}.{} or newer.",
                v.0, v.1, MIN_COMPOSE.0, MIN_COMPOSE.1
            )),
            _ => {}
        }
    }
    p
}

/// The program of Docker that holds the ports of the containers.
const PROXY: &str = "docker-proxy";

/// Is this what holds a port of Odiseus's own Caddy? Docker may not have said which one.
pub fn is_caddy(program: &str) -> bool {
    program == PROXY || program == format!("the container `{}`", compose::container(compose::CADDY))
}

/// Which container it is says more than the program of Docker (not-managed, R9).
fn name_containers(used: &mut BTreeMap<u16, String>, containers: &BTreeMap<u16, String>) {
    for (port, program) in used.iter_mut() {
        if let (PROXY, Some(name)) = (program.as_str(), containers.get(port)) {
            *program = format!("the container `{name}`");
        }
    }
}

/// Parses `ss -Hltnp` output into port -> program.
pub fn parse_ss(out: &str) -> BTreeMap<u16, String> {
    let mut m = BTreeMap::new();
    for line in out.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        let Some(local) = cols.get(3) else { continue };
        let Some(port) = local.rsplit(':').next().and_then(|p| p.parse::<u16>().ok()) else {
            continue;
        };
        let prog = line
            .split("((\"")
            .nth(1)
            .and_then(|r| r.split('"').next())
            .unwrap_or("another program")
            .to_owned();
        m.entry(port).or_insert(prog);
    }
    m
}

/// Parses "Docker Compose version v2.40.3+ds1-0ubuntu1" (or "2.40.3") into (2, 40).
pub fn parse_compose_version(out: &str) -> Option<(u32, u32)> {
    let v = out.split_whitespace().last()?.trim_start_matches('v');
    let mut it = v.split(['.', '+', '-']);
    Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
}

fn os_release() -> (String, String) {
    let text = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let get = |k: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(&format!("{k}=")))
            .map(|v| v.trim_matches('"').to_owned())
            .unwrap_or_default()
    };
    (get("ID"), get("VERSION_ID"))
}

/// Does this disk refuse the hidden attributes of a file? Tried with a file without a name,
/// which is gone when it is closed. None: none can be made here, so it is not known.
pub fn loses_attributes(path: &Path) -> Option<bool> {
    let file = tempfile::tempfile_in(existing_ancestor(path)).ok()?;
    let flags = rustix::fs::XattrFlags::empty();
    Some(rustix::fs::fsetxattr(&file, "user.odiseus", b"1", flags).is_err())
}

/// Does this folder have files, and is it of somebody else than `user`?
pub fn is_taken(folder: &Path, user: Option<u32>) -> bool {
    let of = std::fs::metadata(folder).map(|m| m.uid()).ok();
    let mut inside = std::fs::read_dir(folder).into_iter().flatten();
    of.is_some() && of != user && inside.next().is_some()
}

/// The nearest existing folder at or above `path`.
fn existing_ancestor(path: &Path) -> PathBuf {
    let mut p = path.to_path_buf();
    while !p.exists() {
        if !p.pop() {
            return PathBuf::from("/");
        }
    }
    p
}

pub fn free_bytes(path: &Path) -> u64 {
    free_bytes_if_known(path).unwrap_or(0)
}

/// None: the disk does not answer in time.
pub fn free_bytes_if_known(path: &Path) -> Option<u64> {
    let dir = existing_ancestor(path);
    let args = ["--output=avail", "-B1", &dir.to_string_lossy()];
    let o = system::run("df", &args, None, Duration::from_secs(10)).ok()?;
    o.stdout.lines().nth(1)?.trim().parse().ok()
}

/// Uses util-linux `mountpoint`, which also sees bind mounts on the same device.
fn is_mount_point(path: &Path) -> bool {
    system::run(
        "mountpoint",
        &["-q", &path.to_string_lossy()],
        None,
        Duration::from_secs(10),
    )
    .is_ok_and(|o| o.ok())
}

/// Reads the machine. Writes nothing.
pub fn gather(
    data_root: &Path,
    data_root_given: bool,
    device_recorded: Option<u64>,
    lock_path: &Path,
) -> Facts {
    let (os_id, os_version) = os_release();
    let arch = system::run("uname", &["-m"], None, Duration::from_secs(5))
        .map(|o| o.stdout.trim().to_owned())
        .unwrap_or_default();
    let mut ports_in_use = system::run("ss", &["-Hltnp"], None, Duration::from_secs(10))
        .map(|o| parse_ss(&o.stdout))
        .unwrap_or_default();
    if ports_in_use.values().any(|p| p == PROXY) {
        name_containers(&mut ports_in_use, &others::publishers());
    }
    let link = std::fs::symlink_metadata(data_root).ok();
    let compose = system::run(
        "docker",
        &["compose", "version"],
        None,
        Duration::from_secs(20),
    );
    Facts {
        is_root: std::fs::metadata("/proc/self").is_ok_and(|m| m.uid() == 0),
        os_id,
        os_version,
        arch,
        ports_in_use,
        data_root: data_root.to_path_buf(),
        data_root_given,
        data_root_is_symlink: link.as_ref().is_some_and(|m| m.file_type().is_symlink()),
        data_root_is_dir: link.as_ref().map(|m| m.is_dir()),
        data_root_is_mount: is_mount_point(data_root),
        free_bytes: free_bytes(data_root),
        device_now: std::fs::metadata(data_root).ok().map(|m| m.dev()),
        device_recorded,
        installed: lock_path.with_file_name(INSTALLED).exists(),
        docker_installed: !matches!(compose, Err(system::RunError::NotFound(_))),
        compose_version: compose
            .ok()
            .filter(|o| o.ok())
            .and_then(|o| parse_compose_version(&o.stdout)),
        lock_busy: crate::lock::is_busy(lock_path),
        memory: memory(),
        // Only for whoever adds apps: what is here already is never stopped by this.
        memory_needed: 0,
        without_faces: false,
        needs_name: None,
        loses_attributes: false,
        taken: None,
        fits_alone: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn good() -> Facts {
        Facts {
            is_root: true,
            os_id: "ubuntu".into(),
            os_version: "26.04".into(),
            arch: "x86_64".into(),
            ports_in_use: BTreeMap::from([(22, "sshd".into())]),
            data_root: "/srv/odiseus/data".into(),
            data_root_given: false,
            data_root_is_symlink: false,
            data_root_is_dir: None,
            data_root_is_mount: false,
            free_bytes: 100 * 1024 * 1024 * 1024,
            device_now: None,
            device_recorded: None,
            installed: false,
            docker_installed: false,
            compose_version: None,
            lock_busy: false,
            memory: 3800,
            memory_needed: 0,
            without_faces: false,
            needs_name: None,
            loses_attributes: false,
            taken: None,
            fits_alone: false,
        }
    }

    #[test]
    fn a_port_of_a_container_names_it() {
        let mut used = BTreeMap::from([
            (22, "sshd".to_owned()),
            (80, PROXY.into()),
            (443, PROXY.into()),
        ]);
        name_containers(
            &mut used,
            &BTreeMap::from([(80, "blog".into()), (22, "x".into())]),
        );
        assert_eq!(used[&22], "sshd");
        assert_eq!(used[&80], "the container `blog`");
        assert_eq!(used[&443], PROXY);
        assert!(is_caddy(PROXY) && is_caddy("the container `odiseus-caddy`"));
        assert!(!is_caddy(&used[&80]));
    }

    #[test]
    fn a_machine_of_4_has_one_package_and_one_of_8_has_both() {
        let read = |name| crate::package::check(crate::package::official(name).unwrap()).unwrap();
        let (films, photos) = (read("multimedia"), read("photos"));
        let need = |all: &[&crate::package::Package]| {
            let services = all.iter().flat_map(|p| &p.services);
            crate::adapters::memory(services.map(|s| s.app.as_str()))
        };
        // What the system sees in machines of 2, 4 (with part for its graphics), 6 and 8 GB.
        for (memory, one, both) in [
            (1950, false, false),
            (3000, false, false),
            (3100, true, false),
            (3400, true, false),
            (3500, true, false),
            (3900, true, false),
            (5900, true, false),
            (6041, true, false),
            (7100, true, true),
            (7800, true, true),
        ] {
            assert_eq!(fits(memory, need(&[&films])), one, "{memory}");
            assert_eq!(fits(memory, need(&[&photos])), one, "{memory}");
            assert_eq!(fits(memory, need(&[&films, &photos])), both, "{memory}");
        }
        assert_eq!(need(&[&films, &films]), need(&[&films]), "shared");
        assert_eq!(need(&[]), 0);
        assert_eq!((sold_as(3500), sold_as(7424)), (4, 8));
        assert_eq!(machine_for(need(&[&films])), 4);
        assert_eq!(machine_for(need(&[&films, &photos])), 8);
        assert_eq!(
            memory_in("MemTotal:        7602432 kB\nMemFree: 1 kB\n"),
            Some(7424)
        );
        assert!(fits(0, 9000), "not known");
    }

    #[test]
    fn a_machine_of_6_has_films_and_photos_without_finding_faces() {
        use crate::adapters::{fits, leaves_out_faces, trim, without_faces};
        let apps = |names: &[&str]| crate::package::apps(names);
        let (films, photos) = (apps(&["multimedia"]), apps(&["photos"]));
        let both = apps(&["multimedia", "photos"]);
        // What the system sees in machines of 4, 6 and 8 GB.
        for (memory, fit, left) in [
            (3900, false, false),
            (5800, true, true),
            (6041, true, true),
            (7800, true, false),
        ] {
            assert_eq!(fits(memory, &both), fit, "{memory}");
            assert_eq!(leaves_out_faces(memory, &both), left, "{memory}");
            // Alone they are complete.
            assert!(!leaves_out_faces(memory, &photos));
            assert!(!leaves_out_faces(memory, &films));
        }
        // Only what was asked for: the files do not come in too.
        assert!(!fits(5800, &apps(&["multimedia", "photos", "files"])));
        let read = |name| crate::package::check(crate::package::official(name).unwrap()).unwrap();
        let mut whole = read("photos");
        whole.services.extend(read("multimedia").services);
        let mut little = whole.clone();
        trim(&mut little, 5800);
        assert!(without_faces(&little) && little.services.len() == whole.services.len() - 1);
        trim(&mut whole, 7800);
        assert!(!without_faces(&whole));
    }

    #[test]
    fn a_clean_server_passes() {
        assert!(decide(&good(), &[8096, 5055]).is_empty());
    }

    #[test]
    fn each_rule_stops_with_a_message() {
        type Change = Box<dyn Fn(&mut Facts)>;
        let cases: Vec<(Change, &str)> = vec![
            (Box::new(|f| f.is_root = false), "must run as root"),
            (Box::new(|f| f.memory_needed = 6000), "4 GB of memory"),
            (
                Box::new(|f| f.needs_name = Some("opencloud".into())),
                "sudo odiseus name set",
            ),
            (
                Box::new(|f| f.loses_attributes = true),
                "ext4, xfs or btrfs",
            ),
            (
                Box::new(|f| f.taken = Some("/d/files".into())),
                "/d/files-mine",
            ),
            (
                Box::new(|f| f.os_version = "24.04".into()),
                "Ubuntu Server 26.04 only",
            ),
            (Box::new(|f| f.arch = "aarch64".into()), "amd64"),
            (
                Box::new(|f| {
                    f.ports_in_use.insert(8096, "jellyfin".into());
                }),
                "Port 8096 is already used by jellyfin",
            ),
            (Box::new(|f| f.data_root_is_symlink = true), "symbolic link"),
            (
                Box::new(|f| f.data_root_is_dir = Some(false)),
                "not a folder",
            ),
            (Box::new(|f| f.data_root_given = true), "not a mounted disk"),
            (
                Box::new(|f| {
                    f.device_now = Some(1);
                    f.device_recorded = Some(2);
                }),
                "not on the disk",
            ),
            (Box::new(|f| f.free_bytes = 1024), "at least 10 GB"),
            (Box::new(|f| f.device_recorded = Some(2)), "is gone"),
            (Box::new(|f| f.lock_busy = true), "in progress"),
            (
                Box::new(|f| f.docker_installed = true),
                "Compose plugin is missing",
            ),
            (
                Box::new(|f| {
                    f.docker_installed = true;
                    f.compose_version = Some((2, 5));
                }),
                "too old",
            ),
        ];
        for (change, needle) in cases {
            let mut f = good();
            change(&mut f);
            let p = decide(&f, &[8096]);
            assert!(p.iter().any(|m| m.contains(needle)), "{needle}: {p:?}");
        }
    }

    #[test]
    fn a_disk_that_loses_attributes_is_found() {
        let here = std::env::temp_dir().join("not/there");
        assert_eq!(loses_attributes(&here), Some(false));
        // Nobody can make a file there.
        assert_eq!(loses_attributes(Path::new("/proc/self")), None);
    }

    #[test]
    fn a_folder_with_files_of_somebody_else_is_not_taken() {
        let d = tempfile::tempdir().unwrap();
        let me = std::fs::metadata(d.path()).unwrap().uid();
        assert!(!is_taken(d.path(), Some(me + 1)), "empty");
        std::fs::write(d.path().join("a"), "").unwrap();
        assert!(is_taken(d.path(), Some(me + 1)) && is_taken(d.path(), None));
        assert!(!is_taken(d.path(), Some(me)));
        assert!(!is_taken(&d.path().join("none"), None));
    }

    #[test]
    fn parses_ss_output() {
        let out = "LISTEN 0 4096 0.0.0.0:22 0.0.0.0:* users:((\"sshd\",pid=1,fd=3))\nLISTEN 0 4096 [::]:8096 [::]:* users:((\"docker-proxy\",pid=9,fd=4))\n";
        let m = parse_ss(out);
        assert_eq!(m[&22], "sshd");
        assert_eq!(m[&8096], "docker-proxy");
    }

    #[test]
    fn parses_compose_versions() {
        assert_eq!(
            parse_compose_version("Docker Compose version v2.40.3+ds1-0ubuntu1"),
            Some((2, 40))
        );
        assert_eq!(
            parse_compose_version("Docker Compose version 2.20.0"),
            Some((2, 20))
        );
        assert_eq!(parse_compose_version("garbage"), None);
    }

    #[test]
    fn an_installed_server_needs_less_space_to_be_repaired() {
        let mut f = good();
        f.free_bytes = 5 * 1024 * 1024 * 1024;
        assert!(!decide(&f, &[]).is_empty());
        // Cut before the images were downloaded: it still needs the room.
        (f.device_now, f.device_recorded) = (Some(1), Some(1));
        assert!(!decide(&f, &[]).is_empty());
        f.installed = true;
        assert!(decide(&f, &[]).is_empty());
        f.free_bytes = 1024;
        assert!(decide(&f, &[])[0].contains("at least 1 GB"));
    }

    #[test]
    fn only_real_disks_that_people_mounted_are_offered() {
        let text = "\
22 1 8:2 / / rw,relatime shared:1 - ext4 /dev/sda2 rw
36 22 8:17 / /mnt/media ro,relatime shared:1 - ext4 /dev/sdb1 rw
37 22 8:18 / /mnt/old ro,relatime shared:1 - ext4 /dev/sdc1 ro
38 22 8:19 /films /srv/films rw shared:1 - ext4 /dev/sdb1 rw
39 22 0:50 / /mnt/nas rw shared:1 - nfs4 nas:/x rw
40 22 8:20 / /media/my\\040disk rw shared:1 - ext4 /dev/sdd1 rw
41 22 8:21 / /boot/efi rw shared:1 - vfat /dev/sda1 rw
";
        assert_eq!(mounted_disks(text), ["/mnt/media"]);
    }

    #[test]
    fn the_nearest_mount_holds_a_folder() {
        let text = "1 0 8:1 / / rw - ext4 /dev/sda1 rw\n2 1 8:2 / /srv rw - ext4 /dev/sda2 rw\n3 2 8:3 / /srv/my\\040films rw - ext4 /dev/sdb1 rw";
        let of = |t: &str, p: &str| mount_in(t, Path::new(p)).unwrap();
        assert_eq!(of(text, "/srv/my films/tv"), Path::new("/srv/my films"));
        assert_eq!(of(text, "/srv/my filmsx"), Path::new("/srv"));
        assert_eq!(of(text, "/home"), Path::new("/"));
        // The disk is taken away.
        let less = text.rsplit_once('\n').unwrap().0;
        assert_eq!(of(less, "/srv/my films/tv"), Path::new("/srv"));
    }

    #[test]
    fn the_folders_of_odiseus_are_not_for_films() {
        for (path, of) in [
            ("/srv/odiseus", true),
            ("/srv/odiseus/state", true),
            ("/srv/odiseus/data", false),
            ("/srv/odiseus-films", false),
        ] {
            assert_eq!(of_odiseus(Path::new(path)), of, "{path}");
        }
        let line = "36 35 8:17 / /srv/odiseus rw,relatime shared:1 - ext4 /dev/sdb1 rw";
        assert!(mounted_disks(line).is_empty());
    }
}
