//! Downloading a video (spec: docs/specs/video-download.md).
//!
//! One pastes the address of a page and keeps the file. yt-dlp does the work in a container
//! of its own (`isolate`), and updates itself (`engine`). It is a function that somebody
//! adds: it does not come by default.

pub mod address;
pub mod engine;
pub mod isolate;
pub(crate) use isolate::own_networks;

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt, chown};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::compose::Layout;
use crate::files::{self, Files};
use crate::photos::Trouble;
use crate::secrets::{O_NOFOLLOW, SecretStore};
use crate::{installed, lock, names, preflight, system};

/// The one that downloads. systemd starts no second one with the same name.
pub const UNIT: &str = "odiseus-video";
/// The folder of Files where they end.
const FOLDER: &str = "Videos";
/// What always stays free in the disk.
pub const RESERVE: u64 = 2 * 1024 * 1024 * 1024;
/// The longest that one can take.
const LONGEST: u64 = 6 * 3600;
/// Without Files, how long it waits to be taken.
const WAITS: u64 = 24 * 3600;
/// How many times one that was cut by a restart is taken up again.
const TRIES: u8 = 3;

/// Why something did not work, as far as it can be known (R8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Why {
    /// That is not an address of a page.
    Address,
    /// It is of the home.
    Home,
    /// It asks for an account.
    Account,
    /// A list or a channel.
    List,
    /// Something that is happening now.
    Live,
    /// The page has no video.
    NoVideo,
    Unreachable,
    /// It is not supported now. A newer version may do it.
    Unsupported,
    Space,
    /// The piece could not be had, or did not start.
    Engine,
    /// It is here, but Files did not take it.
    Files,
    Cut,
    Busy,
    /// It was not added.
    Off,
}

impl Why {
    pub fn said(self) -> &'static str {
        match self {
            Why::Address => "That is not the address of a page (http or https).",
            Why::Home => "That address is of your home, and this tool only reaches the internet.",
            Why::Account => "That page asks for an account. Odiseus does not enter accounts.",
            Why::List => "That is a list or a channel. Give the address of one video.",
            Why::Live => "That is a live broadcast, which cannot be saved.",
            Why::NoVideo => "That page has no video that can be saved.",
            Why::Unreachable => "That page does not answer.",
            Why::Unsupported => "That page is not supported now. A newer version may manage.",
            Why::Space => "It does not fit in the disk.",
            Why::Engine => "The piece that downloads could not be prepared.",
            Why::Files => "It was downloaded, but Files did not take it.",
            Why::Cut => "It was cut before it ended.",
            Why::Busy => "Another video is being downloaded.",
            Why::Off => "Downloading videos is not added. Add it with: odiseus video add",
        }
    }
}

/// What yt-dlp complained about, as one of the things that can be said.
fn why_of(said: &str, url: &str) -> Why {
    // The last error, without the address, whose words say nothing.
    let last = said.lines().rev().find(|l| l.contains("ERROR:"));
    let said = last.unwrap_or(said).replace(url, "").to_lowercase();
    let any = |all: &[&str]| all.iter().any(|a| said.contains(a));
    if any(&["no space left"]) {
        Why::Space
    } else if any(&[
        "login",
        "log in",
        "sign in",
        "private video",
        "members-only",
        "members only",
        "account",
        "--cookies",
        "password",
        "http error 401",
    ]) {
        Why::Account
    } else if any(&["unsupported url", "no video", "no media found"]) {
        Why::NoVideo
    } else if any(&[
        "name or service not known",
        "failed to resolve",
        "temporary failure in name resolution",
        "connection refused",
        "timed out",
        "network is unreachable",
        "no route to host",
        "http error 404",
    ]) {
        Why::Unreachable
    } else {
        Why::Unsupported
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Running,
    Done,
    Failed,
}

/// The one that is being downloaded, or the last one.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub url: String,
    /// Only the sound.
    pub sound: bool,
    pub title: String,
    /// The bytes that are expected, 0 if nobody knows.
    pub expected: u64,
    pub state: State,
    pub percent: u8,
    pub problem: Option<Why>,
    /// How the file is called.
    pub name: Option<String>,
    /// It waits here to be saved on the device, as it is not in Files.
    #[serde(default)]
    pub here: bool,
    #[serde(default)]
    pub ended: u64,
    #[serde(default)]
    pub tries: u8,
    #[serde(default)]
    pub started: u64,
    /// It runs in a terminal: if it is cut, somebody cut it.
    #[serde(default)]
    pub terminal: bool,
}

/// What an address has, before anything is downloaded (R3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    pub url: String,
    pub title: String,
    pub seconds: u64,
    /// The bytes of each choice, 0 if nobody knows.
    pub video: u64,
    pub sound: u64,
    pub free: u64,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn state_file(base: &Layout, name: &str) -> PathBuf {
    base.state().join(name)
}

fn folder(base: &Layout, name: &str) -> PathBuf {
    base.root.join("video").join(name)
}

/// Whether somebody added it (R1).
pub fn added(base: &Layout) -> bool {
    state_file(base, "video.json").is_file()
}

pub fn job(base: &Layout) -> Option<Job> {
    let text = fs::read(state_file(base, "video-job.json")).ok()?;
    serde_json::from_slice(&text).ok()
}

fn save(base: &Layout, job: &Job) -> Result<(), String> {
    let text = serde_json::to_string(job).map_err(|e| e.to_string())?;
    // It holds the address: only for root.
    names::put(&state_file(base, "video-job.json"), text, None)
}

/// Who the container works as: never root.
fn user() -> (u32, u32) {
    crate::server::odiseus_ids().unwrap_or((65534, 65534))
}

fn make_dir(path: &Path, mode: u32) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("{}: {e}", path.display());
    fs::create_dir_all(path).map_err(failed)?;
    if !fs::symlink_metadata(path).map_err(failed)?.is_dir() {
        return Err(format!("{} is not a folder", path.display()));
    }
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).map_err(failed)
}

/// An empty folder that only the container can write in.
fn empty_work(base: &Layout, user: (u32, u32)) -> Result<PathBuf, String> {
    let work = folder(base, "work");
    remove_dir(&work)?;
    make_dir(&work, 0o700)?;
    chown(&work, Some(user.0), Some(user.1)).map_err(|e| format!("{}: {e}", work.display()))?;
    Ok(work)
}

/// `remove_dir_all` does not follow links.
fn remove_dir(path: &Path) -> Result<(), String> {
    match fs::remove_dir_all(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {e}", path.display()))
        }
        _ => Ok(()),
    }
}

/// Takes a newer version of the piece, once a day or now.
pub fn refresh(base: &Layout, now_again: bool) -> Result<engine::Engine, String> {
    let at = isolate::engine_folder(&base.root);
    let user = user();
    isolate::have_image()?;
    engine::update(&at, &engine::Github, now(), now_again, &|program| {
        isolate::version(program, user)
    })
}

/// Adds the function: its base, its network and the piece.
pub fn add(base: &Layout) -> Result<(), String> {
    for (name, mode) in [("", 0o755), ("engine", 0o755), ("ready", 0o700)] {
        make_dir(&folder(base, name), mode)?;
    }
    println!("Preparing the base. The first time it takes some minutes.");
    isolate::have_image()?;
    isolate::close_network()?;
    println!("Getting yt-dlp from its authors, and checking their signature.");
    let engine = refresh(base, false)?;
    make_dir(&base.state(), 0o700)?;
    names::put(&state_file(base, "video.json"), "{}", None)?;
    println!(
        "Downloading videos is added, with yt-dlp {}.",
        engine.version
    );
    Ok(())
}

/// Takes it away with all that is its own. What was saved in Files stays.
pub fn remove(base: &Layout) -> Result<(), String> {
    stop(base)?;
    isolate::remove_all()?;
    let _ = fs::remove_file(state_file(base, "video.json"));
    remove_dir(&base.root.join("video"))
}

/// What is always said to yt-dlp: none of its settings, additions, cookies or accounts.
const CLOSED: [&str; 9] = [
    "--ignore-config",
    "--no-plugin-dirs",
    "--no-cache-dir",
    "--no-playlist",
    "--no-cookies",
    "--no-cookies-from-browser",
    "--no-exec",
    "--no-remote-components",
    "--color=never",
];
/// Up to 1080p, and what phones and televisions play (R4). An MP4 goes first, also when it is
/// smaller: some pages have their biggest one as an AVI, which is not taken in the end.
const VIDEO: [&str; 6] = [
    "-f",
    "bv*[height<=?1080][ext=mp4]+ba[ext=m4a]/bv*[height<=?1080][ext=mp4]+ba/\
     b[height<=?1080][ext=mp4]/\
     bv*[height<=?1080]+ba/b[height<=?1080]",
    "-S",
    "vcodec:h264,res:1080,acodec:m4a",
    "--merge-output-format",
    "mp4",
];
const SOUND: [&str; 5] = ["-f", "ba[acodec^=mp4a]/ba/b", "-x", "--audio-format", "m4a"];

/// The size that a format says, or the one that its rate and length make.
fn bytes_of(format: &Value, seconds: f64) -> u64 {
    let said = ["filesize", "filesize_approx"]
        .iter()
        .find_map(|k| format[k].as_f64());
    let made = || format["tbr"].as_f64().map(|kbit| kbit * 125.0 * seconds);
    said.or_else(made).unwrap_or(0.0) as u64
}

/// What yt-dlp said of an address, if it is one video.
fn found_in(said: &Value, url: String) -> Result<Found, Why> {
    if said["_type"].as_str().is_some_and(|t| t != "video") {
        // A page with nothing in it comes as an empty list.
        let empty = said["entries"].as_array().is_some_and(Vec::is_empty);
        return Err(if empty { Why::NoVideo } else { Why::List });
    }
    if said["is_live"] == true || said["live_status"] == "is_upcoming" {
        return Err(Why::Live);
    }
    let seconds = said["duration"].as_f64().unwrap_or(0.0);
    let video = match said["requested_formats"].as_array() {
        Some(parts) => parts.iter().map(|f| bytes_of(f, seconds)).sum(),
        None => bytes_of(said, seconds),
    };
    let alone = |f: &&Value| f["vcodec"] == "none" && f["acodec"] != "none";
    let all = said["formats"].as_array();
    let best = all.and_then(|all| all.iter().rfind(alone));
    // Without one of only sound, about 128 kbit for each second.
    let sound = best
        .map(|f| bytes_of(f, seconds))
        .filter(|n| *n > 0)
        .unwrap_or((seconds * 16_000.0) as u64);
    let title = said["title"].as_str().unwrap_or_default();
    Ok(Found {
        url,
        title: clean(title),
        seconds: seconds as u64,
        video,
        sound,
        free: 0,
    })
}

/// The free bytes of the disks where it passes.
fn free(base: &Layout) -> u64 {
    let films = fs::read_to_string(base.state().join("data-root"))
        .map_or_else(|_| base.data_root.clone(), PathBuf::from);
    preflight::free_bytes(&base.root).min(preflight::free_bytes(&films))
}

/// What an address has. Nothing is downloaded (R3).
pub fn look(base: &Layout, text: &str) -> Result<Found, Why> {
    if !added(base) {
        return Err(Why::Off);
    }
    let url = address::check(text)?;
    let engine = |e: String| {
        eprintln!("video: {e}");
        Why::Engine
    };
    refresh(base, false).map_err(engine)?;
    isolate::close_network().map_err(engine)?;
    let at = isolate::engine_folder(&base.root);
    let run = isolate::Run {
        program: &engine::program(&at),
        work: None,
        online: true,
        name: None,
        user: user(),
        limit: 90,
        largest: None,
    };
    let mut args = CLOSED.to_vec();
    args.extend(["--flat-playlist", "--dump-single-json"]);
    args.extend(&VIDEO[..4]);
    // The address goes apart, not in the arguments that everyone on the server can see.
    args.extend(["--batch-file", "-"]);
    let since = Instant::now();
    let watch = || match since.elapsed() > Duration::from_secs(120) {
        true => Err(Why::Unreachable),
        false => Ok(()),
    };
    let broke = |e: String| {
        eprintln!("video: {e}");
        Why::Engine
    };
    let out = isolate::capture(&run.args(&args), &format!("{url}\n"), watch, broke)?;
    if !out.success {
        return Err(why_of(&out.errors, &url));
    }
    let said: Value = serde_json::from_str(&out.out).map_err(|_| Why::Unsupported)?;
    let mut found = found_in(&said, url.clone())?;
    found.free = free(base);
    Ok(found)
}

/// Whether it fits: what is downloaded is there twice while it is put together.
fn fits(bytes: u64, free: u64) -> bool {
    bytes.saturating_mul(2).saturating_add(RESERVE) <= free
}

fn unit_runs() -> bool {
    let args = ["is-active", "--quiet", UNIT];
    system::run("systemctl", &args, None, Duration::from_secs(10)).is_ok_and(|o| o.ok())
}

fn running(base: &Layout) -> bool {
    lock::is_busy(&state_file(base, "video.lock"))
}

/// Writes down what to download. One at a time (R6).
pub fn prepare(base: &Layout, found: &Found, sound: bool, terminal: bool) -> Result<(), Why> {
    if running(base) || unit_runs() {
        return Err(Why::Busy);
    }
    // So that the care of an old one does not delete this one.
    let _one = lock::acquire(&state_file(base, "video.lock")).map_err(|_| Why::Busy)?;
    let expected = if sound { found.sound } else { found.video };
    if !fits(expected, free(base)) {
        return Err(Why::Space);
    }
    let failed = |e: String| {
        eprintln!("video: {e}");
        Why::Engine
    };
    empty_work(base, user()).map_err(failed)?;
    remove_dir(&folder(base, "ready")).map_err(failed)?;
    let job = Job {
        url: found.url.clone(),
        sound,
        title: found.title.clone(),
        expected,
        state: State::Running,
        percent: 0,
        problem: None,
        name: None,
        here: false,
        ended: 0,
        tries: 0,
        started: now(),
        terminal,
    };
    save(base, &job).map_err(failed)
}

/// Starts it on its own, so that it goes on with the page closed (R6).
pub fn start(program: &str) -> Result<(), String> {
    let unit = format!("--unit={UNIT}");
    let mut args = vec!["--quiet", "--collect", &unit];
    args.extend(["--description=Odiseus: download of a video"]);
    args.extend(["--property=Type=exec", "--nice=10", "--setenv=HOME=/root"]);
    args.extend([program, "video", "run"]);
    let o = system::run("systemd-run", &args, None, Duration::from_secs(20))
        .map_err(|e| e.to_string())?;
    match o.ok() || unit_runs() {
        true => Ok(()),
        false => Err(o.stderr.trim().to_owned()),
    }
}

/// What the panel asks for. Its service writes in no folder of the server, reaches no internet
/// and has no hand in the firewall, so a process of its own does it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Ask {
    /// `again` looks first for a newer version of the piece (R8).
    Look {
        url: String,
        again: bool,
    },
    /// The yes to what was shown.
    Get {
        found: Found,
        sound: bool,
    },
    Stop {},
    /// See `care`.
    Care {},
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Said {
    Found(Found),
    Done,
    No(Why),
    /// Something broke. The reason is for the log.
    Broke(String),
}

/// Does what was asked, in the process of its own.
pub fn answer(base: &Layout, ask: Ask, program: &str) -> Said {
    let ended = |r: Result<(), String>| r.map_or_else(Said::Broke, |()| Said::Done);
    match ask {
        Ask::Look { url, again } => {
            if again && added(base) {
                // Without a newer one, the one that is there is tried again.
                let _ = refresh(base, true);
            }
            look(base, &url).map_or_else(Said::No, Said::Found)
        }
        Ask::Get { found, sound } => match prepare(base, &found, sound, false) {
            Err(why) => Said::No(why),
            Ok(()) => ended(start(program)),
        },
        Ask::Stop {} => ended(stop(base)),
        Ask::Care {} => {
            care(base, program);
            Said::Done
        }
    }
}

/// Has it done by systemd, out of the limits of the service, and waits for the answer. What is
/// asked goes by the input: everyone on the server can see the arguments.
pub fn apart(ask: &Ask, program: &str) -> Result<Said, String> {
    let ask = serde_json::to_vec(ask).map_err(|e| e.to_string())?;
    let mut child = Command::new("systemd-run")
        .args(["--quiet", "--pipe", "--wait", "--collect"])
        .args(["--description=Odiseus: a video", "--setenv=HOME=/root"])
        // The base may have to be made again, which takes some minutes.
        .arg("--property=RuntimeMaxSec=40min")
        .args([program, "video", "answer"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("systemd-run: {e}"))?;
    if let Some(mut to) = child.stdin.take() {
        // If it is not read, there is no answer, and that is said.
        let _ = to.write_all(&ask);
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let errors = String::from_utf8_lossy(&out.stderr);
    if !errors.trim().is_empty() {
        eprintln!("{}", errors.trim());
    }
    serde_json::from_slice(&out.stdout).map_err(|_| "the videos gave no answer".into())
}

/// Stops the one that goes, and deletes what was half done.
pub fn stop(base: &Layout) -> Result<(), String> {
    if unit_runs() {
        let args = ["stop", UNIT];
        let o = system::run("systemctl", &args, None, Duration::from_secs(60))
            .map_err(|e| e.to_string())?;
        if !o.ok() {
            return Err(o.stderr.trim().to_owned());
        }
    } else if running(base) {
        return Err("it was started in a terminal: stop it there, with Ctrl+C".into());
    }
    // Forgotten first, with the care of the service waiting: it would begin it again.
    let mut one = lock::acquire(&state_file(base, "video.lock"));
    for _ in 0..20 {
        if one.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
        one = lock::acquire(&state_file(base, "video.lock"));
    }
    let _one = one.map_err(|e| e.to_string())?;
    if job(base).is_some_and(|j| j.state == State::Running) {
        let _ = fs::remove_file(state_file(base, "video-job.json"));
    }
    isolate::stop_worker();
    remove_dir(&folder(base, "work"))
}

/// What is in the folder of work takes, in bytes.
fn size_of(folder: &Path) -> u64 {
    let all = fs::read_dir(folder).into_iter().flatten().flatten();
    all.filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

/// Runs the download, telling how far it is. Cuts it before the disk is full (R7).
fn download(base: &Layout, job: &mut Job) -> Result<(), Why> {
    let engine = |e: String| {
        eprintln!("video: {e}");
        Why::Engine
    };
    isolate::close_network().map_err(engine)?;
    isolate::stop_worker();
    let work = folder(base, "work");
    let at = isolate::engine_folder(&base.root);
    let run = isolate::Run {
        program: &engine::program(&at),
        work: Some(&work),
        online: true,
        name: Some(isolate::WORKER),
        user: user(),
        limit: LONGEST,
        largest: Some(free(base).saturating_sub(RESERVE)),
    };
    let mut args = CLOSED.to_vec();
    args.extend(["--no-progress", "--no-mtime", "--continue"]);
    args.extend(["--retries=30", "--fragment-retries=30", "--retry-sleep=5"]);
    args.extend(["--abort-on-unavailable-fragments", "--output=video.%(ext)s"]);
    if job.sound {
        args.extend(SOUND);
    } else {
        args.extend(VIDEO);
    }
    args.extend(["--batch-file", "-"]);
    let url = format!("{}\n", job.url);
    let since = Instant::now();
    let watch = || {
        let too_much = free(base) < RESERVE;
        if too_much || since.elapsed() > Duration::from_secs(LONGEST + 120) {
            isolate::stop_worker();
            return Err(if too_much { Why::Space } else { Why::Cut });
        }
        // What arrived, of what is expected. The rest is putting it together.
        let done = (size_of(&work) * 100).checked_div(job.expected);
        if let Some(percent) = done.map(|d| d.min(99) as u8)
            && percent != job.percent
        {
            job.percent = percent;
            let _ = save(base, job);
        }
        Ok(())
    };
    let said = isolate::capture(&run.args(&args), &url, watch, engine)?;
    match said.success {
        true => Ok(()),
        false => Err(why_of(&said.errors, &job.url)),
    }
}

/// The extension of what a file is, by what it has inside and not by its name (R11).
fn kind(head: &[u8], sound: bool) -> Option<&'static str> {
    if head.get(4..8) == Some(b"ftyp") {
        return Some(if sound { "m4a" } else { "mp4" });
    }
    if head.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        return Some("webm");
    }
    if head.starts_with(b"ID3") || head.starts_with(&[0xff, 0xfb]) {
        return Some("mp3");
    }
    match head.get(..4) {
        Some(b"OggS") => Some("ogg"),
        Some(b"fLaC") => Some("flac"),
        _ => None,
    }
}

/// A title as the name of a file: nothing that is a path, a hidden letter or a trick.
pub fn clean(title: &str) -> String {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
    };
    let mut name = String::new();
    for c in title.chars().filter(|c| !hidden(*c)) {
        let c = match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            c => c,
        };
        if c.is_whitespace() && (name.is_empty() || name.ends_with(' ')) {
            continue;
        }
        if name.len() + c.len_utf8() > 180 {
            break;
        }
        name.push(c);
    }
    let name = name.trim_matches([' ', '.']);
    match name.is_empty() {
        true => "video".into(),
        false => name.into(),
    }
}

/// The only file that was made, if it is one of video or sound.
fn result(work: &Path, sound: bool) -> Option<(PathBuf, &'static str)> {
    let mut all = fs::read_dir(work).ok()?;
    let one = all.next()?.ok()?.path();
    if all.next().is_some() || !fs::symlink_metadata(&one).ok()?.is_file() {
        return None;
    }
    let mut head = [0; 12];
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(O_NOFOLLOW)
        .open(&one)
        .ok()?;
    file.read_exact(&mut head).ok()?;
    Some((one, kind(&head, sound)?))
}

/// Puts it in the folder of Files. Says the name it has there, which is another one if
/// that was taken: nothing is replaced (R5).
fn into_files(base: &Layout, from: &Path, name: &str) -> Result<Option<String>, String> {
    let there = installed::server(&base.state().join("package"));
    let app = there
        .ok()
        .and_then(|p| p.services.into_iter().find(|s| s.app == "opencloud"));
    let Some((port, service)) = app.and_then(|s| Some((s.web_port?, s.name))) else {
        return Ok(None);
    };
    let domain = names::open_domain(&base.state())?.ok_or("there is no name for the apps")?;
    let owner = fs::metadata("/proc/self").map_err(|e| e.to_string())?.uid();
    let store = SecretStore::open_existing(&base.root.join("secrets"), owner);
    let password = || {
        let store = store.as_ref().map_err(ToString::to_string)?;
        store.get("admin.password").map_err(|e| e.to_string())
    };
    let app = files::App {
        port,
        name: format!("{service}.{domain}"),
        password: &password,
    };
    let files = Files::default();
    let put = || {
        let why = |e: Trouble| format!("{e:?}");
        let (folder, _, _) = files.make(&app, (files::TOP, FOLDER), true).map_err(why)?;
        let file = File::open(from).map_err(|e| e.to_string())?;
        let new = files::New {
            folder,
            name: name.to_owned(),
            size: file.metadata().map_err(|e| e.to_string())?.len(),
            sum: None,
            changed: None,
        };
        let (_, called) = files.add(&app, &new, file).map_err(why)?;
        Ok::<_, String>(called)
    };
    let done = put();
    files.close();
    done.map(Some)
}

/// Takes what was made to its place (R5, R11).
fn deliver(base: &Layout, job: &mut Job) -> Result<(), Why> {
    let work = folder(base, "work");
    let (made, extension) = result(&work, job.sound).ok_or(Why::Unsupported)?;
    let name = format!("{}.{extension}", clean(&job.title));
    // It may have holes, which take no disk until it is copied.
    let data = fs::symlink_metadata(&made).map_err(|_| Why::Unsupported)?;
    if data.blocks() * 512 + 1024 * 1024 < data.len() {
        return Err(Why::Unsupported);
    }
    // Into Files it is copied: it has to fit once more.
    let taken = if data.len().saturating_add(RESERVE) <= free(base) {
        into_files(base, &made, &name)
    } else {
        Err("there is no room to copy it into Files".into())
    };
    if let Ok(Some(called)) = &taken {
        job.name = Some(called.clone());
        return Ok(());
    }
    // It waits here to be saved on the device.
    let failed = |e: String| {
        eprintln!("video: {e}");
        Why::Files
    };
    let ready = folder(base, "ready");
    make_dir(&ready, 0o700).map_err(failed)?;
    let kept = ready.join(&name);
    fs::rename(&made, &kept).map_err(|e| failed(e.to_string()))?;
    chown(&kept, Some(0), Some(0)).map_err(|e| failed(e.to_string()))?;
    job.name = Some(name);
    job.here = true;
    match taken {
        Err(e) => Err(failed(e)),
        _ => Ok(()),
    }
}

/// What the unit runs: downloads what was written down.
pub fn run(base: &Layout) -> Result<(), String> {
    let _one = lock::acquire(&state_file(base, "video.lock")).map_err(|e| e.to_string())?;
    let mut job = job(base).ok_or("there is nothing to download")?;
    if job.state != State::Running {
        return Err("there is nothing to download".into());
    }
    let done = download(base, &mut job).and_then(|()| deliver(base, &mut job));
    job.state = match done {
        Ok(()) => State::Done,
        Err(_) => State::Failed,
    };
    job.percent = if done.is_ok() { 100 } else { job.percent };
    job.problem = done.err();
    job.ended = now();
    // Half done is deleted (R7).
    remove_dir(&folder(base, "work"))?;
    save(base, &job)?;
    match done {
        Ok(()) => Ok(()),
        Err(why) => Err(why.said().into()),
    }
}

/// The file that waits to be saved on the device.
pub fn waiting(base: &Layout) -> Option<(PathBuf, String)> {
    let job = job(base).filter(|j| j.here)?;
    let name = job.name?;
    let path = folder(base, "ready").join(&name);
    fs::symlink_metadata(&path)
        .ok()?
        .is_file()
        .then_some((path, name))
}

/// Is there anything for `care`? It changes nothing, so the service can look by itself.
pub fn needs_care(base: &Layout) -> bool {
    job(base).is_some_and(|j| match j.state {
        // One that was written down a moment ago is about to begin.
        State::Running => now().saturating_sub(j.started) >= 60 && !running(base) && !unit_runs(),
        _ => now().saturating_sub(j.ended) > WAITS,
    })
}

/// Now and then: takes up one that a restart cut, and deletes what waited
/// for more than a day.
pub fn care(base: &Layout, program: &str) {
    if job(base).is_none() || unit_runs() {
        return;
    }
    let Ok(lock) = lock::acquire(&state_file(base, "video.lock")) else {
        return;
    };
    // Read again with nobody else changing it.
    let Some(mut job) = job(base) else {
        return;
    };
    if job.state == State::Running {
        // One that was written down a moment ago is about to begin.
        if now().saturating_sub(job.started) < 60 {
            return;
        }
        job.tries += 1;
        if job.tries > TRIES || job.terminal {
            job.state = State::Failed;
            job.problem = Some(Why::Cut);
            job.ended = now();
            let _ = remove_dir(&folder(base, "work"));
        }
        let saved = save(base, &job);
        drop(lock);
        if saved.is_ok() && job.state == State::Running {
            let _ = start(program);
        }
    } else if now().saturating_sub(job.ended) > WAITS {
        // The address is not kept either.
        let _ = remove_dir(&folder(base, "ready"));
        let _ = fs::remove_file(state_file(base, "video-job.json"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_phone_plays_is_asked_for_first() {
        let all: Vec<&str> = VIDEO[1].split('/').collect();
        assert!(
            all[..3].iter().all(|one| one.contains("[ext=mp4]")),
            "{all:?}"
        );
        assert!(
            all.iter().all(|one| one.contains("height<=?1080")),
            "{all:?}"
        );
        assert!(!VIDEO[1].contains(' '));
    }

    #[test]
    fn what_the_panel_asks_and_hears_goes_as_text() {
        let base = Layout {
            root: "/nowhere".into(),
            ..Layout::standard(0, 0, "Etc/UTC")
        };
        let ask: Ask = serde_json::from_str(
            r#"{"do":"look","url":"https://example.org/ --exec \"x\"","again":false}"#,
        )
        .unwrap();
        // Nobody added it, so nothing is asked of anybody.
        assert_eq!(answer(&base, ask, "false"), Said::No(Why::Off));
        for said in [Said::Done, Said::No(Why::List), Said::Broke("x".into())] {
            let text = serde_json::to_string(&said).unwrap();
            assert_eq!(serde_json::from_str::<Said>(&text).unwrap(), said, "{text}");
        }
        assert!(serde_json::from_str::<Ask>(r#"{"do":"run"}"#).is_err());
    }

    #[test]
    fn the_service_only_calls_when_there_is_something_to_care_for() {
        let d = tempfile::tempdir().unwrap();
        let base = Layout {
            root: d.path().to_owned(),
            ..Layout::standard(0, 0, "Etc/UTC")
        };
        fs::create_dir(base.state()).unwrap();
        assert!(!needs_care(&base));
        let mut job: Job = serde_json::from_str(
            r#"{"url":"u","sound":false,"title":"t","expected":0,"state":"running","percent":0,"problem":null,"name":null}"#,
        )
        .unwrap();
        job.started = now();
        save(&base, &job).unwrap();
        assert!(!needs_care(&base), "it is about to begin");
        job.started = 1;
        save(&base, &job).unwrap();
        assert!(needs_care(&base), "it was cut");
        let running = lock::acquire(&state_file(&base, "video.lock")).unwrap();
        assert!(!needs_care(&base), "it runs");
        drop(running);
        (job.state, job.ended) = (State::Done, now());
        save(&base, &job).unwrap();
        assert!(!needs_care(&base), "it waits to be taken");
        job.ended = 1;
        save(&base, &job).unwrap();
        assert!(needs_care(&base), "nobody took it");
    }

    /// By hand, with systemd, Docker and the function added, and inside the limits of
    /// `odiseus.service`: `ODISEUS_LAB_VIDEO=<address> <this test> lab_a_video -- --ignored`.
    #[test]
    #[ignore = "needs systemd, Docker and a page"]
    fn lab_a_video_from_inside_the_service() {
        let ask = |a: Ask| apart(&a, crate::service::PROGRAM).unwrap();
        let url = std::env::var("ODISEUS_LAB_VIDEO").unwrap();
        let found = match ask(Ask::Look { url, again: false }) {
            Said::Found(found) => found,
            other => panic!("{other:?}"),
        };
        let get = Ask::Get {
            found,
            sound: false,
        };
        let base = Layout::standard(0, 0, "Etc/UTC");
        assert_eq!(ask(get.clone()), Said::Done);
        assert_eq!(ask(get.clone()), Said::No(Why::Busy));
        assert_eq!(ask(Ask::Stop {}), Said::Done);
        assert!(job(&base).is_none());
        assert_eq!(ask(get), Said::Done);
        let until = Instant::now() + Duration::from_secs(120);
        while job(&base).is_some_and(|j| j.state == State::Running) && Instant::now() < until {
            std::thread::sleep(Duration::from_secs(1));
        }
        let ended = job(&base).unwrap();
        assert_eq!((ended.state, ended.here), (State::Done, true), "{ended:?}");
        assert!(waiting(&base).is_some());
    }
    use serde_json::json;

    #[test]
    fn one_video_is_shown_before_and_lists_and_live_are_refused() {
        let said = json!({
            "title": "The port at dawn", "duration": 252,
            "requested_formats": [{"filesize": 1000}, {"filesize_approx": 500}],
            "formats": [{"vcodec": "none", "acodec": "mp4a", "tbr": 128}, {"vcodec": "h264"}]
        });
        let found = found_in(&said, "u".into()).unwrap();
        assert_eq!(found.title, "The port at dawn");
        assert_eq!(
            (found.seconds, found.video, found.sound),
            (252, 1500, 4_032_000)
        );
        for (said, why) in [
            (json!({"_type": "playlist", "entries": [{}]}), Why::List),
            (json!({"_type": "playlist", "entries": []}), Why::NoVideo),
            (json!({"is_live": true}), Why::Live),
        ] {
            assert_eq!(found_in(&said, "u".into()), Err(why));
        }
    }

    #[test]
    fn each_failure_has_its_sentence() {
        for (said, why) in [
            ("ERROR: Unsupported URL: https://x.org/", Why::NoVideo),
            (
                "ERROR: [x] This video is only for registered users. Use --cookies",
                Why::Account,
            ),
            ("ERROR: Unable to extract player data", Why::Unsupported),
            ("ERROR: <urlopen error timed out>", Why::Unreachable),
        ] {
            assert_eq!(why_of(said, "https://x.org/"), why, "{said}");
        }
    }

    #[test]
    fn the_name_is_clean_and_the_kind_is_what_it_has_inside() {
        assert_eq!(clean("../../etc/passwd"), "etc passwd");
        assert_eq!(clean(".hidden \u{202e}4pm.exe\n"), "hidden 4pm.exe");
        assert_eq!(clean("  <b>a: b</b> "), "b a b b");
        assert_eq!(clean("..."), "video");
        assert!(clean(&"ñ".repeat(500)).len() <= 180);
        assert_eq!(kind(b"\0\0\0\x20ftypisom", false), Some("mp4"));
        assert_eq!(kind(b"\0\0\0\x20ftypM4A ", true), Some("m4a"));
        assert_eq!(kind(b"#!/bin/sh\nxx", false), None);
        let d = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink("/etc/passwd", d.path().join("video.mp4")).unwrap();
        assert_eq!(result(d.path(), false), None);
    }

    #[test]
    fn it_has_to_fit_twice() {
        assert!(fits(1000, RESERVE + 2000));
        assert!(!fits(1001, RESERVE + 2000));
    }
}
