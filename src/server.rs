//! The real runner: carries out operations on this server (spec: installer, R4 to R9).
//!
//! PR A covers the host adapter, folders, env files, qBittorrent's config, starting the
//! containers and waiting until each app answers. Connections come in PR B.

use crate::protection::{self, Gate};
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Seek, Write, read_to_string};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt, chown, fchown};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::adapters::Operation;
use crate::compose::{self, Layout};
use crate::engine::{Apply, Check, Known, Runner, Timing};
use crate::media;
use crate::package::Package;
use crate::qbit;
use crate::secrets::{O_NOFOLLOW, SecretStore};
use crate::servarr;
use crate::{choice, languages, listening, shown, subtitles, waiting};
use crate::{system, tunnel};
use serde_json::Value;
use serde_json::json;

pub const USER: &str = "odiseus";
const ADMIN_SECRET: &str = "admin.password";

/// Port each app listens on inside its container.
pub fn app_port(app: &str) -> Option<u16> {
    Some(match app {
        "jellyfin" => 8096,
        "seerr" => 5055,
        "sonarr" => 8989,
        "radarr" => 7878,
        "prowlarr" => 9696,
        "bazarr" => 6767,
        "qbittorrent" => 8080,
        "immich" => 2283,
        "opencloud" => 9200,
        "navidrome" => 4533,
        "audiobookshelf" => 13378,
        "mealie" => 9000,
        _ => return None,
    })
}

/// The apps of the small catalog, whose first account Odiseus makes.
fn own_login(app: &str) -> bool {
    matches!(app, "navidrome" | "audiobookshelf" | "mealie")
}

/// The first account of one of them.
enum Account {
    Navidrome(media::Navidrome),
    Audiobookshelf(media::Audiobookshelf),
    Mealie(media::Mealie),
}

fn first_account(app: &str, ip: &str) -> Result<Account, String> {
    Ok(match app {
        "navidrome" => Account::Navidrome(media::Navidrome::new(ip)),
        "audiobookshelf" => Account::Audiobookshelf(media::Audiobookshelf::new(ip)),
        "mealie" => Account::Mealie(media::Mealie::new(ip)),
        _ => return Err("unknown app".into()),
    })
}

impl Account {
    fn has_admin(&self) -> Result<bool, String> {
        match self {
            Account::Navidrome(a) => a.has_admin(),
            Account::Audiobookshelf(a) => a.has_admin(),
            Account::Mealie(a) => a.has_admin(),
        }
    }

    fn make_admin(&self, password: &str) -> Result<(), String> {
        match self {
            Account::Navidrome(a) => a.make_admin(password),
            Account::Audiobookshelf(a) => a.make_admin(password),
            Account::Mealie(a) => a.make_admin(password),
        }
    }

    fn admin_enters(&self, password: &str) -> Result<bool, String> {
        match self {
            Account::Navidrome(a) => a.admin_enters(password),
            Account::Audiobookshelf(a) => Ok(a.token(password)?.is_some()),
            Account::Mealie(a) => a.admin_enters(password),
        }
    }
}

/// Name, kind and folder inside the container of each library of the audiobooks.
fn shelf(which: &str) -> Option<(&'static str, &'static str, &'static str)> {
    match which {
        "books" => Some(("Audiobooks", "book", "/audiobooks/books")),
        "podcasts" => Some(("Podcasts", "podcast", "/audiobooks/podcasts")),
        _ => None,
    }
}

/// The uid and gid of the `odiseus` user, if it exists.
pub fn odiseus_ids() -> Option<(u32, u32)> {
    let o = system::run("getent", &["passwd", USER], None, Duration::from_secs(5)).ok()?;
    let f: Vec<&str> = o.stdout.trim().split(':').collect();
    Some((f.get(2)?.parse().ok()?, f.get(3)?.parse().ok()?))
}

/// Makes the `odiseus` system user.
pub fn create_user() -> Result<Apply, String> {
    let args = [
        "--system",
        "--user-group",
        "--no-create-home",
        "--shell",
        "/usr/sbin/nologin",
        USER,
    ];
    let o = system::run("useradd", &args, None, secs(30)).map_err(|e| e.to_string())?;
    Ok(if o.ok() {
        Apply::Ok
    } else {
        Apply::Failed(o.stderr.trim().to_owned())
    })
}

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

/// `01` if a container is in the network that it was made for, and `0` if it is not.
macro_rules! in_its_network {
    () => {
        concat!(
            "0{{range $n, $_ := .NetworkSettings.Networks}}{{if eq $n $.HostConfig.NetworkMode}}1{{end}}{{end}}",
            "{{if eq (printf \"%.10s\" .HostConfig.NetworkMode) \"container:\"}}1{{end}}"
        )
    };
}

/// Does it run, whether it is in its network, its image and its config label.
fn container_from(inspected: &str) -> Option<(bool, String, String)> {
    let mut it = inspected.split_whitespace();
    let (running, networks) = (it.next()?, it.next()?);
    let image = it.next()?.to_owned();
    let label = it.next().unwrap_or_default().to_owned();
    // Without its network nobody reaches it: `reconnect` says how it gets so.
    Some((running == "true" && networks != "0", image, label))
}

/// If a container could not start because another program had its port, Docker takes it out of
/// its network. From then on it starts, says that it runs, and nobody can reach it, whatever
/// is restarted. This puts it back, stopped. It does nothing to the ones that are well.
pub fn reconnect(name: &str) -> Result<(), String> {
    let format = concat!(
        in_its_network!(),
        " {{.HostConfig.NetworkMode}} {{.State.Running}}"
    );
    let o = system::run("docker", &["inspect", "-f", format, name], None, secs(15));
    let out = o.map_err(|e| e.to_string())?.stdout;
    let words: Vec<&str> = out.split_whitespace().collect();
    let (network, runs) = match words[..] {
        ["0", n @ ("odiseus_apps" | "odiseus_immich"), runs] => (n, runs == "true"),
        _ => return Ok(()),
    };
    if runs {
        crate::update::command("docker", &["stop", "-t", "60", name], secs(120))?;
    }
    // The other apps know it by the name of its service.
    let service = name.strip_prefix("odiseus-").unwrap_or(name);
    let label = format!("{{{{index .Config.Labels {:?}}}}}", compose::NAMES_LABEL);
    let names = crate::update::command("docker", &["inspect", "-f", &label, name], secs(15))?;
    let mut args = vec!["network", "connect", "--alias", service];
    for other in names.split_whitespace() {
        args.extend(["--alias", other]);
    }
    args.extend([network, name]);
    crate::update::command("docker", &args, secs(60))?;
    // The network of the tunnel is there only while the tunnel is on, and then Caddy needs it.
    let args = ["network", "inspect", "-f", "x", tunnel::NETWORK];
    let on = system::run("docker", &args, None, secs(15)).is_ok_and(|o| o.ok());
    match name == compose::container(compose::CADDY) && on {
        true => tunnel::let_in(name),
        false => Ok(()),
    }
}

/// The address of a container. One that shares the network of another has that one's.
pub fn address(name: &str) -> Option<String> {
    let format =
        "{{.HostConfig.NetworkMode}} {{range .NetworkSettings.Networks}}{{.IPAddress}} {{end}}";
    let args = ["inspect", "-f", format, name];
    let o = system::run("docker", &args, None, secs(15)).ok()?;
    let mut words = o.stdout.split_whitespace();
    let mode = words.next()?;
    if !o.ok() {
        return None;
    }
    match mode.strip_prefix("container:") {
        Some(other) => address(other),
        // This server reaches all of its networks: any address is good.
        None => words.next().map(str::to_owned),
    }
}

/// In the state folder: Odiseus turned the finding of faces off in the app of the photos.
pub const FACES_OFF: &str = "faces-off";

/// Says in the app of the photos if it finds faces and things, after a server began or ended
/// doing without it (what-fits, R6). Without a change of Odiseus nothing is asked, so what the
/// person chooses there stays.
pub fn keep_faces(state: &Path, package: &Package, secrets: &SecretStore) -> Result<(), String> {
    let Some(app) = package.services.iter().find(|s| s.app == "immich") else {
        return Ok(());
    };
    let off = crate::adapters::without_faces(package);
    let marker = state.join(FACES_OFF);
    if off == marker.exists() {
        return Ok(());
    }
    let ip = address(&compose::container(&app.name)).ok_or("the photos app is not running")?;
    let password = secrets.get("admin.password").map_err(|e| e.to_string())?;
    let changed = media::Immich::new(&ip).find_faces(&password, !off)?;
    match off {
        // The person had turned it off: it is not Odiseus's to turn on later.
        true if !changed => return Ok(()),
        true => std::fs::write(&marker, ""),
        false => std::fs::remove_file(&marker),
    }
    .map_err(|e| format!("{}: {e}", marker.display()))
}

/// Takes away the container that finds faces, which a server that does without it does not have
/// in its Compose file. One that is not there is not an error.
pub fn remove_faces_finder(package: &Package) {
    if crate::adapters::without_faces(package) {
        let name = compose::container("immich-ml");
        let _ = system::run("docker", &["rm", "-f", &name], None, secs(120));
    }
}

/// Takes away a container of the downloads that has a network of its own. An error of Docker is
/// not "there is none".
pub fn stop_if_open(name: &str) -> Result<(), String> {
    let exact = format!("name=^{name}$");
    let args = ["ps", "-a", "-q", "--filter", &exact];
    if crate::update::command("docker", &args, secs(15))?
        .trim()
        .is_empty()
    {
        return Ok(());
    }
    let args = ["inspect", "-f", "{{.HostConfig.NetworkMode}}", name];
    let mode = crate::update::command("docker", &args, secs(15))?;
    if !mode.trim().starts_with("container:") {
        crate::update::command("docker", &["stop", "-t", "60", name], secs(120))?;
        crate::update::command("docker", &["rm", name], secs(60))?;
    }
    Ok(())
}

/// Stops and takes away a container, if there is one.
pub fn remove_container(name: &str) -> Result<(), String> {
    let exact = format!("name=^{name}$");
    let args = ["ps", "-a", "-q", "--filter", &exact];
    if !crate::update::command("docker", &args, secs(15))?
        .trim()
        .is_empty()
    {
        crate::update::command("docker", &["stop", "-t", "60", name], secs(120))?;
        crate::update::command("docker", &["rm", "-f", name], secs(60))?;
    }
    Ok(())
}

/// Takes away the VPN's container, if there is one.
pub fn remove_gate() -> Result<(), String> {
    remove_container(&compose::container(protection::SERVICE))
}

/// Is it running with folders that it must not see? Its container is older than them.
pub fn sees_too_much(
    package: &Package,
    base: &Layout,
    s: &crate::package::Service,
) -> Result<bool, String> {
    let hidden = compose::out_of_reach(package, &s.app, base);
    if hidden.is_empty() {
        return Ok(false);
    }
    let name = compose::container(&s.name);
    let running = system::run("docker", &["ps", "--format", "{{.Names}}"], None, secs(30));
    let running = match running {
        Err(system::RunError::NotFound(_)) => return Ok(false),
        Ok(o) if o.ok() => o.stdout,
        // It would start again with Docker, as it was.
        _ => {
            return Err(
                "Docker does not answer. Start it first: sudo systemctl start docker".into(),
            );
        }
    };
    if !running.lines().any(|n| n == name) {
        return Ok(false);
    }
    let args = ["inspect", "-f", "{{json .HostConfig.Tmpfs}}", &name];
    let there = crate::update::command("docker", &args, secs(30))?;
    let there: Value = serde_json::from_str(&there).map_err(|e| e.to_string())?;
    Ok(hidden.iter().any(|f| there.get(f).is_none()))
}

pub struct ServerRunner {
    pub package: Arc<Package>,
    /// Layout without ids; ids are read from the `odiseus` user when needed.
    pub base: Layout,
    pub secrets: Arc<SecretStore>,
    /// Last successful observation, starting with the preflight Docker inspection.
    pub caddy_running: AtomicBool,
    /// The operations of this run, to say how it goes. None: say nothing.
    pub steps: Option<Vec<&'static str>>,
    /// Apps that are off: Caddy cannot reach them, and that is right.
    pub off: std::collections::BTreeSet<String>,
}

fn inspect(path: &Path) -> Result<Option<fs::Metadata>, String> {
    match fs::symlink_metadata(path) {
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("cannot inspect {}: {e}", path.display())),
    }
}

/// Creates `dir` if missing, with `mode` and owner. Never touches an existing folder.
fn make_dir(dir: &Path, mode: u32, owner: Option<(u32, u32)>) -> Result<(), String> {
    // Create each missing level ourselves, so parents get the same owner and mode.
    let mut missing = Vec::new();
    for path in dir.ancestors() {
        if inspect(path)?.is_some() {
            break;
        }
        missing.push(path);
    }
    for d in missing.into_iter().rev() {
        fs::create_dir(d).map_err(|e| format!("cannot create {}: {e}", d.display()))?;
        fs::set_permissions(d, fs::Permissions::from_mode(mode)).map_err(|e| e.to_string())?;
        if let Some((u, g)) = owner {
            chown(d, Some(u), Some(g)).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Return a finding only if the expected folder is missing or unsafe.
fn check_dir(path: &Path) -> Result<Option<Check>, String> {
    let why = match inspect(path)? {
        None => return Ok(Some(Check::Missing)),
        Some(m) if m.is_symlink() => format!("{} is a symbolic link", path.display()),
        Some(m) if !m.is_dir() => format!("{} is not a folder", path.display()),
        Some(_) => return Ok(None),
    };
    Ok(Some(unsafe_path(why)))
}

fn unsafe_path(why: String) -> Check {
    Check::Changed {
        field: "(path)".into(),
        current: why,
        wanted: "a real folder created by Odiseus".into(),
        secret: false,
        observed: Known::default(),
    }
}

/// NamedTempFile creates a random sibling exclusively and cleans it up on error.
fn stage_file(path: &Path, text: &str, mode: u32) -> Result<tempfile::NamedTempFile, String> {
    let dir = path.parent().ok_or("missing parent directory")?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    tmp.as_file()
        .set_permissions(fs::Permissions::from_mode(mode))
        .map_err(|e| e.to_string())?;
    write_and_sync(tmp.as_file_mut(), text)?;
    Ok(tmp)
}

fn create_private_file(path: &Path, text: &str, owner: Option<(u32, u32)>) -> Result<(), String> {
    let tmp = stage_file(path, text, 0o600)?;
    if let Some((u, g)) = owner {
        fchown(tmp.as_file(), Some(u), Some(g)).map_err(|e| e.to_string())?;
    }
    tmp.persist_noclobber(path).map_err(|e| e.to_string())?;
    Ok(())
}

fn replace_file(path: &Path, text: &str, mode: u32) -> Result<(), String> {
    stage_file(path, text, mode)?
        .persist(path)
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Writes `wanted` over a file Odiseus made, only if it still has one of `ours`.
pub(crate) fn swap_file(path: &Path, ours: &[String], wanted: &str) -> Result<(), String> {
    // Write the new text first, so nothing slow happens between looking and replacing.
    let staged = stage_file(path, wanted, 0o644)?;
    let current = read_config(path, false)?.map(|(_, text)| text);
    match current {
        Some(text) if text == wanted => Ok(()),
        Some(text) if ours.contains(&text) => {
            staged.persist(path).map_err(|e| e.to_string())?;
            let dir = path.parent().ok_or("missing parent directory")?;
            let dir = fs::File::open(dir).map_err(|e| e.to_string())?;
            dir.sync_all().map_err(|e| e.to_string())
        }
        Some(_) => Err(format!(
            "{} was changed during the update; put it back first",
            path.display()
        )),
        None => Err(format!("{} is missing", path.display())),
    }
}

const LAYOUT: &str = "layout:";

/// Which data folders there are, to tell a new one from a removed one.
fn layout_print(data: &[PathBuf]) -> String {
    let all: Vec<_> = data.iter().map(|d| d.to_string_lossy()).collect();
    format!("{LAYOUT}{}", serde_json::json!(all))
}

/// Was `folder` already there when this was written? What an older Odiseus wrote does not say
/// it, and then it counts as being there: nothing is made again without asking.
fn had_folder(print: Option<&str>, folder: &Path) -> bool {
    let list = print.and_then(|p| p.strip_prefix(LAYOUT));
    let list = list.and_then(|l| serde_json::from_str::<Vec<String>>(l).ok());
    list.is_none_or(|l| l.iter().any(|f| *f == folder.to_string_lossy()))
}

/// What the first versions wrote says nothing of the folders. They are those of the packages
/// there are now, so that the ones of another package are new and not removed.
pub fn known_folders(print: Option<&str>, package: &Package, layout: &Layout) -> Option<String> {
    let old = print.is_some_and(|p| !p.starts_with(LAYOUT));
    old.then(|| layout_print(&data_dirs(package, layout)))
}

fn data_dirs(package: &Package, l: &Layout) -> Vec<PathBuf> {
    let mut v = vec![l.data_root.clone()];
    for f in &package.folders {
        v.push(l.data_root.join(&f.default));
        if f.role == "downloads" {
            v.push(l.data_root.join(&f.default).join("incomplete"));
        }
    }
    v
}

fn config_exists(path: &Path) -> Result<bool, String> {
    match inspect(path)? {
        Some(m) if m.is_file() => Ok(true),
        Some(_) => Err(format!("{} is not a regular file", path.display())),
        None => Ok(false),
    }
}

/// Keep the handle so a Caddy overwrite can use the exact file we read.
fn read_config(path: &Path, writable: bool) -> Result<Option<(fs::File, String)>, String> {
    if !config_exists(path)? {
        return Ok(None);
    }
    // Refuse a link even if it replaced the file after the metadata check.
    let file = OpenOptions::new()
        .read(true)
        .write(writable)
        .custom_flags(O_NOFOLLOW)
        .open(path)
        .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let text = read_to_string(&file).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    Ok(Some((file, text)))
}

/// Only an absent base file is missing. Compare it before looking for companions.
fn check_config(
    path: &Path,
    wanted: &str,
    known: &Known,
    active: Option<&Value>,
) -> Result<Check, String> {
    let current = read_config(path, false)?.map(|(_, text)| text);
    compare_config(path, current.as_deref(), wanted, known, active)
}

fn compare_config(
    path: &Path,
    current: Option<&str>,
    wanted: &str,
    known: &Known,
    active: Option<&Value>,
) -> Result<Check, String> {
    let Some(current) = current else {
        let Some(active) = active else {
            return Ok(Check::Missing);
        };
        // A running Caddy can outlive the file. Creating it and reloading would
        // also replace the live routes, so bind consent to those routes.
        let running = compose::fingerprint(&active.to_string());
        return Ok(Check::Changed {
            field: path.display().to_string(),
            current: format!("file missing, running config with fingerprint {running}"),
            wanted: format!("contents with fingerprint {}", compose::fingerprint(wanted)),
            secret: false,
            observed: Known {
                resource_id: None,
                fingerprint: Some(format!("missing:{running}")),
            },
        });
    };
    let fp = compose::fingerprint(current);
    let observed = Known {
        resource_id: None,
        fingerprint: Some(match active {
            Some(v) => format!("{fp}:{}", compose::fingerprint(&v.to_string())),
            None => fp.clone(),
        }),
    };
    if current != wanted {
        if left_by_us(path, current, wanted, known, active) {
            let name = path.file_name().unwrap_or_default();
            return Ok(Check::PlannedUpdate {
                field: name.to_string_lossy().into_owned(),
                observed,
            });
        }
        return Ok(Check::Changed {
            field: path.display().to_string(),
            current: format!("contents with fingerprint {fp}"),
            wanted: format!("contents with fingerprint {}", compose::fingerprint(wanted)),
            secret: false,
            observed,
        });
    }
    if let Some(active) = active {
        let want: Value = serde_json::from_str(wanted).map_err(|e| e.to_string())?;
        if active != &want {
            if left_by_us(path, current, wanted, known, Some(active)) {
                return Ok(Check::PlannedUpdate {
                    field: "Caddy's running config".into(),
                    observed,
                });
            }
            return Ok(Check::Changed {
                field: "Caddy's running config".into(),
                current: format!("fingerprint {}", compose::fingerprint(&active.to_string())),
                wanted: format!("fingerprint {}", compose::fingerprint(&want.to_string())),
                secret: false,
                observed,
            });
        }
    }
    Ok(Check::Correct {
        resource_id: None,
        fingerprint: fp,
    })
}

/// Nobody but Odiseus wrote the file, and nothing else is running. Also when Odiseus was
/// cut while it changed Caddy's config, which is written in place: what it had left is then
/// in the copy, and the file is a beginning of what it wants, or all of it.
fn left_by_us(
    path: &Path,
    current: &str,
    wanted: &str,
    known: &Known,
    active: Option<&Value>,
) -> bool {
    let known = known.fingerprint.as_deref();
    let is_known = |text: &str| known == Some(compose::fingerprint(text).as_str());
    let before = if is_known(current) {
        current.to_owned()
    } else if wanted.starts_with(current) {
        match fs::read_to_string(path.with_file_name("caddy.json.bak")) {
            Ok(copy) if is_known(&copy) => copy,
            _ => return false,
        }
    } else {
        return false;
    };
    active.is_none_or(|a| serde_json::from_str(&before).is_ok_and(|b: Value| b == *a))
}

fn parse_active_config(output: &system::Output) -> Result<Value, String> {
    if output.ok()
        && let Ok(value @ Value::Object(_)) = serde_json::from_str(&output.stdout)
    {
        return Ok(value);
    }
    Err("cannot read Caddy's running config".into())
}

fn check_compose(l: &Layout, wanted: &str, known: &Known) -> Result<Check, String> {
    let check = check_config(&l.compose_file(), wanted, known, None)?;
    if matches!(check, Check::Correct { .. }) && !config_exists(&l.override_file())? {
        return Ok(Check::Incomplete);
    }
    Ok(check)
}

fn create_config(path: &Path, text: &str) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .custom_flags(O_NOFOLLOW)
        .mode(0o644)
        .open(path)
        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    write_and_sync(&mut file, text)
}

fn write_and_sync(file: &mut fs::File, text: &str) -> Result<(), String> {
    file.write_all(text.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|e| e.to_string())
}

fn write_caddy_config(
    path: &Path,
    wanted: &str,
    active: Option<&Value>,
    observed: Option<&Known>,
) -> Result<Apply, String> {
    let config = read_config(path, observed.is_some())?;
    let current = config.as_ref().map(|(_, text)| text.as_str());
    let check = compare_config(path, current, wanted, &Known::default(), active)?;
    match check {
        Check::Missing if observed.is_none_or(|o| o.fingerprint.is_none()) => {}
        Check::Changed { observed: now, .. } if observed == Some(&now) => {}
        _ => {
            let reason = "Caddy config changed since the check";
            return Ok(Apply::Refused(reason.into()));
        }
    }
    if let Some((mut file, text)) = config {
        if text == wanted {
            // Only the running config differs. The caller still needs to reload it.
            return Ok(Apply::Ok);
        }
        // Docker bind-mounts this inode. Never truncate another file through a link.
        if file.metadata().map_err(|e| e.to_string())?.nlink() > 1 {
            return Ok(Apply::Refused("caddy.json has multiple hard links".into()));
        }
        // Half of what is wanted is from a write that was cut: the copy is better than it.
        if !wanted.starts_with(&text) {
            replace_file(&path.with_file_name("caddy.json.bak"), &text, 0o600)?;
        }
        file.rewind()
            .and_then(|()| file.set_len(0))
            .map_err(|e| e.to_string())?;
        write_and_sync(&mut file, wanted)?;
    } else {
        create_config(path, wanted)?;
    }
    Ok(Apply::Ok)
}

fn apply_compose(l: &Layout, wanted: &str, observed: Option<&Known>) -> Result<Apply, String> {
    let path = l.compose_file();
    match check_config(&path, wanted, &Known::default(), None)? {
        Check::Missing if observed.is_none_or(|o| o.fingerprint.is_none()) => {
            create_config(&path, wanted)?;
        }
        Check::Changed { observed: now, .. } if observed == Some(&now) => {
            replace_file(&path, wanted, 0o644)?;
        }
        _ => {
            let reason = "compose.yaml changed since the check";
            return Ok(Apply::Refused(reason.into()));
        }
    }
    ensure_override(l)
}

/// The file for the user's changes, before there are any.
pub const EMPTY_OVERRIDE: &str = "# Your own changes to the Odiseus services go here.\n# Odiseus never writes this file.\nservices: {}\n";

fn ensure_override(l: &Layout) -> Result<Apply, String> {
    if !config_exists(&l.override_file())? {
        create_config(&l.override_file(), EMPTY_OVERRIDE)?;
    }
    Ok(Apply::Ok)
}

impl ServerRunner {
    /// The HTTP status of an anonymous visit through Caddy, and whether it lands on the
    /// app's login (or on Jellyfin's web client, which asks for it).
    pub fn through_caddy(&self, service: &str, port: u16) -> Option<(u16, bool)> {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(secs(3))
            .timeout(secs(10))
            .redirects(0)
            .build();
        let mut ask = agent.get(&format!("http://127.0.0.1:{port}/"));
        let named = self.package.services.iter().find(|s| s.name == service);
        if named.is_some_and(|s| crate::adapters::needs_name(&s.app)) {
            ask = ask.set("Host", &self.name_of(service));
        }
        let resp = match ask.call() {
            Ok(r) | Err(ureq::Error::Status(_, r)) => r,
            Err(_) => return None,
        };
        let status = resp.status();
        let location = resp.header("Location").unwrap_or_default();
        let services = &self.package.services;
        let app = services.iter().find(|s| s.name == service);
        let right = match app.map(|s| s.app.as_str()).unwrap_or_default() {
            "sonarr" | "radarr" | "prowlarr" | "seerr" => {
                (300..400).contains(&status) && location.contains("/login")
            }
            "jellyfin" => (300..400).contains(&status) && location.contains("web"),
            "navidrome" => (300..400).contains(&status) && location.contains("app"),
            _ => status == 200,
        };
        Some((status, right))
    }

    pub fn layout(&self) -> Option<Layout> {
        let (uid, gid) = odiseus_ids()?;
        Some(Layout {
            uid,
            gid,
            ..self.base.clone()
        })
    }

    /// The address by which a service is opened.
    fn name_of(&self, service: &str) -> String {
        format!(
            "{service}.{}",
            self.base.domain.as_deref().unwrap_or("invalid")
        )
    }

    fn caddy_config(&self) -> String {
        let b = &self.base;
        compose::caddy_config(&self.package, b.domain.as_deref(), b.outside)
    }

    /// The panel reads these lines too.
    fn say(&self, op: &Operation) {
        if let Some(steps) = &self.steps
            && let Some(i) = steps.iter().position(|id| *id == op.id)
        {
            let (about, what) = crate::doctor::describe(op.id);
            println!("[{}/{}] {about}: {what}", i + 1, steps.len());
        }
    }

    fn service_of(&self, op: &Operation) -> Option<(String, String)> {
        let app = op.id.split('.').next()?;
        self.package
            .services
            .iter()
            .find(|s| s.app == app)
            .map(|s| (s.name.clone(), s.app.clone()))
    }

    /// Runs `docker compose` on Odiseus's project with extra arguments.
    pub(crate) fn compose(
        &self,
        l: &Layout,
        extra: &[&str],
        limit: Duration,
    ) -> Result<system::Output, String> {
        let file = l.compose_file().to_string_lossy().into_owned();
        let over = l.override_file().to_string_lossy().into_owned();
        let mut a = vec!["compose", "-p", "odiseus", "-f", &file, "-f", &over];
        a.extend_from_slice(extra);
        system::run("docker", &a, None, limit).map_err(|e| e.to_string())
    }

    /// Are the settings that Docker Compose will use still those that protect the downloads?
    pub(crate) fn check_gate(&self, l: &Layout, service: &str) -> Result<(), String> {
        // During a first install some env files are not made yet, and Compose refuses to say
        // anything while one is missing, also when told not to read them. So it is asked about a
        // copy without them: what keeps the downloads in is not in those files.
        let text =
            fs::read_to_string(l.compose_file()).map_err(|e| format!("compose.yaml: {e}"))?;
        let mut copy = tempfile::Builder::new()
            .prefix(".check-")
            .suffix(".yaml")
            .tempfile_in(l.apps())
            .map_err(|e| e.to_string())?;
        copy.write_all(without_env_files(&text).as_bytes())
            .map_err(|e| e.to_string())?;
        let file = copy.path().to_string_lossy().into_owned();
        let over = l.override_file().to_string_lossy().into_owned();
        let args = [
            "compose",
            "-p",
            "odiseus",
            "-f",
            &file,
            "-f",
            &over,
            "config",
            "--format",
            "json",
            "--no-env-resolution",
        ];
        let o = system::run("docker", &args, None, secs(60)).map_err(|e| e.to_string())?;
        if !o.ok() {
            return Err("Docker Compose does not accept compose.yaml with your override".into());
        }
        protection::check_effective(&o.stdout, l.downloads, service)
    }

    /// Starts one app as its settings are now: a container made from older ones is made again.
    pub fn up(&self, l: &Layout, service: &str) -> Result<Apply, String> {
        let app = self.package.services.iter().find(|s| s.name == service);
        let own = app.and_then(|s| compose::own_folder(&self.package, &s.app, l));
        if let Some(own) = own {
            let m = fs::metadata(&own).map_err(|e| format!("{}: {e}", own.display()))?;
            if m.uid() != l.uid {
                return Ok(Apply::Refused(format!(
                    "{0} belongs to another user, so `{service}` could not save anything in it. If it is yours: sudo chown -R odiseus:odiseus {0}",
                    own.display()
                )));
            }
            // One that was kept as it is during this same installation, for example.
            for other in &self.package.services {
                if sees_too_much(&self.package, l, other)? {
                    return Ok(Apply::Refused(format!(
                        "`{0}` runs with settings from before, and it would see what is only for `{service}`. Turn it off first: sudo odiseus stop {0}",
                        other.name
                    )));
                }
            }
        }
        // The downloads that are not open need the container they are in first.
        if app.is_some_and(|s| s.app == "qbittorrent") && l.downloads != Gate::Open {
            // One that is still open stops first, whatever happens to the VPN after.
            stop_if_open(&compose::container(service))?;
            if let Err(why) = self.check_gate(l, service) {
                return Ok(Apply::Refused(why));
            }
            let args = ["up", "-d", "--no-deps", "--quiet-pull", protection::SERVICE];
            let o = self.compose(l, &args, secs(900))?;
            if !o.ok() {
                return Ok(Apply::Failed(self.secrets.redact(&format!(
                    "the protection of the downloads did not start: {}",
                    o.stderr.trim()
                ))));
            }
        }
        let name = compose::container(service);
        reconnect(&name)?;
        let args = ["up", "-d", "--no-deps", "--quiet-pull", service];
        let o = self.compose(l, &args, secs(900))?;
        if o.ok() {
            // With the downloads open again, the VPN's container has nothing to do, and its name
            // for them would take some of their visitors.
            if app.is_some_and(|s| s.app == "qbittorrent") && l.downloads == Gate::Open {
                remove_gate()?;
            }
            return Ok(Apply::Ok);
        }
        // Not the app's own log: it can hold passwords Odiseus does not know, and this text
        // is kept.
        Ok(Apply::Failed(self.secrets.redact(&format!(
            "{service} did not start: {}\n`sudo docker logs --tail 50 {name}` shows what the app says",
            o.stderr.trim()
        ))))
    }

    fn container_ip(&self, service: &str) -> Option<String> {
        address(&compose::container(service))
    }

    /// Reads a secret. Only applies may create one (`create`); checks never do, so a
    /// lost secret is reported instead of silently replaced (state-and-steps R15).
    fn secret(&self, name: &str, create: bool) -> Result<String, String> {
        let r = if create {
            self.secrets.get_or_create(name)
        } else {
            self.secrets.get(name)
        };
        r.map_err(|e| e.to_string())
    }

    fn admin_password(&self, create: bool) -> Result<String, String> {
        self.secret(ADMIN_SECRET, create)
    }

    fn env_text(&self, service: &str, app: &str, create: bool) -> Result<String, String> {
        if app.starts_with("immich") {
            let db = self.service_for_app("immich-db").ok_or("no database")?;
            let password = self.secret(&format!("{db}.password"), create)?;
            let name = match app {
                "immich-db" => "POSTGRES_PASSWORD",
                _ => "DB_PASSWORD",
            };
            return Ok(format!("{name}={password}\n"));
        }
        if app == "opencloud" {
            let password = self.admin_password(create)?;
            return Ok(format!("IDM_ADMIN_PASSWORD={password}\n"));
        }
        // Without its own key, it hides the passwords it keeps with one that everybody knows.
        if app == "navidrome" {
            let key = self.secret(&format!("{service}.encryption_key"), create)?;
            return Ok(format!("ND_PASSWORDENCRYPTIONKEY={key}\n"));
        }
        let key = self.secret(&format!("{service}.api_key"), create)?;
        let p = app.to_ascii_uppercase();
        Ok(format!(
            "{p}__AUTH__APIKEY={key}\n{p}__AUTH__METHOD=Forms\n{p}__AUTH__REQUIRED=Enabled\n"
        ))
    }

    fn folder_of(&self, service: &str) -> PathBuf {
        let found = self.package.services.iter().find(|s| s.name == service);
        match found {
            Some(s) => self.base.app_folder(s),
            None => self.base.app_config(service),
        }
    }

    fn qbit_conf_path(&self, l: &Layout, service: &str) -> PathBuf {
        l.app_config(service)
            .join("qBittorrent")
            .join("qBittorrent.conf")
    }

    /// Published ports (Docker's PortBindings) and network mode of a container.
    fn published(&self, service: &str) -> Result<(Value, String), String> {
        let o = system::run(
            "docker",
            &[
                "inspect",
                "-f",
                "{{json .HostConfig.PortBindings}} {{.HostConfig.NetworkMode}}",
                &compose::container(service),
            ],
            None,
            secs(15),
        )
        .map_err(|e| e.to_string())?;
        let out = o.stdout.trim();
        let (ports, net) = out.rsplit_once(' ').unwrap_or((out, ""));
        Ok((
            serde_json::from_str(ports).unwrap_or(Value::Null),
            net.to_owned(),
        ))
    }

    /// Docker may be manual. A failed query must not forget a running Caddy.
    fn caddy_active_config(&self) -> Result<Option<Value>, String> {
        let name = compose::container(compose::CADDY);
        let ps = system::run("docker", &["ps", "--format", "{{.Names}}"], None, secs(10));
        if let Ok(output) = ps
            && output.ok()
        {
            let running = output.stdout.lines().any(|line| line == name);
            self.caddy_running.store(running, Ordering::Relaxed);
        }
        if !self.caddy_running.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let output = system::run(
            "docker",
            &[
                "exec",
                &name,
                "wget",
                "-qO-",
                "http://127.0.0.1:2019/config/",
            ],
            None,
            secs(15),
        )
        .map_err(|e| e.to_string())?;
        parse_active_config(&output).map(Some)
    }

    /// Image and config label of the running container, if it runs.
    fn running(&self, service: &str) -> Option<(String, String)> {
        self.container(service)
            .and_then(|(runs, image, label)| runs.then_some((image, label)))
    }

    /// Does it run, its image and its config label, if the container exists.
    fn container(&self, service: &str) -> Option<(bool, String, String)> {
        let o = system::run(
            "docker",
            &[
                "inspect",
                "-f",
                concat!(
                    "{{.State.Running}} ",
                    in_its_network!(),
                    " {{.Config.Image}} {{index .Config.Labels \"odiseus.config\"}}"
                ),
                &compose::container(service),
            ],
            None,
            secs(15),
        )
        .ok()?;
        o.ok().then(|| container_from(&o.stdout)).flatten()
    }

    fn agent() -> ureq::Agent {
        ureq::AgentBuilder::new()
            .timeout_connect(secs(3))
            .timeout(secs(10))
            .build()
    }

    fn is_ready(&self, service: &str, app: &str) -> Result<bool, String> {
        let Some(ip) = self.container_ip(service) else {
            return Ok(false);
        };
        let inside = |command: &[&str]| {
            let name = compose::container(service);
            let args = [&["exec", &name], command].concat();
            system::run("docker", &args, None, secs(20))
        };
        match app {
            "immich-db" => {
                // While it makes its files it already answers, but only to itself.
                let user = compose::IMMICH_DB;
                let ready = ["pg_isready", "-q", "-h", &ip, "-U", user];
                // From inside it asks for no password, so this says that the database is there.
                let ask = ["psql", "-U", user, "-d", user, "-w", "-tAc", "SELECT 1"];
                return Ok(inside(&ready).is_ok_and(|o| o.ok())
                    && inside(&ask).is_ok_and(|o| o.ok() && o.stdout.trim() == "1"));
            }
            "immich-cache" => {
                let said = inside(&["valkey-cli", "ping"]);
                return Ok(said.is_ok_and(|o| o.stdout.trim() == "PONG"));
            }
            "immich-ml" => {
                let ask = Self::agent().get(&format!("http://{ip}:3003/ping"));
                return Ok(ask.call().is_ok());
            }
            _ => {}
        }
        let port = app_port(app).ok_or("unknown app")?;
        let base = format!("http://{ip}:{port}");
        let agent = Self::agent();
        let ok = match app {
            "sonarr" | "radarr" | "prowlarr" => {
                let v = if app == "prowlarr" { "v1" } else { "v3" };
                let key = self
                    .secrets
                    .get(&format!("{service}.api_key"))
                    .map_err(|e| e.to_string())?;
                agent
                    .get(&format!("{base}/api/{v}/system/status"))
                    .set("X-Api-Key", &key)
                    .call()
                    .is_ok()
            }
            "qbittorrent" => {
                let pw = self.admin_password(false)?;
                agent
                    .post(&format!("{base}/api/v2/auth/login"))
                    .send_form(&[("username", "admin"), ("password", &pw)])
                    .ok()
                    // qBittorrent 5 answers 204 on success; older versions 200 "Ok.".
                    .is_some_and(|r| {
                        r.status() == 204 || r.into_string().is_ok_and(|b| b.trim() == "Ok.")
                    })
            }
            "seerr" => agent.get(&format!("{base}/api/v1/status")).call().is_ok(),
            _ => agent.get(&format!("{base}/")).call().is_ok(),
        };
        Ok(ok)
    }

    fn check_inner(&self, op: &'static Operation, known: &Known) -> Result<Check, String> {
        let correct = |fp: String| Check::Correct {
            resource_id: None,
            fingerprint: fp,
        };
        match op.id {
            "host.docker" => {
                // The daemon must answer too, not only the client be installed.
                let daemon = system::run(
                    "docker",
                    &["info", "--format", "{{.ServerVersion}}"],
                    None,
                    secs(20),
                )
                .is_ok_and(|o| o.ok());
                let compose = system::run("docker", &["compose", "version"], None, secs(20))
                    .is_ok_and(|o| o.ok());
                Ok(if daemon && compose {
                    correct("docker".into())
                } else {
                    Check::Missing
                })
            }
            "host.user" => Ok(match odiseus_ids() {
                Some((u, g)) => correct(format!("{u}:{g}")),
                None => Check::Missing,
            }),
            "host.layout" => {
                let l = &self.base;
                for d in [l.root.clone(), l.apps(), l.state(), l.secrets()] {
                    if let Some(check) = check_dir(&d)? {
                        return Ok(check);
                    }
                }
                let data = data_dirs(&self.package, l);
                let print = layout_print(&data);
                let mut new = false;
                for d in &data {
                    match check_dir(d)? {
                        // Made for a package with other folders: this one is new, not removed.
                        Some(Check::Missing) if !had_folder(known.fingerprint.as_deref(), d) => {
                            new = true;
                        }
                        Some(check) => return Ok(check),
                        None => {}
                    }
                }
                if new {
                    return Ok(Check::PlannedUpdate {
                        field: "the data folders".into(),
                        observed: known.clone(),
                    });
                }
                // The disk check (installer R5) needs the recorded device.
                if read_config(&l.state().join("data-root-device"), false)?.is_none() {
                    return Ok(Check::Missing);
                }
                Ok(correct(print))
            }
            "host.compose_file" => {
                let l = self.layout().ok_or("the odiseus user does not exist")?;
                check_compose(&l, &compose::generate(&self.package, &l), known)
            }
            "host.caddy_config" => check_config(
                &self.base.caddy_config(),
                &self.caddy_config(),
                known,
                self.caddy_active_config()?.as_ref(),
            ),
            "host.caddy_start" => {
                let l = self.layout().ok_or("the odiseus user does not exist")?;
                let label = compose::fingerprint(&compose::caddy_block(&self.package, &l));
                Ok(match self.container(compose::CADDY) {
                    None => Check::Missing,
                    Some((runs, img, lab)) if img == compose::CADDY_IMAGE && lab == label => {
                        if !runs {
                            return Ok(Check::Missing);
                        }
                        // The override file could change ports or network and keep the label:
                        // compare what Docker actually publishes.
                        let mut want = serde_json::Map::new();
                        let domain = l.domain.as_deref();
                        for p in compose::published_ports(&self.package, domain) {
                            want.insert(
                                format!("{p}/tcp"),
                                json!([{"HostIp": "0.0.0.0", "HostPort": p.to_string()}]),
                            );
                        }
                        let (ports, net) = self.published(compose::CADDY)?;
                        if ports != Value::Object(want) || net != "odiseus_apps" {
                            Check::Changed {
                                field: "Caddy's published ports or network".into(),
                                current: format!("{ports} on {net}"),
                                wanted: "one IPv4 port per app on odiseus_apps".into(),
                                secret: false,
                                observed: Known::default(),
                            }
                        } else {
                            correct(label)
                        }
                    }
                    Some((_, _, lab)) if known.fingerprint.as_deref() == Some(&lab) => {
                        Check::PlannedUpdate {
                            field: "Caddy container".into(),
                            observed: known.clone(),
                        }
                    }
                    Some((_, img, lab)) => Check::Changed {
                        field: "Caddy container".into(),
                        current: format!("{img} {lab}"),
                        wanted: format!("{} {label}", compose::CADDY_IMAGE),
                        secret: false,
                        observed: Known::default(),
                    },
                })
            }
            "host.caddy_ready" => {
                for (svc, port) in compose::web_ports(&self.package) {
                    let app = self.package.services.iter().find(|s| s.name == svc);
                    if app.is_some_and(|s| self.off.contains(&s.app)) {
                        continue;
                    }
                    let Some((status, right)) = self.through_caddy(&svc, port) else {
                        return Ok(Check::Missing);
                    };
                    if !right {
                        return Ok(if status == 502 || status == 503 {
                            Check::Missing
                        } else {
                            Check::Changed {
                                field: format!("{svc} through Caddy"),
                                current: format!("HTTP {status}"),
                                wanted: "the app's login page".into(),
                                secret: false,
                                observed: Known::default(),
                            }
                        });
                    }
                }
                Ok(correct("caddy answers".into()))
            }
            id => {
                let (service, app) = self
                    .service_of(op)
                    .ok_or("operation of an unknown service")?;
                if let Some(r) = self.arr_check(op, known, &service, &app) {
                    return r;
                }
                if let Some(r) = self.media_check(op, known, &service, &app) {
                    return r;
                }
                let what = id.rsplit('.').next().unwrap_or_default();
                match what {
                    "folders" => {
                        let dir = self.folder_of(&service);
                        match check_dir(&dir)? {
                            Some(check) => Ok(check),
                            None => {
                                let m = fs::metadata(&dir).map_err(|e| e.to_string())?;
                                let ids = odiseus_ids();
                                if m.mode() & 0o077 != 0 {
                                    Ok(Check::Changed {
                                        field: format!("mode of {}", dir.display()),
                                        current: format!("{:o}", m.mode() & 0o777),
                                        wanted: "700".into(),
                                        secret: false,
                                        observed: Known::default(),
                                    })
                                } else if ids.is_some_and(|(u, _)| u != m.uid()) {
                                    Ok(Check::Changed {
                                        field: format!("owner of {}", dir.display()),
                                        current: m.uid().to_string(),
                                        wanted: USER.into(),
                                        secret: false,
                                        observed: Known::default(),
                                    })
                                } else {
                                    Ok(correct("folder".into()))
                                }
                            }
                        }
                    }
                    "env" => {
                        let path = self.base.env_file(&service);
                        let Some((_, cur)) = read_config(&path, false)? else {
                            return Ok(Check::Missing);
                        };
                        let wanted = self.env_text(&service, &app, false)?;
                        Ok(if cur == wanted {
                            correct(compose::fingerprint(&self.secrets.redact(&cur)))
                        } else {
                            Check::Changed {
                                field: path.display().to_string(),
                                current: "<secret>".into(),
                                wanted: "<secret>".into(),
                                secret: true,
                                observed: Known::default(),
                            }
                        })
                    }
                    "config" if app == "qbittorrent" => {
                        let path = self.qbit_conf_path(&self.base, &service);
                        let Some((_, conf)) = read_config(&path, false)? else {
                            return Ok(Check::Missing);
                        };
                        let pw = self.admin_password(false)?;
                        Ok(match qbit::first_difference(&conf, &pw) {
                            None => correct("qbittorrent config".into()),
                            Some((field, current, wanted)) => Check::Changed {
                                secret: field.contains("Password"),
                                observed: Known::default(),
                                field,
                                current,
                                wanted,
                            },
                        })
                    }
                    "start" => {
                        let l = self.layout().ok_or("the odiseus user does not exist")?;
                        let svc = self
                            .package
                            .services
                            .iter()
                            .find(|s| s.name == service)
                            .ok_or("unknown service")?;
                        let label = compose::service_fingerprint(&self.package, svc, &l);
                        // Stopped is not an edit; stopped with other settings still is.
                        Ok(match self.container(&service) {
                            None => Check::Missing,
                            Some((runs, img, lab)) if img == svc.image && lab == label => {
                                if !runs {
                                    return Ok(Check::Missing);
                                }
                                let (ports, net) = self.published(&service)?;
                                if svc.app == "qbittorrent"
                                    && l.downloads != Gate::Open
                                    && !net.starts_with("container:")
                                {
                                    return Ok(Check::Changed {
                                        field: format!("network of {service}"),
                                        current: net,
                                        wanted: "only that of the VPN".into(),
                                        secret: false,
                                        observed: Known::default(),
                                    });
                                }
                                let none = ports.is_null()
                                    || ports.as_object().is_some_and(|m| m.is_empty());
                                if none {
                                    correct(label)
                                } else {
                                    Check::Changed {
                                        field: format!("published ports of {service}"),
                                        current: ports.to_string(),
                                        wanted: "none (only Caddy publishes ports)".into(),
                                        secret: false,
                                        observed: Known::default(),
                                    }
                                }
                            }
                            Some((_, img, _)) if img != svc.image => Check::Changed {
                                field: "image".into(),
                                current: img,
                                wanted: svc.image.clone(),
                                secret: false,
                                observed: Known::default(),
                            },
                            // As Odiseus left it, and it wants something else of it now: another
                            // package came, or this Odiseus is newer.
                            Some((_, _, lab)) if known.fingerprint.as_deref() == Some(&lab) => {
                                Check::PlannedUpdate {
                                    field: format!("container of {service}"),
                                    observed: known.clone(),
                                }
                            }
                            Some((_, _, lab)) => Check::Changed {
                                field: "container settings (odiseus.config label)".into(),
                                current: lab,
                                wanted: label,
                                secret: false,
                                observed: Known::default(),
                            },
                        })
                    }
                    "ready" => Ok(if self.is_ready(&service, &app)? {
                        correct("ready".into())
                    } else {
                        Check::Missing
                    }),
                    _ => Ok(Check::CannotCheck(format!(
                        "`{id}` is not implemented yet (next installer PR)"
                    ))),
                }
            }
        }
    }

    fn apply_inner(
        &self,
        op: &'static Operation,
        observed: Option<&Known>,
    ) -> Result<Apply, String> {
        match op.id {
            "host.docker" => {
                let env_ok = |o: system::Output, what: &str| {
                    if o.ok() {
                        Ok(())
                    } else {
                        Err(format!(
                            "{what} failed: {}",
                            o.stderr.lines().last().unwrap_or("")
                        ))
                    }
                };
                // Installed but stopped: start it, and never let apt touch it.
                let absent = matches!(
                    system::run("docker", &["--version"], None, secs(20)),
                    Err(system::RunError::NotFound(_))
                );
                if !absent {
                    // Once Odiseus is installed, whether it starts at boot is the user's.
                    let ours = config_exists(&self.base.state().join("data-root-device"))?;
                    let how: &[&str] = if ours {
                        &["start", "docker"]
                    } else {
                        &["enable", "--now", "docker"]
                    };
                    env_ok(
                        system::run("systemctl", how, None, secs(120))
                            .map_err(|e| e.to_string())?,
                        "starting Docker",
                    )?;
                    return Ok(Apply::Ok);
                }
                // A server installed from an ISO often keeps a `cdrom:` package source that no
                // longer works, which makes `apt-get update` fail as a whole. The other
                // sources are still refreshed, so carry on and only fail if Docker cannot be
                // installed; then explain the likely cause.
                let update = system::run("apt-get", &["update", "-q"], None, secs(300))
                    .map_err(|e| e.to_string())?;
                let update_note = if update.ok() {
                    String::new()
                } else {
                    let last = update.stderr.lines().last().unwrap_or("").to_owned();
                    let hint = if update.stderr.contains("cdrom") {
                        " (an old installation-disc source; remove its line from /etc/apt/sources.list or /etc/apt/sources.list.d/)"
                    } else {
                        ""
                    };
                    format!("; earlier, apt-get update said: {last}{hint}")
                };
                let install = system::run(
                    "apt-get",
                    &["install", "-y", "-q", "docker.io", "docker-compose-v2"],
                    None,
                    secs(900),
                )
                .map_err(|e| e.to_string())?;
                if !install.ok() {
                    return Ok(Apply::Failed(format!(
                        "installing Docker failed: {}{update_note}",
                        install.stderr.lines().last().unwrap_or("")
                    )));
                }
                env_ok(
                    system::run("systemctl", &["enable", "--now", "docker"], None, secs(120))
                        .map_err(|e| e.to_string())?,
                    "starting Docker",
                )?;
                Ok(Apply::Ok)
            }
            "host.user" => create_user(),
            "host.layout" => {
                let l = self.layout().ok_or("the odiseus user does not exist")?;
                let ids = Some((l.uid, l.gid));
                make_dir(&l.root, 0o755, None)?;
                make_dir(&l.apps(), 0o755, None)?;
                make_dir(&l.state(), 0o700, None)?;
                make_dir(&l.secrets(), 0o700, None)?;
                for d in data_dirs(&self.package, &l) {
                    make_dir(&d, 0o775, ids)?;
                }
                // Remember which disk holds the data (installer R5).
                let dev_file = l.state().join("data-root-device");
                if !config_exists(&dev_file)? {
                    let dev = fs::metadata(&l.data_root).map_err(|e| e.to_string())?.dev();
                    create_private_file(&dev_file, &dev.to_string(), None)?;
                }
                Ok(Apply::Ok)
            }
            "host.compose_file" => {
                let l = self.layout().ok_or("the odiseus user does not exist")?;
                apply_compose(&l, &compose::generate(&self.package, &l), observed)
            }
            "host.caddy_config" => {
                let l = self.layout().ok_or("the odiseus user does not exist")?;
                let ids = Some((l.uid, l.gid));
                make_dir(&l.caddy_dir(), 0o755, None)?;
                make_dir(&l.caddy_dir().join("data"), 0o700, ids)?;
                make_dir(&l.caddy_dir().join("config"), 0o700, ids)?;
                let active = self.caddy_active_config()?;
                let path = l.caddy_config();
                let wanted = self.caddy_config();
                let result = write_caddy_config(&path, &wanted, active.as_ref(), observed)?;
                if result != Apply::Ok {
                    return Ok(result);
                }
                if active.is_some() {
                    // It is made again later, but it takes these settings now.
                    if l.outside {
                        tunnel::let_in(&compose::container(compose::CADDY))?;
                    }
                    // An earlier external rename or deletion may already have left
                    // the mount pointing at an old inode. Reload the JSON we synced.
                    let o = system::run(
                        "docker",
                        &[
                            "exec",
                            "-i",
                            &compose::container(compose::CADDY),
                            "caddy",
                            "reload",
                            "--config",
                            "-",
                            "--address",
                            "127.0.0.1:2019",
                        ],
                        Some(&wanted),
                        secs(60),
                    )
                    .map_err(|e| e.to_string())?;
                    if !o.ok() {
                        return Ok(Apply::Failed("Caddy refused the config".into()));
                    }
                }
                Ok(Apply::Ok)
            }
            "host.caddy_start" => {
                let l = self.layout().ok_or("the odiseus user does not exist")?;
                reconnect(&compose::container(compose::CADDY))?;
                if l.outside {
                    tunnel::make_network()?;
                }
                // Before the ports open. If it cannot, they open as before and doctor says it.
                let ports = compose::published_ports(&self.package, l.domain.as_deref());
                let _ = crate::lan::apply(&self.base.state(), &ports);
                let o = self.compose(
                    &l,
                    &["up", "-d", "--no-deps", "--quiet-pull", compose::CADDY],
                    secs(900),
                )?;
                Ok(if o.ok() {
                    Apply::Ok
                } else {
                    Apply::Failed(format!("Caddy did not start: {}", o.stderr.trim()))
                })
            }
            "host.caddy_ready" => Ok(Apply::Ok),
            id => {
                let (service, app) = self
                    .service_of(op)
                    .ok_or("operation of an unknown service")?;
                if let Some(r) = self.arr_apply(op, &service, &app) {
                    return r;
                }
                if let Some(r) = self.media_apply(op, &service, &app) {
                    return r;
                }
                let l = self.layout().ok_or("the odiseus user does not exist")?;
                let ids = Some((l.uid, l.gid));
                match id.rsplit('.').next().unwrap_or_default() {
                    "folders" => {
                        let dir = self.folder_of(&service);
                        if let Some(above) = dir.parent().filter(|d| *d != l.apps()) {
                            make_dir(above, 0o755, None)?;
                        }
                        make_dir(&dir, 0o700, ids)?;
                        Ok(Apply::Ok)
                    }
                    "env" => {
                        // Also when somebody made the first account by hand: then this one
                        // does not enter, which is what has to be said.
                        if app == "immich" {
                            self.admin_password(true)?;
                        }
                        create_private_file(
                            &l.env_file(&service),
                            &self.env_text(&service, &app, true)?,
                            None,
                        )?;
                        Ok(Apply::Ok)
                    }
                    "config" if app == "qbittorrent" => {
                        let was_running = self.running(&service).is_some();
                        if was_running {
                            self.compose(&l, &["stop", &service], secs(120))?;
                        }
                        let path = self.qbit_conf_path(&l, &service);
                        let dir = path.parent().expect("has a parent");
                        make_dir(dir, 0o700, ids)?;
                        let mut salt = [0u8; 16];
                        fs::File::open("/dev/urandom")
                            .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut salt))
                            .map_err(|e| e.to_string())?;
                        let hash = qbit::hash_password(&self.admin_password(true)?, &salt);
                        create_private_file(&path, &qbit::initial_config(&hash), ids)?;
                        if was_running {
                            let o = self.compose(&l, &["start", &service], secs(120));
                            if !o.is_ok_and(|o| o.ok()) {
                                return Ok(Apply::RestartFailed(format!(
                                    "{service} did not start"
                                )));
                            }
                        }
                        Ok(Apply::Ok)
                    }
                    "start" => self.up(&l, &service),
                    // Waiting is all there is to do: the engine's settle window checks again.
                    "ready" => Ok(Apply::Ok),
                    _ => Ok(Apply::Failed(format!("`{id}` is not implemented yet"))),
                }
            }
        }
    }
}

/// The Servarr operations of installer part B1.
impl ServerRunner {
    fn arr(&self, service: &str, app: &str) -> Result<servarr::Arr, String> {
        let ip = self
            .container_ip(service)
            .ok_or_else(|| format!("{service} is not running"))?;
        let port = app_port(app).ok_or("unknown app")?;
        let key = self.secret(&format!("{service}.api_key"), false)?;
        Ok(servarr::Arr::new(&ip, port, app, key))
    }

    fn service_for_app(&self, app: &str) -> Option<String> {
        self.package
            .services
            .iter()
            .find(|s| s.app == app)
            .map(|s| s.name.clone())
    }

    /// Path inside the containers of a package folder role (the data root is /data).
    fn container_path(&self, role: &str) -> Option<String> {
        self.package
            .folders
            .iter()
            .find(|f| f.role == role)
            .map(|f| format!("/data/{}", f.default.trim_end_matches('/')))
    }

    pub(crate) fn root_role(app: &str) -> &'static str {
        if app == "sonarr" {
            "media.tv"
        } else {
            "media.movies"
        }
    }

    fn dl_wanted(&self, app: &str) -> Result<Vec<(&'static str, serde_json::Value)>, String> {
        let host = self
            .service_for_app("qbittorrent")
            .ok_or("no qbittorrent service")?;
        let (cat_field, cat) = if app == "sonarr" {
            ("tvCategory", "tv")
        } else {
            ("movieCategory", "movies")
        };
        Ok(vec![
            ("host", json!(host)),
            ("port", json!(8080)),
            ("username", json!("admin")),
            (cat_field, json!(cat)),
            ("enable", json!(true)),
        ])
    }

    fn app_wanted(
        &self,
        target_app: &str,
    ) -> Result<Vec<(&'static str, serde_json::Value)>, String> {
        let target = self
            .service_for_app(target_app)
            .ok_or("target service missing")?;
        let prowlarr = self
            .service_for_app("prowlarr")
            .ok_or("no prowlarr service")?;
        let port = app_port(target_app).ok_or("unknown app")?;
        Ok(vec![
            ("baseUrl", json!(format!("http://{target}:{port}"))),
            ("prowlarrUrl", json!(format!("http://{prowlarr}:9696"))),
            ("syncLevel", json!("fullSync")),
        ])
    }

    fn arr_check(
        &self,
        op: &'static Operation,
        known: &Known,
        service: &str,
        app: &str,
    ) -> Option<Result<Check, String>> {
        if !matches!(app, "sonarr" | "radarr" | "prowlarr") {
            return None;
        }
        let kind = op.id.split('.').nth(1)?;
        if !matches!(
            kind,
            "login" | "root_folder" | "download_client" | "application"
        ) {
            return None;
        }
        Some((|| {
            let arr = match self.arr(service, app) {
                Ok(a) => a,
                Err(e) => return Ok(Check::CannotCheck(e)),
            };
            let correct = |id: Option<String>, fp: String| Check::Correct {
                resource_id: id,
                fingerprint: fp,
            };
            match kind {
                "login" => {
                    let pw = self.admin_password(false)?;
                    Ok(if arr.login_enforced(&pw)? {
                        correct(None, "admin".into())
                    } else {
                        Check::Missing
                    })
                }
                "root_folder" => {
                    let path = self
                        .container_path(Self::root_role(app))
                        .ok_or("no media folder in the package")?;
                    let list = arr.list("rootfolder")?;
                    Ok(
                        match list.iter().find(|r| {
                            r["path"].as_str().map(|p| p.trim_end_matches('/'))
                                == Some(path.as_str())
                        }) {
                            Some(r) => correct(Some(r["id"].to_string()), path),
                            None => Check::Missing,
                        },
                    )
                }
                "download_client" => arr.check_download_client(known, &self.dl_wanted(app)?),
                _ => {
                    let target_app = op.id.rsplit('.').next().unwrap_or_default();
                    let wanted = self.app_wanted(target_app)?;
                    let list = arr.list("applications")?;
                    let item = match servarr::find(
                        &list,
                        known.resource_id.as_deref(),
                        &servarr::application_name(target_app),
                        servarr::app_name(target_app),
                    ) {
                        Err(e) => return Ok(Check::CannotCheck(e)),
                        Ok(None) => return Ok(Check::Missing),
                        Ok(Some(i)) => i,
                    };
                    let recorded = known.fingerprint.as_deref();
                    if let Some(changed) = servarr::compare(item, &wanted, recorded) {
                        return Ok(changed);
                    }
                    // The API key is masked: let Prowlarr test the connection.
                    Ok(match arr.test_saved("applications", item)? {
                        None => {
                            correct(Some(item["id"].to_string()), servarr::fingerprint(&wanted))
                        }
                        Some(why) => Check::Changed {
                            field: "connection test (API key or address)".into(),
                            current: why,
                            wanted: format!("Prowlarr reaches {target_app}"),
                            secret: false,
                            observed: Known::default(),
                        },
                    })
                }
            }
        })())
    }

    fn arr_apply(
        &self,
        op: &'static Operation,
        service: &str,
        app: &str,
    ) -> Option<Result<Apply, String>> {
        if !matches!(app, "sonarr" | "radarr" | "prowlarr") {
            return None;
        }
        let kind = op.id.split('.').nth(1)?;
        if !matches!(
            kind,
            "login" | "root_folder" | "download_client" | "application"
        ) {
            return None;
        }
        Some((|| {
            let arr = self.arr(service, app)?;
            match kind {
                "login" => arr.set_login(&self.admin_password(true)?)?,
                "root_folder" => {
                    let path = self
                        .container_path(Self::root_role(app))
                        .ok_or("no media folder in the package")?;
                    arr.send("POST", "rootfolder", &json!({ "path": path }))?;
                }
                "download_client" => {
                    let mut item = arr.schema_item("downloadclient", "QBittorrent")?;
                    servarr::configure_download_client(
                        &mut item,
                        &self.dl_wanted(app)?,
                        &self.admin_password(false)?,
                    )?;
                    item["name"] = json!(servarr::DL_CLIENT_NAME);
                    arr.send("POST", "downloadclient", &item)?;
                }
                _ => {
                    let target_app = op.id.rsplit('.').next().unwrap_or_default();
                    let target = self
                        .service_for_app(target_app)
                        .ok_or("target service missing")?;
                    let mut item =
                        arr.schema_item("applications", servarr::app_name(target_app))?;
                    for (k, v) in self.app_wanted(target_app)? {
                        if k == "syncLevel" {
                            item["syncLevel"] = v;
                        } else {
                            servarr::set_field(&mut item, k, v)?;
                        }
                    }
                    let key = self.secret(&format!("{target}.api_key"), false)?;
                    servarr::set_field(&mut item, "apiKey", json!(key))?;
                    item["name"] = json!(servarr::application_name(target_app));
                    arr.send("POST", "applications", &item)?;
                }
            }
            Ok(Apply::Ok)
        })())
    }
}

/// What is remembered of the languages between looks. It is to be kept also when a look fails.
#[derive(Default)]
pub struct Memory {
    /// By app, as `waiting`.
    pub heard: BTreeMap<String, listening::Heard>,
    pub waiting: BTreeMap<String, waiting::Waiting>,
    pub told: subtitles::Told,
    /// What the panel says of each title, by app. An app that fails keeps what it had.
    pub shown: BTreeMap<String, Vec<shown::Title>>,
    /// As `shown::Shown`: both keep what they had when an app does not answer.
    pub nowhere: bool,
    pub out_of_subtitles: bool,
}

/// Listening to what is downloaded (spec: your-language, R11 to R16).
impl ServerRunner {
    /// One look at Radarr and at Sonarr.
    pub fn listen(
        &self,
        memory: &mut Memory,
        home: Option<languages::Language>,
        now: &waiting::Now,
        save: &mut dyn FnMut(&str, &waiting::Waiting) -> Result<(), String>,
    ) -> Result<listening::Looked, String> {
        let (uid, gid) = odiseus_ids().ok_or("the odiseus user does not exist")?;
        let mut all = listening::Looked::default();
        let Memory {
            heard,
            waiting,
            told,
            shown,
            nowhere,
            out_of_subtitles,
        } = memory;
        // Profiles changed for a search go back before anything reads them, and even when
        // qBittorrent does not answer.
        for (app, name) in [
            (languages::App::Radarr, "radarr"),
            (languages::App::Sonarr, "sonarr"),
        ] {
            let Some(service) = self.service_for_app(name) else {
                continue;
            };
            let waiting = waiting.entry(name.to_owned()).or_default();
            if waiting.swapped.is_empty() {
                continue;
            }
            let mut save = |w: &waiting::Waiting| save(name, w);
            let restored = self
                .arr(&service, name)
                .and_then(|arr| waiting::restore(app, &arr, waiting, &mut save));
            match restored {
                Ok(problems) => all.problems.extend(problems),
                Err(e) => all.problems.push(format!("{name}: {e}")),
            }
        }
        let client = self
            .service_for_app("qbittorrent")
            .ok_or("no qbittorrent service")?;
        let client = qbit::Client::login(
            &format!("http://{}:8080", self.ip(&client)?),
            &self.admin_password(false)?,
        )?;
        let before: BTreeSet<(subtitles::Kind, i64)> = shown
            .values()
            .flatten()
            .filter(|t| t.without_subtitles)
            .map(|t| (shown::kind_of(&t.app), t.id))
            .collect();
        let mut subtitled = BTreeMap::new();
        for (app, name) in [
            (languages::App::Radarr, "radarr"),
            (languages::App::Sonarr, "sonarr"),
        ] {
            let Some(service) = self.service_for_app(name) else {
                continue;
            };
            if self.off.contains(name) {
                continue;
            }
            let probe = listening::InContainer {
                container: compose::container(&service),
                app,
                user: format!("{uid}:{gid}"),
            };
            let heard = heard.entry(name.to_owned()).or_default();
            let waiting = waiting.entry(name.to_owned()).or_default();
            let mut save = |w: &waiting::Waiting| save(name, w);
            let looked = self.arr(&service, name).and_then(|arr| {
                let looked = listening::look(app, &arr, &client, &probe, heard, now.text)?;
                all.refused.extend(looked.refused);
                all.gave_up.extend(looked.gave_up);
                all.problems.extend(looked.problems);
                let looked = waiting::look(app, &arr, heard, waiting, now, &mut save)?;
                all.problems.extend(looked.problems);
                let kind = match app {
                    languages::App::Radarr => subtitles::Kind::Movie,
                    languages::App::Sonarr => subtitles::Kind::Series,
                };
                subtitled.extend(subtitles::titles(kind, &arr, home)?);
                shown.insert(name.to_owned(), shown::titles(app, &arr, heard, waiting)?);
                Ok(())
            });
            // One app that does not answer does not stop the other.
            if let Err(e) = looked {
                all.problems.push(format!("{name}: {e}"));
            }
        }
        if let Err(e) = self.subtitles(&subtitled, told) {
            all.problems.push(format!("bazarr: {e}"));
        }
        let without = self.without_subtitles().unwrap_or_else(|e| {
            all.problems.push(format!("bazarr: {e}"));
            // As it was known before.
            before
        });
        for titles in shown.values_mut() {
            shown::finish(titles, &without);
        }
        match self.nowhere_to_search() {
            Ok(none) => *nowhere = none,
            Err(e) => all.problems.push(e),
        }
        match self.out_of_subtitles() {
            Ok(out) => *out_of_subtitles = out,
            Err(e) => all.problems.push(format!("bazarr: {e}")),
        }
        Ok(all)
    }

    /// Tells Bazarr which titles want subtitles, and with which account.
    fn subtitles(
        &self,
        wanted: &BTreeMap<(subtitles::Kind, i64), languages::Language>,
        told: &mut subtitles::Told,
    ) -> Result<(), String> {
        let Some(service) = self.service_for_app("bazarr") else {
            return Ok(());
        };
        if wanted.is_empty() || self.off.contains("bazarr") {
            return Ok(());
        }
        // Without an account only what comes inside the files is used (R22).
        let (user, password) = self.opensubtitles();
        let account = match (&user, &password) {
            (Ok(user), Ok(password)) => Some(subtitles::Account { user, password }),
            _ => None,
        };
        subtitles::look(&self.bazarr(&service)?, wanted, account.as_ref(), told)
    }

    fn without_subtitles(&self) -> Result<BTreeSet<(subtitles::Kind, i64)>, String> {
        match self.service_for_app("bazarr") {
            Some(service) if !self.off.contains("bazarr") => {
                shown::without_subtitles(&self.bazarr(&service)?)
            }
            _ => Ok(BTreeSet::new()),
        }
    }

    /// Whether neither Radarr nor Sonarr has a site to search in (R31).
    pub fn nowhere_to_search(&self) -> Result<bool, String> {
        for name in ["radarr", "sonarr"] {
            let Some(service) = self.service_for_app(name) else {
                continue;
            };
            if self.off.contains(name) {
                continue;
            }
            let none = self
                .arr(&service, name)
                .and_then(|arr| shown::nowhere(&arr));
            if !none.map_err(|e| format!("{name}: {e}"))? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn out_of_subtitles(&self) -> Result<bool, String> {
        match self.service_for_app("bazarr") {
            Some(service) if !self.off.contains("bazarr") => {
                subtitles::out_for_today(&self.bazarr(&service)?)
            }
            _ => Ok(false),
        }
    }

    fn opensubtitles(&self) -> (Result<String, String>, Result<String, String>) {
        (
            self.secret(subtitles::SECRETS[0], false),
            self.secret(subtitles::SECRETS[1], false),
        )
    }

    /// What is known of the account of the home.
    pub fn account_state(&self, told: &subtitles::Told) -> subtitles::State {
        match self.opensubtitles() {
            (Ok(user), Ok(password)) => told.state(Some(&subtitles::Account {
                user: &user,
                password: &password,
            })),
            _ => subtitles::State::None,
        }
    }
}

/// The language the home chose (spec: your-language, R1 to R4).
impl ServerRunner {
    /// Writes the profiles of the choice in Radarr and Sonarr and makes Seerr ask with the
    /// chosen one. Repeating it carries on. `choice.records` is to be kept also when this fails.
    pub fn choose_language(&self, choice: &mut choice::Choice) -> Result<(), String> {
        let language = choice.language().ok_or("no language chosen")?;
        let mut apps = Vec::new();
        for (app, name) in [
            (languages::App::Radarr, "radarr"),
            (languages::App::Sonarr, "sonarr"),
        ] {
            let service = self
                .service_for_app(name)
                .ok_or_else(|| format!("films and series are not installed: no {name}"))?;
            apps.push((app, name, self.arr(&service, name)?, service));
        }
        let mut wanted = vec![language];
        if language != languages::Language::AsFilmed {
            wanted.push(languages::Language::AsFilmed);
        }
        choice.changed_by_others.clear();
        let mut profiles = Vec::new();
        for (app, name, arr, service) in &apps {
            for (n, one) in wanted.iter().enumerate() {
                let records = choice.records.entry((*name).to_owned()).or_default();
                let written = languages::write(arr, *app, *one, records)
                    .map_err(|e| format!("{name}: {e}"))?;
                for changed in written.changed_by_others {
                    choice.changed_by_others.push(format!("{name}: {changed}"));
                }
                if n == 0 {
                    profiles.push((*name, service.clone(), written.profile));
                }
            }
        }
        // A format that both profiles share is said once.
        choice.changed_by_others.sort();
        choice.changed_by_others.dedup();
        let seerr = self
            .service_for_app("seerr")
            .ok_or("films and series are not installed: no seerr")?;
        let seerr = self.seerr(&seerr)?;
        if !seerr.login(&self.admin_password(false)?, None)? {
            return Err("Seerr refused the Jellyfin admin login".into());
        }
        for (name, service, profile) in profiles {
            let kept = choice::default_profile(
                &seerr,
                name,
                &service,
                profile,
                language.profile_name(),
                &mut choice.asked,
            )
            .map_err(|e| format!("seerr: {e}"))?;
            choice.changed_by_others.extend(kept);
        }
        Ok(())
    }
}

/// Bazarr, Jellyfin and Seerr: installer part B2.
impl ServerRunner {
    fn ip(&self, service: &str) -> Result<String, String> {
        self.container_ip(service)
            .ok_or_else(|| format!("{service} is not running"))
    }

    fn bazarr(&self, service: &str) -> Result<media::Bazarr, String> {
        let yaml = fs::read_to_string(
            self.base
                .app_config(service)
                .join("config")
                .join("config.yaml"),
        )
        .map_err(|e| format!("cannot read Bazarr's config: {e}"))?;
        let key = media::bazarr_key(&yaml).ok_or("Bazarr has not made its API key yet")?;
        Ok(media::Bazarr::new(&self.ip(service)?, key))
    }

    fn seerr(&self, service: &str) -> Result<media::Seerr, String> {
        Ok(media::Seerr::new(&self.ip(service)?))
    }

    fn jellyfin_service(&self) -> Result<String, String> {
        self.service_for_app("jellyfin")
            .ok_or_else(|| "no jellyfin service".into())
    }

    /// Library name, Jellyfin kind and path inside the container for each media role.
    fn jf_libraries(&self) -> Vec<(&'static str, &'static str, String)> {
        let mut v = Vec::new();
        if let Some(p) = self.container_path("media.movies") {
            v.push(("Movies", "movies", p));
        }
        if let Some(p) = self.container_path("media.tv") {
            v.push(("Shows", "tvshows", p));
        }
        v
    }

    fn media_check(
        &self,
        op: &'static Operation,
        known: &Known,
        service: &str,
        app: &str,
    ) -> Option<Result<Check, String>> {
        if !matches!(
            app,
            "bazarr"
                | "jellyfin"
                | "seerr"
                | "immich"
                | "opencloud"
                | "navidrome"
                | "audiobookshelf"
                | "mealie"
        ) {
            return None;
        }
        let rest: Vec<&str> = op.id.split('.').skip(1).collect();
        let correct = |fp: String| Check::Correct {
            resource_id: None,
            fingerprint: fp,
        };
        let unavailable = |e: String| Ok(Check::CannotCheck(e));
        let r = match (app, rest.as_slice()) {
            ("bazarr", ["login"]) => (|| {
                let b = match self.bazarr(service) {
                    Ok(b) => b,
                    Err(e) => return unavailable(e),
                };
                let s = b.settings()?;
                let pw = self.admin_password(false)?;
                Ok(
                    if s["auth"]["type"] == "form"
                        && b.refuses_anonymous()?
                        && b.login_works(&pw)?
                    {
                        correct("form".into())
                    } else {
                        Check::Missing
                    },
                )
            })(),
            ("bazarr", ["connect", target]) => (|| {
                let b = match self.bazarr(service) {
                    Ok(b) => b,
                    Err(e) => return unavailable(e),
                };
                let tsvc = self.service_for_app(target).ok_or("target missing")?;
                let s = b.settings()?;
                let use_key = format!("use_{target}");
                if s["general"][&use_key] != json!(true) {
                    return Ok(Check::Missing);
                }
                let key = self.secret(&format!("{tsvc}.api_key"), false)?;
                let port = app_port(target).ok_or("unknown app")?;
                let t = &s[*target];
                for (field, want) in [
                    ("ip", json!(tsvc)),
                    ("port", json!(port)),
                    ("apikey", json!(key)),
                ] {
                    if t[field] != want {
                        return Ok(Check::Changed {
                            field: format!("{target}.{field}"),
                            current: t[field].to_string(),
                            wanted: want.to_string(),
                            secret: field == "apikey",
                            observed: Known::default(),
                        });
                    }
                }
                let st = b.status()?;
                Ok(
                    if st["data"][format!("{target}_version")]
                        .as_str()
                        .is_some_and(|v| !v.is_empty())
                    {
                        correct(format!("{target}={tsvc}:{port}"))
                    } else {
                        Check::Changed {
                            field: format!("{target} connection"),
                            current: "Bazarr cannot reach it".into(),
                            wanted: format!("Bazarr sees {target}'s version"),
                            secret: false,
                            observed: Known::default(),
                        }
                    },
                )
            })(),
            ("jellyfin", ["first_run"]) => (|| {
                let j = match self.ip(service) {
                    Ok(ip) => media::Jellyfin::new(&ip),
                    Err(e) => return unavailable(e),
                };
                Ok(if j.wizard_done()? {
                    correct("wizard".into())
                } else {
                    Check::Missing
                })
            })(),
            ("jellyfin", ["ready"]) => (|| {
                let Ok(ip) = self.ip(service) else {
                    return Ok(Check::Missing);
                };
                let pw = self.admin_password(false)?;
                let j = media::Jellyfin::new(&ip);
                Ok(match j.token(&pw) {
                    // Ready means: admin logs in, is an administrator, anonymous is refused.
                    Ok(Some(t)) if j.admin_only(&t).unwrap_or(false) => correct("ready".into()),
                    _ => Check::Missing,
                })
            })(),
            ("immich", ["first_run"]) => (|| {
                let i = match self.ip(service) {
                    Ok(ip) => media::Immich::new(&ip),
                    Err(e) => return unavailable(e),
                };
                Ok(match i.has_admin()? {
                    true => correct("admin".into()),
                    false => Check::Missing,
                })
            })(),
            ("immich", ["ready"]) => (|| {
                let Ok(ip) = self.ip(service) else {
                    return Ok(Check::Missing);
                };
                let pw = self.admin_password(false)?;
                Ok(match media::Immich::new(&ip).admin_enters(&pw) {
                    Ok(true) => correct("ready".into()),
                    _ => Check::Missing,
                })
            })(),
            ("opencloud", ["ready"]) => (|| {
                let Ok(ip) = self.ip(service) else {
                    return Ok(Check::Missing);
                };
                let pw = self.admin_password(false)?;
                let o = media::OpenCloud::new(&ip, &self.name_of(service));
                // Once it was right, its password is of whoever changes it there.
                let before = known.fingerprint.is_some();
                Ok(
                    match o.is_ready() && (before || o.admin_enters(&pw) == Ok(true)) {
                        true => correct("ready".into()),
                        false => Check::Missing,
                    },
                )
            })(),
            (_, ["first_run"]) if own_login(app) => (|| {
                let ip = match self.ip(service) {
                    Ok(ip) => ip,
                    Err(e) => return unavailable(e),
                };
                Ok(match first_account(app, &ip)?.has_admin()? {
                    true => correct("admin".into()),
                    false => Check::Missing,
                })
            })(),
            (_, ["ready"]) if own_login(app) => (|| {
                let Ok(ip) = self.ip(service) else {
                    return Ok(Check::Missing);
                };
                let account = first_account(app, &ip)?;
                // Once it was right, its password is of whoever changes it there.
                let before = known.fingerprint.is_some();
                let pw = self.admin_password(false)?;
                Ok(
                    match account.has_admin() == Ok(true)
                        && (before || account.admin_enters(&pw) == Ok(true))
                    {
                        true => correct("ready".into()),
                        false => Check::Missing,
                    },
                )
            })(),
            ("audiobookshelf", ["library", which]) => (|| {
                let a = media::Audiobookshelf::new(&self.ip(service)?);
                let Some(token) = a.token(&self.admin_password(false)?)? else {
                    // Once it was made, the password is of whoever changes it there. Before,
                    // applying it says what to do.
                    return Ok(match &known.fingerprint {
                        Some(made) => correct(made.clone()),
                        None => Check::Missing,
                    });
                };
                let (name, _, path) = shelf(which).ok_or("no such library")?;
                let libraries = a.libraries(&token)?;
                if libraries.iter().any(|(_, f)| f.iter().any(|f| f == path)) {
                    return Ok(correct(format!("{name}={path}")));
                }
                Ok(match libraries.into_iter().find(|(n, _)| n == name) {
                    None => Check::Missing,
                    Some((_, folders)) => Check::Changed {
                        field: format!("folder of library {name}"),
                        current: folders.join(", "),
                        wanted: path.into(),
                        secret: false,
                        observed: Known::default(),
                    },
                })
            })(),
            ("jellyfin", ["library", which]) => (|| {
                let j = media::Jellyfin::new(&self.ip(service)?);
                let pw = self.admin_password(false)?;
                let Some(token) = j.token(&pw)? else {
                    return unavailable("the Jellyfin admin password is refused".into());
                };
                let want = self
                    .jf_libraries()
                    .into_iter()
                    .find(|(_, kind, _)| (*which == "movies") == (*kind == "movies"))
                    .ok_or("no such media folder")?;
                let libs = j.libraries(&token)?;
                let named: Vec<&Value> = libs.iter().filter(|l| l["Name"] == want.0).collect();
                let lib = match named.as_slice() {
                    [] => return Ok(Check::Missing),
                    [l] => *l,
                    _ => {
                        return Ok(Check::CannotCheck(format!(
                            "there are {} Jellyfin libraries named {}",
                            named.len(),
                            want.0
                        )));
                    }
                };
                if lib["CollectionType"] != json!(want.1) {
                    return Ok(Check::Changed {
                        field: format!("type of library {}", want.0),
                        current: lib["CollectionType"].to_string(),
                        wanted: want.1.to_string(),
                        secret: false,
                        observed: Known::default(),
                    });
                }
                let paths: Vec<&str> = lib["Locations"]
                    .as_array()
                    .map(|a| a.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                Ok(if paths.iter().any(|p| p.trim_end_matches('/') == want.2) {
                    correct(format!("{}={}", want.0, want.2))
                } else {
                    Check::Changed {
                        field: format!("path of library {}", want.0),
                        current: paths.join(", "),
                        wanted: want.2,
                        secret: false,
                        observed: Known::default(),
                    }
                })
            })(),
            ("seerr", rest)
                if !rest.is_empty()
                    && rest[0] != "folders"
                    && rest[0] != "start"
                    && rest[0] != "ready" =>
            {
                (|| {
                    let s = match self.seerr(service) {
                        Ok(s) => s,
                        Err(e) => return unavailable(e),
                    };
                    let pw = self.admin_password(false)?;
                    match rest {
                        ["initialize"] => Ok(if s.public()?["initialized"] == json!(true) {
                            correct("initialized".into())
                        } else {
                            Check::Missing
                        }),
                        ["connect", "jellyfin"] => {
                            if !s.login(&pw, None)? {
                                return Ok(Check::Missing);
                            }
                            let jf = self.jellyfin_service()?;
                            let st = s.get("settings/jellyfin")?;
                            Ok(if st["ip"] == json!(jf) && st["port"] == json!(8096) {
                                correct(format!("{jf}:8096"))
                            } else {
                                Check::Changed {
                                    field: "Jellyfin server in Seerr".into(),
                                    current: format!("{}:{}", st["ip"], st["port"]),
                                    wanted: format!("{jf}:8096"),
                                    secret: false,
                                    observed: Known::default(),
                                }
                            })
                        }
                        ["libraries"] => {
                            if !s.login(&pw, None)? {
                                return unavailable("Seerr refuses the Jellyfin admin".into());
                            }
                            let libs = s.get("settings/jellyfin/library")?;
                            let libs = libs.as_array().cloned().unwrap_or_default();
                            // Every library Odiseus made in Jellyfin must be there and enabled.
                            let wanted: Vec<&str> =
                                self.jf_libraries().iter().map(|(n, _, _)| *n).collect();
                            let all = wanted.iter().all(|n| {
                                libs.iter()
                                    .any(|l| l["name"] == json!(n) && l["enabled"] == json!(true))
                            });
                            Ok(if all {
                                correct(wanted.join(","))
                            } else {
                                Check::Missing
                            })
                        }
                        ["connect", target] => {
                            if !s.login(&pw, None)? {
                                return unavailable("Seerr refuses the Jellyfin admin".into());
                            }
                            let tsvc = self.service_for_app(target).ok_or("target missing")?;
                            let list = s.get(&format!("settings/{target}"))?;
                            let list = list.as_array().cloned().unwrap_or_default();
                            let Some(item) = list.iter().find(|x| x["name"] == json!(tsvc)) else {
                                return Ok(Check::Missing);
                            };
                            let key = self.secret(&format!("{tsvc}.api_key"), false)?;
                            let port = app_port(target).ok_or("unknown app")?;
                            let dir = self
                                .container_path(Self::root_role(target))
                                .ok_or("no media folder")?;
                            for (field, want) in [
                                ("hostname", json!(tsvc)),
                                ("port", json!(port)),
                                ("apiKey", json!(key)),
                                ("activeDirectory", json!(dir)),
                                ("useSsl", json!(false)),
                                ("isDefault", json!(true)),
                                ("is4k", json!(false)),
                            ] {
                                if item[field] != want {
                                    return Ok(Check::Changed {
                                        field: format!("{target} in Seerr: {field}"),
                                        current: item[field].to_string(),
                                        wanted: want.to_string(),
                                        secret: field == "apiKey",
                                        observed: Known::default(),
                                    });
                                }
                            }
                            // Ask Seerr to test the connection.
                            let test = s.send(
                                "POST",
                                &format!("settings/{target}/test"),
                                Some(json!({"hostname": tsvc, "port": port, "apiKey": key,
                                            "useSsl": false, "baseUrl": ""})),
                            );
                            if let Err(e) = test {
                                return Ok(Check::Changed {
                                    field: format!("{target} connection test in Seerr"),
                                    current: e,
                                    wanted: format!("Seerr reaches {target}"),
                                    secret: false,
                                    observed: Known::default(),
                                });
                            }
                            // The app itself is asked for its profiles: Seerr answers with
                            // those it remembers, without one that was just created.
                            let profiles = self.arr(&tsvc, target)?.get("qualityprofile")?;
                            let profiles = profiles.as_array().ok_or("no list of profiles")?;
                            if !profiles.iter().any(|p| p["id"] == item["activeProfileId"]) {
                                return Ok(Check::Changed {
                                    field: format!("{target} in Seerr: activeProfileId"),
                                    current: item["activeProfileId"].to_string(),
                                    wanted: "a quality profile that exists".into(),
                                    secret: false,
                                    observed: Known::default(),
                                });
                            }
                            Ok(correct(format!("{tsvc}:{port}")))
                        }
                        _ => Ok(Check::CannotCheck(format!("unknown operation {}", op.id))),
                    }
                })()
            }
            _ => return None,
        };
        Some(r)
    }

    fn media_apply(
        &self,
        op: &'static Operation,
        service: &str,
        app: &str,
    ) -> Option<Result<Apply, String>> {
        if !matches!(
            app,
            "bazarr"
                | "jellyfin"
                | "seerr"
                | "immich"
                | "opencloud"
                | "navidrome"
                | "audiobookshelf"
                | "mealie"
        ) {
            return None;
        }
        let rest: Vec<&str> = op.id.split('.').skip(1).collect();
        let r = match (app, rest.as_slice()) {
            ("bazarr", ["login"]) => (|| {
                let b = self.bazarr(service)?;
                // Bazarr generated its own key: keep a copy like every other secret.
                let yaml = fs::read_to_string(
                    self.base
                        .app_config(service)
                        .join("config")
                        .join("config.yaml"),
                )
                .map_err(|e| e.to_string())?;
                if let Some(k) = media::bazarr_key(&yaml) {
                    self.secrets
                        .record_generated(&format!("{service}.api_key"), &k)
                        .map_err(|e| e.to_string())?;
                }
                let pw = self.admin_password(true)?;
                b.save(&[
                    ("settings-auth-type", "form"),
                    ("settings-auth-username", "admin"),
                    ("settings-auth-password", &pw),
                ])?;
                Ok(Apply::Ok)
            })(),
            ("bazarr", ["connect", target]) => (|| {
                let b = self.bazarr(service)?;
                let tsvc = self.service_for_app(target).ok_or("target missing")?;
                let key = self.secret(&format!("{tsvc}.api_key"), false)?;
                let port = app_port(target).ok_or("unknown app")?.to_string();
                let use_key = format!("settings-general-use_{target}");
                let ip_key = format!("settings-{target}-ip");
                let port_key = format!("settings-{target}-port");
                let api_key = format!("settings-{target}-apikey");
                b.save(&[
                    (use_key.as_str(), "true"),
                    (ip_key.as_str(), tsvc.as_str()),
                    (port_key.as_str(), port.as_str()),
                    (api_key.as_str(), key.as_str()),
                ])?;
                Ok(Apply::Ok)
            })(),
            ("jellyfin", ["first_run"]) => (|| {
                media::Jellyfin::new(&self.ip(service)?).run_wizard(&self.admin_password(true)?)?;
                Ok(Apply::Ok)
            })(),
            ("jellyfin", ["ready"]) => Ok(Apply::Ok),
            (_, ["first_run"]) if own_login(app) => (|| {
                let pw = self.admin_password(true)?;
                first_account(app, &self.ip(service)?)?.make_admin(&pw)?;
                Ok(Apply::Ok)
            })(),
            (_, ["ready"]) if own_login(app) => (|| {
                let pw = self.admin_password(false)?;
                let ip = self.ip(service);
                let refused = ip.is_ok_and(|ip| {
                    first_account(app, &ip).is_ok_and(|a| a.admin_enters(&pw) == Ok(false))
                });
                if refused {
                    return Ok(Apply::Refused(format!(
                        "{service} does not accept the login of Odiseus: somebody made its first account or changed the password. Put back the one that `sudo odiseus password` shows, or keep yours: sudo odiseus manual {app}.ready on, and then the same command again"
                    )));
                }
                Ok(Apply::Ok)
            })(),
            ("audiobookshelf", ["library", which]) => (|| {
                let a = media::Audiobookshelf::new(&self.ip(service)?);
                let Some(token) = a.token(&self.admin_password(false)?)? else {
                    return Ok(Apply::Refused(format!(
                        "{service} does not accept the login of Odiseus: somebody changed the password. Put back the one that `sudo odiseus password` shows, or make the libraries yourself: sudo odiseus manual {} on, and then the same command again",
                        op.id
                    )));
                };
                let (name, kind, path) = shelf(which).ok_or("no such library")?;
                a.add_library(&token, name, kind, path)?;
                Ok(Apply::Ok)
            })(),
            ("immich", ["first_run"]) => (|| {
                media::Immich::new(&self.ip(service)?).make_admin(&self.admin_password(true)?)?;
                Ok(Apply::Ok)
            })(),
            ("immich", ["ready"]) => (|| {
                let pw = self.admin_password(false)?;
                // It answers, and says no: waiting would not change that.
                let ip = self.ip(service);
                if ip.is_ok_and(|ip| media::Immich::new(&ip).admin_enters(&pw) == Ok(false)) {
                    return Ok(Apply::Refused(
                        "Immich does not accept the login of Odiseus: somebody made its first account or changed the password. Put back the one that `sudo odiseus password` shows. If it was installed already, you can keep yours: sudo odiseus manual immich.ready on, and then the same command again".into(),
                    ));
                }
                Ok(Apply::Ok)
            })(),
            ("opencloud", ["ready"]) => (|| {
                let pw = self.admin_password(false)?;
                let name = self.name_of(service);
                let ip = self.ip(service);
                if ip.is_ok_and(|ip| {
                    let o = media::OpenCloud::new(&ip, &name);
                    o.is_ready() && o.admin_enters(&pw) == Ok(false)
                }) {
                    return Ok(Apply::Refused(
                        "OpenCloud does not accept the login of Odiseus: somebody changed the password of `admin`. Put back the one that `sudo odiseus password` shows, or keep yours: sudo odiseus manual opencloud.ready on, and then the same command again".into(),
                    ));
                }
                Ok(Apply::Ok)
            })(),
            ("jellyfin", ["library", which]) => (|| {
                let j = media::Jellyfin::new(&self.ip(service)?);
                let token = j
                    .token(&self.admin_password(false)?)?
                    .ok_or("the Jellyfin admin password is refused")?;
                let (name, kind, path) = self
                    .jf_libraries()
                    .into_iter()
                    .find(|(_, kind, _)| (*which == "movies") == (*kind == "movies"))
                    .ok_or("no such media folder")?;
                j.add_library(&token, name, kind, &path)?;
                Ok(Apply::Ok)
            })(),
            ("seerr", ["connect", "jellyfin"]) => (|| {
                let s = self.seerr(service)?;
                let pw = self.admin_password(false)?;
                let jf = self.jellyfin_service()?;
                if !s.login(&pw, Some((&jf, 8096)))? && !s.login(&pw, None)? {
                    return Ok(Apply::Failed(
                        "Seerr refused the Jellyfin admin login".into(),
                    ));
                }
                Ok(Apply::Ok)
            })(),
            ("seerr", ["libraries"]) => (|| {
                let s = self.seerr(service)?;
                if !s.login(&self.admin_password(false)?, None)? {
                    return Ok(Apply::Failed(
                        "Seerr refused the Jellyfin admin login".into(),
                    ));
                }
                let libs = s.send("POST", "settings/jellyfin/library/sync", None)?;
                for l in libs.as_array().cloned().unwrap_or_default() {
                    if l["enabled"] != json!(true)
                        && let Some(id) = l["id"].as_str()
                    {
                        s.send(
                            "PUT",
                            &format!("settings/jellyfin/library/{id}"),
                            Some(json!({"enabled": true})),
                        )?;
                    }
                }
                Ok(Apply::Ok)
            })(),
            ("seerr", ["connect", target]) => (|| {
                let s = self.seerr(service)?;
                if !s.login(&self.admin_password(false)?, None)? {
                    return Ok(Apply::Failed(
                        "Seerr refused the Jellyfin admin login".into(),
                    ));
                }
                let tsvc = self.service_for_app(target).ok_or("target missing")?;
                let port = app_port(target).ok_or("unknown app")?;
                let key = self.secret(&format!("{tsvc}.api_key"), false)?;
                let dir = self
                    .container_path(Self::root_role(target))
                    .ok_or("no media folder")?;
                let arr = self.arr(&tsvc, target)?;
                let profile = arr
                    .list("qualityprofile")?
                    .into_iter()
                    .next()
                    .ok_or("no quality profile")?;
                let body = json!({
                    "name": tsvc, "hostname": tsvc, "port": port, "apiKey": key,
                    "useSsl": false, "baseUrl": "",
                    "activeProfileId": profile["id"], "activeProfileName": profile["name"],
                    "activeDirectory": dir, "is4k": false, "isDefault": true,
                    "syncEnabled": true, "preventSearch": false,
                    "minimumAvailability": "released", "enableSeasonFolders": true,
                    "seriesType": "standard", "animeSeriesType": "anime"
                });
                s.send("POST", &format!("settings/{target}"), Some(body))?;
                Ok(Apply::Ok)
            })(),
            ("seerr", ["initialize"]) => (|| {
                let s = self.seerr(service)?;
                if !s.login(&self.admin_password(false)?, None)? {
                    return Ok(Apply::Failed(
                        "Seerr refused the Jellyfin admin login".into(),
                    ));
                }
                s.send("POST", "settings/initialize", None)?;
                Ok(Apply::Ok)
            })(),
            _ => return None,
        };
        Some(r)
    }
}

impl Runner for ServerRunner {
    fn check(&self, op: &'static Operation, known: &Known) -> Check {
        let start = std::time::Instant::now();
        let c = self
            .check_inner(op, known)
            .unwrap_or_else(|e| Check::CannotCheck(self.secrets.redact(&e)));
        if std::env::var_os("ODISEUS_TRACE").is_some() {
            let what = match &c {
                Check::Correct { .. } => "correct",
                Check::Missing => "missing",
                Check::Incomplete => "incomplete",
                Check::Changed { .. } => "changed",
                Check::PlannedUpdate { .. } => "planned update",
                Check::CannotCheck(_) => "cannot check",
            };
            eprintln!("check {:<40} {what:<14} {:?}", op.id, start.elapsed());
        }
        c
    }

    fn apply(&self, op: &'static Operation) -> Apply {
        self.say(op);
        self.apply_inner(op, None)
            .unwrap_or_else(|e| Apply::Failed(self.secrets.redact(&e)))
    }

    fn complete(&self, op: &'static Operation) -> Apply {
        debug_assert_eq!(op.id, "host.compose_file");
        ensure_override(&self.base).unwrap_or_else(Apply::Failed)
    }

    fn only_runs(&self, op: &'static Operation) -> bool {
        matches!(
            op.id,
            "host.docker" | "host.caddy_start" | "host.caddy_ready"
        ) || op.id.ends_with(".start")
            || op.id.ends_with(".ready")
    }

    fn supports_overwrite(&self, op: &'static Operation) -> bool {
        matches!(
            op.id,
            "host.compose_file"
                | "host.caddy_config"
                | "sonarr.download_client.qbittorrent"
                | "radarr.download_client.qbittorrent"
        )
    }

    fn moves_forward(&self, op: &'static Operation) -> bool {
        matches!(
            op.id,
            "host.layout" | "host.compose_file" | "host.caddy_config" | "host.caddy_start"
        ) || op.id.ends_with(".start")
    }

    fn overwrite(&self, op: &'static Operation, observed: &Known) -> Apply {
        self.say(op);
        let result = (|| match op.id {
            // Only forward: `supports_overwrite` never offers it to a person.
            "host.layout" | "host.caddy_start" => self.apply_inner(op, None),
            id if id.ends_with(".start") => self.apply_inner(op, None),
            "host.compose_file" | "host.caddy_config" => self.apply_inner(op, Some(observed)),
            "sonarr.download_client.qbittorrent" | "radarr.download_client.qbittorrent" => {
                let (service, app) = self.service_of(op).ok_or("unknown service")?;
                self.arr(&service, &app)?.overwrite_download_client(
                    observed,
                    &self.dl_wanted(&app)?,
                    &self.admin_password(false)?,
                )
            }
            _ => Err(crate::engine::OVERWRITE_UNSUPPORTED.into()),
        })();
        result.unwrap_or_else(|e: String| Apply::Failed(self.secrets.redact(&e)))
    }

    fn timing(&self, op: &'static Operation) -> Option<Timing> {
        let base = Timing::default();
        if op.id == "host.docker" {
            Some(Timing {
                apply: secs(1200),
                ..base
            })
        } else if matches!(
            op.id,
            "jellyfin.first_run"
                | "immich.first_run"
                | "navidrome.first_run"
                | "audiobookshelf.first_run"
                | "mealie.first_run"
        ) {
            // Jellyfin answers 503 for minutes on its first start, and again after the wizard.
            Some(Timing {
                apply: secs(960),
                settle: secs(600),
                // It may have been started a moment ago.
                retry_for: secs(300),
                pause: secs(3),
                ..base
            })
        } else if op.id.ends_with(".start") || op.id == "host.caddy_start" {
            Some(Timing {
                apply: secs(960),
                ..base
            })
        } else if op.id.ends_with(".ready") || op.id == "host.caddy_ready" {
            // Bazarr's first start in the lab took several minutes.
            Some(Timing {
                settle: secs(900),
                pause: secs(3),
                ..base
            })
        } else {
            None
        }
    }
}

/// `compose.yaml` without the lines that name the env files of the apps.
fn without_env_files(compose: &str) -> String {
    compose
        .lines()
        .filter(|line| !line.starts_with("    env_file:"))
        .map(|line| format!("{line}\n"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn layout() -> (tempfile::TempDir, Layout) {
        let dir = tempfile::tempdir().unwrap();
        let mut l = Layout::standard(1000, 1000, "UTC");
        l.root = dir.path().to_owned();
        fs::create_dir_all(l.caddy_dir()).unwrap();
        (dir, l)
    }

    #[test]
    fn the_check_of_the_downloads_does_not_need_the_env_files() {
        let compose = "services:\n  sonarr:\n    env_file: [\"/s/sonarr.env\"]\n    image: \"x\"\n";
        assert_eq!(
            without_env_files(compose),
            "services:\n  sonarr:\n    image: \"x\"\n"
        );
    }

    #[test]
    fn folders_of_a_second_package_are_new_on_a_server_of_the_first_versions() {
        let text = crate::package::official("multimedia").unwrap();
        let mut package = crate::package::check(text).unwrap();
        package.folders.retain(|f| f.role != "media.movies");
        let l = Layout::standard(1, 1, "Etc/UTC");
        let movies = l.data_root.join("media/movies");
        let shows = l.data_root.join("media/tv");
        assert!(had_folder(Some("layout"), &movies));
        let print = known_folders(Some("layout"), &package, &l).unwrap();
        assert!(!had_folder(Some(&print), &movies));
        assert!(had_folder(Some(&print), &shows), "this one was removed");
        assert_eq!(known_folders(Some(&print), &package, &l), None);
        assert_eq!(known_folders(None, &package, &l), None);
    }

    #[test]
    fn missing_override_never_hides_drift_or_allows_a_blind_write() {
        let (_dir, l) = layout();
        let path = l.compose_file();
        let check = || check_compose(&l, "wanted", &Known::default()).unwrap();
        assert_eq!(check(), Check::Missing);
        fs::write(&path, "custom-secret").unwrap();
        let drift = check();
        assert!(!format!("{drift:?}").contains("custom-secret"));
        let Check::Changed { observed, .. } = drift else {
            panic!("expected drift");
        };
        let apply = apply_compose(&l, "wanted", None).unwrap();
        assert!(matches!(apply, Apply::Refused(_)));
        assert_eq!(fs::read_to_string(&path).unwrap(), "custom-secret");
        assert!(!l.override_file().exists());

        fs::write(&path, "edited again").unwrap();
        let apply = apply_compose(&l, "wanted", Some(&observed)).unwrap();
        assert!(matches!(apply, Apply::Refused(_)));
        assert_eq!(fs::read_to_string(&path).unwrap(), "edited again");
    }

    #[test]
    fn an_update_only_replaces_a_compose_file_it_knows() {
        let (_dir, l) = layout();
        let path = l.compose_file();
        let ours = ["old".to_owned(), "new".to_owned()];
        assert!(swap_file(&path, &ours, "new").is_err());
        fs::write(&path, "old").unwrap();
        swap_file(&path, &ours, "new").unwrap();
        swap_file(&path, &ours, "new").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        fs::write(&path, "mine").unwrap();
        assert!(swap_file(&path, &ours, "old").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "mine");
    }

    #[test]
    fn correct_compose_only_needs_the_missing_override() {
        let (_dir, l) = layout();
        let path = l.compose_file();
        fs::write(&path, "wanted").unwrap();
        let original = fs::metadata(&path).unwrap();
        let check = || check_compose(&l, "wanted", &Known::default()).unwrap();
        assert_eq!(check(), Check::Incomplete);
        ensure_override(&l).unwrap();
        assert!(matches!(check(), Check::Correct { .. }));
        fs::remove_file(l.override_file()).unwrap();
        assert_eq!(check(), Check::Incomplete);
        ensure_override(&l).unwrap();
        assert!(l.override_file().is_file());
        assert_eq!(fs::metadata(&path).unwrap().ino(), original.ino());
        fs::write(l.override_file(), "user settings").unwrap();
        let unrelated = path.with_extension("odiseus-tmp");
        fs::write(&unrelated, "user file").unwrap();
        fs::write(&path, "custom").unwrap();
        let Check::Changed { observed, .. } = check() else {
            panic!("expected drift");
        };
        let apply = apply_compose(&l, "wanted", Some(&observed)).unwrap();
        assert_eq!(apply, Apply::Ok);
        assert_eq!(fs::read_to_string(unrelated).unwrap(), "user file");
        let settings = fs::read_to_string(l.override_file()).unwrap();
        assert_eq!(settings, "user settings");
    }

    #[test]
    fn unreadable_configs_and_dangling_links_are_not_missing() {
        let (_dir, l) = layout();
        for path in [l.compose_file(), l.caddy_config()] {
            let check = || check_config(&path, "{}", &Known::default(), None);
            fs::write(&path, [0xff]).unwrap();
            assert!(check().is_err());
            assert!(create_config(&path, "{}").is_err());
            assert_eq!(fs::read(&path).unwrap(), [0xff]);
            fs::remove_file(&path).unwrap();
            symlink("missing", &path).unwrap();
            assert!(check().is_err());
            assert!(create_config(&path, "{}").is_err());
        }
    }

    #[test]
    fn a_cut_write_of_caddys_config_is_finished_and_an_edit_is_not_touched() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("caddy.json");
        let (old, wanted) = ("{\"a\":1}", "{\"b\":2}");
        fs::write(d.path().join("caddy.json.bak"), old).unwrap();
        let known = Known {
            resource_id: None,
            fingerprint: Some(compose::fingerprint(old)),
        };
        let running: Value = serde_json::from_str(old).unwrap();
        let check = |file: &str, active: &Value| {
            fs::write(&path, file).unwrap();
            check_config(&path, wanted, &known, Some(active)).unwrap()
        };
        // Not begun, emptied, half written, and written but not told to Caddy.
        for file in [old, "", "{\"b\"", wanted] {
            let c = check(file, &running);
            assert!(matches!(c, Check::PlannedUpdate { .. }), "{file}: {c:?}");
            let Check::PlannedUpdate { observed, .. } = c else {
                unreachable!()
            };
            let done = write_caddy_config(&path, wanted, Some(&running), Some(&observed));
            assert_eq!(done, Ok(Apply::Ok), "{file}");
            assert_eq!(fs::read_to_string(&path).unwrap(), wanted);
            let copy = fs::read_to_string(d.path().join("caddy.json.bak")).unwrap();
            assert_eq!(copy, old, "{file}");
        }
        // Somebody's work: in the file, or in what is running.
        let theirs = json!({"theirs": 1});
        for (file, active) in [
            ("{\"mine\":1}", &running),
            (old, &theirs),
            (wanted, &theirs),
        ] {
            let c = check(file, active);
            assert!(matches!(c, Check::Changed { .. }), "{file}: {c:?}");
        }
    }

    #[test]
    fn caddy_reload_sees_the_new_config_through_the_original_inode() {
        let (_dir, l) = layout();
        let path = l.caddy_config();
        create_config(&path, r#"{"old":true}"#).unwrap();
        let mounted = fs::File::open(&path).unwrap();
        let active = json!({"old": true});
        let check = check_config(&path, "{}", &Known::default(), Some(&active)).unwrap();
        let Check::Changed { observed, .. } = check else {
            panic!("expected drift");
        };
        let apply = write_caddy_config(&path, "{}", Some(&active), Some(&observed)).unwrap();
        assert_eq!(apply, Apply::Ok);
        assert_eq!(read_to_string(mounted).unwrap(), "{}");
        let backup = l.caddy_dir().join("caddy.json.bak");
        assert_eq!(fs::read_to_string(&backup).unwrap(), r#"{"old":true}"#);
        assert_eq!(fs::metadata(backup).unwrap().mode() & 0o777, 0o600);
        let check = check_config(&path, "{}", &Known::default(), Some(&active)).unwrap();
        assert!(matches!(check, Check::Changed { .. }));
    }

    #[test]
    fn failed_backup_leaves_caddy_intact_and_removes_the_temporary_file() {
        let (_dir, l) = layout();
        let path = l.caddy_config();
        fs::write(&path, "custom").unwrap();
        fs::create_dir(l.caddy_dir().join("caddy.json.bak")).unwrap();
        let check = check_config(&path, "{}", &Known::default(), None).unwrap();
        let Check::Changed { observed, .. } = check else {
            panic!("expected drift");
        };
        assert!(write_caddy_config(&path, "{}", None, Some(&observed)).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "custom");
        assert_eq!(fs::read_dir(l.caddy_dir()).unwrap().count(), 2);
    }

    #[test]
    fn caddy_consent_expires_if_live_routes_change_even_without_a_file() {
        let (_dir, l) = layout();
        let path = l.caddy_config();
        let active = json!({"old": true});
        let edited = json!({"new": true});
        for contents in [None, Some("custom")] {
            if let Some(text) = contents {
                fs::write(&path, text).unwrap();
            }
            let check = check_config(&path, "{}", &Known::default(), Some(&active)).unwrap();
            let Check::Changed { observed, .. } = check else {
                panic!("expected drift");
            };
            let apply = write_caddy_config(&path, "{}", Some(&edited), Some(&observed)).unwrap();
            assert!(matches!(apply, Apply::Refused(_)));
            match contents {
                Some(text) => assert_eq!(fs::read_to_string(&path).unwrap(), text),
                None => assert!(!path.try_exists().unwrap()),
            }
        }
    }

    #[test]
    fn a_stopped_container_or_one_without_network_does_not_run() {
        for (text, runs) in [
            ("true 1 img lab\n", true),
            ("true 2 img lab", true),
            ("true 0 img lab", false),
            ("false 1 img lab", false),
            ("false 0 img lab", false),
        ] {
            let got = container_from(text).unwrap();
            assert_eq!(got, (runs, "img".into(), "lab".into()), "{text}");
        }
        assert_eq!(
            container_from("false 1 img "),
            Some((false, "img".into(), String::new()))
        );
        assert_eq!(container_from(""), None);
    }

    #[test]
    fn failed_or_invalid_active_config_queries_are_errors() {
        for (status, stdout) in [(1, "{}"), (0, "not json"), (0, "null")] {
            let output = system::Output {
                status,
                stdout: stdout.into(),
                stderr: String::new(),
            };
            assert!(parse_active_config(&output).is_err());
        }
    }
}
