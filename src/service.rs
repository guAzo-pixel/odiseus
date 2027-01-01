//! The system service (spec: docs/specs/system-service.md): an API on a socket that only
//! root can open. It does no work itself. Each job is this same program, run apart by
//! systemd, so it goes on if the service stops or is replaced.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::backup::{RESTORE_PLACING, STOPPED_FOR_BACKUP};
use crate::panel::{self, NumberState, Panel};
use crate::{lock, package, saving, system};

pub const PROGRAM: &str = "/usr/local/bin/odiseus";
pub const SOCKET: &str = "/run/odiseus/odiseus.sock";
/// The key of a backup that the panel asked to bring back: in memory, for root, until it is read.
pub const KEY: &str = "/run/odiseus/restore.key";
/// The account of OpenSubtitles.com that the panel was given: in memory, for root, until it is read.
pub const ACCOUNT: &str = "/run/odiseus/account.json";
/// The file of a VPN that the panel was given: in memory, for root, until it is read.
pub const DOWNLOADS: &str = "/run/odiseus/vpn.conf";
/// Caddy sees this folder. The socket in it is the panel, with its login.
pub const PANEL_DIR: &str = "/run/odiseus-panel";
/// The devices that can enter the panel. Not in /srv/odiseus: they are of this name.
pub(crate) const PANEL_FILE: &str = "/var/lib/odiseus/panel.json";

/// Nobody who comes from outside opens `apps` any more, until it is chosen again. A server
/// without the panel's folder has given nobody anything.
pub fn forget_outside(apps: &[&str]) -> Result<(), String> {
    let chosen = Path::new(PANEL_FILE).with_file_name("outside.json");
    match apps.is_empty() {
        true => Ok(()),
        false => crate::door::forget_apps(&chosen, apps),
    }
}
/// Only records of what was run. What Odiseus knows about the server is in /srv/odiseus.
pub const JOBS: &str = "/var/lib/odiseus/jobs";
/// The place for local programs' units: a file or drop-in in /etc/systemd/system wins over it, so
/// a person's changes are never overwritten.
const UNITS_DIR: &str = "/usr/local/lib/systemd/system";
const UNITS: [(&str, &str); 4] = [
    (
        "odiseus-firewall.service",
        include_str!("odiseus-firewall.service"),
    ),
    ("odiseus.service", include_str!("odiseus.service")),
    ("odiseus-care.service", include_str!("odiseus-care.service")),
    ("odiseus-care.timer", include_str!("odiseus-care.timer")),
];
/// Only in a server installed with the stick, which has no other first console.
const SCREEN: (&str, &str) = (
    "odiseus-screen.service",
    include_str!("odiseus-screen.service"),
);
/// How often the service looks if it is time for a backup.
const FIRST_LOOK: Duration = Duration::from_secs(30);
const BACKUP_PAUSE: Duration = Duration::from_secs(5 * 60);
const BIN_PAUSE: Duration = Duration::from_secs(30 * 60);
const KEPT_JOBS: usize = 20;
const KEPT_LOOKS: usize = 4;
/// Of what was looked for or taken out of the copies.
const KEPT_BACK: usize = 4;
/// The copy of the package of this server.
const INSTALLED_PACKAGE: &str = "/srv/odiseus/state/package";
/// The code of a job whose program never ran, as shells say it.
const NOT_RUN: i32 = 127;
/// The end of a job's output that the API returns.
const OUTPUT_LIMIT: u64 = 256 * 1024;

/// What can be asked. Nothing else reaches the command line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase", deny_unknown_fields)]
pub enum Order {
    /// Installs, or repairs what is installed.
    Install {
        package: String,
        /// Another disk for the films and downloads. Only before there are apps.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        data_root: Option<String>,
        /// If what it keeps goes in the second copy.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        second_copy: Option<bool>,
    },
    /// Takes away a package. Its data stays.
    Remove {
        package: String,
    },
    /// What `Remove` would do. The output of the job is JSON.
    RemovePlan {
        package: String,
    },
    /// What was removed and what there is to delete of it. The output of the job is JSON.
    DataList {},
    /// A backup with the photos or files of a removed package too.
    CopyData {
        package: String,
    },
    /// Deletes for ever what is named, of a removed package.
    DeleteData {
        package: String,
        items: Vec<String>,
    },
    /// Several packages one after another, so that the page can be closed meanwhile.
    Prepare {
        packages: Vec<String>,
    },
    /// What `Install` would do. The output of the job is JSON.
    Plan {
        package: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        data_root: Option<String>,
    },
    /// `service` can be `all`.
    Update {
        service: String,
        package: String,
    },
    /// Ends an update that was cut, and nothing else.
    Finish {
        app: String,
        package: String,
    },
    /// Takes back an update that was cut.
    Rollback {
        app: String,
        package: String,
    },
    Stop {
        app: String,
    },
    Start {
        app: String,
    },
    Backup {
        folder: String,
    },
    /// Brings everything back on a server without apps. The key waits in `KEY`.
    Bring {
        file: String,
        /// The disk for the films. Without it, the one of the system.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        data_root: Option<String>,
    },
    /// The language of films and series.
    Language {
        language: String,
        /// Of the subtitles, for who watches things as they were filmed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subtitles: Option<String>,
    },
    /// Of one film or series: search it now, or leave it as it was filmed.
    LanguageTitle {
        app: String,
        id: i64,
        search: bool,
    },
    /// The account of OpenSubtitles.com that waits in `ACCOUNT`.
    LanguageAccount {},
    /// Puts the downloads behind the VPN whose file waits in `DOWNLOADS`.
    Protect {
        company: String,
        /// The open port that the company gave, where it is chosen on its page.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        port: Option<u16>,
    },
    /// The downloads go on without a VPN.
    Unprotected {},
    /// The downloads stop until it is chosen again how.
    StopDownloads {},
    /// Looks now where the downloads go out.
    CheckDownloads {},
    /// Adds the function of downloading a video, or takes it away.
    VideoAdd {},
    VideoRemove {},
    /// To the folder of the schedule.
    Save {},
    /// Starts the apps that a cut backup left stopped.
    Resume {},
    /// Backups are for this key from now on. It is the half that only encrypts.
    UseKey {
        recipient: String,
    },
    /// When backups are made by themselves, and in which disk.
    Every {
        every: saving::Every,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        disk: Option<String>,
    },
    /// Cuts the copy of the photos that is running.
    StopPhotos {},
    /// Finds what is in the copies and not here.
    Lost {},
    /// Takes one file or folder out of a copy, to be downloaded.
    Hand {
        copy: String,
        path: String,
        folder: bool,
    },
    /// The access from outside home.
    Outside {
        on: bool,
    },
    /// Doctor. The output of the job is JSON: `doctor::Report`.
    Doctor {},
    /// Starts and completes what is missing, with the package that is installed.
    Repair {},
    Restart {
        app: String,
    },
    /// Leaves an operation to the user, as somebody changed it.
    Keep {
        id: String,
    },
    /// Gives it back to Odiseus.
    Release {
        id: String,
    },
    /// Puts back what Odiseus had, over the change that was seen.
    Replace {
        id: String,
        seen: String,
    },
}

impl Order {
    /// It only looks, and only its last answer matters.
    pub fn only_looks(&self) -> bool {
        matches!(
            self,
            Order::Doctor {} | Order::Plan { .. } | Order::RemovePlan { .. } | Order::DataList {}
        )
    }

    /// It takes something out of the copies.
    fn takes_back(&self) -> bool {
        matches!(self, Order::Lost {} | Order::Hand { .. })
    }

    /// It may change how the server is, so the last look is old.
    pub fn touches_apps(&self) -> bool {
        !self.only_looks()
            && !self.takes_back()
            && !matches!(
                self,
                Order::UseKey { .. } | Order::Every { .. } | Order::StopPhotos {}
            )
    }

    /// The arguments of the same command in a terminal. Asking for it is the consent.
    pub fn args(&self) -> Result<Vec<String>, String> {
        let official = |name: &str| match package::official(name) {
            Some(_) => Ok(name.to_owned()),
            None => Err(format!("`{name}` is not an official package")),
        };
        let plain = |text: &str, more: &str| {
            let good = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || more.contains(c);
            !text.is_empty() && !text.starts_with('-') && text.chars().all(good)
        };
        let app = |name: &String| match plain(name, "-") {
            true => Ok(name.clone()),
            false => Err("that is not the name of an app".to_owned()),
        };
        let operation = |id: &String| match plain(id, "-_.") {
            true => Ok(id.clone()),
            false => Err("that is not an operation".to_owned()),
        };
        let repair = || {
            vec![
                "install".to_owned(),
                INSTALLED_PACKAGE.into(),
                "--yes".into(),
            ]
        };
        let args = match self {
            Order::Install {
                package,
                data_root,
                second_copy,
            } => {
                let mut args = vec!["install".into(), official(package)?, "--yes".into()];
                if let Some(disk) = data_root {
                    args.extend(["--data-root".into(), other_disk(disk)?]);
                }
                if let Some(keep) = second_copy {
                    let keep = if *keep { "yes" } else { "no" };
                    args.extend(["--second-copy".into(), keep.into()]);
                }
                args
            }
            Order::Plan { package, data_root } => {
                let mut args = vec!["install".into(), official(package)?, "--plan".into()];
                if let Some(disk) = data_root {
                    args.extend(["--data-root".into(), other_disk(disk)?]);
                }
                args
            }
            Order::Remove { package } => {
                vec!["remove".into(), official(package)?, "--yes".into()]
            }
            Order::RemovePlan { package } => {
                vec!["remove".into(), official(package)?, "--plan".into()]
            }
            Order::DataList {} => vec!["data".into(), "list".into(), "--json".into()],
            Order::CopyData { package } => {
                vec!["data".into(), "copy".into(), official(package)?]
            }
            Order::DeleteData { package, items } => {
                // Each one is a name that was listed: it is compared, never used as a path.
                if items.is_empty() || items.iter().any(|i| i.is_empty() || i.starts_with('-')) {
                    return Err("that is nothing to delete".into());
                }
                let mut args = vec!["data".into(), "delete".into(), official(package)?];
                args.extend(items.iter().cloned());
                args.push("--yes".into());
                args
            }
            Order::Prepare { packages } => {
                let mut args = vec!["prepare".to_owned()];
                for name in packages {
                    args.push(official(name)?);
                }
                args
            }
            Order::Finish { app: name, package } => vec![
                "update".into(),
                app(name)?,
                official(package)?,
                "--finish".into(),
                "--yes".into(),
            ],
            Order::Rollback { app: name, package } => vec![
                "update".into(),
                app(name)?,
                official(package)?,
                "--rollback".into(),
                "--yes".into(),
            ],
            Order::Stop { app: name } => vec!["stop".into(), app(name)?],
            Order::Start { app: name } => vec!["start".into(), app(name)?],
            Order::Update { service, package } => {
                let package = official(package)?;
                vec!["update".into(), app(service)?, package, "--yes".into()]
            }
            Order::Backup { folder } => {
                if !folder.starts_with('/') || folder.contains('\0') {
                    return Err("the folder must be a full path, such as /mnt/disk".into());
                }
                vec!["backup".into(), folder.clone()]
            }
            Order::Bring { file, data_root } => {
                let home = || Ok("/srv/odiseus/data".to_owned());
                let disk = data_root.as_ref().map_or_else(home, |d| other_disk(d))?;
                let args = ["restore", &other_disk(file)?, "--yes", "--key-file", KEY];
                let mut args = args.map(str::to_owned).to_vec();
                args.extend(["--data-root".into(), disk]);
                args
            }
            Order::Language {
                language,
                subtitles,
            } => {
                let known = |id: &String| match crate::languages::ALL.iter().any(|l| l.id() == id) {
                    true => Ok(id.clone()),
                    false => Err("that is not a language that is offered".to_owned()),
                };
                let mut args = vec!["language".into(), "set".into(), known(language)?];
                if let Some(subtitles) = subtitles {
                    args.extend(["--subtitles".into(), known(subtitles)?]);
                }
                args
            }
            Order::LanguageTitle { app, id, search } => {
                if !matches!(app.as_str(), "radarr" | "sonarr") || *id < 1 {
                    return Err("that is not a film or series".into());
                }
                let how = if *search { "search" } else { "leave" };
                vec!["language".into(), how.into(), app.clone(), id.to_string()]
            }
            Order::Protect { company, port } => {
                if !["proton", "airvpn", "mullvad", "other"].contains(&company.as_str()) {
                    return Err("that is not a company of VPN".into());
                }
                let args = ["downloads", "protect", DOWNLOADS, "--company", company];
                let mut args = args.map(str::to_owned).to_vec();
                if let Some(port) = port {
                    args.extend(["--port".into(), port.to_string()]);
                }
                args
            }
            Order::Unprotected {} => vec!["downloads".into(), "unprotected".into()],
            Order::StopDownloads {} => vec!["downloads".into(), "stop".into()],
            Order::CheckDownloads {} => vec!["downloads".into(), "check".into()],
            Order::VideoAdd {} => vec!["video".into(), "add".into()],
            Order::VideoRemove {} => vec!["video".into(), "remove".into()],
            Order::LanguageAccount {} => {
                let args = ["language", "account", "--from", ACCOUNT];
                args.map(str::to_owned).to_vec()
            }
            Order::Save {} => vec!["backup".into(), "now".into()],
            Order::Resume {} => vec!["backup".into(), "resume".into()],
            Order::UseKey { recipient } => {
                if !plain(recipient, "") {
                    return Err("that is not a key".into());
                }
                vec!["backup".into(), "use-key".into(), recipient.clone()]
            }
            Order::Every { every, disk } => {
                let mut args = vec!["backup".to_owned()];
                match every {
                    saving::Every::Never => args.push("off".into()),
                    saving::Every::Day => args.extend(["every".into(), "day".into()]),
                    saving::Every::Week => args.extend(["every".into(), "week".into()]),
                }
                if let Some(disk) = disk.as_ref().filter(|_| *every != saving::Every::Never) {
                    args.push(other_disk(disk)?);
                }
                args
            }
            Order::StopPhotos {} => vec!["photos".into(), "stop".into()],
            Order::Lost {} => vec!["copies".into(), "lost".into()],
            Order::Hand { copy, path, folder } => {
                if !plain(copy, "") || !crate::lost::is_path(path) {
                    return Err("that is not a file of a copy".into());
                }
                let kind = if *folder { "folder" } else { "file" };
                let args = ["copies", "hand", kind, copy, path];
                args.map(str::to_owned).to_vec()
            }
            Order::Outside { on } => {
                let how = if *on { "on" } else { "off" };
                vec!["outside".into(), how.into()]
            }
            Order::Doctor {} => vec!["doctor".into(), "--json".into()],
            Order::Repair {} => repair(),
            Order::Restart { app: name } => vec!["restart".into(), app(name)?],
            Order::Keep { id } => vec!["manual".into(), operation(id)?, "on".into()],
            Order::Release { id } => vec!["manual".into(), operation(id)?, "off".into()],
            Order::Replace { id, seen } => {
                let mut args = repair();
                if !plain(seen, "") {
                    return Err("that is not a change that was seen".into());
                }
                args.extend(["--replace".into(), operation(id)?]);
                args.extend(["--seen".into(), seen.clone()]);
                args
            }
        };
        Ok(args)
    }
}

/// Where people mount disks. `install` checks that one is really mounted there.
fn other_disk(path: &str) -> Result<String, String> {
    let known = ["/mnt/", "/media/", "/srv/"];
    let clean = !path.contains(|c: char| c.is_control())
        && path
            .split('/')
            .skip(1)
            .all(|p| !matches!(p, "" | "." | ".."));
    if clean && known.iter().any(|k| path.starts_with(k)) {
        Ok(path.to_owned())
    } else {
        Err("the disk must be mounted under /mnt, /media or /srv".into())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum JobState {
    Running,
    Done,
    Failed,
    /// It was killed, for example by a power cut. Asking for the same again carries on.
    Interrupted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Job {
    pub id: u64,
    pub order: Order,
    pub state: JobState,
    /// Unix seconds.
    pub started: u64,
    pub ended: Option<u64>,
}

#[derive(Serialize, Deserialize)]
struct Begun {
    order: Order,
    started: u64,
}

#[derive(Serialize, Deserialize)]
struct Ended {
    /// None: a signal killed it.
    code: Option<i32>,
    ended: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    Invalid(String),
    /// The job that is running.
    Busy(u64),
    Failed(String),
}

type Launch = Box<dyn Fn(u64) -> Result<(), String> + Send + Sync>;

pub struct Jobs {
    dir: PathBuf,
    launch: Launch,
    /// Held while a job begins, so nobody sees it half begun or begins another.
    one: Mutex<()>,
}

pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub(crate) fn write_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let failed = |e: String| format!("cannot write {}: {e}", path.display());
    let dir = path.parent().expect("inside a job folder");
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| failed(e.to_string()))?;
    serde_json::to_writer(&mut tmp, value).map_err(|e| failed(e.to_string()))?;
    tmp.as_file()
        .sync_all()
        .map_err(|e| failed(e.to_string()))?;
    tmp.persist(path).map_err(|e| failed(e.to_string()))?;
    sync_dir(dir)
}

/// So that the names in it survive a power cut too.
fn sync_dir(dir: &Path) -> Result<(), String> {
    File::open(dir)
        .and_then(|d| d.sync_all())
        .map_err(|e| format!("{}: {e}", dir.display()))
}

/// Whoever creates the output decides: the worker, that the job runs; `begin`, that it
/// never will.
fn claim(job: &Path) -> std::io::Result<File> {
    File::options()
        .write(true)
        .create_new(true)
        .open(job.join("output"))
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// Held by the job that is running.
fn running_lock(jobs: &Path) -> PathBuf {
    jobs.join("running")
}

impl Jobs {
    pub fn new(dir: PathBuf, launch: Launch) -> Self {
        Jobs {
            dir,
            launch,
            one: Mutex::new(()),
        }
    }

    fn ids(&self) -> Vec<u64> {
        let mut ids: Vec<u64> = fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().to_str()?.parse().ok())
            .collect();
        ids.sort_unstable();
        ids
    }

    /// `busy`: a job is running now. Only the last one can be.
    fn read(&self, id: u64, last: bool, busy: bool) -> Option<Job> {
        let dir = self.dir.join(id.to_string());
        let begun: Begun = read_json(&dir.join("job.json"))?;
        let ended: Option<Ended> = read_json(&dir.join("result.json"));
        let state = match &ended {
            Some(Ended { code: Some(0), .. }) => JobState::Done,
            Some(Ended { code: Some(_), .. }) => JobState::Failed,
            Some(_) => JobState::Interrupted,
            None if last && busy => JobState::Running,
            None => JobState::Interrupted,
        };
        Some(Job {
            id,
            order: begun.order,
            state,
            started: begun.started,
            ended: ended.map(|e| e.ended),
        })
    }

    fn read_all(&self) -> Vec<Job> {
        // Before the results: a job that ends in between has written its own by then.
        let busy = lock::is_busy(&running_lock(&self.dir));
        let ids = self.ids();
        let last = ids.last().copied();
        ids.iter()
            .filter_map(|&id| self.read(id, Some(id) == last, busy))
            .collect()
    }

    /// Oldest first.
    pub fn list(&self) -> Vec<Job> {
        let _one = self.one.lock().unwrap_or_else(PoisonError::into_inner);
        self.read_all()
    }

    /// One job and the end of what it printed.
    pub fn get(&self, id: u64) -> Option<(Job, String)> {
        let job = self.list().into_iter().find(|j| j.id == id)?;
        let mut text = Vec::new();
        if let Ok(mut f) = File::open(self.dir.join(id.to_string()).join("output")) {
            let len = f.metadata().map_or(0, |m| m.len());
            let _ = f.seek(SeekFrom::Start(len.saturating_sub(OUTPUT_LIMIT)));
            let _ = f.take(OUTPUT_LIMIT).read_to_end(&mut text);
        }
        Some((job, String::from_utf8_lossy(&text).into_owned()))
    }

    /// Begins a job, unless one is running.
    pub fn begin(&self, order: Order) -> Result<Job, Refused> {
        order.args().map_err(Refused::Invalid)?;
        let _one = self.one.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(j) = self
            .read_all()
            .iter()
            .find(|j| j.state == JobState::Running)
        {
            return Err(Refused::Busy(j.id));
        }
        let failed = |e: std::io::Error| Refused::Failed(format!("{}: {e}", self.dir.display()));
        fs::create_dir_all(&self.dir).map_err(failed)?;
        let ids = self.ids();
        let id = ids.last().map_or(1, |n| n + 1);
        let dir = self.dir.join(id.to_string());
        fs::create_dir(&dir).map_err(failed)?;
        sync_dir(&self.dir).map_err(Refused::Failed)?;
        let begun = Begun {
            order,
            started: now(),
        };
        if let Err(e) = write_json(&dir.join("job.json"), &begun) {
            let _ = fs::remove_dir_all(&dir);
            return Err(Refused::Failed(e));
        }
        // Looks are many, and only the last one matters: they must not push the others out.
        let (mut looks, mut back, mut others) = (0, 0, 0);
        for old in ids.iter().rev() {
            let begun = read_json::<Begun>(&self.dir.join(old.to_string()).join("job.json"));
            let (many, limit) = match begun.map(|b| b.order) {
                Some(o) if o.only_looks() => (&mut looks, KEPT_LOOKS),
                Some(o) if o.takes_back() => (&mut back, KEPT_BACK),
                _ => (&mut others, KEPT_JOBS - 1),
            };
            *many += 1;
            if *many > limit {
                let _ = fs::remove_dir_all(self.dir.join(old.to_string()));
            }
        }
        let launched = (self.launch)(id).and_then(|()| {
            let deadline = Instant::now() + Duration::from_secs(10);
            while !dir.join("output").exists() {
                if Instant::now() > deadline {
                    return Err("the job did not start".into());
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Ok(())
        });
        // It may still begin late, so forbid it; if it began meanwhile, it is just running.
        if let Err(e) = launched
            && let Ok(mut output) = claim(&dir)
        {
            let _ = writeln!(output, "{e}");
            let ended = Ended {
                code: Some(NOT_RUN),
                ended: now(),
            };
            let _ = write_json(&dir.join("result.json"), &ended);
            return Err(Refused::Failed(e));
        }
        self.read_all()
            .into_iter()
            .find(|j| j.id == id)
            .ok_or_else(|| Refused::Failed("the job left no record".into()))
    }
}

/// Runs job `id` with `program` and records how it ended. In a process of its own.
pub fn run_job(jobs: &Path, id: u64, program: &Path) -> Result<(), String> {
    let dir = jobs.join(id.to_string());
    // Before `output`, which says that the job began.
    // The job before may be a moment from exiting, and reading the list touches the lock.
    let deadline = Instant::now() + Duration::from_secs(5);
    let _lock = loop {
        match lock::acquire(&running_lock(jobs)) {
            Err(lock::LockError::Busy(_)) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20));
            }
            other => break other.map_err(|e| e.to_string())?,
        }
    };
    let begun: Begun = read_json(&dir.join("job.json")).ok_or("there is no such job")?;
    let args = begun.order.args()?;
    let output = claim(&dir).map_err(|e| format!("job {id} cannot run: {e}"))?;
    sync_dir(&dir)?;
    let errors = output.try_clone().map_err(|e| e.to_string())?;
    let mut said = output.try_clone().map_err(|e| e.to_string())?;
    let status = Command::new(program)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(output)
        .stderr(errors)
        .status();
    let code = status.map_or_else(
        |e| {
            let _ = writeln!(said, "cannot run {}: {e}", program.display());
            Some(NOT_RUN)
        },
        |s| s.code(),
    );
    let _ = said.sync_all();
    let ended = Ended { code, ended: now() };
    write_json(&dir.join("result.json"), &ended)
}

/// Runs a job apart from this service.
fn launch_with_systemd(id: u64) -> Result<(), String> {
    let out = system::run(
        "systemd-run",
        &[
            "--quiet",
            "--collect",
            &format!("--unit=odiseus-job-{id}"),
            "--description=Odiseus job",
            "--property=Type=exec",
            "--setenv=HOME=/root",
            PROGRAM,
            "job",
            &id.to_string(),
        ],
        None,
        Duration::from_secs(20),
    )
    .map_err(|e| e.to_string())?;
    if out.ok() {
        return Ok(());
    }
    Err(format!(
        "systemd did not start the job: {}",
        out.stderr.trim()
    ))
}

fn router(jobs: Arc<Jobs>, panel: Arc<Panel>) -> Router {
    let (panel_too, panel_too_again) = (Arc::clone(&panel), Arc::clone(&panel));
    let link = move || {
        apart(move || match panel.link() {
            Ok(link) => Json(json!({ "link": link })).into_response(),
            Err(e) => error(StatusCode::CONFLICT, &e),
        })
    };
    let number = {
        let panel = Arc::clone(&panel_too);
        move || {
            let panel = Arc::clone(&panel);
            apart(move || match panel.number() {
                Ok((number, address)) => {
                    Json(json!({ "number": number, "address": address })).into_response()
                }
                Err(e) => error(StatusCode::CONFLICT, &e),
            })
        }
    };
    let became = move |Json(asked): Json<Asked>| {
        let panel = Arc::clone(&panel_too_again);
        apart(move || match panel.number_state(&asked.number) {
            Ok(state) => Json(json!({ "state": state })).into_response(),
            Err(e) => error(StatusCode::CONFLICT, &e),
        })
    };
    Router::new()
        .route("/v1/panel/number", axum::routing::post(number))
        .route("/v1/panel/number/state", axum::routing::post(became))
        .route("/v1/panel/link", axum::routing::post(link))
        .route("/v1/health", get(health))
        .route("/v1/jobs", get(list).post(begin))
        .route("/v1/jobs/{id}", get(one))
        .with_state(jobs)
}

/// The number that the screen of the server shows.
#[derive(Deserialize)]
struct Asked {
    number: String,
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({ "version": env!("CARGO_PKG_VERSION") }))
}

fn error(code: StatusCode, message: &str) -> Response {
    (code, Json(json!({ "error": message }))).into_response()
}

/// Files and other programs are slow; they must not stop the other answers.
async fn apart(f: impl FnOnce() -> Response + Send + 'static) -> Response {
    tokio::task::spawn_blocking(f).await.unwrap_or_else(|_| {
        error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Odiseus failed; see its log",
        )
    })
}

async fn list(State(jobs): State<Arc<Jobs>>) -> Response {
    apart(move || Json(jobs.list()).into_response()).await
}

async fn one(State(jobs): State<Arc<Jobs>>, UrlPath(id): UrlPath<u64>) -> Response {
    apart(move || match jobs.get(id) {
        Some((job, output)) => Json(json!({ "job": job, "output": output })).into_response(),
        None => error(StatusCode::NOT_FOUND, "there is no such job"),
    })
    .await
}

async fn begin(State(jobs): State<Arc<Jobs>>, Json(order): Json<Order>) -> Response {
    apart(move || match jobs.begin(order) {
        Ok(job) => (StatusCode::ACCEPTED, Json(job)).into_response(),
        Err(Refused::Invalid(e)) => error(StatusCode::BAD_REQUEST, &e),
        Err(Refused::Busy(id)) => error(
            StatusCode::CONFLICT,
            &format!("job {id} is still running; wait for it to end"),
        ),
        Err(Refused::Failed(e)) => error(StatusCode::INTERNAL_SERVER_ERROR, &e),
    })
    .await
}

fn bind(socket: &Path, mode: u32) -> Result<tokio::net::UnixListener, String> {
    let failed = |e: std::io::Error| format!("{}: {e}", socket.display());
    // Left by an earlier service.
    let _ = fs::remove_file(socket);
    let listener = tokio::net::UnixListener::bind(socket).map_err(failed)?;
    fs::set_permissions(socket, fs::Permissions::from_mode(mode)).map_err(failed)?;
    Ok(listener)
}

/// Answers on `socket`, only to root, and on `door`, which is the panel, until the process
/// is stopped.
fn listen(socket: &Path, door: &Path, jobs: Arc<Jobs>, panel: Panel) -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(16)
        .build()
        .map_err(|e| e.to_string())?;
    let panel = Arc::new(panel);
    let ours = Arc::clone(&panel);
    let bin = Arc::clone(&panel);
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_LOOK);
        let mut done = 0;
        loop {
            look_at_bin(now, &mut done, saving::last_night, clock_is_right, |now| {
                bin.clear_files(now)
            });
            std::thread::sleep(BIN_PAUSE);
        }
    });
    let end = runtime.block_on(async {
        let mut stop = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .map_err(|e| e.to_string())?;
        let root = bind(socket, 0o600)?;
        // Caddy runs as another user. What protects this one is the login behind it.
        let visitors = bind(door, 0o666)?;
        // Who comes from outside is asked about here. It has a path of its own: at home the
        // panel is open to anybody who can reach it.
        let guard_socket = bind(&door.with_file_name(crate::door::SOCKET), 0o666)?;
        let guard = crate::door::guarded(panel.door(), || {
            // Asked again now and then: the user can be made later, or made again.
            static CADDY: Mutex<Option<(Instant, Option<u32>)>> = Mutex::new(None);
            let mut known = CADDY.lock().unwrap_or_else(PoisonError::into_inner);
            match *known {
                Some((at, uid)) if at.elapsed() < Duration::from_secs(30) => uid,
                _ => {
                    let uid = crate::server::odiseus_ids().map(|(uid, _)| uid);
                    *known = Some((Instant::now(), uid));
                    uid
                }
            }
        });
        let guard = axum::serve(
            guard_socket,
            guard.into_make_service_with_connect_info::<crate::door::Caller>(),
        );
        let root = axum::serve(root, router(jobs, Arc::clone(&panel)));
        let visitors = axum::serve(visitors, panel::router(panel));
        let all = async {
            tokio::try_join!(
                root.into_future(),
                visitors.into_future(),
                guard.into_future()
            )
        };
        tokio::select! {
            end = all => end.map(|_| ()).map_err(|e| e.to_string()),
            _ = stop.recv() => {
                let _ = tokio::task::spawn_blocking(move || ours.close()).await;
                Ok(())
            }
        }
    });
    // Whoever is still downloading does not keep it from stopping.
    runtime.shutdown_background();
    end
}

/// `odiseus serve`: what systemd runs.
pub fn serve() -> Result<(), String> {
    let dir = Path::new(PANEL_DIR);
    fs::set_permissions(dir, fs::Permissions::from_mode(0o755))
        .map_err(|e| format!("{PANEL_DIR}: {e}"))?;
    let state = crate::compose::Layout::standard(0, 0, "Etc/UTC").state();
    let jobs = Arc::new(Jobs::new(JOBS.into(), Box::new(launch_with_systemd)));
    // Of a job that never read it, or that was being written.
    if !jobs.list().iter().any(|j| j.state == JobState::Running) {
        let folder = Path::new(KEY).parent().expect("it is in a folder");
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            if entry.file_name().to_string_lossy().starts_with(".tmp")
                || [KEY, DOWNLOADS, ACCOUNT]
                    .iter()
                    .any(|f| entry.path() == Path::new(f))
            {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    let (nights, place) = (Arc::clone(&jobs), state.clone());
    std::thread::spawn(move || {
        // Docker may still be starting.
        std::thread::sleep(FIRST_LOOK);
        let mut resumes = Resumes::default();
        let mut photos = 0;
        loop {
            look_at_backups(&nights, &place, now(), clock_is_right, &mut resumes);
            look_at_photos(&place, now(), &mut photos, || crate::large::start(PROGRAM));
            let base = crate::compose::Layout::standard(0, 0, "Etc/UTC");
            if crate::video::needs_care(&base)
                && let Err(e) = crate::video::apart(&crate::video::Ask::Care {}, PROGRAM)
            {
                eprintln!("video: {e}");
            }
            if !nights.list().iter().any(|j| j.state == JobState::Running) {
                crate::lost::tidy(Path::new(crate::lost::DIR));
            }
            std::thread::sleep(BACKUP_PAUSE);
        }
    });
    let panel = Panel::new(PANEL_FILE.into(), state, Arc::clone(&jobs));
    listen(Path::new(SOCKET), &dir.join("panel.sock"), jobs, panel)
}

/// Once each night, or when the server starts if it was off, the trash of the files loses what is
/// older than a month. Never with a clock that may be wrong: that is not undone.
fn look_at_bin(
    now: impl Fn() -> u64,
    done: &mut u64,
    last_night: impl Fn(u64) -> Option<u64>,
    clock_is_right: impl Fn() -> bool,
    clear: impl FnOnce(u64) -> Result<usize, String>,
) {
    // In this order: the hour of before the clock was corrected would be wrong.
    if !clock_is_right() {
        return;
    }
    let now = now();
    let Some(night) = last_night(now).filter(|night| *night != *done) else {
        return;
    };
    match clear(now) {
        Ok(n) => {
            *done = night;
            if n > 0 {
                eprintln!("files: {n} went out of the trash after a month");
            }
        }
        // Later, then.
        Err(e) => eprintln!("files: not all that is old went out of the trash: {e}"),
    }
}

/// How often the apps that a cut backup left stopped were started. One of them may not be able
/// to, and that is not solved by insisting.
#[derive(Default)]
struct Resumes {
    tries: u32,
    not_before: u64,
}

/// A copy of the photos that was asked for and did not end, because it was cut or failed.
fn look_at_photos(
    state: &Path,
    now: u64,
    not_before: &mut u64,
    start: impl Fn() -> Result<(), String>,
) {
    let Ok(Some(large)) = saving::read(state).map(|p| p.and_then(|p| p.large)) else {
        return;
    };
    // The clock may have gone back.
    let waits = |until: u64| now < until && until <= now + saving::RETRY;
    if large.owed.is_none()
        || waits(large.tried + saving::RETRY)
        || waits(*not_before)
        || lock::is_busy(&state.join("large.lock"))
        || state.join(RESTORE_PLACING).exists()
    {
        return;
    }
    *not_before = now + saving::RETRY;
    match start() {
        Ok(()) => eprintln!("backups: the copy of the photos goes on"),
        Err(e) => eprintln!("backups: the copy of the photos did not start: {e}"),
    }
}

/// Did the clock ask another one? A server with a dead battery starts in another year.
fn clock_is_right() -> bool {
    let args = ["show", "-p", "NTPSynchronized", "--value"];
    system::run("timedatectl", &args, None, Duration::from_secs(10))
        .is_ok_and(|o| o.stdout.trim() == "yes")
}

/// A scheduled backup is a job like any other: one at a time, and the panel shows it. And if
/// the light went out during one, the apps are still stopped: Docker does not start them.
fn look_at_backups(
    jobs: &Jobs,
    state: &Path,
    now: u64,
    clock_is_right: impl Fn() -> bool,
    resumes: &mut Resumes,
) {
    if lock::is_busy(&state.join("lock")) || state.join(RESTORE_PLACING).exists() {
        return;
    }
    let stopped = state.join(STOPPED_FOR_BACKUP).exists();
    // The second one: the clock went back.
    if !stopped || resumes.not_before > now + saving::RETRY {
        *resumes = Resumes::default();
    }
    let due = || {
        let plan = match saving::read(state) {
            Ok(plan) => plan?,
            Err(e) => {
                eprintln!("backups: {e}");
                return None;
            }
        };
        let night = saving::last_night(now)?;
        let mut left = plan.clone();
        left.forget_deleted();
        // If somebody deleted them, another one, but not in the middle of the day.
        let due = plan.due(now, night) || now < night + saving::RETRY && left.due(now, night);
        (due && (!plan.from_the_future(now) || clock_is_right())).then_some(())
    };
    let (order, what) = if stopped && now >= resumes.not_before {
        resumes.tries += 1;
        let wait = if resumes.tries < 3 { 0 } else { saving::RETRY };
        resumes.not_before = now + wait;
        let what = "one was cut with the apps stopped, starting them";
        (Order::Resume {}, what)
    } else if due().is_some() {
        (Order::Save {}, "the scheduled one")
    } else {
        return;
    };
    match jobs.begin(order) {
        Ok(job) => eprintln!("backups: {what} is job {}", job.id),
        // Later, then.
        Err(Refused::Busy(_)) => {}
        Err(Refused::Invalid(e) | Refused::Failed(e)) => eprintln!("backups: {e}"),
    }
}

/// `odiseus panel link`: the address that adds a device to the panel.
pub fn panel_link() -> Result<String, String> {
    let (status, body) =
        request(Path::new(SOCKET), "POST", "/v1/panel/link", "").map_err(no_service)?;
    let body: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let say = |key: &str| body[key].as_str().map(str::to_owned);
    match say("link") {
        Some(link) if status == 200 => Ok(link),
        _ => Err(say("error").unwrap_or("the service failed; see its log".into())),
    }
}

/// A number to enter from a computer, and the address where it is written.
pub fn panel_number() -> Result<(String, String), String> {
    let (status, body) =
        request(Path::new(SOCKET), "POST", "/v1/panel/number", "").map_err(no_service)?;
    let body: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let say = |key: &str| body[key].as_str().map(str::to_owned);
    match (say("number"), say("address")) {
        (Some(number), Some(address)) if status == 200 => Ok((number, address)),
        _ => Err(say("error").unwrap_or("the service failed; see its log".into())),
    }
}

/// What became of this number.
pub fn panel_number_state(number: &str) -> Result<NumberState, String> {
    let asked = json!({ "number": number }).to_string();
    let (status, body) =
        request(Path::new(SOCKET), "POST", "/v1/panel/number/state", &asked).map_err(no_service)?;
    let body: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    serde_json::from_value(body["state"].clone())
        .ok()
        .filter(|_| status == 200)
        .ok_or("the service failed; see its log".into())
}

fn no_service(e: std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => "run this as root, with sudo".to_owned(),
        _ => "the service does not answer; `systemctl status odiseus` says why".to_owned(),
    }
}

/// The version of the service that answers on `socket`.
fn running_version(socket: &Path) -> Option<String> {
    let (status, body) = request(socket, "GET", "/v1/health", "").ok()?;
    let body: serde_json::Value = serde_json::from_str(&body).ok()?;
    (status == 200).then(|| body["version"].as_str().map(str::to_owned))?
}

/// One request to the service: its status and body.
fn request(socket: &Path, method: &str, path: &str, body: &str) -> std::io::Result<(u16, String)> {
    let mut s = UnixStream::connect(socket)?;
    s.set_read_timeout(Some(Duration::from_secs(30)))?;
    write!(
        s,
        "{method} {path} HTTP/1.1\r\nHost: odiseus\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )?;
    let mut text = String::new();
    s.read_to_string(&mut text)?;
    let status = text.split(' ').nth(1).and_then(|c| c.parse().ok());
    let body = text.split_once("\r\n\r\n").map(|(_, b)| b.to_owned());
    match (status, body) {
        (Some(status), Some(body)) => Ok((status, body)),
        _ => Err(std::io::ErrorKind::InvalidData.into()),
    }
}

/// `odiseus service install`: starts the service now and with the server. Repeating it
/// moves the service to this version; a job that is running goes on.
pub fn install() -> Result<(), String> {
    if std::env::current_exe().ok().as_deref() != Some(Path::new(PROGRAM)) {
        return Err(format!(
            "the service runs {PROGRAM}; install Odiseus there first"
        ));
    }
    // Not a link: that is how somebody turns it off.
    let screen =
        fs::symlink_metadata(Path::new(UNITS_DIR).join(SCREEN.0)).is_ok_and(|m| m.is_file());
    write_units(screen)?;
    crate::lid::keep_awake();
    let on = [
        "odiseus-firewall.service",
        "odiseus.service",
        "odiseus-care.timer",
    ];
    systemctl(&["daemon-reload"])?;
    systemctl(&[&["enable", "--quiet"][..], &on].concat())?;
    systemctl(&[&["restart"][..], &on].concat())?;
    // The screen changes by itself when nobody is using it.
    let deadline = Instant::now() + Duration::from_secs(10);
    while running_version(Path::new(SOCKET)).as_deref() != Some(env!("CARGO_PKG_VERSION")) {
        if Instant::now() > deadline {
            return Err(
                "the service does not answer; `systemctl status odiseus` says why".to_owned(),
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

/// `odiseus service prepare`: for a server that is being installed. Everything starts when it does.
pub fn prepare() -> Result<(), String> {
    if !Path::new(crate::home::LANGUAGE).exists() {
        return Err("this is only for the installation with the stick".into());
    }
    write_units(true)?;
    crate::lid::keep_awake();
    systemctl(&[
        "enable",
        "--quiet",
        "odiseus-firewall.service",
        "odiseus.service",
        "odiseus-care.timer",
        SCREEN.0,
    ])
}

fn systemctl(args: &[&str]) -> Result<(), String> {
    let out =
        system::run("systemctl", args, None, Duration::from_secs(60)).map_err(|e| e.to_string())?;
    if out.ok() {
        Ok(())
    } else {
        Err(format!("systemctl {}: {}", args[0], out.stderr.trim()))
    }
}

fn write_units(screen: bool) -> Result<(), String> {
    let dir = Path::new(UNITS_DIR);
    let failed = |e: std::io::Error| format!("cannot write in {UNITS_DIR}: {e}; run as root");
    fs::create_dir_all(dir).map_err(failed)?;
    for (name, text) in UNITS.into_iter().chain(screen.then_some(SCREEN)) {
        let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(failed)?;
        tmp.write_all(text.as_bytes()).map_err(failed)?;
        tmp.as_file()
            .set_permissions(fs::Permissions::from_mode(0o644))
            .map_err(failed)?;
        tmp.persist(dir.join(name)).map_err(|e| failed(e.error))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program that prints its arguments and does what `end` says, and jobs that run
    /// it in a thread instead of with systemd.
    fn jobs(d: &Path, end: &str) -> Jobs {
        let program = d.join("program");
        let text = format!("#!/bin/sh\necho \"$@\"\n{end}\n");
        // A job that is starting may be reading it. And another process writes it: open for writing in this one, a
        // program that another test starts meanwhile would keep it so, and Linux does not run a file like that.
        if fs::read_to_string(&program).ok().as_ref() != Some(&text) {
            let write = "printf %s \"$1\" > \"$2\" && chmod 700 \"$2\"";
            let mut sh = Command::new("sh");
            sh.args(["-c", write, "sh", &text]).arg(&program);
            assert!(sh.status().unwrap().success());
        }
        let dir = d.join("jobs");
        let jobs = dir.clone();
        Jobs::new(
            dir,
            Box::new(move |id| {
                let (jobs, program) = (jobs.clone(), program.clone());
                std::thread::spawn(move || run_job(&jobs, id, &program));
                Ok(())
            }),
        )
    }

    fn wait(jobs: &Jobs, id: u64) -> (Job, String) {
        for _ in 0..500 {
            let got = jobs.get(id).unwrap();
            if got.0.state != JobState::Running {
                return got;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("job {id} does not end");
    }

    #[test]
    fn the_trash_is_looked_at_once_a_night_and_with_a_good_clock() {
        let mut done = 0;
        let mut times = 0;
        let mut look = |hour: u64, right: bool, said: Result<usize, String>| {
            let night = |now: u64| Some(now / 100 * 100);
            // Until it is asked, the clock is of another year.
            let clock = std::cell::Cell::new(9_000_000);
            let asks = || {
                clock.set(hour);
                right
            };
            look_at_bin(
                || clock.get(),
                &mut done,
                night,
                asks,
                |now| {
                    assert_eq!(now, hour);
                    times += 1;
                    said
                },
            );
            times
        };
        assert_eq!(look(150, false, Ok(0)), 0);
        assert_eq!(look(151, true, Err("off".into())), 1);
        assert_eq!(look(152, true, Ok(2)), 2);
        assert_eq!(look(199, true, Ok(0)), 2);
        assert_eq!(look(200, true, Ok(0)), 3);
    }

    #[test]
    fn the_language_orders_take_only_what_is_offered() {
        let language = |language: &str, subtitles: Option<&str>| Order::Language {
            language: language.into(),
            subtitles: subtitles.map(str::to_owned),
        };
        let line = |order: Order| order.args().map(|a| a.join(" "));
        assert_eq!(line(language("es-ES", None)).unwrap(), "language set es-ES");
        let filmed = line(language("original", Some("es-ES")));
        assert_eq!(filmed.unwrap(), "language set original --subtitles es-ES");
        assert!(line(language("--help", None)).is_err());
        assert!(line(language("original", Some("klingon"))).is_err());
        let title = |app: &str, id| Order::LanguageTitle {
            app: app.into(),
            id,
            search: false,
        };
        assert_eq!(line(title("radarr", 4)).unwrap(), "language leave radarr 4");
        assert!(line(title("bazarr", 4)).is_err() && line(title("radarr", -1)).is_err());
        let account = line(Order::LanguageAccount {});
        assert_eq!(
            account.unwrap(),
            format!("language account --from {ACCOUNT}")
        );
    }

    #[test]
    fn a_restore_says_where_the_key_is_and_not_the_key() {
        let order = |file: &str, data_root: Option<&str>| Order::Bring {
            file: file.into(),
            data_root: data_root.map(str::to_owned),
        };
        let file = "/mnt/usb/odiseus-backups/odiseus-backup-1.tar.age";
        assert_eq!(
            order(file, None).args().unwrap().join(" "),
            format!("restore {file} --yes --key-file {KEY} --data-root /srv/odiseus/data")
        );
        assert!(order(file, Some("/mnt/films")).args().is_ok());
        for bad in ["--yes", "/etc/passwd", "/mnt/../etc/x"] {
            assert!(order(bad, None).args().is_err(), "{bad}");
        }
    }

    #[test]
    fn only_known_orders_reach_the_command_line() {
        let args = |text: &str| -> Result<Vec<String>, String> {
            serde_json::from_str::<Order>(text)
                .map_err(|e| e.to_string())?
                .args()
        };
        assert_eq!(
            args(r#"{"do":"update","service":"radarr","package":"multimedia"}"#).unwrap(),
            ["update", "radarr", "multimedia", "--yes"]
        );
        assert_eq!(args(r#"{"do":"doctor"}"#).unwrap(), ["doctor", "--json"]);
        let remove = args(r#"{"do":"remove","package":"photos"}"#).unwrap();
        assert_eq!(remove, ["remove", "photos", "--yes"]);
        assert!(args(r#"{"do":"remove","package":"/tmp/mine"}"#).is_err());
        let copy = args(r#"{"do":"copydata","package":"photos"}"#).unwrap();
        assert_eq!(copy, ["data", "copy", "photos"]);
        let delete =
            args(r#"{"do":"deletedata","package":"multimedia","items":["movies/A b","settings"]}"#);
        let expected = [
            "data",
            "delete",
            "multimedia",
            "movies/A b",
            "settings",
            "--yes",
        ];
        assert_eq!(delete.unwrap(), expected);
        for items in [r#"[]"#, r#"["--yes"]"#, r#"[""]"#] {
            let said = format!(r#"{{"do":"deletedata","package":"photos","items":{items}}}"#);
            assert!(args(&said).is_err(), "{said}");
        }
        let outside = args(r#"{"do":"outside","on":false}"#).unwrap();
        assert_eq!(outside, ["outside", "off"]);
        for bad in [
            r#"{"do":"password"}"#,
            r#"{"do":"restore","file":"/x"}"#,
            r#"{"do":"doctor","service":"radarr"}"#,
            r#"{"do":"install","package":"/tmp/mine"}"#,
            r#"{"do":"install","package":"multimedia","data_root":"/"}"#,
            r#"{"do":"install","package":"multimedia","data_root":"/mnt/../etc"}"#,
            r#"{"do":"plan","package":"multimedia","data_root":"--yes"}"#,
            r#"{"do":"stop","app":"--help"}"#,
            r#"{"do":"update","service":"--rollback","package":"multimedia"}"#,
            r#"{"do":"update","service":"","package":"multimedia"}"#,
            r#"{"do":"backup","folder":"--help"}"#,
            r#"{"do":"backup","folder":"relative"}"#,
            r#"{"do":"usekey","recipient":"--help"}"#,
            r#"{"do":"every","every":"day","disk":"/etc"}"#,
            r#"{"do":"every","every":"hour"}"#,
            r#"{"do":"restart","app":"--help"}"#,
            r#"{"do":"restart","app":"a b"}"#,
            r#"{"do":"keep","id":"../x"}"#,
            r#"{"do":"replace","id":"--yes","seen":"00"}"#,
            r#"{"do":"replace","id":"host.compose_file"}"#,
            r#"{"do":"replace","id":"host.compose_file","seen":"--yes"}"#,
            r#"{"do":"repair","package":"/tmp/mine"}"#,
        ] {
            assert!(args(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_job_leaves_its_output_and_how_it_ended() {
        let d = tempfile::tempdir().unwrap();
        let j = jobs(d.path(), "echo wrong >&2; exit 3");
        let id = j.begin(Order::Doctor {}).unwrap().id;
        let (job, output) = wait(&j, id);
        assert_eq!((job.state, job.ended.is_some()), (JobState::Failed, true));
        assert_eq!(output, "doctor --json\nwrong\n");

        let j = jobs(d.path(), "");
        let id = j.begin(Order::Doctor {}).unwrap().id;
        assert_eq!((id, wait(&j, id).0.state), (2, JobState::Done));
    }

    #[test]
    fn one_job_at_a_time_and_a_new_service_still_sees_it() {
        let d = tempfile::tempdir().unwrap();
        let go = d.path().join("go");
        let end = format!("while [ ! -e {} ]; do sleep 0.01; done", go.display());
        let first = jobs(d.path(), &end);
        let id = first.begin(Order::Doctor {}).unwrap().id;
        drop(first);
        let second = jobs(d.path(), &end);
        assert_eq!(second.get(id).unwrap().0.state, JobState::Running);
        assert_eq!(second.begin(Order::Doctor {}), Err(Refused::Busy(id)));
        fs::write(go, "").unwrap();
        assert_eq!(wait(&second, id).0.state, JobState::Done);
        assert!(second.begin(Order::Doctor {}).is_ok());
    }

    #[test]
    fn a_killed_job_is_interrupted_and_does_not_block() {
        let d = tempfile::tempdir().unwrap();
        let j = jobs(d.path(), "");
        let dir = d.path().join("jobs/7");
        fs::create_dir_all(&dir).unwrap();
        let begun = Begun {
            order: Order::Doctor {},
            started: 1,
        };
        write_json(&dir.join("job.json"), &begun).unwrap();
        fs::write(dir.join("output"), "half").unwrap();
        assert_eq!(j.get(7).unwrap().0.state, JobState::Interrupted);
        // It is not run twice either.
        assert!(run_job(&d.path().join("jobs"), 7, Path::new("/bin/true")).is_err());
        // A program that another test starts in this process holds the lock too, for a moment.
        assert_eq!(wait(&j, 7).0.state, JobState::Interrupted);
        let new = (0..500).find_map(|_| match j.begin(Order::Doctor {}) {
            Err(Refused::Busy(7)) => {
                std::thread::sleep(Duration::from_millis(10));
                None
            }
            other => Some(other.unwrap().id),
        });
        assert_eq!(new, Some(8));
    }

    #[test]
    fn a_job_that_does_not_start_never_runs() {
        let d = tempfile::tempdir().unwrap();
        let j = Jobs::new(d.path().join("jobs"), Box::new(|_| Err("no".into())));
        assert_eq!(j.begin(Order::Doctor {}), Err(Refused::Failed("no".into())));
        // Said and kept, and one that comes late does not run.
        assert_eq!(j.get(1).unwrap().0.state, JobState::Failed);
        assert_eq!(j.get(1).unwrap().1, "no\n");
        assert!(run_job(&d.path().join("jobs"), 1, Path::new("/bin/true")).is_err());
    }

    #[test]
    fn a_program_killed_by_a_signal_is_interrupted() {
        let d = tempfile::tempdir().unwrap();
        let j = jobs(d.path(), "kill -9 $$");
        let id = j.begin(Order::Doctor {}).unwrap().id;
        assert_eq!(wait(&j, id).0.state, JobState::Interrupted);
    }

    #[test]
    fn keeps_only_the_last_jobs() {
        let d = tempfile::tempdir().unwrap();
        let j = jobs(d.path(), "");
        for _ in 0..KEPT_JOBS + 2 {
            let id = j.begin(Order::Repair {}).unwrap().id;
            wait(&j, id);
        }
        let ids: Vec<u64> = j.list().iter().map(|j| j.id).collect();
        assert_eq!((ids.len(), ids[0]), (KEPT_JOBS, 3));
        // Looking many times does not push them out.
        for _ in 0..KEPT_LOOKS + 3 {
            let id = j.begin(Order::Doctor {}).unwrap().id;
            wait(&j, id);
        }
        for _ in 0..KEPT_BACK + 3 {
            let id = j.begin(Order::Lost {}).unwrap().id;
            wait(&j, id);
        }
        let looks = |j: &&Job| j.order == Order::Doctor {};
        let all = j.list();
        assert_eq!(all.iter().filter(looks).count(), KEPT_LOOKS);
        assert_eq!(all.len(), KEPT_JOBS - 1 + KEPT_LOOKS + KEPT_BACK + 1);
    }

    #[test]
    fn the_service_goes_on_with_a_copy_of_the_photos() {
        let d = tempfile::tempdir().unwrap();
        let started = std::cell::Cell::new(0);
        let mut not_before = 0;
        let mut look = |now| {
            let start = || {
                started.set(started.get() + 1);
                Ok(())
            };
            look_at_photos(d.path(), now, &mut not_before, start);
            started.get()
        };
        let t = 50 * saving::RETRY;
        assert_eq!(look(t), 0);
        saving::use_key(d.path(), &saving::new_key().1).unwrap();
        let change = |f: &dyn Fn(&mut crate::large::Large)| {
            saving::change(d.path(), |p| {
                f(p.as_mut().unwrap().large.get_or_insert_default());
                Ok(())
            })
            .unwrap();
        };
        change(&|_| {});
        assert_eq!(look(t), 0, "nobody asked for one");
        change(&|l| l.owe(None, t));
        assert_eq!((look(t), look(t + 60)), (1, 1));
        // It failed, or was cut, after beginning.
        change(&|l| l.tried = t + 100);
        assert_eq!(look(t + saving::RETRY + 50), 1);
        assert_eq!(look(t + saving::RETRY + 100), 2);
        // The clock went back.
        assert_eq!(look(t / 2), 3);
        change(&|l| l.owed = None);
        assert_eq!(look(t * 2), 3);
    }

    #[test]
    fn the_service_makes_the_backup_and_starts_what_a_cut_one_left_stopped() {
        let d = tempfile::tempdir().unwrap();
        let state = d.path().join("state");
        fs::create_dir_all(&state).unwrap();
        let now = now();
        let orders = |j: &Jobs| -> Vec<Order> { j.list().into_iter().map(|j| j.order).collect() };
        let look = |j: &Jobs, now: u64, right: bool, r: &mut Resumes| {
            look_at_backups(j, &state, now, || right, r);
        };
        let r = &mut Resumes::default();
        // It says that it began, as a real one, or each would be waited for.
        let new = |n: &str| {
            let dir = d.path().join(n);
            let to = dir.clone();
            let begins = move |id: u64| {
                fs::write(to.join(id.to_string()).join("output"), "").map_err(|e| e.to_string())
            };
            Jobs::new(dir, Box::new(begins))
        };
        let j = new("a");
        look(&j, now, true, r);
        assert!(orders(&j).is_empty(), "no key");
        saving::use_key(&state, &saving::new_key().1).unwrap();
        saving::schedule(&state, d.path(), None, saving::Every::Day, now).unwrap();
        look(&j, now, true, r);
        assert!(orders(&j).is_empty(), "chosen just now");
        saving::change(&state, |p| {
            p.as_mut().unwrap().since = 5;
            Ok(())
        })
        .unwrap();
        let busy = lock::acquire(&state.join("lock")).unwrap();
        look(&j, now, true, r);
        assert!(orders(&j).is_empty(), "something is running");
        drop(busy);
        // A program that another test starts may have it open for an instant more.
        for _ in 0..400 {
            look(&j, now, true, r);
            if !orders(&j).is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(orders(&j), [Order::Save {}]);
        fs::write(state.join(STOPPED_FOR_BACKUP), "").unwrap();
        let j = new("b");
        look(&j, now, true, r);
        assert_eq!(orders(&j), [Order::Resume {}]);
        // One of them cannot start: soon at first, and then only from time to time. The backups
        // go on.
        for (k, at, wanted) in [
            ("c", 300, Order::Resume {}),
            ("d", 600, Order::Resume {}),
            ("e", 900, Order::Save {}),
            ("f", 600 + saving::RETRY, Order::Resume {}),
        ] {
            let j = new(k);
            look(&j, now + at, true, r);
            assert_eq!(orders(&j), [wanted], "{k}");
        }
        // Nothing while a restore is half done.
        fs::write(state.join(RESTORE_PLACING), "").unwrap();
        let j = new("g");
        look(&j, now + 99_999, true, r);
        assert!(orders(&j).is_empty());
        fs::remove_file(state.join(RESTORE_PLACING)).unwrap();
        fs::remove_file(state.join(STOPPED_FOR_BACKUP)).unwrap();
        // The clock starts years behind: wait until it knows the time.
        saving::change(&state, |p| {
            p.as_mut().unwrap().tried = now + 9_999;
            Ok(())
        })
        .unwrap();
        let j = new("h");
        look(&j, now, false, r);
        assert!(orders(&j).is_empty());
        look(&j, now, true, r);
        assert_eq!(orders(&j), [Order::Save {}]);
    }

    #[test]
    fn answers_on_a_socket_only_for_its_owner() {
        let d = tempfile::tempdir().unwrap();
        let socket = d.path().join("s");
        fs::write(&socket, "left by an earlier service").unwrap();
        let (j, s) = (Arc::new(jobs(d.path(), "")), socket.clone());
        let file = d.path().join("panel.json");
        let panel = Panel::new(file, d.path().to_owned(), Arc::clone(&j));
        let door = d.path().join("door");
        std::thread::spawn(move || listen(&s, &door, j, panel));
        for _ in 0..500 {
            if running_version(&socket).is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            running_version(&socket).as_deref(),
            Some(env!("CARGO_PKG_VERSION"))
        );
        let mode = fs::metadata(&socket).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let ask =
            |method: &str, path: &str, body: &str| request(&socket, method, path, body).unwrap();
        assert_eq!(ask("POST", "/v1/jobs", r#"{"do":"doctor"}"#).0, 202);
        assert_eq!(ask("POST", "/v1/jobs", r#"{"do":"password"}"#).0, 422);
        assert_eq!(
            ask("POST", "/v1/jobs", r#"{"do":"backup","folder":"x"}"#).0,
            400
        );
        assert_eq!(ask("GET", "/v1/jobs/9", "").0, 404);
        let (code, body) = ask("GET", "/v1/jobs/1", "");
        assert_eq!(code, 200);
        assert!(body.contains(r#""do":"doctor""#), "{body}");
    }
}
