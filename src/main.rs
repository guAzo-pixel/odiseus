//! Command line entry point.

use std::collections::BTreeMap;
use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use odiseus::backup::{self, Containers, Places};
use odiseus::compose::{self, Layout};
use odiseus::doctor::{self, Action, Cause, Kind};
use odiseus::downloads;
use odiseus::engine::{self, Apply, Check, Choice, Drift, Known, Outcome, Runner, Timing};
use odiseus::protection;
use odiseus::server::{self, ServerRunner};
use odiseus::state::{OpRecord, OpState};
use odiseus::update::{self, Host, ServerHost};
use odiseus::vault::Back;
use odiseus::{
    adapters, choice, installed, large, leftovers, lock, look_out, lost, names, notices, package,
    plan, player, preflight, removed, saving, secrets::SecretStore, service, state::State, tunnel,
};

const USAGE: &str =
    "<package> is `multimedia`, `photos`, `files`, `music`, `audiobooks`, `recipes`, or a folder with a package.toml, such as ./my-package
usage:
  odiseus --version
  odiseus self look
  odiseus package check <package>
  odiseus install <package> [--yes] [--data-root <path>]
  odiseus prepare <package>...
  odiseus remove <package> [--yes | --plan]
  odiseus data list [--json]
  odiseus data copy <package>
  odiseus data delete <package> <item>... [--yes]
  odiseus update <service>|all <package> [--yes] [--data-root <path>] [--rollback]
  odiseus backup key
  odiseus backup <folder>|now
  odiseus backup every day|week [<disk>]
  odiseus backup off
  odiseus restore <file> [--yes] [--data-root <path>] [--key-file <path>] [--without-copies] [--unencrypted]
  odiseus copies
  odiseus copies stop
  odiseus copies get <copy> <file or folder> <new folder>
  odiseus status
  odiseus doctor [service]
  odiseus stop|start|restart <service>
  odiseus manual <operation-id> on|off
  odiseus password
  odiseus name set <name>.duckdns.org|<name>.<your domain at Cloudflare>
  odiseus name off
  odiseus outside on|off
  odiseus network [allow|remove <range>]
  odiseus downloads
  odiseus downloads protect <wireguard file> [--company proton|airvpn|mullvad|other] [--port <n>]
  odiseus downloads unprotected|stop|check
  odiseus video add|remove|stop
  odiseus video look <address>
  odiseus video get <address> [--sound]
  odiseus panel link [--phone]
  odiseus service install";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match Command::parse(&args) {
        Ok(Command::Version) => {
            println!("{}", odiseus::version_line());
            ExitCode::SUCCESS
        }
        Ok(Command::SelfLook) => or_fail(self_look(false).map(|()| ExitCode::SUCCESS)),
        Ok(Command::PackageCheck(p)) => package_check(p),
        Ok(Command::Install(p, a)) => install(p, a),
        Ok(Command::Prepare(names)) => or_fail(prepare(names)),
        Ok(Command::Remove(name, yes)) => or_fail(remove(name, yes)),
        Ok(Command::RemovePlan(name)) => or_fail(remove_plan(name)),
        Ok(Command::DataList(json)) => or_fail(data_list(json)),
        Ok(Command::DataCopy(name)) => or_fail(data_copy(name)),
        Ok(Command::DataDelete(name, items, yes)) => or_fail(data_delete(name, &items, yes)),
        Ok(Command::Update(service, p, a)) => or_fail(update_app(service, p, a)),
        Ok(Command::Backup(dest)) => or_fail(backup_command(dest.map(Path::new))),
        Ok(Command::BackupUseKey(recipient)) => or_fail(backup_use_key(recipient)),
        Ok(Command::BackupResume) => or_fail(backup_resume()),
        Ok(Command::Photos) => or_fail(photos()),
        Ok(Command::PhotosGet(id, what, to)) => or_fail(photos_get(id, what, to)),
        Ok(Command::PhotosCopy) => or_fail(photos_copy()),
        Ok(Command::Lost) => or_fail(lost_look()),
        Ok(Command::Hand(id, what, folder)) => or_fail(lost_hand(id, what, folder)),
        Ok(Command::PhotosStop) => or_fail(photos_stop()),
        Ok(Command::PhotosMoved) => or_fail(photos_moved()),
        Ok(Command::BackupKey) => or_fail(backup_key()),
        Ok(Command::BackupEvery(every, disk)) => or_fail(backup_every(every, disk)),
        Ok(Command::Restore(file, a)) => or_fail(restore_command(Path::new(file), a)),
        Ok(Command::Doctor(service)) => or_fail(doctor_command(service, false)),
        Ok(Command::Look) => or_fail(doctor_command(None, true)),
        Ok(Command::Restart(app)) => or_fail(turn(app, Turn::Again)),
        Ok(Command::Stop(app)) => or_fail(turn(app, Turn::Off)),
        Ok(Command::Start(app)) => or_fail(turn(app, Turn::On)),
        Ok(Command::Password) => password(),
        Ok(Command::ServiceInstall) => {
            or_fail(odiseus::service::install().map(|()| ExitCode::SUCCESS))
        }
        Ok(Command::PanelLink { phone }) => or_fail(panel_link(phone)),
        Ok(Command::NameSet(name)) => or_fail(name_set(name)),
        Ok(Command::NameOff) => or_fail(name_off()),
        Ok(Command::NoticesTest(id)) => {
            or_fail(notices::test(Path::new(notices::DIR), id).map(|()| ExitCode::SUCCESS))
        }
        Ok(Command::LanguageCheck) => or_fail(language_check()),
        Ok(Command::LanguageTitle(app, id, search)) => or_fail(language_title(app, id, search)),
        Ok(Command::LanguageAccount(from)) => or_fail(language_account(from)),
        Ok(Command::LanguageSet(language, subtitles)) => or_fail(language_set(language, subtitles)),
        Ok(Command::NameCare) => {
            // Again, as somebody may have chosen otherwise since the service was installed.
            odiseus::lid::keep_awake();
            // The networks of the server may have changed.
            let _ = or_fail(network_apply().map(|()| ExitCode::SUCCESS));
            // First, because the others can take long or fail.
            let _ = or_fail(notices_care());
            let _ = or_fail(downloads_care());
            let name = or_fail(name_care());
            let outside = or_fail(outside_care());
            files_care();
            if let Err(e) = self_look(true) {
                eprintln!("odiseus: release check: {e}");
            }
            // Last: its searches take the longest.
            let _ = or_fail(language_care());
            match outside {
                ExitCode::SUCCESS => name,
                failed => failed,
            }
        }
        Ok(Command::OutsideOn) => or_fail(outside_on()),
        Ok(Command::Network) => or_fail(network_show()),
        Ok(Command::NetworkAllow(range)) => or_fail(network_change(range, true)),
        Ok(Command::NetworkRemove(range)) => or_fail(network_change(range, false)),
        Ok(Command::NetworkApply) => or_fail(network_apply().map(|()| ExitCode::SUCCESS)),
        Ok(Command::Downloads) => or_fail(downloads_status()),
        Ok(Command::DownloadsProtect(file, company, port)) => {
            or_fail(downloads_protect(Path::new(file), company, port))
        }
        Ok(Command::DownloadsOpen(open)) => or_fail(downloads_open(open)),
        Ok(Command::DownloadsCheck) => or_fail(downloads_care().and_then(|_| downloads_status())),
        Ok(Command::OutsideOff) => or_fail(outside_off()),
        Ok(Command::Video(what)) => or_fail(video_command(what)),
        Ok(Command::Serve) => or_fail(odiseus::service::serve().map(|()| ExitCode::SUCCESS)),
        Ok(Command::Job(id)) => or_fail(run_job(id)),
        Ok(Command::Take(dir, size, path)) => or_fail(take(Path::new(dir), size, path)),
        Ok(Command::ServicePrepare) => {
            or_fail(odiseus::service::prepare().map(|()| ExitCode::SUCCESS))
        }
        Ok(Command::Screen) => or_fail(odiseus::home::start().map(|()| ExitCode::SUCCESS)),
        Ok(Command::StickLook) => or_fail(stick_look()),
        Ok(Command::StickStart) => or_fail(odiseus::stick::start().map(|()| ExitCode::SUCCESS)),
        Ok(Command::Status) => state_command(None),
        Ok(Command::Manual(id, enabled)) => state_command(Some((id, enabled))),
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn run_job(id: u64) -> Result<ExitCode, String> {
    use odiseus::service::{JOBS, PROGRAM, run_job};
    run_job(Path::new(JOBS), id, Path::new(PROGRAM)).map(|()| ExitCode::SUCCESS)
}

fn stick_look() -> Result<ExitCode, String> {
    let seen = odiseus::computer::look()?;
    let json = serde_json::to_string_pretty(&seen).map_err(|e| e.to_string())?;
    println!("{json}");
    Ok(ExitCode::SUCCESS)
}

fn video_command(what: VideoWhat) -> Result<ExitCode, String> {
    use odiseus::video;
    let base = layout(None)?.0;
    let why = |w: video::Why| w.said().to_owned();
    let size = |bytes: u64| match bytes {
        0 => "size not known".into(),
        n => format!("about {} MB", n.div_ceil(1_000_000)),
    };
    let look = |url: &str| {
        let found = video::look(&base, url).map_err(why)?;
        println!(
            "{}\n{} min {} s. Video: {}. Only sound: {}.",
            found.title,
            found.seconds / 60,
            found.seconds % 60,
            size(found.video),
            size(found.sound)
        );
        Ok::<_, String>(found)
    };
    match what {
        VideoWhat::Add => video::add(&base)?,
        VideoWhat::Remove => video::remove(&base)?,
        VideoWhat::Stop => video::stop(&base)?,
        VideoWhat::Run => video::run(&base)?,
        VideoWhat::Answer => {
            let ask = serde_json::from_reader(std::io::stdin().lock())
                .map_err(|_| "that is not something to ask of the videos")?;
            let said = video::answer(&base, ask, service::PROGRAM);
            println!(
                "{}",
                serde_json::to_string(&said).map_err(|e| e.to_string())?
            );
        }
        VideoWhat::Look(url) => drop(look(url)?),
        VideoWhat::Get(url, sound) => {
            let found = look(url)?;
            println!("Keep only what you have permission to keep.");
            if std::io::stdin().is_terminal() && !confirm() {
                println!("Nothing was downloaded.");
                return Ok(ExitCode::from(1));
            }
            video::prepare(&base, &found, sound, true).map_err(why)?;
            video::run(&base)?;
            let name = video::job(&base).and_then(|j| j.name).unwrap_or_default();
            match video::waiting(&base) {
                Some((path, _)) => println!("Saved: {}. It is deleted in a day.", path.display()),
                None => println!("Saved in Files, in the folder Videos: {name}"),
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// One file into a library (src/library.rs). The panel reads the answer.
fn take(dir: &Path, size: u64, path: &str) -> Result<ExitCode, String> {
    use odiseus::{library, preflight};
    let room = (preflight::free_bytes(dir), preflight::MIN_FREE_INSTALLED);
    let answer = library::take(dir, path, size, room, std::io::stdin().lock())
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    println!(
        "{}",
        serde_json::to_string(&answer).map_err(|e| e.to_string())?
    );
    Ok(ExitCode::SUCCESS)
}

fn or_fail(r: Result<ExitCode, String>) -> ExitCode {
    r.unwrap_or_else(|e| {
        eprintln!("{e}");
        ExitCode::from(1)
    })
}

#[derive(Debug, PartialEq, Eq)]
enum VideoWhat<'a> {
    Add,
    Remove,
    Stop,
    Run,
    /// What the panel asked for, by the input.
    Answer,
    Look(&'a str),
    /// The address, and whether only the sound.
    Get(&'a str, bool),
}

#[derive(Debug, PartialEq, Eq)]
enum Command<'a> {
    Version,
    SelfLook,
    PackageCheck(&'a str),
    Install(&'a str, InstallArgs),
    Prepare(Vec<&'a str>),
    Remove(&'a str, bool),
    RemovePlan(&'a str),
    DataList(bool),
    DataCopy(&'a str),
    DataDelete(&'a str, Vec<String>, bool),
    Update(&'a str, &'a str, InstallArgs),
    /// To this folder, or to the one of the schedule.
    Backup(Option<&'a str>),
    BackupKey,
    /// For the service: a cut left the apps stopped.
    BackupResume,
    PhotosCopy,
    Photos,
    PhotosGet(&'a str, &'a str, &'a str),
    PhotosMoved,
    Lost,
    Hand(&'a str, &'a str, bool),
    PhotosStop,
    /// For the panel, where the person already saw the key.
    BackupUseKey(&'a str),
    BackupEvery(saving::Every, Option<&'a str>),
    Restore(&'a str, InstallArgs),
    Doctor(Option<&'a str>),
    /// Doctor, for the panel.
    Look,
    Restart(&'a str),
    Stop(&'a str),
    Start(&'a str),
    Password,
    ServiceInstall,
    PanelLink {
        phone: bool,
    },
    NameSet(&'a str),
    NameOff,
    OutsideOn,
    OutsideOff,
    /// For the timer: corrects the address, renews the certificates and minds the tunnel.
    NameCare,
    /// Who reaches the apps and the panel.
    Network,
    NetworkAllow(&'a str),
    NetworkRemove(&'a str),
    /// For systemd, before Docker opens the ports.
    NetworkApply,
    /// How the downloads are protected.
    Downloads,
    /// With the file of the VPN, its company and the port opened on its page.
    DownloadsProtect(&'a str, protection::Company, Option<u16>),
    /// Without protection (`true`), or stopped until it is chosen again.
    DownloadsOpen(bool),
    DownloadsCheck,
    Video(VideoWhat<'a>),
    /// Listens to the new downloads of titles that ask for a language.
    LanguageCheck,
    /// The app, the id and whether to search now or to leave it as it was filmed.
    LanguageTitle(&'a str, &'a str, bool),
    /// With the file that the panel left, if it was the panel.
    LanguageAccount(Option<&'a str>),
    /// The language of the home, and the one of the subtitles of what is as it was filmed.
    LanguageSet(&'a str, Option<&'a str>),
    /// Only for the panel.
    NoticesTest(&'a str),
    /// For systemd, not for people: the service, and one of its jobs.
    Serve,
    Job(u64),
    /// The folder of a library, the size and the name of what comes by the input.
    Take(&'a str, u64, &'a str),
    /// Only for a server installed with the stick: its units, and what is on its screen.
    ServicePrepare,
    Screen,
    /// Only for the stick: what this computer and its disks are like.
    StickLook,
    StickStart,
    Status,
    Manual(&'a str, bool),
}

impl<'a> Command<'a> {
    fn parse(args: &[&'a str]) -> Result<Self, String> {
        match args {
            [] | ["--version"] | ["-V"] => Ok(Self::Version),
            ["self", "look"] => Ok(Self::SelfLook),
            ["package", "check", dir] => Ok(Self::PackageCheck(dir)),
            ["remove", name] if !name.starts_with('-') => Ok(Self::Remove(name, false)),
            ["remove", name, "--yes"] if !name.starts_with('-') => Ok(Self::Remove(name, true)),
            ["remove", name, "--plan"] if !name.starts_with('-') => Ok(Self::RemovePlan(name)),
            ["data", "list"] => Ok(Self::DataList(false)),
            ["data", "list", "--json"] => Ok(Self::DataList(true)),
            ["data", "copy", name] if !name.starts_with('-') => Ok(Self::DataCopy(name)),
            ["data", "delete", name, rest @ ..] if !name.starts_with('-') => {
                let yes = rest.last() == Some(&"--yes");
                let items = &rest[..rest.len() - usize::from(yes)];
                match items.is_empty() {
                    true => Err("say what to delete; `odiseus data list` names it".into()),
                    false => Ok(Self::DataDelete(
                        name,
                        items.iter().map(|i| (*i).to_owned()).collect(),
                        yes,
                    )),
                }
            }
            ["prepare", names @ ..]
                if !names.is_empty() && names.iter().all(|n| package::official(n).is_some()) =>
            {
                Ok(Self::Prepare(names.to_vec()))
            }
            ["install", dir, rest @ ..] => match InstallArgs::parse(rest)? {
                a if a.key_file.is_some() || a.without_photos || a.unencrypted => Err(
                    "--key-file, --without-copies and --unencrypted are only for restore".into(),
                ),
                a if a.rollback || a.finish => Err("that is only for update".into()),
                a => Ok(Self::Install(dir, a)),
            },
            ["backup", "key"] => Ok(Self::BackupKey),
            ["backup", "use-key", recipient] => Ok(Self::BackupUseKey(recipient)),
            ["backup", "resume"] => Ok(Self::BackupResume),
            ["backup", "now"] => Ok(Self::Backup(None)),
            ["copies" | "photos"] => Ok(Self::Photos),
            ["copies" | "photos", "get", id, what, to] => Ok(Self::PhotosGet(id, what, to)),
            // For the panel: `lost` makes its list, and `hand` leaves what it downloads.
            ["copies", "lost"] => Ok(Self::Lost),
            ["copies", "hand", "file", id, what] => Ok(Self::Hand(id, what, false)),
            ["copies", "hand", "folder", id, what] => Ok(Self::Hand(id, what, true)),
            ["copies" | "photos", "copy"] => Ok(Self::PhotosCopy),
            ["copies" | "photos", "stop"] => Ok(Self::PhotosStop),
            ["copies" | "photos", "moved"] => Ok(Self::PhotosMoved),
            ["backup", "every"] => Err("every what? day or week".into()),
            ["backup", "off"] => Ok(Self::BackupEvery(saving::Every::Never, None)),
            ["backup", "every", when @ ("day" | "week"), disk @ ..]
                if disk.len() < 2 && disk.iter().all(|d| !d.starts_with('-')) =>
            {
                let every = match *when {
                    "day" => saving::Every::Day,
                    _ => saving::Every::Week,
                };
                Ok(Self::BackupEvery(every, disk.first().copied()))
            }
            ["backup", dest] if !dest.starts_with('-') => Ok(Self::Backup(Some(dest))),
            ["restore", file, rest @ ..] if !file.starts_with('-') => {
                match InstallArgs::parse(rest)? {
                    a if a.rollback || a.finish => Err("that is only for update".into()),
                    a => Ok(Self::Restore(file, a)),
                }
            }
            ["update", service, dir, rest @ ..] if !service.starts_with('-') => {
                Ok(Self::Update(service, dir, InstallArgs::parse(rest)?))
            }
            ["doctor", "--json"] => Ok(Self::Look),
            ["stop", app] if !app.starts_with('-') => Ok(Self::Stop(app)),
            ["start", app] if !app.starts_with('-') => Ok(Self::Start(app)),
            ["restart", app] if !app.starts_with('-') => Ok(Self::Restart(app)),
            ["doctor"] => Ok(Self::Doctor(None)),
            ["doctor", service] if !service.starts_with('-') => Ok(Self::Doctor(Some(service))),
            ["password"] => Ok(Self::Password),
            ["service", "install"] => Ok(Self::ServiceInstall),
            ["panel", "link"] => Ok(Self::PanelLink { phone: false }),
            ["panel", "link", "--phone"] => Ok(Self::PanelLink { phone: true }),
            ["name", "set", name] if !name.starts_with('-') => Ok(Self::NameSet(name)),
            ["name", "off"] => Ok(Self::NameOff),
            ["name", "care"] => Ok(Self::NameCare),
            ["network"] => Ok(Self::Network),
            ["network", "allow", range] => Ok(Self::NetworkAllow(range)),
            ["network", "remove", range] => Ok(Self::NetworkRemove(range)),
            ["network", "apply"] => Ok(Self::NetworkApply),
            ["downloads"] => Ok(Self::Downloads),
            ["downloads", "protect", file, rest @ ..] if !file.starts_with('-') => {
                protect_args(file, rest).ok_or_else(|| USAGE.to_owned())
            }
            ["downloads", "unprotected"] => Ok(Self::DownloadsOpen(true)),
            ["downloads", "stop"] => Ok(Self::DownloadsOpen(false)),
            ["downloads", "check"] => Ok(Self::DownloadsCheck),
            ["video", "add"] => Ok(Self::Video(VideoWhat::Add)),
            ["video", "remove"] => Ok(Self::Video(VideoWhat::Remove)),
            ["video", "stop"] => Ok(Self::Video(VideoWhat::Stop)),
            // What the unit runs.
            ["video", "run"] => Ok(Self::Video(VideoWhat::Run)),
            ["video", "answer"] => Ok(Self::Video(VideoWhat::Answer)),
            ["video", "look", url] => Ok(Self::Video(VideoWhat::Look(url))),
            ["video", "get", url] => Ok(Self::Video(VideoWhat::Get(url, false))),
            ["video", "get", url, "--sound"] => Ok(Self::Video(VideoWhat::Get(url, true))),
            ["language", "check"] => Ok(Self::LanguageCheck),
            ["language", "leave", app, id] => Ok(Self::LanguageTitle(app, id, false)),
            ["language", "search", app, id] => Ok(Self::LanguageTitle(app, id, true)),
            ["language", "account"] => Ok(Self::LanguageAccount(None)),
            ["language", "account", "--from", file] => Ok(Self::LanguageAccount(Some(file))),
            ["language", "set", id] if !id.starts_with('-') => Ok(Self::LanguageSet(id, None)),
            ["language", "set", id, "--subtitles", other] if !id.starts_with('-') => {
                Ok(Self::LanguageSet(id, Some(other)))
            }
            ["notices", "test", id] => Ok(Self::NoticesTest(id)),
            ["outside", "on"] => Ok(Self::OutsideOn),
            ["outside", "off"] => Ok(Self::OutsideOff),
            ["serve"] => Ok(Self::Serve),
            ["service", "prepare"] => Ok(Self::ServicePrepare),
            ["screen"] => Ok(Self::Screen),
            ["stick", "look"] => Ok(Self::StickLook),
            ["stick", "start"] => Ok(Self::StickStart),
            ["job", id] => id.parse().map(Self::Job).map_err(|_| "not a job".into()),
            ["take", dir, size, "--", path] => size
                .parse()
                .map(|size| Self::Take(dir, size, path))
                .map_err(|_| "not a size".into()),
            ["status"] => Ok(Self::Status),
            ["manual", id, "on"] if !id.is_empty() => Ok(Self::Manual(id, true)),
            ["manual", id, "off"] if !id.is_empty() => Ok(Self::Manual(id, false)),
            _ => Err("invalid command or arguments".into()),
        }
    }
}

fn package_check(name: &str) -> ExitCode {
    match package::read(name) {
        Ok((p, _)) => {
            println!(
                "{} {}: ok ({} services, {} connections)",
                p.name,
                p.version,
                p.services.len(),
                p.connections.len()
            );
            ExitCode::SUCCESS
        }
        Err(problems) => {
            for p in &problems {
                eprintln!("{name}: {p}");
            }
            eprintln!("{} problem(s) found", problems.len());
            ExitCode::from(1)
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct InstallArgs {
    yes: bool,
    data_root: Option<PathBuf>,
    /// Only from inside: part of another command, which says what it does itself.
    quiet: bool,
    /// With `yes`, from inside: ask all the same about what somebody changed by hand.
    ask: bool,
    /// Only for `update`: go back from an unfinished one.
    rollback: bool,
    /// Only for `update`: end an unfinished one, and nothing else.
    finish: bool,
    /// Only for `install`: put back this operation's setting, though somebody changed it.
    replace: Option<String>,
    /// With `replace`: the change that the person saw.
    seen: Option<String>,
    /// Only for `install`: say what it would do, as JSON for the panel, and stop.
    plan: bool,
    /// Only for `install`: if what the new package keeps goes in the second copy.
    second_copy: Option<bool>,
    /// Only for `restore`: the user knows that the photos do not come.
    without_photos: bool,
    /// Only for `restore`: a backup without encryption is wanted.
    unencrypted: bool,
    /// Only for `restore`: the file with the key, instead of asking for it.
    key_file: Option<PathBuf>,
}

impl InstallArgs {
    fn parse(rest: &[&str]) -> Result<Self, String> {
        let mut a = InstallArgs::default();
        let mut it = rest.iter();
        while let Some(x) = it.next() {
            match *x {
                "--yes" | "-y" => a.yes = true,
                "--data-root" => {
                    a.data_root = Some(PathBuf::from(it.next().ok_or("--data-root needs a path")?))
                }
                "--rollback" => a.rollback = true,
                "--finish" => a.finish = true,
                "--without-copies" | "--without-photos" => a.without_photos = true,
                "--plan" => a.plan = true,
                "--unencrypted" => a.unencrypted = true,
                "--second-copy" => {
                    a.second_copy = match it.next() {
                        Some(&"yes") => Some(true),
                        Some(&"no") => Some(false),
                        _ => return Err("--second-copy needs yes or no".into()),
                    }
                }
                "--key-file" => {
                    a.key_file = Some(PathBuf::from(it.next().ok_or("--key-file needs a path")?))
                }
                "--replace" => {
                    a.replace = Some((*it.next().ok_or("--replace needs an operation")?).to_owned())
                }
                "--seen" => a.seen = Some((*it.next().ok_or("--seen needs a value")?).to_owned()),
                other => return Err(format!("unknown option {other}")),
            }
        }
        if a.replace.is_some() != a.seen.is_some() {
            return Err(
                "--replace and --seen go together; `odiseus doctor --json` has both".into(),
            );
        }
        Ok(a)
    }
}

fn caddy_runs() -> bool {
    runs(&compose::container(compose::CADDY))
}

fn runs(name: &str) -> bool {
    let args = ["inspect", "-f", "{{.State.Running}}", name];
    odiseus::system::run("docker", &args, None, std::time::Duration::from_secs(15))
        .is_ok_and(|o| o.stdout.trim() == "true")
}

/// What was read before the lock may have changed while the person was being asked.
fn same_name(base: &Layout) -> Result<(), String> {
    if names::open_domain(&base.state())? == base.domain {
        Ok(())
    } else {
        Err("the name of this server changed meanwhile. Run the same command again".into())
    }
}

/// The packages that the server will have, and which of them is new or has to be kept again.
/// The folder with the installed ones means all of them, as they are.
fn to_install(
    name: &str,
    base: &Layout,
) -> Result<(Vec<installed::One>, Option<installed::One>), String> {
    let dir = places(base).package_dir();
    if Path::new(name) == dir {
        return Ok((installed::read(&dir)?, None));
    }
    let new = package::read(name).map_err(|problems| {
        let lines: Vec<String> = problems.iter().map(|p| format!("{name}: {p}")).collect();
        lines.join("\n")
    })?;
    let all = installed::with(&there(base)?, &new)?;
    let new = all.iter().find(|(p, _)| p.name == new.0.name).cloned();
    Ok((all, new))
}

/// The installed packages. None on an empty server.
fn there(base: &Layout) -> Result<Vec<installed::One>, String> {
    let dir = places(base).package_dir();
    // Without permission to look, `exists` says no: the checks of who runs this come later.
    // One left half written by a cut does not count: it was the first one.
    let half = |f: std::io::Result<std::fs::DirEntry>| {
        f.is_ok_and(|f| f.file_name().to_string_lossy().starts_with(".tmp"))
    };
    match std::fs::read_dir(&dir).is_ok_and(|mut d| d.any(|f| !half(f))) {
        true => installed::read(&dir),
        false => Ok(Vec::new()),
    }
}

/// Which data folders there are, if the version that made them did not write it down.
fn note_folders(state: &mut State, there: &package::Package, base: &Layout) -> Result<(), String> {
    let id = "host.layout";
    let made = state.operation(id).map_err(|e| e.to_string())?;
    let made = made.filter(|o| o.state == OpState::Done);
    let print = made.as_ref().and_then(|o| o.fingerprint.as_deref());
    match server::known_folders(print, there, base) {
        Some(print) => state
            .set_operation(id, OpState::Done, None, Some(&print), None)
            .map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

/// Writes down which package each app belongs to.
fn note_packages(state: &mut State, all: &[installed::One]) -> Result<(), String> {
    for (p, _) in all {
        for s in &p.services {
            state
                .add_service_use(&p.name, &p.version.to_string(), &s.name, &s.app, &s.image)
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// The images of the apps that this server does without move with their package, or they would
/// be asked for an update that never runs.
fn note_images_without(
    state: &State,
    pkg: &package::Package,
    here: &package::Package,
) -> Result<(), String> {
    for s in &pkg.services {
        if !here.services.iter().any(|h| h.name == s.name) {
            state
                .set_image(&s.name, &s.image)
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Where OpenCloud has its files, if it is in this package.
fn files_of(pkg: &package::Package, base: &Layout) -> Option<PathBuf> {
    let mut apps = pkg.services.iter();
    let app = apps.find(|s| s.app == "opencloud")?;
    compose::own_folder(pkg, &app.app, base)
}

fn loses_attributes(folder: &Path, quiet: bool) -> bool {
    let known = preflight::loses_attributes(folder);
    if known.is_none() && !quiet {
        println!(
            "NOTE: it is not known if the disk of {} can keep the extended attributes that OpenCloud needs in its files.",
            folder.display()
        );
    }
    known.unwrap_or(false)
}

/// Installs several official packages, without questions. What is there is only repaired.
fn prepare(mut names: Vec<&str>) -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    // The quickest first: there is something to use while the others come.
    names.sort_by_key(|n| (package::memory(&[n]), *n));
    names.dedup();
    // With everything that is here, also from a package of one's own.
    let mut apps = installed::apps(&places(&base).package_dir())?;
    for new in names.iter().filter_map(|n| package::official(n)) {
        let new = package::check(new).map_err(|_| "a package of Odiseus is wrong")?;
        apps.extend(new.services.into_iter().map(|s| s.app));
    }
    let memory = preflight::memory();
    let all: Vec<&str> = apps.iter().map(String::as_str).collect();
    if !odiseus::adapters::fits(memory, &all) {
        return Err(format!(
            "{} and what is already here do not fit together in the {} GB of memory of this server. Nothing was changed.",
            names.join(", "),
            preflight::sold_as(memory)
        ));
    }
    let mut failed = Vec::new();
    for name in &names {
        println!("Preparing {name}.");
        let args = InstallArgs {
            yes: true,
            ..InstallArgs::default()
        };
        // One that fails does not leave the others out.
        if install(name, args) != ExitCode::SUCCESS {
            failed.push(*name);
        }
    }
    if failed.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    Err(format!(
        "not everything is ready. When the above is solved: sudo odiseus prepare {}",
        failed.join(" ")
    ))
}

fn install(name: &str, args: InstallArgs) -> ExitCode {
    if !args.plan
        && let Err(e) = settle_package(&Layout::standard(0, 0, "Etc/UTC"), None)
    {
        eprintln!("{e}");
        return ExitCode::from(1);
    }
    let found =
        layout(args.data_root.as_ref()).and_then(|(b, g)| Ok((to_install(name, &b)?, b, g)));
    let ((all, new), base, given) = match found {
        Ok(f) => f,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    // Half deleted, it must not come back as if its data were whole (remove, R14).
    if let Some((p, _)) = &new
        && let Err(e) = not_half_deleted(&base, &p.name)
    {
        eprintln!("{e}");
        return ExitCode::from(1);
    }
    let pkg = installed::together(&all);
    let before = installed::server(&places(&base).package_dir()).ok();
    let is_there = |app: &str| {
        let mut there = before.iter().flat_map(|p| &p.services);
        there.any(|s| s.name == app)
    };

    // Only looking changes nothing.
    if !args.plan
        && let Err(e) = start_apps_left_stopped(&base)
    {
        eprintln!("{e}");
        return ExitCode::from(1);
    }
    // Preflight: reads only (installer R1, R2).
    let device_file = base.state().join("data-root-device");
    let device_before = std::fs::read(&device_file).ok();
    let first_apps = !pkg.services.is_empty() && no_data_yet(&base);
    let recorded = std::fs::read_to_string(&device_file)
        .ok()
        .filter(|_| !first_apps)
        .and_then(|s| s.trim().parse().ok());
    let mut facts = preflight::gather(&base.data_root, given, recorded, &base.state().join("lock"));
    let adds = new.is_some() && !pkg.services.iter().all(|s| is_there(&s.name));
    facts.installed &= !first_apps && !adds;
    facts.without_faces = odiseus::adapters::without_faces(&pkg);
    if adds {
        facts.memory_needed =
            odiseus::adapters::memory(pkg.services.iter().map(|s| s.app.as_str()));
        let mine = new.iter().flat_map(|(p, _)| &p.services);
        let mine = odiseus::adapters::memory(mine.map(|s| s.app.as_str()));
        let mut apps = pkg.services.iter().filter(|s| !is_there(&s.name));
        if base.domain.is_none() {
            let app = apps.clone().find(|s| odiseus::adapters::needs_name(&s.app));
            facts.needs_name = app.map(|s| s.name.clone());
        }
        let owner = server::odiseus_ids().map(|(uid, _)| uid);
        let own = apps.clone();
        let mut own = own.filter_map(|s| compose::own_folder(&pkg, &s.app, &base));
        facts.taken = own.find(|f| preflight::is_taken(f, owner));
        if let Some(f) = files_of(&pkg, &base).filter(|_| apps.any(|s| s.app == "opencloud")) {
            facts.loses_attributes = loses_attributes(&f, args.plan);
        }
        facts.fits_alone = mine < facts.memory_needed && preflight::fits(facts.memory, mine);
    }
    // Ports published by Odiseus's own Caddy, from an earlier run, are not a conflict.
    let caddy_running = caddy_runs();
    let ports: Vec<u16> = compose::published_ports(&pkg, base.domain.as_deref())
        .into_iter()
        .filter(|p| {
            !(caddy_running
                && facts
                    .ports_in_use
                    .get(p)
                    .is_some_and(|prog| preflight::is_caddy(prog)))
        })
        .collect();
    let mut problems = preflight::decide(&facts, &ports);
    if facts.without_faces {
        let edited = std::fs::read_to_string(base.override_file()).unwrap_or_default();
        if is_about(&edited, "immich-ml") {
            problems.push(format!(
                "Your {} has settings for `immich-ml`, which does not fit in this server with the rest. Take them out first, or Docker would refuse all the apps.",
                base.override_file().display()
            ));
        }
    }
    if args.plan {
        let asked = new.as_ref().map_or(&pkg, |(p, _)| p);
        let apps: Vec<&str> = asked.services.iter().map(|s| s.name.as_str()).collect();
        let plan = serde_json::json!({
            "apps": apps,
            "memory": odiseus::adapters::memory_alone(asked.services.iter().map(|s| s.app.as_str())),
            // Before adding what has to be kept: if the disk of the copies has room (R14).
            "second_copy": large::can_leave_out(asked).then(|| {
                let plan = saving::read(&base.state()).ok().flatten();
                let folder = plan.filter(|p| p.every != saving::Every::Never);
                let folder = folder.and_then(|p| saving::folder(&p).ok());
                serde_json::json!({ "free": folder.map(|f| preflight::free_bytes(&f)) })
            }),
            "folder": base.data_root,
            "without_faces": facts.without_faces,
            "free": facts.free_bytes,
            "needed": facts.min_free(),
            "docker": facts.docker_installed,
            "problems": problems,
            "disks": preflight::other_disks()
        });
        println!("{plan}");
        return ExitCode::SUCCESS;
    }
    if !problems.is_empty() {
        eprintln!("Odiseus cannot install yet:");
        for p in &problems {
            eprintln!("  - {p}");
        }
        eprintln!("Nothing was changed.");
        return ExitCode::from(1);
    }

    // What will happen (installer R3).
    if !args.quiet {
        let what: Vec<String> = match &new {
            Some((p, _)) => vec![format!("{} {}", p.name, p.version)],
            None => all
                .iter()
                .map(|(p, _)| format!("{} {}", p.name, p.version))
                .collect(),
        };
        println!(
            "Odiseus will install {} on this server:",
            what.join(" and ")
        );
        if !facts.docker_installed {
            println!("  - install Docker and its Compose plugin from Ubuntu");
        }
        println!(
            "  - create the system user `{}` and the folders under /srv/odiseus",
            server::USER
        );
        println!(
            "  - keep media and downloads in {}",
            base.data_root.display()
        );
        let start = |adds: bool| {
            let names = pkg.services.iter().map(|s| s.name.as_str());
            names
                .filter(|n| !adds || !is_there(n))
                .collect::<Vec<_>>()
                .join(", ")
        };
        println!("  - start {}", start(adds));
        if facts.without_faces {
            println!(
                "  - keep the photos without finding faces or things in them: this server has {} GB of memory, and that needs 8",
                preflight::sold_as(facts.memory)
            );
        }
        if adds && before.as_ref().is_some_and(|b| !b.services.is_empty()) {
            println!("  - keep the apps that are already here, with their data");
        }
    }
    if !args.yes && !confirm() {
        println!("Nothing was changed.");
        return ExitCode::from(1);
    }

    // From here on, under the lock.
    if let Err(e) = make_state_dir(&base.state()) {
        eprintln!("{e}");
        return ExitCode::from(1);
    }
    let run_lock = match lock::acquire(&base.state().join("lock")) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    let mut state = match State::open(&base.state().join("odiseus.db"), &run_lock) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    let secrets = match SecretStore::open(&base.secrets(), 0) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    let places = places(&base);
    let mut base = base;
    // A new server downloads nothing until it is chosen how (protected-downloads, R1). One that
    // already did keeps doing it (R3).
    let new_downloads = adds
        && pkg
            .services
            .iter()
            .any(|s| s.app == "qbittorrent" && !is_there(&s.name))
        && !base.state().join(protection::FILE).exists();
    if new_downloads {
        if let Err(e) = protection::Choice::Held.save(&base.state()) {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
        base.downloads = protection::Gate::Held;
    }
    let ready = same_name(&base)
        .and_then(|()| check_none_is_lost(&base, &state, &all))
        .and_then(|()| check_no_update_needed(&state, &pkg))
        .and_then(|()| {
            // Another install may have ended while the person was being asked.
            let same = to_install(name, &base)?.0 == all
                && first_apps == (!pkg.services.is_empty() && no_data_yet(&base))
                && device_before == std::fs::read(&device_file).ok()
                && layout(args.data_root.as_ref())?.0.data_root == base.data_root;
            match same {
                true => Ok(()),
                false => Err("this server changed meanwhile. Run the same command again".into()),
            }
        })
        .and_then(|()| match first_apps {
            true => Ok(()),
            false => data_disk_is_there(&base),
        })
        // Again under the lock: a deletion may have begun while the person was being asked.
        .and_then(|()| match &new {
            Some((p, _)) => not_half_deleted(&base, &p.name),
            None => Ok(()),
        })
        .and_then(|()| finish_interrupted(&base))
        .and_then(|()| check_reach(&base, &pkg, &state))
        // Before the package, so that a cut never leaves apps without their folder and disk.
        .and_then(|()| keep_data_root(&base, facts.device_now.filter(|_| first_apps)))
        .and_then(|()| match (&new, args.second_copy) {
            (Some((p, _)), Some(keep)) => large::keep_in_copies(&base.apps(), p, keep),
            _ => Ok(()),
        })
        .and_then(|()| match &before {
            Some(p) => note_folders(&mut state, p, &base),
            None => Ok(()),
        })
        .and_then(|()| match &new {
            // Whatever it adds, nobody opens from outside until it is chosen (remove, R8).
            Some(new) => {
                let added = new.0.services.iter().map(|s| s.name.as_str());
                let added: Vec<&str> = added.filter(|app| !is_there(app)).collect();
                service::forget_outside(&added)?;
                installed::save(&places.package_dir(), new)
            }
            None => Ok(()),
        })
        .and_then(|()| finish_removal(&base, &mut state))
        .and_then(|()| note_packages(&mut state, &all))
        // What is here again is not of something removed.
        .and_then(|()| {
            let here: Vec<&str> = all.iter().map(|(p, _)| p.name.as_str()).collect();
            removed::forget(&base.state(), &here)
        });
    if let Err(e) = ready {
        eprintln!("{e}");
        return ExitCode::from(1);
    }

    let off = match state.off() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    let ops = plan::plan(&pkg);
    let pkg = Arc::new(pkg);
    let installed = base.state().join(preflight::INSTALLED);
    let state_dir = base.state();
    // Before the others start, so that they find its memory free.
    server::remove_faces_finder(&pkg);
    let held = base.downloads == protection::Gate::Held;
    let runner: Arc<dyn Runner> = Arc::new(ServerRunner {
        package: Arc::clone(&pkg),
        base,
        secrets: Arc::clone(&secrets),
        caddy_running: caddy_running.into(),
        steps: Some(ops.iter().map(|o| o.id).collect()),
        off,
    });
    let redact = |s: &str| secrets.redact(s);
    let total = ops.len();
    if !args.quiet {
        println!(
            "Running {total} steps. This can take a while the first time (images are downloaded)."
        );
    }
    let interactive = can_prompt_drift(
        args.yes && !args.ask,
        std::io::stdin().is_terminal(),
        std::io::stdout().is_terminal(),
    );
    if let Some(id) = &args.replace
        && !ops
            .iter()
            .any(|o| o.id == id && runner.supports_overwrite(o))
    {
        eprintln!("`{id}` is not something that Odiseus can put back.");
        return ExitCode::from(1);
    }
    let mut replaced = false;
    let result = engine::run_with_choices(
        &ops,
        runner,
        &mut state,
        Timing::default(),
        &redact,
        &mut |drift| {
            if args.replace.as_deref() == Some(drift.operation) {
                replaced = true;
                if args.seen.as_ref() != Some(&drift.seen) {
                    eprintln!(
                        "`{}` was changed again since you looked at it.",
                        drift.operation
                    );
                    return Choice::Stop;
                }
                return Choice::Overwrite;
            }
            drift_choice(
                drift,
                interactive,
                &mut std::io::stdin().lock(),
                &mut std::io::stdout().lock(),
            )
        },
    );
    if let Some(id) = args.replace.as_ref().filter(|_| !replaced) {
        let left = |r: &engine::RunReport| {
            r.manual.contains(id) || r.skipped.iter().any(|s| s.operation == *id)
        };
        if result.as_ref().is_ok_and(left) {
            eprintln!("`{id}` was not put back: it is left to you, or needs something that is.");
            return ExitCode::from(1);
        }
        println!("NOTE: `{id}` was not put back: it was already right, or nobody got to it.");
    }
    let here = places.clone();
    if let Err(e) = Containers::new(places).forget_running() {
        println!("NOTE: {e}");
    }
    let mut partial = false;
    if let Ok(report) = &result {
        partial = !report.manual.is_empty() || !report.skipped.is_empty();
        for id in &report.manual {
            println!("MANUAL: {id} (left to you)");
        }
        for skip in &report.skipped {
            println!(
                "SKIPPED: {} (dependency {} is manual or skipped)",
                skip.operation, skip.dependency
            );
        }
    }
    match result.map(|r| r.outcome) {
        Ok(Outcome::Completed) => {
            if let Err(e) = std::fs::write(&installed, "") {
                eprintln!("NOTE: {}: {e}", installed.display());
            }
            let _ = std::fs::remove_file(installed.with_file_name(REMOVING));
            if let Err(e) = server::keep_faces(&state_dir, &pkg, &secrets) {
                eprintln!(
                    "NOTE: the settings of the photos app were not changed: {e}. The next `odiseus install` tries again."
                );
            }
            if !pkg.services.is_empty() {
                backup::forget_restore(&here);
            }
            if partial {
                println!(
                    "Finished with manual operations; skipped steps were not checked or applied."
                );
            } else if !args.quiet {
                println!("Done: all {total} steps are in place.");
                finish_message(&pkg, &secrets);
                if held {
                    println!(
                        "\nNothing is downloaded until you choose how. With a VPN, recommended:\n  sudo odiseus downloads protect <its WireGuard file>\nOr without protection, so that others see the address of your home:\n  sudo odiseus downloads unprotected"
                    );
                }
            }
            ExitCode::SUCCESS
        }
        Ok(Outcome::Stopped { operation, reason }) => {
            eprintln!(
                "Stopped at `{operation}`: {}",
                redact(&format!("{reason:?}"))
            );
            eprintln!("Fix the cause and run the same command again; finished steps are kept.");
            ExitCode::from(1)
        }
        Ok(Outcome::Interrupted { operation }) => {
            eprintln!("Interrupted at `{operation}`. Run the same command again to carry on.");
            ExitCode::from(1)
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}

/// The package that is being removed, until nothing of it is left running.
const REMOVING: &str = "removing.toml";

fn removing(base: &Layout) -> Option<package::Package> {
    let text = std::fs::read_to_string(base.state().join(REMOVING)).ok();
    text.and_then(|t| package::check(&t).ok())
}

/// Has the user written something for `app` in this compose file?
fn is_about(edited: &str, app: &str) -> bool {
    edited.lines().any(|l| {
        let l = l.trim_start();
        let quote = l.chars().next().filter(|c| matches!(c, '"' | '\''));
        let rest = l.trim_start_matches(['"', '\'']).strip_prefix(app);
        let rest = rest.map(|r| quote.map_or(r, |q| r.strip_prefix(q).unwrap_or(r)));
        rest.is_some_and(|r| r.trim_start().starts_with(':'))
    })
}

/// What removing a package would take away and what would stay.
struct Removal {
    gone: package::Package,
    rest: package::Package,
}

impl Removal {
    fn look(base: &Layout, name: &str) -> Result<Removal, String> {
        let (gone, rest) = installed::without(there(base)?, name)?;
        Ok(Removal { gone, rest })
    }

    /// The apps that are taken away, and the ones that stay because another package uses them.
    fn apps(&self) -> (Vec<&str>, Vec<&str>) {
        let mine = apps_of(&self.gone, &[&self.rest]);
        let shared = self.gone.services.iter().map(|s| s.name.as_str());
        let shared = shared.filter(|n| !mine.contains(n)).collect();
        (mine, shared)
    }

    /// What stops it before anything changes (spec: remove, R7).
    fn check(&self, base: &Layout) -> Result<(), String> {
        if large::progress(&base.state()).is_some() {
            return Err("your files are being copied to the other disk. Wait until it ends, or stop it: sudo odiseus photos stop".into());
        }
        let edited = match std::fs::read_to_string(base.override_file()) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(format!(
                    "cannot read {}: {e}",
                    base.override_file().display()
                ));
            }
            text => text.unwrap_or_default(),
        };
        match self.apps().0.iter().find(|app| is_about(&edited, app)) {
            Some(app) => Err(format!(
                "your {} has settings for `{app}`. Take them out first, or Docker would refuse all the apps. Nothing was changed.",
                base.override_file().display()
            )),
            None => Ok(()),
        }
    }
}

/// Something else that is running, such as a backup, or an update that was cut.
fn unfinished_work(base: &Layout) -> Result<(), String> {
    let db = base.state().join("odiseus.db");
    if !db.exists() {
        return Ok(());
    }
    let run_lock = passing_lock(base)?;
    let state = State::open_to_look(&db, &run_lock).map_err(|e| e.to_string())?;
    match state.unfinished_update().map_err(|e| e.to_string())? {
        Some(u) => Err(update::unfinished_message(&u)),
        None => Ok(()),
    }
}

/// What removing would do, as data for the panel. It changes nothing (spec: remove, R2).
fn remove_plan(name: &str) -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    let removal = Removal::look(&base, name)?;
    let (mine, shared) = removal.apps();
    // Without its disk, the size below would say that there is almost nothing.
    let stops = data_disk_is_there(&base).and_then(|()| removal.check(&base));
    let problem = stops.and_then(|()| unfinished_work(&base)).err();
    let data = removed::places(&base, &removal.gone, &removal.rest);
    let stays: Vec<String> = there(&base)?
        .into_iter()
        .map(|(p, _)| p.name)
        .filter(|n| n != name && n != installed::BASE)
        .collect();
    let plan = serde_json::json!({
        "package": name,
        "goes": mine,
        "shared": shared,
        "stays": stays,
        "bytes": removed::size(&data),
        "folder": base.data_root,
        "problem": problem,
    });
    println!("{plan}");
    Ok(ExitCode::SUCCESS)
}

/// Takes a package away, but for the apps that another one uses. Its data stays (spec:
/// several-packages, R6, and remove). Repeating it carries on.
fn remove(name: &str, yes: bool) -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    let places = places(&base);
    let dir = places.package_dir();
    let going = base.state().join(REMOVING);
    let db = base.state().join("odiseus.db");
    if !db.exists() {
        return Err("nothing is installed, or this needs sudo".into());
    }
    // Installed again after a removal that was cut, it is there and nothing is half done.
    let is_there = |name: &str| Ok::<_, String>(there(&base)?.iter().any(|(p, _)| p.name == name));
    let half = removing(&base);
    if half.is_some_and(|p| p.name == name) && !is_there(name)? {
        println!("Going on with what was left of removing `{name}`.");
    } else {
        let removal = Removal::look(&base, name)?;
        removal.check(&base)?;
        let (gone, rest) = (&removal.gone, &removal.rest);
        let (mine, shared) = removal.apps();
        println!("Odiseus will remove `{name}`:");
        if !mine.is_empty() {
            println!("  - take away {}", mine.join(", "));
        }
        if !shared.is_empty() {
            println!(
                "  - leave {}, which another package uses",
                shared.join(", ")
            );
        }
        println!(
            "  - delete none of their data: settings in {}, and your files in {}",
            base.apps().display(),
            base.data_root.display()
        );
        let kept = gone.folders.iter().filter(|f| f.is_kept());
        let kept = kept.filter(|k| !rest.folders.iter().any(|f| f.role == k.role));
        let kept: Vec<String> = kept.map(|f| f.default.clone()).collect();
        for f in &kept {
            println!(
                "  - stop making the second copy of {}. The copies that there are stay",
                base.data_root.join(f).display()
            );
        }
        if !yes && !confirm() {
            println!("Nothing was changed.");
            return Ok(ExitCode::from(1));
        }
        let run_lock = lock::acquire(&base.state().join("lock")).map_err(|e| e.to_string())?;
        finish_interrupted(&base)?;
        // What `install` would refuse, before anything changes.
        data_disk_is_there(&base)?;
        // An update that was cut may still have to say what the other packages have now.
        settle_package(&base, Some(&run_lock))?;
        let state = State::open(&db, &run_lock).map_err(|e| e.to_string())?;
        if let Some(u) = state.unfinished_update().map_err(|e| e.to_string())? {
            return Err(update::unfinished_message(&u));
        }
        let half = removing(&base);
        let half = match &half {
            Some(p) => !is_there(&p.name)?,
            None => going.exists(),
        };
        if half {
            return Err(format!(
                "another package was left half removed. First: sudo odiseus install {}",
                dir.display()
            ));
        }
        let now = Removal::look(&base, name)?;
        if (&now.gone, &now.rest) != (gone, rest) {
            return Err("this server changed meanwhile. Run the same command again".into());
        }
        now.check(&base)?;
        // Without any package left, the server still has its name and its way in (R5). It is
        // written first, and does not count while there is another one.
        if rest.services.is_empty() {
            save_no_apps(&dir, rest)?;
        }
        // Its photos and files stay, and are still out of reach of the other apps.
        keep_hidden(&base, &kept)?;
        // From here on it is not one of the packages, and whatever runs next finishes this.
        installed::take_out(&dir, name, &going)?;
    }
    let done = install(
        &dir.to_string_lossy(),
        InstallArgs {
            yes: true,
            quiet: true,
            ask: !yes,
            ..InstallArgs::default()
        },
    );
    if done != ExitCode::SUCCESS {
        eprintln!(
            "`{name}` is half removed; its data is not touched. If something that you changed by hand stops it, run this on a terminal, and it asks what to do: sudo odiseus remove {name}"
        );
    } else {
        println!(
            "Done: `{name}` is not running any more. Installing it again finds its data where it was."
        );
    }
    Ok(done)
}

/// The apps of `gone` that `rest` does not have.
fn apps_of<'a>(gone: &'a package::Package, rest: &[&package::Package]) -> Vec<&'a str> {
    let has = |n: &str| rest.iter().any(|p| p.services.iter().any(|r| r.name == n));
    let names = gone.services.iter().map(|s| s.name.as_str());
    names.filter(|n| !has(n)).collect()
}

/// Writes down that the server has no apps, beside what is there: the only package of an old
/// server has the name that `save_package` writes.
fn save_no_apps(dir: &Path, rest: &package::Package) -> Result<(), String> {
    installed::save(dir, &(rest.clone(), package::EMPTY.to_owned()))
}

fn not_half_deleted(base: &Layout, name: &str) -> Result<(), String> {
    let all = removed::read(&base.state())?;
    match all
        .iter()
        .find(|r| r.name == name && !r.deleting.is_empty())
    {
        Some(r) => Err(format!(
            "deleting the data of `{name}` did not end. First: sudo odiseus data delete {name} {}",
            r.deleting
                .iter()
                .map(|i| format!("'{}'", i.replace('\'', "'\\''")))
                .collect::<Vec<_>>()
                .join(" ")
        )),
        None => Ok(()),
    }
}

/// A package that was removed, and what is installed now, as one. None if it is installed
/// again, or its list says nothing that can be read.
fn gone_and_rest(
    base: &Layout,
    one: &removed::Removed,
) -> Result<Option<(package::Package, package::Package)>, String> {
    let there = there(base)?;
    if there.iter().any(|(p, _)| p.name == one.name) {
        return Ok(None);
    }
    let gone = package::check(&one.package)
        .map_err(|_| format!("what is written of `{}` is damaged", one.name))?;
    let rest = match there.is_empty() {
        true => package::check(package::EMPTY).map_err(|_| "the empty package is wrong")?,
        false => installed::together(&there),
    };
    Ok(Some((gone, rest)))
}

/// `odiseus data list`: what was removed, since when, and what there is to delete of it.
fn data_list(json: bool) -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    if !base.state().join("odiseus.db").exists() {
        return Err("nothing is installed, or this needs sudo".into());
    }
    data_disk_is_there(&base)?;
    let mut list = Vec::new();
    for one in removed::read(&base.state())? {
        let Some((gone, rest)) = gone_and_rest(&base, &one)? else {
            continue;
        };
        let items = leftovers::items(&base, &gone, &rest)?;
        let bytes = removed::size(&removed::places(&base, &gone, &rest));
        list.push(serde_json::json!({
            "package": one.name,
            "since": one.since,
            "bytes": bytes,
            "items": items,
            "deleting": one.deleting,
        }));
    }
    if json {
        println!("{}", serde_json::json!({ "removed": list }));
        return Ok(ExitCode::SUCCESS);
    }
    if list.is_empty() {
        println!("Nothing that was removed has data here.");
    }
    for one in &list {
        println!(
            "{} ({} MB)",
            one["package"].as_str().unwrap_or_default(),
            one["bytes"].as_u64().unwrap_or_default() / 1_000_000
        );
        if one["deleting"].as_array().is_some_and(|d| !d.is_empty()) {
            let name = one["package"].as_str().unwrap_or_default();
            if let Err(e) = not_half_deleted(&base, name) {
                println!("  {e}");
            }
        }
        for item in one["items"].as_array().into_iter().flatten() {
            println!(
                "  {}  ({} MB)",
                item["id"].as_str().unwrap_or_default(),
                item["bytes"].as_u64().unwrap_or_default() / 1_000_000
            );
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// The folders of photos or files of a removed package that nothing installed uses.
fn kept_of_removed(base: &Layout, one: &removed::Removed) -> Result<Vec<PathBuf>, String> {
    let Some((gone, rest)) = gone_and_rest(base, one)? else {
        return Ok(Vec::new());
    };
    let used = large::folders(base, &rest);
    let mut mine = large::all_folders(base, &gone);
    mine.retain(|f| !used.contains(f));
    Ok(mine)
}

/// The folders of what was removed whose copy was asked for and has not ended well yet.
fn copies_asked(base: &Layout) -> Result<Vec<(String, Vec<PathBuf>)>, String> {
    let mut asked = Vec::new();
    for one in removed::read(&base.state())? {
        if one.copy && one.copied.is_none() {
            let folders = kept_of_removed(base, &one)?;
            if !folders.is_empty() && folders.iter().all(|f| f.is_dir()) {
                asked.push((one.name, folders));
            }
        }
    }
    Ok(asked)
}

/// Writes down how the copy of what was removed ended. It is a copy only if it has the files and
/// the backup of the apps that goes with them. One that failed is not tried again on its own: it
/// could leave no room for the copies of what is installed.
fn settle_copies(
    base: &Layout,
    asked: &[(String, Vec<PathBuf>)],
    copied: bool,
    // The backup that asked for this copy, if one did; in it, its file, if it was made.
    owed: Option<Option<String>>,
) -> Result<(), String> {
    let state = base.state();
    // An update or an install may be running after hours of copying.
    let mut tries = 0;
    let _lock = loop {
        match lock::acquire(&state.join("lock")) {
            Ok(l) => break l,
            Err(_) if tries < 4320 => std::thread::sleep(std::time::Duration::from_secs(5)),
            Err(e) => return Err(e.to_string()),
        }
        tries += 1;
    };
    let failed = !copied || owed == Some(None);
    let backup = owed.flatten();
    let mut held = None;
    saving::change(&state, |plan| {
        let Some(plan) = plan else { return Ok(()) };
        let large = plan.large.clone().unwrap_or_default();
        let paired = backup
            .as_deref()
            .filter(|b| !failed && large.pair.as_deref() == Some(*b));
        if let Some(backup) = paired {
            for (name, _) in asked {
                plan.held.insert(name.clone(), backup.to_owned());
            }
            held = Some(large.id);
        }
        Ok(())
    })?;
    for (name, _) in asked {
        removed::change(&state, name, |mut r| {
            // Not if it was deleted meanwhile.
            if r.copy {
                match &held {
                    Some(id) => (r.copied, r.copied_in) = (Some(names::now()), Some(id.clone())),
                    None if failed => (r.copy, r.failed) = (false, true),
                    // It ended long after its backup: the next backup makes the two go together.
                    None => {}
                }
            }
            Some(r)
        })?;
    }
    Ok(())
}

/// `odiseus data copy`: a backup that takes the photos or files of a removed package too, to
/// make before deleting them (spec: remove, R11). It deletes nothing.
fn data_copy(name: &str) -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    let state = base.state();
    if !state.join("odiseus.db").exists() {
        return Err("nothing is installed, or this needs sudo".into());
    }
    data_disk_is_there(&base)?;
    let plan = saving::read(&state)?
        .filter(|p| !p.recipient.is_empty())
        .ok_or("backups are always encrypted, and there is no key yet: sudo odiseus backup key")?;
    let to = saving::folder(&plan)?;
    {
        let _lock = lock::acquire(&state.join("lock")).map_err(|e| e.to_string())?;
        if large::progress(&state).is_some() {
            return Err("your files are being copied now. Wait until it ends".into());
        }
        let one = removed::read(&state)?.into_iter().find(|r| r.name == name);
        let one = one.ok_or(format!("`{name}` is not in the list of what was removed"))?;
        let folders = kept_of_removed(&base, &one)?;
        let folders: Vec<PathBuf> = folders.into_iter().filter(|f| f.is_dir()).collect();
        if folders.is_empty() {
            return Err(format!("`{name}` has no files that a backup can take"));
        }
        // What these copies have already takes no more room: only what is new goes.
        let there = large::list(&base).unwrap_or_default();
        let new: Vec<PathBuf> = folders
            .into_iter()
            .filter(|f| !there.iter().any(|c| c.paths.contains(f)))
            .collect();
        let needed = removed::size(&new);
        let free = preflight::free_bytes(&to);
        if needed > free {
            return Err(format!(
                "there is not enough room in {}: {} GB are needed and {} GB are free",
                to.display(),
                needed.div_ceil(1 << 30),
                free >> 30
            ));
        }
        removed::change(&state, name, |mut r| {
            (r.copy, r.copied, r.copied_in, r.failed) = (true, None, None, false);
            Some(r)
        })?;
    }
    backup_command(None)
}

/// `odiseus data delete`: for ever (spec: remove, R10 to R15). The same words finish it.
fn data_delete(name: &str, items: &[String], yes: bool) -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    let db = base.state().join("odiseus.db");
    if !db.exists() {
        return Err("nothing is installed, or this needs sudo".into());
    }
    let find = || -> Result<_, String> {
        let all = removed::read(&base.state())?;
        let one = all.into_iter().find(|r| r.name == name);
        let one = one.ok_or(format!("`{name}` is not in the list of what was removed"))?;
        let both = gone_and_rest(&base, &one)?;
        let (gone, rest) = both.ok_or(format!("`{name}` is installed: its data is in use"))?;
        let there = leftovers::items(&base, &gone, &rest)?;
        let known = |i: &String| there.iter().any(|t| t.id == *i) || one.deleting.contains(i);
        match items.iter().find(|i| !known(i)) {
            Some(i) => Err(format!(
                "there is no `{i}` to delete; `sudo odiseus data list` names what there is"
            )),
            None => Ok((one, gone, rest)),
        }
    };
    find()?;
    if !yes {
        println!("This deletes for ever, from this server:");
        for i in items {
            println!("  - {i}");
        }
        println!("The copies that there are in your backups are not deleted.");
        print!("To go on, type DELETE: ");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        let read = std::io::stdin().lock().read_line(&mut line);
        if read.is_err() || !matches!(line.trim(), "DELETE" | "BORRAR") {
            println!("Nothing was deleted.");
            return Ok(ExitCode::from(1));
        }
    }
    let run_lock = lock::acquire(&base.state().join("lock")).map_err(|e| e.to_string())?;
    finish_interrupted(&base)?;
    data_disk_is_there(&base)?;
    if large::progress(&base.state()).is_some() {
        return Err("your files are being copied to the other disk. Wait until it ends".into());
    }
    if base.state().join(REMOVING).exists() {
        return Err(format!(
            "a removal did not end. First: sudo odiseus install {}",
            places(&base).package_dir().display()
        ));
    }
    let mut state = State::open(&db, &run_lock).map_err(|e| e.to_string())?;
    if let Some(u) = state.unfinished_update().map_err(|e| e.to_string())? {
        return Err(update::unfinished_message(&u));
    }
    let (_, gone, rest) = find()?;
    // No app of it may be running while its files go.
    let running = Containers::new(places(&base)).all()?;
    let mine = apps_of(&gone, &[&rest]);
    if let Some(app) = mine
        .iter()
        .find(|a| running.contains(&compose::container(a)))
    {
        return Err(format!(
            "`{app}` is still there. First: sudo odiseus install"
        ));
    }
    let owner = server::odiseus_ids()
        .ok_or("the odiseus user is not there")?
        .0;
    if let Some(f) = leftovers::not_ours(&base, &gone, &rest, owner).first() {
        return Err(format!(
            "{} has files of somebody else, so Odiseus did not make it: nothing was deleted",
            f.display()
        ));
    }
    leftovers::look(&base, &gone, &rest, items)?;
    removed::change(&base.state(), name, |mut r| {
        let more = items.iter().filter(|i| !r.deleting.contains(i));
        r.deleting.extend(more.cloned().collect::<Vec<_>>());
        // A copy that did not end must not be tried on what goes.
        r.copy &= r.copied.is_some();
        Some(r)
    })?;
    leftovers::delete(&base, &gone, &rest, items)?;
    let apps = leftovers::apps_that_go(&gone, &rest, items);
    // Before their records, which say that there were some.
    leftovers::forget_copies(&base, &apps)?;
    for app in &apps {
        state.forget_app(app).map_err(|e| e.to_string())?;
    }
    leftovers::forget_secrets(&base, &apps)?;
    leftovers::forget_choices(&base, &gone, &apps, Path::new(player::OWN))?;
    // The setting of the finding of faces was in that database.
    if apps.iter().any(|a| a == "immich-db") {
        match std::fs::remove_file(base.state().join(server::FACES_OFF)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(format!("cannot remove {}: {e}", server::FACES_OFF));
            }
            _ => {}
        }
    }
    // The profiles of the language are in the databases that are gone.
    if apps.iter().any(|a| a == "radarr" || a == "sonarr") {
        state
            .forget_setting(choice::SETTING)
            .map_err(|e| e.to_string())?;
        for file in [
            odiseus::shown::FILE,
            "heard.json",
            "subtitles.json",
            "waiting.json",
        ] {
            match std::fs::remove_file(base.state().join(file)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    return Err(format!("cannot remove {file}: {e}"));
                }
                _ => {}
            }
        }
    }
    let nothing = leftovers::items(&base, &gone, &rest)?.is_empty();
    // On the disks before the mark goes, or a power cut could bring files back without one.
    rustix::fs::sync();
    removed::change(&base.state(), name, |mut r| {
        r.deleting.retain(|i| !items.contains(i));
        (!nothing || !r.deleting.is_empty()).then_some(r)
    })?;
    println!("Deleted.");
    Ok(ExitCode::SUCCESS)
}

/// Takes away the containers of a package that is not one of the installed ones any more.
fn finish_removal(base: &Layout, state: &mut State) -> Result<(), String> {
    let Ok(text) = std::fs::read_to_string(base.state().join(REMOVING)) else {
        return Ok(());
    };
    let gone = package::check(&text)
        .map_err(|_| format!("{} is damaged", base.state().join(REMOVING).display()))?;
    let limit = std::time::Duration::from_secs(120);
    let there = installed::read(&places(base).package_dir())?;
    // Also if it is being installed again: Docker may still be ending what a cut run asked for,
    // and would stop an app that looked right a moment before. The steps make them again.
    let rest = there.iter().map(|(p, _)| p).filter(|p| p.name != gone.name);
    for app in apps_of(&gone, &rest.collect::<Vec<_>>()) {
        let name = compose::container(app);
        for args in [&["stop", "-t", "60", &name][..], &["rm", "-f", &name]] {
            match odiseus::system::run("docker", args, None, limit) {
                Ok(o) if o.ok() || o.stderr.contains("No such container") => {}
                Ok(o) => return Err(format!("Docker refused: {}", o.stderr.trim())),
                // Then it runs nothing, and the steps say what happens to Docker.
                Err(odiseus::system::RunError::NotFound(_)) => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        // One that was turned off is not off when it comes back.
        let start = gone.services.iter().find(|s| s.name == app);
        let start = start
            .map(|s| format!("{}.start", s.app))
            .unwrap_or_default();
        let record = state.operation(&start).map_err(|e| e.to_string())?;
        if record.is_some_and(|r| r.state == OpState::Manual) {
            state.set_manual(&start, false).map_err(|e| e.to_string())?;
        }
    }
    let downloads = |p: &package::Package| p.services.iter().any(|s| s.app == "qbittorrent");
    if downloads(&gone) && !there.iter().any(|(p, _)| downloads(p)) {
        server::remove_gate()?;
        downloads::Health::forget(&base.state());
    }
    // Unless it is being installed again already.
    if !there.iter().any(|(p, _)| p.name == gone.name) {
        // Nobody opens from outside what is not here, also if it is added again (R8).
        let rest: Vec<_> = there.iter().map(|(p, _)| p).collect();
        service::forget_outside(&apps_of(&gone, &rest))?;
        let since = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let one = removed::Removed {
            name: gone.name.clone(),
            since,
            package: text,
            deleting: Vec::new(),
            copy: false,
            copied: None,
            copied_in: None,
            failed: false,
        };
        removed::add(&base.state(), one)?;
        // The choice was of what is added: added again, it is made again.
        large::keep_in_copies(&base.apps(), &gone, true)?;
        state
            .remove_package(&gone.name)
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    let file = base.state().join(REMOVING);
    std::fs::remove_file(&file).map_err(|e| format!("cannot remove {}: {e}", file.display()))
}

/// Where the disk of the data folder is mounted.
const DATA_MOUNT: &str = "data-root-mount";

/// So that later commands find the data folder without being told again, and know its disk.
/// Each file whole or not at all, and the one that says "installed" last.
fn keep_data_root(base: &Layout, device: Option<u64>) -> Result<(), String> {
    let write = |name: &str, text: &str| names::put(&base.state().join(name), text, None);
    write("data-root", &base.data_root.to_string_lossy())?;
    // Only of the first install: a repair must not take for right the folder below a disk.
    let state = base.state();
    let known = device.is_none()
        && state.join("data-root-device").exists()
        && state.join(DATA_MOUNT).exists();
    if let Some(mount) = preflight::mount_of(&base.data_root).filter(|_| !known) {
        write(DATA_MOUNT, &mount.to_string_lossy())?;
    }
    match device {
        Some(device) => write("data-root-device", &device.to_string()),
        None => Ok(()),
    }
}

/// Only Caddy is installed, for the name of the server.
fn no_apps_yet(base: &Layout) -> bool {
    installed::server(&places(base).package_dir()).is_ok_and(|p| p.services.is_empty())
}

/// There is no data yet: no apps, nothing that is being removed, and nothing that was removed
/// left any behind.
fn no_data_yet(base: &Layout) -> bool {
    no_apps_yet(base)
        && !base.state().join(REMOVING).exists()
        && removed::read(&base.state()).is_ok_and(|r| r.is_empty())
}

/// The folders of this server. The data folder is the one given, or the one it was
/// installed with; the second value says that it is not the default.
fn layout(data_root: Option<&PathBuf>) -> Result<(Layout, bool), String> {
    let mut base = Layout::standard(0, 0, &timezone());
    // Without apps there is no data yet, so its folder can still be chosen.
    let installed = base.state().join("data-root-device").exists() && !no_data_yet(&base);
    let recorded = match std::fs::read_to_string(base.state().join("data-root")) {
        Ok(p) if installed => Some(PathBuf::from(p)),
        _ => None,
    };
    if let (Some(given), Some(recorded)) = (data_root, &recorded)
        && given != recorded
    {
        return Err(format!(
            "Odiseus was installed with its data in {}; moving it to {} is not supported yet",
            recorded.display(),
            given.display()
        ));
    }
    let chosen = data_root.cloned().or(recorded);
    let other = chosen.as_ref().is_some_and(|c| *c != base.data_root);
    if let Some(c) = chosen {
        base.data_root = c;
    }
    // Without permission to read it, the command fails later and says so.
    if std::fs::read_dir(base.state()).is_ok() {
        base.domain = names::open_domain(&base.state())?;
        // One that cannot be read is on: Caddy stays as it is, and `outside off` still works.
        base.outside = base.domain.is_some() && !matches!(tunnel::read(&base.root), Ok(None));
        base.hidden = hidden(&base)?;
        base.downloads = downloads_choice(&base)?.gate();
    }
    Ok((base, other))
}

/// The folders that packages which were removed left with what cannot be downloaded again.
const HIDDEN: &str = "hidden-folders";

fn hidden(base: &Layout) -> Result<Vec<String>, String> {
    let file = base.state().join(HIDDEN);
    match std::fs::read_to_string(&file) {
        Ok(text) => Ok(text.lines().map(str::to_owned).collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("cannot read {}: {e}", file.display())),
    }
}

fn keep_hidden(base: &Layout, more: &[String]) -> Result<(), String> {
    let mut all = hidden(base)?;
    let before = all.len();
    for f in more {
        if !all.contains(f) {
            all.push(f.clone());
        }
    }
    match all.len() == before {
        true => Ok(()),
        false => names::put(&base.state().join(HIDDEN), all.join("\n"), None),
    }
}

/// An app that the user keeps for himself is not made again, so it would go on seeing the
/// folders that it must not see from now on.
fn check_reach(base: &Layout, pkg: &package::Package, state: &State) -> Result<(), String> {
    let records = state.operations().map_err(|e| e.to_string())?;
    let records = records.into_iter().collect();
    let plan = plan::plan(pkg);
    for s in &pkg.services {
        let start = format!("{}.start", s.app);
        let start = plan.iter().copied().find(|o| o.id == start);
        let held = start.and_then(|o| doctor::held_by(&plan, &records, o));
        if let Some(held) = held
            && server::sees_too_much(pkg, base, s)?
        {
            return Err(format!(
                "`{0}` runs and is left to you ({held} is manual), so Odiseus cannot take your photos and files out of its reach. Turn it off first: sudo odiseus stop {0}. Then you can start it again, without another image or ports in compose.override.yaml",
                s.name
            ));
        }
    }
    Ok(())
}

fn runner(base: &Layout, pkg: package::Package, secrets: Arc<SecretStore>) -> ServerRunner {
    ServerRunner {
        package: Arc::new(pkg),
        base: base.clone(),
        secrets,
        caddy_running: true.into(),
        steps: None,
        off: Default::default(),
    }
}

fn places(base: &Layout) -> Places {
    Places {
        root: base.root.clone(),
    }
}

/// The apps do not start without the disk of the films: they would write below it, or forget
/// what they do not find. It looks at where the disk is mounted
/// and not at its number, which can change when the server starts.
fn data_disk_is_there(base: &Layout) -> Result<(), String> {
    let recorded = std::fs::read_to_string(base.state().join(DATA_MOUNT)).ok();
    // Until there is a disk recorded, the folder can still be chosen.
    let recorded = recorded.filter(|_| base.state().join("data-root-device").exists());
    let now = preflight::mount_of(&base.data_root);
    let now = now.as_ref().map(|m| m.to_string_lossy());
    // One installed by an older Odiseus has nothing to compare with.
    match recorded.is_some() && recorded.as_deref() != now.as_deref() {
        true => Err(format!(
            "the disk with {} is not mounted, so nothing starts the apps now: they would not find their files",
            base.data_root.display()
        )),
        false => Ok(()),
    }
}

/// What an interrupted backup or restore left, before doing anything else.
fn finish_interrupted(base: &Layout) -> Result<(), String> {
    let places = places(base);
    places.check_no_cut_restore()?;
    if !places.apps_left_stopped() {
        return Ok(());
    }
    if let Err(e) = data_disk_is_there(base) {
        println!("NOTE: {e}");
        return Ok(());
    }
    // Without Docker no app is stopping, and `install` is what brings it back.
    let limit = std::time::Duration::from_secs(20);
    if !odiseus::system::run("docker", &["info"], None, limit).is_ok_and(|o| o.ok()) {
        println!("NOTE: Docker does not answer, so the apps of an interrupted backup wait.");
        return Ok(());
    }
    // One that cannot start must not keep the user from the command that repairs it.
    if let Some(not_started) = Containers::new(places.clone()).recover()? {
        println!("NOTE: {not_started}");
    }
    Ok(())
}

/// The same, before checks that could fail for other reasons and leave the apps stopped.
fn start_apps_left_stopped(base: &Layout) -> Result<(), String> {
    if !places(base).apps_left_stopped() {
        return Ok(());
    }
    let _lock = lock::acquire(&base.state().join("lock")).map_err(|e| e.to_string())?;
    finish_interrupted(base)
}

/// `odiseus backup key`: a new key, shown once. This server keeps only the half that encrypts.
fn backup_key() -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    if !base.state().join("odiseus.db").exists() {
        return Err("nothing is installed yet, or this needs sudo".into());
    }
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return Err("this shows a secret: run it yourself in a terminal".into());
    }
    if saving::read(&base.state())?.is_some() {
        println!(
            "There is a key already. With a new one, the backups made until now still need the old one."
        );
        if !confirm() {
            return Ok(ExitCode::from(1));
        }
    }
    let (key, recipient) = saving::new_key();
    println!(
        "This is the key of your backups:\n\n{key}\n\nKeep it outside this server, such as in your password manager. It is not shown again, and\nwithout it nobody can open a backup, not even Odiseus."
    );
    for _ in 0..3 {
        print!(
            "When you have it, type its last {} characters: ",
            saving::PROOF
        );
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        std::io::stdin()
            .lock()
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        if saving::proves(&key, &line) {
            saving::use_key(&base.state(), &recipient)?;
            println!("Done. To make backups by themselves: sudo odiseus backup every day <disk>");
            return Ok(ExitCode::SUCCESS);
        }
        println!("Those are not its last characters.");
    }
    Err("The key was not changed.".into())
}

fn backup_resume() -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    let places = places(&base);
    let _lock = lock::acquire(&base.state().join("lock")).map_err(|e| e.to_string())?;
    places.check_no_cut_restore()?;
    data_disk_is_there(&base)?;
    Containers::new(places).recover()?.map_or(Ok(()), Err)?;
    println!("The apps are running again.");
    Ok(ExitCode::SUCCESS)
}

fn backup_use_key(recipient: &str) -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    if !base.state().join("odiseus.db").exists() {
        return Err("nothing is installed yet, or this needs sudo".into());
    }
    saving::use_key(&base.state(), recipient)?;
    println!("Done: backups are for the new key.");
    Ok(ExitCode::SUCCESS)
}

fn backup_every(every: saving::Every, disk: Option<&str>) -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    if !base.state().join("odiseus.db").exists() {
        return Err("nothing is installed yet, or this needs sudo".into());
    }
    let disk = match disk {
        Some(d) => Some(std::fs::canonicalize(d).map_err(|e| format!("{d}: {e}"))?),
        None => None,
    };
    saving::schedule(
        &base.state(),
        &base.root,
        disk.as_deref(),
        every,
        names::now(),
    )?;
    let plan = saving::read(&base.state())?.unwrap_or_default();
    match every {
        saving::Every::Never => println!("Done: no more backups by themselves."),
        _ => println!(
            "Done: a backup in {} at night, and the last {} stay. The first one is tonight.\nTo make one now: sudo odiseus backup now",
            plan.folder.display(),
            saving::KEPT
        ),
    }
    if every != saving::Every::Never && plan.on_own_disk(&base.root) {
        println!("WARNING: it is the disk of the apps. If it fails you lose both.");
    }
    Ok(ExitCode::SUCCESS)
}

/// Writes one file with the apps' data, settings and passwords (backup-and-restore). Always
/// encrypted (scheduled-backups).
fn backup_command(dest: Option<&Path>) -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    let state = base.state();
    let db = std::fs::metadata(state.join("odiseus.db"));
    db.map_err(|_| "nothing is installed yet, or this needs sudo")?;
    let run_lock = lock::acquire(&state.join("lock")).map_err(|e| e.to_string())?;
    // First of all: what follows can fail, and a cut backup left the apps stopped. If one of
    // them cannot start, the others are saved all the same.
    // A backup starts again what it stops, so it waits for the disk too.
    let recovered = data_disk_is_there(&base).and_then(|()| finish_interrupted(&base));
    let plan = saving::read(&state)?
        .ok_or("backups are always encrypted, and there is no key yet: sudo odiseus backup key")?;
    let mut written = None;
    if let Some(dest) = dest {
        recovered?;
        return make_backup(dest, &plan.recipient, &run_lock, &mut written);
    }
    saving::begins(&state, names::now())?;
    // Also this failure is written down, so that it is told and not tried all the time.
    let result = recovered
        .and_then(|()| saving::folder(&plan))
        .and_then(|to| make_backup(&to, &plan.recipient, &run_lock, &mut written));
    let ended = match (&written, &result) {
        (Some(file), _) => Ok(file.as_path()),
        (None, Err(e)) => Err(e.as_str()),
        (None, Ok(_)) => Err("no file was written"),
    };
    let after = result.as_ref().err().map(String::as_str);
    let photos = has_photos(&base);
    saving::ended(&state, &plan, ended, after, photos, names::now())?;
    drop(run_lock);
    // Also if the rest failed: they are not in it, and nobody can download them again.
    if photos {
        let me = std::env::current_exe().map_err(|e| e.to_string())?;
        match large::start(&me.to_string_lossy()) {
            Ok(()) => println!(
                "Your photos and files are being copied now, and the first time can take hours. You can close this.\nHow it goes: sudo journalctl -u {} -f",
                large::UNIT
            ),
            // It is written down as pending, and the service tries it again.
            Err(e) => println!("NOTE: the second copy of your things did not start: {e}"),
        }
    }
    result
}

/// What `backup now` leaves running: the copy of the folders that cannot be downloaded again.
fn photos_copy() -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    let pkg = installed::server(&places(&base).package_dir())
        .map_err(|_| "nothing is installed yet, or this needs sudo")?;
    let mut folders = large::folders(&base, &pkg);
    let asked = copies_asked(&base)?;
    folders.extend(asked.iter().flat_map(|(_, f)| f.clone()));
    if folders.is_empty() {
        large::nothing_to_copy(&base)?;
        println!("The installed apps have no folder that needs this copy.");
        return Ok(ExitCode::SUCCESS);
    }
    let secrets = SecretStore::open_existing(&base.secrets(), 0).map_err(|e| e.to_string())?;
    let secrets = Arc::new(secrets);
    let there = Containers::new(places(&base)).all().unwrap_or_default();
    let ready = data_disk_is_there(&base).and_then(|()| {
        update::check_own_folders(&runner(&base, pkg, Arc::clone(&secrets)), &there)
    });
    // Not a failure of the one that runs, which says how it ends.
    if large::progress(&base.state()).is_some() {
        return Err("the folders are being copied already".into());
    }
    // Who asked for this copy, and the backup of the apps if it was made.
    let owed = saving::read(&base.state())?.and_then(|p| p.large?.owed);
    let owed = owed.map(|o| o.backup);
    let result = large::copy(&base, &secrets, &folders, ready, names::now);
    if !asked.is_empty() {
        settle_copies(&base, &asked, result.is_ok(), owed)?;
    }
    result?;
    println!("Done: what was new in your photos and files is copied.");
    Ok(ExitCode::SUCCESS)
}

/// The copies of the photos.
fn photos() -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    let copies = large::list(&base)?;
    for c in &copies {
        let lacks = if c.whole() {
            ""
        } else {
            "  some file is missing in it"
        };
        println!("{}  {}{lacks}", &c.id[..8.min(c.id.len())], c.day());
    }
    if let Some(c) = copies.first() {
        let id = &c.id[..8.min(c.id.len())];
        println!(
            "To bring something back: sudo odiseus copies get {id} <folder>/<name> <new folder>"
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn photos_get(id: &str, what: &str, to: &str) -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    let to = std::path::absolute(to).map_err(|e| e.to_string())?;
    match large::bring_one(&base, id, Path::new(what), &to)? {
        Back::All => {
            println!("Done: it is in {}.", to.display());
            Ok(ExitCode::SUCCESS)
        }
        Back::Cut { folder, why } => Err(format!(
            "it was stopped before the end: {why}. Run it again. What came until then is in {}",
            folder.display()
        )),
        Back::Some { folder, lost } => {
            println!(
                "The copy is damaged. What came back is in {}, and {} files are wrong or missing, such as {}.",
                folder.display(),
                lost.len(),
                large::some(&lost)
            );
            Ok(ExitCode::from(1))
        }
    }
}

fn lost_look() -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    let pkg = installed::server(&places(&base).package_dir())
        .map_err(|_| "nothing is installed yet, or this needs sudo")?;
    // Also what was left out since: older copies hold it, and it is still where it was.
    let kept: Vec<PathBuf> = large::all_folders(&base, &pkg)
        .iter()
        .filter_map(|f| f.strip_prefix(&base.data_root).ok().map(Path::to_owned))
        .collect();
    let n = lost::look(&base, &kept, Path::new(lost::DIR), &|| {
        data_disk_is_there(&base)
    })?;
    println!("Done: {n} files of the copies are not here like that.");
    Ok(ExitCode::SUCCESS)
}

fn lost_hand(copy: &str, what: &str, folder: bool) -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    let got = lost::hand(&base, Path::new(lost::DIR), copy, Path::new(what), folder)?;
    println!("Done: {} can be downloaded in the panel.", got.name);
    Ok(ExitCode::SUCCESS)
}

fn photos_stop() -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    large::stop(&base)?;
    println!("Stopped. What was copied is not copied again: the next backup carries on.");
    Ok(ExitCode::SUCCESS)
}

fn photos_moved() -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    large::moved(&base)?;
    println!("Done: the next copy takes your photos and files from where they are now.");
    Ok(ExitCode::SUCCESS)
}

/// Do the installed apps have photos?
fn has_photos(base: &Layout) -> bool {
    let pkg = installed::server(&places(base).package_dir());
    pkg.is_ok_and(|p| !large::folders(base, &p).is_empty())
        || copies_asked(base).is_ok_and(|a| !a.is_empty())
}

/// The secrets without which the apps of a backup would not work again.
fn needed_secrets(pkg: &package::Package, made: impl Fn(&str) -> bool) -> Vec<String> {
    let mut needed = Vec::new();
    for s in &pkg.services {
        if made(&format!("{}.ready", s.app)) && matches!(&*s.app, "sonarr" | "radarr" | "prowlarr")
        {
            needed.extend([format!("{}.api_key", s.name), format!("{}.env", s.name)]);
        }
    }
    if pkg.services.iter().any(|s| s.app == "immich-db") && made("immich-db.ready") {
        for s in pkg.services.iter().filter(|s| s.app.starts_with("immich")) {
            if compose::uses_env_file(&s.app) {
                needed.push(format!("{}.env", s.name));
            }
            if s.app == "immich-db" {
                needed.push(format!("{}.password", s.name));
            }
        }
    }
    for s in pkg.services.iter().filter(|s| s.app == "opencloud") {
        if made("opencloud.ready") {
            needed.push(format!("{}.env", s.name));
        }
    }
    for s in pkg.services.iter().filter(|s| s.app == "navidrome") {
        if made("navidrome.ready") {
            needed.extend([
                format!("{}.encryption_key", s.name),
                format!("{}.env", s.name),
            ]);
        }
    }
    // These take the password before their login counts as done.
    let first = [
        "qbittorrent.config",
        "jellyfin.first_run",
        "immich.first_run",
        "navidrome.first_run",
        "audiobookshelf.first_run",
        "mealie.first_run",
    ];
    if first.iter().chain(adapters::LOGINS).any(|id| made(id)) {
        needed.push("admin.password".into());
    }
    needed
}

fn make_backup(
    dest: &Path,
    recipient: &str,
    run_lock: &lock::RunLock,
    written: &mut Option<PathBuf>,
) -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    let places = places(&base);
    settle_package(&base, Some(run_lock))?;
    let db = base.state().join("odiseus.db");
    let mut state = State::open(&db, run_lock).map_err(|e| e.to_string())?;
    if let Some(u) = state.unfinished_update().map_err(|e| e.to_string())? {
        return Err(update::unfinished_message(&u));
    }
    let outdated = "run `odiseus install <package>` once with the installed package first";
    let pkg = installed::server(&places.package_dir()).map_err(|_| outdated.to_owned())?;
    for s in &pkg.services {
        let image = state.service_image(&s.name).map_err(|e| e.to_string())?;
        if image.as_ref() != Some(&s.image) {
            return Err(outdated.into());
        }
    }
    let (uid, gid) = server::odiseus_ids().ok_or("the odiseus user does not exist")?;
    let date = odiseus::system::run(
        "date",
        &["+%Y%m%d-%H%M%S"],
        None,
        std::time::Duration::from_secs(5),
    )
    .map_err(|e| e.to_string())?;
    let mut operations = state.operations().map_err(|e| e.to_string())?;
    // Without the apps that were removed: the server that is restored will not have them.
    let ours = plan::plan(&pkg);
    operations.retain(|(id, _)| ours.iter().any(|o| o.id == id));
    let mut edited = Vec::new();
    for (id, path) in [
        ("host.compose_file", base.compose_file()),
        ("host.caddy_config", base.caddy_config()),
    ] {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        // What Odiseus wrote last. Caddy's also has the fingerprint of its live config.
        let ours = operations
            .iter()
            .find(|(op, _)| op == id)
            .and_then(|(_, r)| r.fingerprint.as_deref()?.split(':').next());
        if ours != Some(odiseus::compose::fingerprint(&text).as_str()) {
            edited.push(id.to_owned());
        }
    }
    let finished = state.finished().map_err(|e| e.to_string())?;
    let made = operations
        .iter()
        .filter(|(id, r)| {
            // A login that was set and then left to the user: Caddy does not wait for it.
            if r.state == OpState::Manual && finished.contains(id) {
                return backup::lives_in_app_data(id) || adapters::LOGINS.contains(&id.as_str());
            }
            backup::lives_in_app_data(id)
                && (matches!(r.state, OpState::Done | OpState::Changed)
                    || r.state == OpState::Manual && r.fingerprint.is_some())
        })
        .map(|(id, r)| backup::Made {
            id: id.clone(),
            resource_id: r.resource_id.clone(),
            fingerprint: r.fingerprint.clone(),
        })
        .collect();
    let about = backup::About {
        made,
        data_root: base.data_root.display().to_string(),
        hidden: base.hidden.clone(),
        removed: removed::read(&base.state())?,
        language: state.setting(choice::SETTING).map_err(|e| e.to_string())?,
        look: match std::fs::read_to_string(player::OWN) {
            Ok(look) => Some(look),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("{}: {e}", player::OWN)),
        },
        downloads: kept_choice(&downloads_choice(&base)?)?,
        created: date.stdout.trim().to_owned(),
        uid,
        gid,
        manual: operations
            .into_iter()
            .filter(|(_, r)| r.state == OpState::Manual)
            .map(|(id, _)| id)
            .collect(),
        edited,
    };
    let secrets = Arc::new(SecretStore::open(&base.secrets(), 0).map_err(|e| e.to_string())?);
    for name in
        needed_secrets(&pkg, |id| {
            state.operation(id).ok().flatten().is_some_and(|r| {
                matches!(r.state, OpState::Done | OpState::Changed | OpState::Manual)
            })
        })
    {
        let lost = |e| {
            format!(
                "{name} is missing in {}, so a backup would not be complete: {e}\nNothing was changed.",
                base.secrets().display()
            )
        };
        let text = secrets.get(&name).map_err(lost)?;
        // The file that gives an app its key: an empty or old one would not be the app's.
        if let Some(service) = name.strip_suffix(".env") {
            let app = pkg.services.iter().find(|s| s.name == service);
            // Immich and its database have the same one: the password of the database.
            let key = match app.map(|s| s.app.as_str()) {
                Some("opencloud") => secrets.get("admin.password"),
                Some(a) if a.starts_with("immich") => {
                    let db = pkg.services.iter().find(|s| s.app == "immich-db");
                    secrets.get(&format!("{}.password", db.map_or("immich-db", |s| &s.name)))
                }
                Some("navidrome") => secrets.get(&format!("{service}.encryption_key")),
                _ => secrets.get(&format!("{service}.api_key")),
            };
            if !key.is_ok_and(|k| !k.trim().is_empty() && text.contains(k.trim())) {
                return Err(format!(
                    "{name} in {} does not have the key of {service}, so a backup would not be complete.\nNothing was changed.",
                    base.secrets().display()
                ));
            }
        }
    }
    if (!large::folders(&base, &pkg).is_empty() || copies_asked(&base).is_ok_and(|a| !a.is_empty()))
        && let Some(plan) = saving::read(&base.state())?
        && let Err(e) = large::prepare(&secrets, &plan)
    {
        println!("NOTE: about the second copy of your things: {e}");
    }
    let pkg = Arc::new(pkg);
    let runner = ServerRunner {
        package: Arc::clone(&pkg),
        base: base.clone(),
        secrets: Arc::clone(&secrets),
        caddy_running: true.into(),
        steps: None,
        off: Default::default(),
    };
    let apps = Containers::new(places.clone());
    update::check_data_folders(&runner, &apps.all()?)
        .map_err(|e| format!("{e}\nNothing was changed."))?;
    // The photos have their own copy, which stops for this. The apps are saved all the same.
    match update::check_own_folders(&runner, &apps.all()?) {
        Err(e) => println!("WARNING: {e}"),
        Ok(wrong) => wrong.iter().for_each(|(_, e)| println!("WARNING: {e}")),
    }
    let running = apps.running()?;
    let run = state.start_run("backup").map_err(|e| e.to_string())?;
    let result = backup::backup(&places, &apps, dest, recipient, about, &|s| println!("{s}"));
    let text = match &result {
        Ok((file, _)) => format!("written {}", file.display()),
        Err(e) => format!("failed: {e}"),
    };
    state.end_run(run, &text).map_err(|e| e.to_string())?;
    let (file, not_started) = result?;
    *written = Some(file.clone());
    println!(
        "Done: {}\nIt holds the settings and passwords of your apps. Only your backup key opens it.\nYour films, series and downloads are NOT in it: copy {} yourself.",
        file.display(),
        base.data_root.display()
    );
    if !large::folders(&base, &pkg).is_empty() {
        println!(
            "Your photos and files are not in that file either: `odiseus backup now` copies them apart."
        );
    }
    let device = |p: &Path| {
        std::fs::metadata(p)
            .ok()
            .map(|m| std::os::unix::fs::MetadataExt::dev(&m))
    };
    if device(&file) == device(&base.root) {
        println!(
            "WARNING: the file is on the same disk as the apps. If that disk fails you lose both: copy it elsewhere."
        );
    }
    if let Some(e) = not_started {
        return Err(format!(
            "The backup is good, but the apps did not start again: {e}"
        ));
    }
    // Only what was running: the rest was stopped by the user.
    // Caddy's check asks every app through it, so it needs them all.
    let up = |service: &str| running.contains(&odiseus::compose::container(service));
    let all_up = up("caddy") && pkg.services.iter().all(|s| up(&s.name));
    let plan = plan::plan(&pkg);
    let records = state.operations().map_err(|e| e.to_string())?;
    let records = records.into_iter().collect();
    let ops = plan.iter().copied().filter(|op| match op.id {
        "host.caddy_ready" => all_up,
        id => id.strip_suffix(".ready").is_some_and(up),
    });
    // What was left to the user is not looked at.
    let ops: Vec<_> = ops
        .filter(|op| doctor::held_by(&plan, &records, op).is_none())
        .collect();
    let runner: Arc<dyn Runner> = Arc::new(runner);
    let patience = Some(std::time::Duration::from_secs(180));
    update::wait_correct(&runner, &state, &ops, patience, &|s| secrets.redact(s))
        .map_err(|e| format!("The backup is good, but not every app answers again yet: {e}"))?;
    println!("The apps are running again.");
    Ok(ExitCode::SUCCESS)
}

/// The logins that were set on the old server and that this plan does not look at, because they,
/// or something they need, are left to the user. Caddy must not wait for them.
fn logins_already_set(
    ops: &[&'static adapters::Operation],
    manual: &[&str],
    made: &[backup::Made],
) -> Vec<&'static str> {
    let mut held = std::collections::BTreeSet::new();
    for op in ops {
        if manual.contains(&op.id) || op.depends_on.iter().any(|d| held.contains(d)) {
            held.insert(op.id);
        }
    }
    let was = |id: &str| made.iter().any(|m| m.id == id);
    let set = |id: &&str| {
        let app = id.split('.').next().unwrap_or_default();
        // An older Odiseus only wrote down what is in the data of the apps.
        was(id) || was(&format!("{app}.first_run")) || was(&format!("{app}.config"))
    };
    let logins = adapters::LOGINS.iter().copied();
    logins.filter(|id| held.contains(id)).filter(set).collect()
}

/// A file without encryption is taken only when it is asked for by name.
fn may_restore(encrypted: bool, should_be: bool, unencrypted: bool) -> Result<(), &'static str> {
    match (encrypted, should_be, unencrypted) {
        (true, _, _) => Ok(()),
        // Somebody may have put it in the place of the good one.
        (false, true, _) => {
            Err("should be encrypted and it is not: it is not a backup that Odiseus made.")
        }
        (false, false, false) => Err(
            "is not encrypted. Only the first version of Odiseus made backups like that, and whoever could change the file controls this server afterwards. If you trust where it has been, add --unencrypted.",
        ),
        (false, false, true) => Ok(()),
    }
}

/// Brings a backup to a server without Odiseus, then runs the normal install on it.
fn restore_command(file: &Path, args: InstallArgs) -> Result<ExitCode, String> {
    // From the panel. Whatever happens next, it does not stay there.
    let waiting = Path::new(odiseus::service::KEY);
    let from_panel = args.key_file.as_deref() == Some(waiting);
    let given_key = from_panel.then(|| {
        let key = std::fs::read_to_string(waiting);
        let _ = std::fs::remove_file(waiting);
        key.map_err(|_| "the key is not there any more: ask for it again".to_owned())
    });
    let given_key = given_key.transpose()?;
    let (base, given) = layout(args.data_root.as_ref())?;
    let places = places(&base);
    if backup::is_in_place(&places, file) {
        // Going on needs no look at the file, but one without encryption is still asked for.
        if matches!(saving::is_encrypted(file), Ok(false)) {
            may_restore(false, args.key_file.is_some(), args.unencrypted)
                .map_err(|why| format!("{} {why}", file.display()))?;
        }
        println!("The files of that backup are in place already. Going on with its apps.");
        let package = places.package_dir();
        return Ok(install(
            &package.to_string_lossy(),
            InstallArgs { yes: true, ..args },
        ));
    }
    let mut facts = preflight::gather(&base.data_root, given, None, &base.state().join("lock"));
    // The apps are not here yet, with all the room that they need.
    facts.installed &= !backup::only_the_door(&places);
    let check = |facts: &preflight::Facts, ports: &[u16]| match preflight::decide(facts, ports) {
        p if p.is_empty() => Ok(()),
        p => Err(format!(
            "Odiseus cannot restore yet:\n  - {}\nNothing was put in place.",
            p.join("\n  - ")
        )),
    };
    check(&facts, &[])?;
    let named_age = file.extension().is_some_and(|e| e == "age");
    let encrypted = saving::is_encrypted(file)?;
    // Said before asking anything.
    may_restore(
        encrypted,
        named_age || args.key_file.is_some(),
        args.unencrypted,
    )
    .map_err(|why| format!("{} {why}\nNothing was put in place.", file.display()))?;
    println!(
        "Odiseus will restore the apps, settings and passwords in {}, and your photos and files if they are beside it.\nFilms, series and downloads are not in a backup. Copy them to {} BEFORE going on: apps can forget files they do not find.",
        file.display(),
        base.data_root.display()
    );
    if !args.yes && !confirm() {
        println!("Nothing was changed.");
        return Ok(ExitCode::from(1));
    }
    let key = match (encrypted, &args.key_file) {
        (false, _) => {
            println!(
                "WARNING: this file is not encrypted, as in the first version of Odiseus. Whoever could change it controls this server afterwards."
            );
            if !args.yes && !confirm() {
                println!("Nothing was changed.");
                return Ok(ExitCode::from(1));
            }
            None
        }
        (true, Some(_)) if given_key.is_some() => given_key,
        (true, Some(path)) => {
            Some(std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?)
        }
        (true, None) => Some(
            rpassword::prompt_password("The key of the backup (it is not shown as you type): ")
                .map_err(|e| format!("cannot ask for the key: {e}; use --key-file"))?,
        ),
    };
    if let Some(key) = &key {
        saving::check_key(key)?;
    }
    make_state_dir(&base.state())?;
    let run_lock = lock::acquire(&base.state().join("lock")).map_err(|e| e.to_string())?;
    println!("Unpacking and checking the backup.");
    let found = backup::unpack(&places, file, key.as_deref())?;
    let ports: Vec<u16> = found
        .package
        .services
        .iter()
        .filter_map(|s| s.web_port)
        .collect();
    let old_data = &found.manifest.data_root;
    let standard = Layout::standard(0, 0, "Etc/UTC").data_root;
    // They would come back without the attributes that say whose each one is.
    if let Some(files) = files_of(&found.package, &base) {
        facts.loses_attributes = loses_attributes(&files, false);
    }
    let ready = check(&facts, &ports).and_then(|()| {
        if args.data_root.is_none() && *old_data != standard.display().to_string() {
            return Err(format!(
                "the old server kept films and downloads in {old_data}. Say where they are on this one, with `--data-root {old_data}` (its disk must be mounted) or `--data-root {}`.\nNothing was put in place.",
                standard.display()
            ));
        }
        Ok(())
    });
    if let Err(e) = ready {
        backup::discard(&places);
        return Err(e);
    }
    if server::odiseus_ids().is_none() {
        match server::create_user()? {
            engine::Apply::Ok => {}
            other => return Err(format!("cannot create the odiseus user: {other:?}")),
        }
    }
    let ids = server::odiseus_ids().ok_or("the odiseus user does not exist")?;
    // Before the apps that name them. A cut here starts again with nothing in place.
    let removed_folders = {
        let mut all = vec![(found.package.clone(), String::new())];
        for one in found.manifest.removed.iter().filter(|r| r.copy) {
            let gone = package::check(&one.package)
                .map_err(|_| format!("what the backup says of `{}` is damaged", one.name))?;
            all.push((gone, String::new()));
        }
        let mut all = installed::together(&all);
        let used = large::all_folders(&base, &found.package);
        all.folders.retain(|f| {
            f.is_kept() && !used.contains(&base.data_root.join(f.default.trim_end_matches('/')))
        });
        all
    };
    // What did not come whole of what was removed is not copied again as if it had.
    let mut lost = false;
    if !args.without_photos {
        let moved = large::Moved {
            file,
            old_root: Path::new(old_data),
            old_user: (found.manifest.uid, found.manifest.gid),
            new_user: ids,
        };
        let key = key.as_deref().unwrap_or_default();
        let say = &|s: &str| println!("{s}");
        // What was left out of the copies is not in them.
        let off = large::left_out(&places.unpacked_apps());
        for f in found
            .package
            .folders
            .iter()
            .filter(|f| off.contains(&f.role))
        {
            say(&format!(
                "NOTE: {} was chosen to be left out of the copies, so it does not come back.",
                base.data_root
                    .join(f.default.trim_end_matches('/'))
                    .display()
            ));
        }
        let wanted = large::without(&found.package, &off);
        if !large::folders(&base, &wanted).is_empty()
            && let Err(e) = large::bring_all(&base, &wanted, &moved, key, say)
        {
            backup::discard(&places);
            return Err(e);
        }
        // Apart, and it never stops the restore: nothing installed needs it.
        if !large::folders(&base, &removed_folders).is_empty()
            && let Err(e) = large::bring_all(&base, &removed_folders, &moved, key, say)
        {
            println!("NOTE: what had been removed did not come back whole: {e}");
            println!("The rest is restored. Its copies stay on the disk of the backups.");
            lost = true;
        }
    }
    let plan = plan::plan(&found.package);
    let ops: Vec<&str> = plan.iter().map(|o| o.id).collect();
    // `host.*` describes the old server (R10).
    let manual: Vec<&str> = found
        .manifest
        .manual
        .iter()
        .map(String::as_str)
        .filter(|id| ops.contains(id) && !id.starts_with("host."))
        .collect();
    for id in &found.manifest.manual {
        if !ops.contains(&id.as_str()) {
            println!("NOTE: `{id}` was manual, but this Odiseus does not have that step.");
        }
    }
    let logins = logins_already_set(&plan, &manual, &found.manifest.made);
    let door = backup::only_the_door(&places);
    if door {
        println!("Closing the panel for a moment. It opens again with the apps.");
        let caddy = compose::container(compose::CADDY);
        let args = ["rm", "-f", &caddy];
        let gone = odiseus::system::run("docker", &args, None, std::time::Duration::from_secs(120));
        let gone = gone.map_err(|e| e.to_string())?;
        // A restore that was cut may have closed it.
        if !gone.ok() && !gone.stderr.contains("No such container") {
            return Err(format!("cannot stop {caddy}. Nothing was put in place."));
        }
    }
    let placed = backup::place(&places, &found.manifest, ids, || {
        let db = base.state().join("odiseus.db");
        let mut state = State::open(&db, &run_lock).map_err(|e| e.to_string())?;
        state.register_operations(&ops).map_err(|e| e.to_string())?;
        // Without this, something the user renamed would be made again, and something
        // the user deleted would come back.
        for m in &found.manifest.made {
            if ops.contains(&m.id.as_str()) && backup::lives_in_app_data(&m.id) {
                let (resource, print) = (m.resource_id.as_deref(), m.fingerprint.as_deref());
                state
                    .set_operation(&m.id, OpState::Done, resource, print, None)
                    .map_err(|e| e.to_string())?;
            }
        }
        for id in logins {
            state
                .set_operation(id, OpState::Done, None, None, None)
                .map_err(|e| e.to_string())?;
        }
        for id in &manual {
            // It was finished before it was turned off, so it holds nobody back.
            let ready = id.strip_suffix(".start").map(|app| format!("{app}.ready"));
            if let Some(ready) = ready.filter(|r| ops.contains(&r.as_str())) {
                state
                    .set_operation(&ready, OpState::Done, None, None, None)
                    .map_err(|e| e.to_string())?;
            }
        }
        // After all of those, which may be among them.
        for id in &manual {
            state.set_manual(id, true).map_err(|e| e.to_string())?;
        }
        // What the data of the photos says, so that a machine with more memory turns it on.
        if found.manifest.without_faces {
            std::fs::write(base.state().join(server::FACES_OFF), "").map_err(|e| e.to_string())?;
        }
        let keys = base.secrets().join(protection::PRIVATE_KEY).exists();
        restored_choice(found.manifest.downloads.as_deref(), keys)?.save(&base.state())?;
        if let Some(language) = &found.manifest.language {
            state
                .set_setting(choice::SETTING, language)
                .map_err(|e| e.to_string())?;
        }
        // The record of the player's look follows the data of the player that came.
        player::bring(
            &places.root.join("apps").join(player::BACKED),
            std::path::Path::new(player::OWN),
        )?;
        // What `install` knows of an installed server, so that whatever runs next goes on with
        // this folder and these versions.
        keep_data_root(&base, facts.device_now)?;
        keep_hidden(&base, &found.manifest.hidden)?;
        for one in &found.manifest.removed {
            // What was half deleted was on the other server.
            let mut one = one.clone();
            one.deleting.clear();
            // Nor were these disks: the next backup copies again what came.
            (one.copied, one.copied_in, one.failed) = (None, None, false);
            one.copy &= !lost;
            one.copy &= kept_of_removed(&base, &one)?
                .iter()
                .all(|f| std::fs::read_dir(f).is_ok_and(|mut d| d.next().is_some()));
            removed::add(&base.state(), one)?;
        }
        note_packages(&mut state, &found.packages)?;
        backup::note_in_place(&places, file)
    });
    let kept = match placed {
        Ok(kept) => kept,
        Err(e) => {
            backup::discard(&places);
            // Without the panel nobody would see why.
            if door && backup::undo_cut(&places)? {
                drop(run_lock);
                println!("The backup could not be put in place: {e}\nOpening the panel again.");
                let (base, args) = (
                    places.package_dir(),
                    InstallArgs {
                        yes: true,
                        data_root: None,
                        ..args
                    },
                );
                if install(&base.to_string_lossy(), args) != ExitCode::SUCCESS {
                    println!(
                        "The panel did not open again. Try: sudo odiseus install {}",
                        base.display()
                    );
                }
            }
            return Err(e);
        }
    };
    drop(run_lock);
    for path in kept {
        println!(
            "NOTE: you had edited a file that describes the old server. It is kept in {}, but not used.",
            path.display()
        );
    }
    let package = places.package_dir();
    let mut again = format!("sudo odiseus install {}", package.display());
    if let Some(d) = &args.data_root {
        again += &format!(" --data-root {}", d.display());
    }
    println!("The files are in place. If what follows is interrupted, carry on with: {again}");
    Ok(install(
        &package.to_string_lossy(),
        InstallArgs { yes: true, ..args },
    ))
}

/// An update cut at its very end leaves the new app installed and the copy of the package from
/// before, which no longer describes this server.
fn settle_package(base: &Layout, held: Option<&lock::RunLock>) -> Result<(), String> {
    let places = places(base);
    let Ok((pkg, text)) = package::read_dir(&places.update_package_dir()) else {
        return Ok(());
    };
    let db = base.state().join("odiseus.db");
    let dir = places.package_dir();
    let there = there(base)?;
    // It was removed after that update, and does not come back.
    if removing(base).is_some_and(|p| p.name == pkg.name)
        && !there.iter().any(|(p, _)| p.name == pkg.name)
    {
        return Ok(());
    }
    let mut others = there.clone();
    others.retain(|(p, _)| p.name != pkg.name);
    for s in &pkg.services {
        for one in installed::sharing(&others, &pkg.name, &s.name, &s.image)? {
            others.retain(|(p, _)| p.name != one.0.name);
            others.push(one);
        }
    }
    others.retain(|one| !there.contains(one));
    let kept = there.iter().any(|(p, t)| p.name == pkg.name && *t == text);
    if (kept && others.is_empty()) || !db.exists() {
        return Ok(());
    }
    let own;
    let run_lock = match held {
        Some(l) => l,
        None => {
            own = lock::acquire(&base.state().join("lock")).map_err(|e| e.to_string())?;
            &own
        }
    };
    let e = |e: odiseus::state::StateError| e.to_string();
    let state = State::open(&db, run_lock).map_err(e)?;
    let mut right = state.unfinished_update().map_err(e)?.is_none()
        && state.package_version(&pkg.name).map_err(e)? == Some(pkg.version.to_string());
    for s in &pkg.services {
        right &= state.service_image(&s.name).map_err(e)?.as_ref() == Some(&s.image);
    }
    match right {
        true => {
            for one in &others {
                installed::save(&dir, one)?;
            }
            installed::save(&dir, &(pkg, text))
        }
        // That update went back, or was never made.
        false => Ok(()),
    }
}

/// The first versions of Odiseus kept no copy of the package. Another one installed over it
/// would take its apps away.
fn check_none_is_lost(base: &Layout, state: &State, all: &[installed::One]) -> Result<(), String> {
    let going = removing(base);
    for name in state.packages().map_err(|e| e.to_string())? {
        let known = all
            .iter()
            .map(|(p, _)| &p.name)
            .chain(going.iter().map(|p| &p.name));
        if !known.into_iter().any(|n| *n == name) {
            return Err(format!(
                "this server has the package `{name}`, but not its copy. Install that one again first (sudo odiseus install <package>), and then this one"
            ));
        }
    }
    Ok(())
}

/// `install` never changes the image of an installed app (update-one-app R8).
fn check_no_update_needed(state: &State, pkg: &package::Package) -> Result<(), String> {
    if let Some(u) = state.unfinished_update().map_err(|e| e.to_string())? {
        return Err(update::unfinished_message(&u));
    }
    for s in &pkg.services {
        let e = |e: odiseus::state::StateError| e.to_string();
        let image = state.service_image(&s.name).map_err(e)?;
        if image.is_none()
            && let Some(last) = state.last_image(&s.name).map_err(e)?
            && update::app_version(&last) > update::app_version(&s.image)
        {
            return Err(format!(
                "`{}` was here before as {}, and its data cannot go back to {}",
                s.name,
                update::short_image(&last),
                update::short_image(&s.image)
            ));
        }
        if let Some(image) = image
            && image != s.image
        {
            return Err(format!(
                "`{0}` is installed as {1} and this package has {2}. To change it: odiseus update {0} <package>",
                s.name,
                update::short_image(&image),
                update::short_image(&s.image)
            ));
        }
    }
    Ok(())
}

/// Updates one app, or finishes an update that was cut (spec: update-one-app).
fn update_app(service: &str, name: &str, args: InstallArgs) -> Result<ExitCode, String> {
    let (pkg, text) = package::read(name).map_err(|problems| {
        let lines: Vec<String> = problems.iter().map(|p| format!("{name}: {p}")).collect();
        lines.join("\n")
    })?;
    let (base, _) = layout(args.data_root.as_ref())?;
    let (pkg, text) = installed::keeping(&there(&base)?, &(pkg, text), true)?;
    if service == "all" {
        update_all(&pkg, &text, args)
    } else {
        update_one(service, pkg, text, &args)
    }
}

/// Updates every app that the package changes, one after another, each on its own.
fn update_all(pkg: &package::Package, text: &str, args: InstallArgs) -> Result<ExitCode, String> {
    let (base, _) = layout(args.data_root.as_ref())?;
    // What there is to do, read under the lock. `update_one` checks everything again.
    let look = || -> Result<_, String> {
        let db = base.state().join("odiseus.db");
        if !db.exists() {
            return Err("nothing is installed yet, or this needs sudo".into());
        }
        let run_lock = lock::acquire(&base.state().join("lock")).map_err(|e| e.to_string())?;
        let state = State::open(&db, &run_lock).map_err(|e| e.to_string())?;
        let e = |e: odiseus::state::StateError| e.to_string();
        let installed = state.package_version(&pkg.name).map_err(e)?;
        let installed =
            installed.ok_or_else(|| format!("the package `{}` is not installed", pkg.name))?;
        let changes = update::changes(&state, pkg)?;
        let records = state.operations().map_err(e)?;
        let manual = records.iter().filter(|(_, r)| r.state == OpState::Manual);
        let manual = manual.map(|(id, _)| id.clone()).collect();
        Ok((
            state.unfinished_update().map_err(e)?,
            installed,
            changes,
            manual,
        ))
    };
    let yes = InstallArgs {
        yes: true,
        ..args.clone()
    };
    let (unfinished, mut installed, mut changes, manual) = look()?;
    if args.rollback && unfinished.is_none() {
        return Err("there is no unfinished update to go back from".into());
    }
    if args.finish && unfinished.is_none() {
        return Err("there is no unfinished update any more. Nothing was changed.".into());
    }
    if let Some(u) = unfinished {
        // It asks for itself, and with the package it began with.
        let code = update_one(&u.service, pkg.clone(), text.to_owned(), &args)?;
        if args.rollback || args.finish || code != ExitCode::SUCCESS {
            return Ok(code);
        }
        (_, installed, changes, _) = look()?;
    }
    // What this machine does without is not updated: it is not here.
    let here = {
        let mut all = there(&base)?;
        all.retain(|(p, _)| p.name != pkg.name);
        all.push((pkg.clone(), text.to_owned()));
        installed::together(&all)
    };
    let all_changes = changes.len();
    changes.retain(|(app, _, _)| here.services.iter().any(|s| s.name == *app));
    // Nothing changes but what is not here.
    let newer = semver::Version::parse(&installed).is_ok_and(|v| pkg.version > v);
    if changes.is_empty() && all_changes > 0 && newer {
        let run_lock = lock::acquire(&base.state().join("lock")).map_err(|e| e.to_string())?;
        let db = base.state().join("odiseus.db");
        let mut state = State::open(&db, &run_lock).map_err(|e| e.to_string())?;
        note_images_without(&state, pkg, &here)?;
        let new = (pkg.clone(), text.to_owned());
        note_packages(&mut state, std::slice::from_ref(&new))?;
        installed::save(&places(&base).package_dir(), &new)?;
        println!("Every app is already on the version of this package.");
        return Ok(ExitCode::SUCCESS);
    }
    if changes.is_empty() {
        // A cut after the last app may have left the copy of the package behind.
        let places = places(&base);
        let same = |(p, _): &installed::One| p.name == pkg.name && p.version == pkg.version;
        let going = removing(&base).is_some_and(|p| p.name == pkg.name);
        if installed == pkg.version.to_string() && !going && !there(&base)?.iter().any(same) {
            let _lock = lock::acquire(&base.state().join("lock")).map_err(|e| e.to_string())?;
            installed::save(&places.package_dir(), &(pkg.clone(), text.to_owned()))?;
        }
        // Its new versions came with another package that shares them: only the number is left.
        let only_number = |(p, _): &installed::One| {
            let mut same = p.clone();
            same.version = pkg.version.clone();
            same.description = pkg.description.clone();
            p.version < pkg.version && same == *pkg
        };
        if there(&base)?.iter().any(only_number) {
            let run_lock = lock::acquire(&base.state().join("lock")).map_err(|e| e.to_string())?;
            let db = base.state().join("odiseus.db");
            let mut state = State::open(&db, &run_lock).map_err(|e| e.to_string())?;
            let new = (pkg.clone(), text.to_owned());
            note_packages(&mut state, std::slice::from_ref(&new))?;
            installed::save(&places.package_dir(), &new)?;
        }
        println!("Every app is already on the version of this package.");
        return Ok(ExitCode::SUCCESS);
    }
    // With the steps of the other packages that need the same apps.
    let mut others = there(&base)?;
    others.retain(|(p, _)| p.name != pkg.name);
    others.push((pkg.clone(), text.to_owned()));
    let plan = plan::plan(&installed::together(&others));
    for (app, _, _) in &changes {
        update::relevant(&plan, app, &manual).map_err(|e| format!("{e}\nNothing was changed."))?;
    }
    println!("Odiseus will update, one after another:");
    for (app, now, after) in &changes {
        let (now, after) = (update::short_image(now), update::short_image(after));
        println!("  {app}\n    from {now}\n    to   {after}");
    }
    println!(
        "Each app stops for a moment, its data is copied first, and it goes back if the new version does not work."
    );
    if !args.yes && !confirm() {
        println!("Nothing was changed.");
        return Ok(ExitCode::from(1));
    }
    let of = changes.len();
    for at in 1..=of {
        let (_, installed, mut changes, _) = look()?;
        changes.retain(|(app, _, _)| here.services.iter().any(|s| s.name == *app));
        let Some((app, _, _)) = changes.first() else {
            break;
        };
        println!("[{at}/{of}] {app}: update");
        let (step, step_text) = update::one_step(text, pkg, &installed, &changes)?;
        let code = update_one(app, step, step_text, &yes)?;
        if code != ExitCode::SUCCESS {
            if at < of {
                eprintln!("The apps after `{app}` were not touched.");
            }
            return Ok(code);
        }
    }
    println!("Done: every app is on the version of this package.");
    Ok(ExitCode::SUCCESS)
}

fn update_one(
    service: &str,
    mut pkg: package::Package,
    mut pkg_text: String,
    args: &InstallArgs,
) -> Result<ExitCode, String> {
    let (base, given) = layout(args.data_root.as_ref())?;
    start_apps_left_stopped(&base)?;
    // The same rules as an install: root, this Ubuntu, the right data disk, no other run.
    let recorded = std::fs::read_to_string(base.state().join("data-root-device"))
        .ok()
        .and_then(|s| s.trim().parse().ok());
    let mut facts = preflight::gather(&base.data_root, given, recorded, &base.state().join("lock"));
    // The minimum for an install must not block finishing an update that was cut. The
    // update measures the space it needs before it begins.
    facts.free_bytes = u64::MAX;
    let problems = preflight::decide(&facts, &[]);
    if !problems.is_empty() {
        return Err(format!(
            "Odiseus cannot update yet:\n  - {}\nNothing was changed.",
            problems.join("\n  - ")
        ));
    }
    let db = base.state().join("odiseus.db");
    if !db.exists() {
        return Err("nothing is installed yet; install a package first".into());
    }
    let run_lock = lock::acquire(&base.state().join("lock")).map_err(|e| e.to_string())?;
    same_name(&base)?;
    // What the update before left, because this one writes over it.
    settle_package(&base, Some(&run_lock))?;
    let mut state = State::open(&db, &run_lock).map_err(|e| e.to_string())?;
    let secrets = Arc::new(SecretStore::open(&base.secrets(), 0).map_err(|e| e.to_string())?);
    let places = places(&base);
    finish_interrupted(&base)?;
    let unfinished = state.unfinished_update().map_err(|e| e.to_string())?;
    // Finish with the package it began with: this program may carry a newer one by now.
    if let Some(u) = unfinished.as_ref().filter(|u| u.service == service)
        && let Ok((p, text)) = package::read_dir(&places.update_package_dir())
        && (&p.name, p.version.to_string()) == (&u.package, u.package_version.clone())
    {
        (pkg, pkg_text) = (p, text);
    }
    if args.finish && unfinished.is_none() {
        return Err("there is no unfinished update any more. Nothing was changed.".into());
    }
    // What the other packages say of this app, once it is updated.
    let before = there(&base)?;
    let image = pkg.services.iter().find(|s| s.name == service);
    let sharing = match image {
        Some(s) => installed::sharing(&before, &pkg.name, service, &s.image)?,
        None => Vec::new(),
    };
    // The first versions kept no copy of it.
    let now = (!before.is_empty()).then(|| installed::together(&before));
    let mut others = before;
    others.retain(|(p, _)| !sharing.iter().any(|(s, _)| s.name == p.name));
    others.extend(sharing.iter().cloned());
    let whole = installed::together(&installed::with(&others, &(pkg.clone(), pkg_text.clone()))?);
    let (request, old) = update::prepare(&state, &pkg, now.as_ref(), &whole, service).map_err(
        |e| match &unfinished {
            Some(u) => update::unfinished_message(u),
            None => format!("{e}\nNothing was changed."),
        },
    )?;

    let (from, to) = (
        update::short_image(&request.old_image).to_owned(),
        update::short_image(&request.new_image).to_owned(),
    );
    match (&unfinished, args.rollback) {
        (Some(_), true) => println!(
            "Odiseus will put `{service}` back to {from}, with its data as it was before the update.\nWhat the app saved since then is kept aside, not merged."
        ),
        (Some(_), false) => println!("Odiseus will finish the update of `{service}` to {to}."),
        _ => println!(
            "Odiseus will update `{service}`:\n  from {from}\n  to   {to}\nIt stops the app for a moment, copies its data first, and goes back if the new version does not work."
        ),
    }
    if !args.yes && !confirm() {
        println!("Nothing was changed.");
        return Ok(ExitCode::from(1));
    }
    if unfinished.is_none() {
        backup::save_package(&places.update_package_dir(), &pkg_text)
            .map_err(|e| format!("cannot keep a copy of the package: {e}\nNothing was changed."))?;
    }
    let off = state.off().map_err(|e| e.to_string())?;
    let here = whole.clone();
    let host = ServerHost::new(request.clone(), old, whole, base, Arc::clone(&secrets), off)?;
    let command = format!("update {service}");
    let run = state.start_run(&command).map_err(|e| e.to_string())?;
    let result = update::run(&host, &mut state, &request, args.rollback);
    if let Err(e) = Containers::new(places.clone()).forget_running() {
        println!("NOTE: {e}");
    }
    let result = result.map_err(|e| secrets.redact(&e.to_string()))?;
    let text = secrets.redact(&format!("{result:?}"));
    state.end_run(run, &text).map_err(|e| e.to_string())?;
    let copy = |id: i64, what: &str| host.copies().dir(id).join(what).display().to_string();
    let again = "Run the same command again";
    let rolled = matches!(result, update::Outcome::RolledBack { .. });
    let later = match rolled && ["immich", "immich-db"].contains(&service) {
        true => {
            " Photos that were uploaded after the update began are still in the folder, but Immich does not know them: upload them again."
        }
        false => "",
    };
    // Going back is what was asked for: it is not a failure.
    let back = args.rollback
        && matches!(
            result,
            update::Outcome::Cancelled(_) | update::Outcome::RolledBack { .. }
        );
    match result {
        _ if back => {
            println!("Done: `{service}` is back on {from}, with its data as it was.{later}");
            return Ok(ExitCode::SUCCESS);
        }
        update::Outcome::Updated { id } => {
            let dir = places.package_dir();
            let mut kept = sharing
                .iter()
                .try_for_each(|one| installed::save(&dir, one));
            if kept.is_ok() {
                kept = note_images_without(&state, &pkg, &here)
                    .and_then(|()| installed::save(&dir, &(pkg, pkg_text)));
            }
            if let Err(e) = kept {
                eprintln!("WARNING: could not keep a copy of the package: {e}");
            }
            host.say(&format!(
                "Done: `{service}` now runs {to} and its connections work.\nThe data from before the update is in {}.",
                copy(id, "app")
            ));
            return Ok(ExitCode::SUCCESS);
        }
        update::Outcome::NotStarted(e) => eprintln!("Not updated: {e}\nNothing was changed."),
        update::Outcome::Cancelled(e) => {
            eprintln!(
                "Not updated: {e}\n`{service}` runs again on {from}, with its data untouched."
            )
        }
        update::Outcome::RolledBack { id, reason } => eprintln!(
            "Not updated: {reason}\n`{service}` is back on {from}, with its data as it was.{later} What the new version left is in {}.",
            copy(id, "failed")
        ),
        update::Outcome::Unfinished { id, reason } => eprintln!(
            "The update stopped halfway: {reason}\n{again} to carry on. The copies are in {}.",
            host.copies().dir(id).display()
        ),
        update::Outcome::NeedsDecision { id, reason } => eprintln!(
            "`{service}` was started on {to}, but: {reason}\n{again} to check once more, or add --rollback to go back to {from}.\nThe data from before the update is in {}.",
            copy(id, "app")
        ),
    }
    Ok(ExitCode::from(1))
}

/// Backups that should be there and are not.
fn backup_trouble(plan: &saving::Plan, now: u64) -> Option<Cause> {
    let fact = match (&plan.problem, plan.made.last()) {
        _ if plan.every == saving::Every::Never => return None,
        (Some(why), Some(m)) if !m.clean => format!("after the last backup: {why}"),
        (Some(why), _) => format!("the last backup was not made: {why}"),
        _ if !plan.late(now) => return None,
        (None, Some(m)) => {
            let days = now.saturating_sub(m.at) / (24 * 3600);
            format!("the last backup is {days} days old")
        }
        (None, None) => "there is no backup yet".into(),
    };
    Some(Cause {
        kind: Kind::Copies,
        fact,
        remedy: "make one now, and see what it says: sudo odiseus backup now".into(),
        action: Action::Words,
    })
}

/// The copy of the photos, whatever happened to the rest.
fn photos_trouble(plan: &saving::Plan, running: bool) -> Vec<Cause> {
    let Some(large) = &plan.large else {
        return Vec::new();
    };
    let cause = |fact: String, remedy: &str| Cause {
        kind: Kind::Copies,
        fact,
        remedy: remedy.into(),
        action: Action::Words,
    };
    let damaged = large.damaged.then(|| {
        cause(
            "part of the copies of your photos and files is damaged, and cannot be brought back"
                .into(),
            "begin again on another disk: sudo odiseus backup every day <disk>",
        )
    });
    // While it runs, it says that it was cut.
    let why = large.problem.as_ref().filter(|_| !running);
    let problem = why.map(|why| {
        cause(
            format!("the second copy of your things: {why}"),
            "make one now, and see what it says: sudo odiseus copies copy",
        )
    });
    damaged.into_iter().chain(problem).collect()
}

/// What doctor says about the name. Each with its remedy.
fn name_trouble(base: &Layout, name: &names::Name) -> Vec<Cause> {
    let domain = &name.domain;
    let cause = |fact: String, remedy: String| Cause {
        kind: Kind::Name,
        fact,
        remedy,
        action: Action::Words,
    };
    let unfinished = match name.stage {
        names::Stage::Open => None,
        names::Stage::Getting => Some(("was not finished", format!("set {domain}"))),
        names::Stage::Leaving => Some(("was not taken away completely", "off".to_owned())),
    };
    if let Some((what, command)) = unfinished {
        return vec![cause(
            format!("the name {domain} {what}"),
            format!("run: sudo odiseus name {command}"),
        )];
    }
    let again =
        format!("it is tried again by itself; to do it now: sudo odiseus name set {domain}");
    let mut found = Vec::new();
    if let Some(p) = &name.problem {
        found.push(format!("the name {domain}: {p}"));
    }
    match names::certificates(base, domain) {
        names::Certificates::Good => {}
        names::Certificates::Missing => found.push(format!("a certificate of {domain} is missing")),
        names::Certificates::Late(d) => found.push(format!(
            "the certificate of {domain} ends in {d} days and was not renewed"
        )),
    }
    found
        .into_iter()
        .map(|fact| cause(fact, again.clone()))
        .collect()
}

/// What `name` needs to know about this server, and the lock.
fn for_name(base: &Layout) -> Result<lock::RunLock, String> {
    if !base.state().join(preflight::INSTALLED).exists() {
        return Err(
            "install the apps first (`sudo odiseus install multimedia`), or run this as root"
                .into(),
        );
    }
    places(base).check_no_cut_restore()?;
    lock::acquire(&base.state().join("lock")).map_err(|e| e.to_string())
}

/// As `for_name`, for a look that others wait for instead of failing, and that never waits.
fn passing_lock(base: &Layout) -> Result<lock::RunLock, String> {
    if !base.state().join(preflight::INSTALLED).exists() {
        return Err("there are no apps yet".into());
    }
    places(base).check_no_cut_restore()?;
    lock::passing(&base.state().join("lock")).map_err(|e| e.to_string())
}

/// An update that was cut has to end with the files it began with, and Caddy must be ours.
fn can_change_name(base: &Layout, run_lock: &lock::RunLock) -> Result<(), String> {
    let state =
        State::open(&base.state().join("odiseus.db"), run_lock).map_err(|e| e.to_string())?;
    if let Some(u) = state.unfinished_update().map_err(|e| e.to_string())? {
        return Err(update::unfinished_message(&u));
    }
    // Then `install` would leave Caddy as it is, and the name would only seem changed.
    let pkg = installed::server(&places(base).package_dir())
        .map_err(|_| "cannot read the installed package".to_owned())?;
    let plan = plan::plan(&pkg);
    let records = state.operations().map_err(|e| e.to_string())?;
    let caddy = plan.iter().find(|o| o.id == "host.caddy_start");
    match caddy.and_then(|c| doctor::held_by(&plan, &records.into_iter().collect(), c)) {
        Some(id) => Err(format!(
            "`{id}` is manual, so Odiseus leaves Caddy as it is and cannot change how the apps open. Give it back first: sudo odiseus manual {id} off"
        )),
        None => Ok(()),
    }
}

fn panel_link(phone: bool) -> Result<ExitCode, String> {
    if !std::io::stdout().is_terminal() {
        return Err("This is only shown on a terminal, not in a redirected output.".into());
    }
    if !phone {
        let (number, address) = odiseus::service::panel_number()?;
        let (first, last) = number.split_at(number.len().min(3));
        println!(
            "On your computer, open {address} and write this number:\n\n  {first} {last}\n\n\
             It works once, for 15 minutes. Whoever uses it can see and change everything, so do not\n\
             tell it to anyone. To use a phone instead: sudo odiseus panel link --phone"
        );
        return Ok(ExitCode::SUCCESS);
    }
    let link = odiseus::service::panel_link()?;
    println!(
        "Open this on the phone that you want to enter with. It works once, for 15 minutes, and\nwhoever uses it can see and change everything, so do not send it to anyone:\n\n  {link}\n"
    );
    print_code(&link);
    Ok(ExitCode::SUCCESS)
}

/// The link again, for the camera of a phone.
fn print_code(link: &str) {
    if let Ok(code) = qrcode::QrCode::new(link) {
        // Light on dark, as most terminals are: the colors are swapped for the camera.
        let picture = code
            .render::<qrcode::render::unicode::Dense1x2>()
            .dark_color(qrcode::render::unicode::Dense1x2::Light)
            .light_color(qrcode::render::unicode::Dense1x2::Dark)
            .build();
        println!("Or point the camera of the phone here:\n\n{picture}");
    }
}

/// A server without apps gets Docker and Caddy first, so that it can have a name.
fn only_caddy(base: &Layout) -> Result<bool, String> {
    if base.state().join(preflight::INSTALLED).exists() {
        return Ok(true);
    }
    // Without it, an installed server cannot be told from an empty one.
    let me = std::fs::metadata("/proc/self").map_err(|e| e.to_string())?;
    if std::os::unix::fs::MetadataExt::uid(&me) != 0 {
        return Err("run this as root, with sudo".into());
    }
    println!(
        "There are no apps on this server yet. Odiseus will first install Docker, if it is missing,\nand Caddy, which opens the names."
    );
    if std::io::stdin().is_terminal() && !confirm() {
        println!("Nothing was changed.");
        return Ok(false);
    }
    make_state_dir(&base.state())?;
    let dir = places(base).package_dir();
    {
        let _lock = lock::acquire(&base.state().join("lock")).map_err(|e| e.to_string())?;
        if there(base)?.is_empty() {
            backup::save_package(&dir, package::EMPTY)?;
        }
    }
    Ok(apply_name(base)? == ExitCode::SUCCESS)
}

/// Gives the server a name with HTTPS (spec: names-and-https). Repeating it carries on.
fn name_set(text: &str) -> Result<ExitCode, String> {
    let domain = names::domain(text)?;
    let (mut base, _) = layout(None)?;
    if !only_caddy(&base)? {
        return Ok(ExitCode::from(1));
    }
    let run_lock = for_name(&base)?;
    can_change_name(&base, &run_lock)?;
    let before = names::read(&base.state())?;
    if let Some(n) = before.as_ref().filter(|n| n.domain != domain) {
        return Err(format!(
            "this server is {}. To change it, first: sudo odiseus name off",
            n.domain
        ));
    }
    let address = names::home_address()?;
    let used = preflight::gather(&base.data_root, false, None, &base.state().join("lock"));
    let caddy = compose::container(compose::CADDY);
    for port in [80, 443] {
        let Some(program) = used.ports_in_use.get(&port) else {
            continue;
        };
        // Our own Caddy has them if this is a repetition.
        let args = ["port", &caddy, &format!("{port}/tcp")];
        let ours = odiseus::system::run("docker", &args, None, std::time::Duration::from_secs(15))
            .is_ok_and(|o| o.ok() && o.stdout.lines().any(|l| l.ends_with(&format!(":{port}"))));
        if !ours {
            return Err(format!(
                "port {port} is used by {program}, and HTTPS needs it. Nothing was changed."
            ));
        }
    }
    let secrets = SecretStore::open(&base.secrets(), 0).map_err(|e| e.to_string())?;
    println!(
        "Odiseus will point {domain} to {address}, an address that only works at home, and get a\ncertificate from Let's Encrypt, whose terms you accept: https://letsencrypt.org/repository/\nThe name and that address are public. No port is opened to the internet."
    );
    let provider = names::Provider::of(&domain);
    let site = provider.site();
    if provider == names::Provider::Cloudflare {
        println!(
            "It is made at Cloudflare with a token of yours. Make one for this domain only, with the permissions\nZone > Zone > Read and Zone > DNS > Edit: https://dash.cloudflare.com/profile/api-tokens"
        );
    }
    let saved = secrets.get(provider.secret()).ok();
    let hint = match saved {
        Some(_) => " (Enter keeps the saved one)",
        None => "",
    };
    let typed = if std::io::stdin().is_terminal() {
        rpassword::prompt_password(format!("Token of {site}, it will not be shown{hint}: "))
    } else {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line).map(|_| line)
    }
    .map_err(|e| e.to_string())?;
    let token = match (typed.trim(), saved.clone()) {
        ("", Some(saved)) => saved,
        (typed, _) if provider.is_token(typed) => typed.to_owned(),
        _ => {
            return Err(format!(
                "that is not a token of {site}. Nothing was changed."
            ));
        }
    };
    // Written down first, so that `name off` can undo it from here on.
    let mut name = before.clone().unwrap_or(names::Name::new(&domain));
    if name.stage == names::Stage::Leaving {
        name.stage = names::Stage::Getting;
    }
    // The token too: what is changed from here on is undone with it.
    let secret = provider.secret();
    secrets.replace(secret, &token).map_err(|e| e.to_string())?;
    names::save(&base.state(), &name)?;
    if let Err(e) = names::point(&token, &domain, address, true) {
        // Only a token that works takes the place of the one before. DuckDNS did not say if this
        // one does, when it did not answer.
        let unknown = provider == names::Provider::DuckDns && before.is_some() && saved.is_some();
        if e.untouched || unknown {
            match saved {
                Some(old) => secrets.replace(secret, &old),
                None => secrets.remove(secret),
            }
            .map_err(|e| e.to_string())?;
        }
        match before {
            Some(n) => names::save(&base.state(), &n)?,
            None if e.untouched => names::forget(&base.state())?,
            // It may have been done without us hearing of it: `name off` can undo it.
            None => {}
        }
        return Err(e.why);
    }
    println!("{domain} points to {address}.");
    name.address = Some(address);

    (base.uid, base.gid) = server::odiseus_ids().ok_or("the odiseus user does not exist")?;
    names::renew(&base, &secrets, &mut name)?;
    name.stage = names::Stage::Open;
    name.problem = None;
    names::save(&base.state(), &name)?;
    drop(run_lock);
    println!("Opening the names in Caddy.");
    if apply_name(&base)? != ExitCode::SUCCESS {
        return Err(format!(
            "The name is ready, but the apps are not. When the above is solved, run `sudo odiseus name set {domain}` again."
        ));
    }
    {
        let _lock = for_name(&base)?;
        if let Some(mut name) = names::read(&base.state())? {
            names::tell_caddy(&base, &mut name)?;
        }
    }

    let pkg = installed::server(&places(&base).package_dir())
        .map_err(|_| "the installed package cannot be read")?;
    let mut wrong = 0;
    println!();
    for (service, _) in compose::web_ports(&pkg) {
        match names::opens(&service, &domain) {
            Ok(()) => println!("  https://{service}.{domain}"),
            Err(e) => {
                wrong += 1;
                println!("  PROBLEM  https://{service}.{domain}: {e}");
            }
        }
    }
    println!(
        "\nThe addresses with IP and port still work, without encryption, for when there is no internet."
    );
    println!(
        "\nThe panel: https://{domain}\nTo enter it for the first time: sudo odiseus panel link"
    );
    if let Err(e) = names::resolves(&domain, address) {
        println!("NOTE: {e}");
    }
    Ok(ExitCode::from(u8::from(wrong > 0)))
}

fn name_off() -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    let run_lock = for_name(&base)?;
    can_change_name(&base, &run_lock)?;
    let Some(mut name) = names::read(&base.state())? else {
        println!("This server has no name.");
        return Ok(ExitCode::SUCCESS);
    };
    // `problem` says here that taking the address away failed once.
    if !matches!(tunnel::read(&base.root), Ok(None)) {
        return Err(
            "the access from outside home needs the name. To take it away, first: sudo odiseus outside off".into(),
        );
    }
    let failed_before = name.stage == names::Stage::Leaving && name.problem.is_some();
    if name.stage != names::Stage::Leaving {
        name.stage = names::Stage::Leaving;
        name.problem = None;
    }
    names::save(&base.state(), &name)?;
    let secrets = SecretStore::open(&base.secrets(), 0).map_err(|e| e.to_string())?;
    let mut later = false;
    if let Err(e) = names::unpoint(&secrets, &name.domain) {
        // The second time it is left so: perhaps that company is not there any more.
        later = !failed_before;
        name.problem = Some(e.clone());
        names::save(&base.state(), &name)?;
        println!(
            "NOTE: {} still points here ({e}). You can take the address away at {}.",
            name.domain,
            names::Provider::of(&name.domain).site()
        );
    }
    drop(run_lock);
    let code = apply_name(&base)?;
    if code == ExitCode::SUCCESS {
        // Last, so that until here the same command carries on.
        let _lock = for_name(&base)?;
        if names::read(&base.state())?.is_some_and(|n| n.stage != names::Stage::Leaving) {
            return Err("the name was set again meanwhile, so it stays".into());
        }
        println!("The apps no longer open by name, only by IP and port.");
        let pkg = installed::server(&places(&base).package_dir());
        for s in pkg.iter().flat_map(|p| &p.services) {
            if adapters::needs_name(&s.app) {
                println!(
                    "NOTE: `{}` opens only by a name. Its files stay, and it opens again when this server has one.",
                    s.name
                );
            }
        }
        if later {
            println!(
                "Run this again to try once more to take the address away: sudo odiseus name off\nIf it fails again, Odiseus forgets the name all the same."
            );
            return Ok(ExitCode::from(1));
        }
        names::forget(&base.state())?;
    }
    Ok(code)
}

/// Brings the generated files and Caddy to the name there is now, or to none.
fn apply_name(base: &Layout) -> Result<ExitCode, String> {
    let package = places(base).package_dir();
    let yes = InstallArgs {
        yes: true,
        quiet: true,
        ..InstallArgs::default()
    };
    Ok(install(&package.to_string_lossy(), yes))
}

/// What was heard of the downloads, in the folder of state.
const HEARD: &str = "heard.json";

/// What is not in its language yet, in the folder of state.
const WAITING: &str = "waiting.json";

/// What Bazarr was already told, in the folder of state.
const TOLD: &str = "subtitles.json";

/// Reads one of the files that are kept between looks; a new one is empty.
fn kept<T: Default + serde::de::DeserializeOwned>(file: &Path) -> Result<T, String> {
    match std::fs::read(file) {
        Ok(text) => serde_json::from_slice(&text).map_err(|e| format!("{}: {e}", file.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(format!("{}: {e}", file.display())),
    }
}

/// The output of `date` with these arguments.
fn date(args: &[&str]) -> Result<String, String> {
    let five = std::time::Duration::from_secs(5);
    let out = odiseus::system::run("date", args, None, five).map_err(|e| e.to_string())?;
    Ok(out.stdout.trim().to_owned())
}

/// The database of the state, opened with the lock that the caller holds.
fn chosen(base: &Layout, lock: &lock::RunLock) -> Result<(State, choice::Choice), String> {
    let state = State::open(&base.state().join("odiseus.db"), lock).map_err(|e| e.to_string())?;
    let choice = match state.setting(choice::SETTING).map_err(|e| e.to_string())? {
        Some(text) => {
            serde_json::from_str(&text).map_err(|e| format!("the chosen language: {e}"))?
        }
        None => choice::Choice::default(),
    };
    Ok((state, choice))
}

/// Takes the language of the home for films and series (spec: your-language, R1 to R4).
fn language_set(language: &str, subtitles: Option<&str>) -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    // Checked before anything, so that a mistake does not wait.
    choice::Choice::default().answer(language, subtitles)?;
    let pkg = installed::server(&places(&base).package_dir())
        .map_err(|_| "install films and series first: sudo odiseus install multimedia")?;
    let lock = for_name(&base)?;
    let (mut state, mut choice) = chosen(&base, &lock)?;
    if let Some(u) = state.unfinished_update().map_err(|e| e.to_string())? {
        return Err(update::unfinished_message(&u));
    }
    choice.answer(language, subtitles)?;
    let secrets = SecretStore::open(&base.secrets(), 0).map_err(|e| e.to_string())?;
    let runner = runner(&base, pkg, Arc::new(secrets));
    let done = runner.choose_language(&mut choice);
    // Kept also when it failed half way, so that what was written is known as ours. The
    // language is only taken when all of it is.
    let mut after = choice.clone();
    if done.is_err() {
        let (_, before) = chosen(&base, &lock)?;
        (after.language, after.subtitles) = (before.language, before.subtitles);
    }
    let text = serde_json::to_string(&after).map_err(|e| e.to_string())?;
    state
        .set_setting(choice::SETTING, &text)
        .map_err(|e| e.to_string())?;
    let mut shown: odiseus::shown::Shown = kept(&base.state().join(odiseus::shown::FILE))?;
    // Said at once, not only at the next check.
    if done.is_ok() {
        shown.nowhere = runner.nowhere_to_search().unwrap_or(shown.nowhere);
    }
    say_shown(&base, &after, shown)?;
    done?;
    for changed in &choice.changed_by_others {
        println!("Left as it is, because somebody changed it: {changed}");
    }
    println!("From now on, what is asked for arrives in the language you chose.");
    Ok(ExitCode::SUCCESS)
}

/// One look at what is downloading and what came in, and at what is still missing in its
/// language (spec: your-language, R11 to R20).
fn language_check() -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    let Ok(pkg) = installed::server(&places(&base).package_dir()) else {
        return Ok(ExitCode::SUCCESS);
    };
    // Something else is changing the apps: next time.
    let Ok(lock) = passing_lock(&base) else {
        return Ok(ExitCode::SUCCESS);
    };
    let (state, choice) = chosen(&base, &lock)?;
    // Its apps may be of the version before, or half of it.
    if state
        .unfinished_update()
        .map_err(|e| e.to_string())?
        .is_some()
    {
        return Ok(ExitCode::SUCCESS);
    }
    let file = |name: &str| base.state().join(name);
    let mut shown: odiseus::shown::Shown = kept(&file(odiseus::shown::FILE))?;
    let mut memory = server::Memory {
        heard: kept(&file(HEARD))?,
        waiting: kept(&file(WAITING))?,
        told: kept(&file(TOLD))?,
        shown: std::mem::take(&mut shown.apps),
        nowhere: shown.nowhere,
        out_of_subtitles: shown.out_of_subtitles,
    };
    let secrets = SecretStore::open(&base.secrets(), 0).map_err(|e| e.to_string())?;
    let runner = runner(&base, pkg, Arc::new(secrets));
    let text = date(&["-u", "+%Y-%m-%dT%H:%M:%SZ"])?;
    let now = odiseus::waiting::Now {
        seconds: names::now(),
        text: &text,
        hour: date(&["+%H"])?.parse().map_err(|_| "no hour of the day")?,
    };
    let mut saved = memory.waiting.clone();
    let mut save = |app: &str, one: &odiseus::waiting::Waiting| {
        saved.insert(app.to_owned(), one.clone());
        keep(&file(WAITING), &saved)
    };
    let looked = runner.listen(&mut memory, choice.subtitles(), &now, &mut save);
    // Also when it failed half way: a refusal made must stay counted.
    let kept_heard = keep(&file(HEARD), &memory.heard);
    let kept_waiting = keep(&file(WAITING), &memory.waiting);
    let kept_told = keep(&file(TOLD), &memory.told);
    shown.account = runner.account_state(&memory.told);
    shown.apps = memory.shown;
    shown.nowhere = memory.nowhere;
    shown.out_of_subtitles = memory.out_of_subtitles;
    shown.at = now.seconds;
    say_shown(&base, &choice, shown)?;
    kept_heard.and(kept_waiting).and(kept_told)?;
    let looked = looked?;
    for title in &looked.refused {
        println!("Not in the language asked for, searching another: {title}");
    }
    match looked.problems.is_empty() {
        true => Ok(ExitCode::SUCCESS),
        false => Err(looked.problems.join("; ")),
    }
}

fn keep<T: serde::Serialize>(file: &Path, what: &T) -> Result<(), String> {
    let text = serde_json::to_string(what).map_err(|e| e.to_string())?;
    names::put(file, text, None)
}

/// Writes what the panel says, with the choice as it is now.
fn say_shown(
    base: &Layout,
    choice: &choice::Choice,
    mut shown: odiseus::shown::Shown,
) -> Result<(), String> {
    choice.language.clone_into(&mut shown.language);
    choice.subtitles.clone_into(&mut shown.subtitles);
    choice
        .changed_by_others
        .clone_into(&mut shown.changed_by_others);
    keep(&base.state().join(odiseus::shown::FILE), &shown)
}

/// `language leave` and `language search`, of one film or series (R19, R27).
fn language_title(app: &str, id: &str, search: bool) -> Result<ExitCode, String> {
    let kind = match app {
        "radarr" => odiseus::languages::App::Radarr,
        "sonarr" => odiseus::languages::App::Sonarr,
        _ => return Err("the app is radarr or sonarr".into()),
    };
    let id: i64 = id.parse().map_err(|_| "that is not a film or series")?;
    let (base, _) = layout(None)?;
    {
        let _lock = for_name(&base)?;
        let file = base.state().join(WAITING);
        let mut waiting: BTreeMap<String, odiseus::waiting::Waiting> = kept(&file)?;
        let one = waiting.entry(app.to_owned()).or_default();
        let units = odiseus::shown::units_of(kind, one, id);
        if units.is_empty() {
            return Err("that title is not waited for".into());
        }
        for unit in units {
            if search {
                one.left.remove(&unit);
                if let Some(wait) = one.titles.get_mut(&unit) {
                    wait.asked = true;
                }
            } else {
                one.left.insert(unit);
            }
        }
        keep(&file, &waiting)?;
        let file = base.state().join(odiseus::shown::FILE);
        let mut shown: odiseus::shown::Shown = kept(&file)?;
        let titles = shown.apps.entry(app.to_owned()).or_default();
        for title in titles.iter_mut().filter(|t| t.id == id) {
            title.left = !search;
        }
        keep(&file, &shown)?;
    }
    match search {
        true => language_check(),
        false => Ok(ExitCode::SUCCESS),
    }
}

/// The account of OpenSubtitles.com, as the panel leaves it for this command.
#[derive(serde::Deserialize)]
struct Account {
    user: String,
    password: String,
}

/// Keeps the account of OpenSubtitles.com as a secret (R22, R23) and tells Bazarr. From a
/// file, which is deleted, or asked on the terminal.
fn language_account(from: Option<&str>) -> Result<ExitCode, String> {
    let account = match from {
        Some(file) => {
            let text = std::fs::read(file).map_err(|e| format!("cannot read {file}: {e}"));
            let _ = std::fs::remove_file(file);
            // Never with what was read: it has the password.
            serde_json::from_slice::<Account>(&text?).map_err(|_| "that is not an account")?
        }
        None => {
            if !std::io::stdin().is_terminal() {
                return Err("run this on a terminal".into());
            }
            println!("The account of opensubtitles.com. Its user name, not the email:");
            let mut user = String::new();
            std::io::stdin()
                .read_line(&mut user)
                .map_err(|e| e.to_string())?;
            let password = rpassword::prompt_password("Its password, it will not be shown: ")
                .map_err(|e| e.to_string())?;
            Account {
                user: user.trim().to_owned(),
                password,
            }
        }
    };
    if account.user.is_empty() || account.password.is_empty() {
        return Err("the user and the password cannot be empty".into());
    }
    let (base, _) = layout(None)?;
    {
        let _lock = for_name(&base)?;
        let secrets = SecretStore::open(&base.secrets(), 0).map_err(|e| e.to_string())?;
        for (name, value) in [
            (odiseus::subtitles::SECRETS[0], &account.user),
            (odiseus::subtitles::SECRETS[1], &account.password),
        ] {
            secrets.replace(name, value).map_err(|e| e.to_string())?;
        }
        // The same one written again is tried again, for who has just confirmed it there.
        let file = base.state().join(TOLD);
        let mut told: odiseus::subtitles::Told = kept(&file)?;
        (told.tried, told.asked) = (None, None);
        keep(&file, &told)?;
        let file = base.state().join(odiseus::shown::FILE);
        let mut shown: odiseus::shown::Shown = kept(&file)?;
        shown.account = odiseus::subtitles::State::Unchecked;
        keep(&file, &shown)?;
    }
    println!("The account is saved.");
    language_check()
}

/// The check of the languages, for the timer: only where somebody chose one.
fn language_care() -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    let chosen = {
        let Ok(lock) = passing_lock(&base) else {
            return Ok(ExitCode::SUCCESS);
        };
        chosen(&base, &lock)?.1.language()
    };
    match chosen {
        Some(_) => language_check(),
        None => Ok(ExitCode::SUCCESS),
    }
}

fn protect_args<'a>(file: &'a str, mut rest: &[&str]) -> Option<Command<'a>> {
    use protection::Company;
    let (mut company, mut port) = (Company::Other, None);
    while let [flag, value, more @ ..] = rest {
        match *flag {
            "--company" => {
                company = match *value {
                    "proton" => Company::Proton,
                    "airvpn" => Company::Airvpn,
                    "mullvad" => Company::Mullvad,
                    "other" => Company::Other,
                    _ => return None,
                }
            }
            "--port" => port = Some(value.parse().ok().filter(|p| *p > 0)?),
            _ => return None,
        }
        rest = more;
    }
    rest.is_empty()
        .then_some(Command::DownloadsProtect(file, company, port))
}

/// What a backup keeps of the choice. Nothing while nobody chose.
fn kept_choice(choice: &protection::Choice) -> Result<Option<String>, String> {
    match choice {
        protection::Choice::Unasked => Ok(None),
        _ => serde_json::to_string(choice)
            .map(Some)
            .map_err(|e| e.to_string()),
    }
}

/// The choice of a server that is brought back. A backup without one is from before there was a
/// choice, of a server that downloaded: nothing is cut, unless it has the keys of a VPN.
fn restored_choice(kept: Option<&str>, keys: bool) -> Result<protection::Choice, String> {
    match kept {
        Some(text) => serde_json::from_str(text)
            .map_err(|e| format!("the choice for the downloads in this backup: {e}")),
        None if keys => Ok(protection::Choice::Held),
        None => Ok(protection::Choice::Unasked),
    }
}

/// The choice for the downloads. Keys without it are of a choice that was lost: nothing is
/// downloaded until it is made again, rather than openly.
fn downloads_choice(base: &Layout) -> Result<protection::Choice, String> {
    let choice = protection::Choice::read(&base.state())?;
    let lost = !base.state().join(protection::FILE).exists()
        && base.secrets().join(protection::PRIVATE_KEY).exists();
    Ok(match lost {
        true => protection::Choice::Held,
        false => choice,
    })
}

/// The package of this server and the service of its downloads.
fn downloads_service(base: &Layout) -> Result<(package::Package, String), String> {
    let pkg = installed::server(&places(base).package_dir())
        .map_err(|_| "cannot read the installed package, or this needs sudo".to_owned())?;
    let service = pkg.services.iter().find(|s| s.app == "qbittorrent");
    let name = service.map(|s| s.name.clone()).ok_or(
        "there are no downloads on this server. They come with: sudo odiseus install multimedia",
    )?;
    Ok((pkg, name))
}

/// How the step that starts the downloads is.
fn downloads_start(base: &Layout, lock: &lock::RunLock) -> Result<Option<OpState>, String> {
    let state = State::open(&base.state().join("odiseus.db"), lock).map_err(|e| e.to_string())?;
    if let Some(u) = state.unfinished_update().map_err(|e| e.to_string())? {
        return Err(update::unfinished_message(&u));
    }
    let start = state
        .operation("qbittorrent.start")
        .map_err(|e| e.to_string())?;
    Ok(start.map(|r| r.state))
}

/// Reads the file of a VPN, keeps its keys with the secrets and puts the downloads behind it.
fn downloads_protect(
    file: &Path,
    company: protection::Company,
    open_port: Option<u16>,
) -> Result<ExitCode, String> {
    let text =
        std::fs::read_to_string(file).map_err(|e| format!("cannot read {}: {e}", file.display()));
    // The one of the panel waited only to be read.
    if file == Path::new(service::DOWNLOADS) {
        let _ = std::fs::remove_file(file);
    }
    let text = text?;
    let w = protection::read(&text).map_err(|e| e.to_string())?;
    let mut vpn = protection::Vpn {
        company,
        public_key: w.public_key,
        addresses: w.addresses,
        ip: protection::address_of(&w.host, w.port)?,
        host: w.host,
        port: w.port,
        stamp: 0,
        open_port,
    };
    let keys = (w.private_key, w.shared_key);
    let code = choose(|secrets| {
        secrets_of(secrets, &mut vpn, Some(&keys))?;
        Ok(protection::Choice::Vpn(vpn))
    })?;
    if code != ExitCode::SUCCESS {
        return Ok(code);
    }
    println!("Looking where the downloads go out. It can take a minute.");
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        let _ = downloads_care()?;
        let (base, _) = layout(None)?;
        let health = downloads::Health::read(&base.state());
        if health.problem == Some(downloads::Problem::HomeAddress) {
            return Err("with this file the downloads go out with the address of your home, so they stay stopped. It is not the file of a VPN outside your home".into());
        }
        if health.protected() || std::time::Instant::now() > until {
            return downloads_status();
        }
        std::thread::sleep(std::time::Duration::from_secs(5));
    }
}

/// Writes what Gluetun reads, from the keys given or the ones kept.
fn secrets_of(
    secrets: &SecretStore,
    vpn: &mut protection::Vpn,
    given: Option<&(String, Option<String>)>,
) -> Result<(), String> {
    let said = |e: odiseus::secrets::SecretError| e.to_string();
    let (private, shared) = match given {
        Some((private, shared)) => {
            secrets
                .replace(protection::PRIVATE_KEY, private)
                .map_err(said)?;
            match shared {
                Some(k) => secrets.replace(protection::SHARED_KEY, k),
                None => secrets.remove(protection::SHARED_KEY),
            }
            .map_err(said)?;
            (private.clone(), shared.clone())
        }
        None => (
            secrets.get(protection::PRIVATE_KEY).map_err(said)?,
            secrets.get(protection::SHARED_KEY).ok(),
        ),
    };
    let conf = protection::conf(vpn, &private, shared.as_deref());
    vpn.stamp = protection::stamp(&conf);
    secrets.replace(protection::CONF, &conf).map_err(said)?;
    secrets
        .replace(protection::RULES, &protection::rules(vpn))
        .map_err(said)
}

fn downloads_open(open: bool) -> Result<ExitCode, String> {
    if open {
        println!(
            "Without a VPN, everyone who shares the same file sees the address of your home on the\ninternet, and your internet company can see that you use this kind of download."
        );
        if std::io::stdin().is_terminal() && !confirm() {
            println!("Nothing was changed.");
            return Ok(ExitCode::from(1));
        }
    }
    let code = choose(|secrets| {
        for name in [
            protection::PRIVATE_KEY,
            protection::SHARED_KEY,
            protection::CONF,
            protection::RULES,
        ] {
            secrets.remove(name).map_err(|e| e.to_string())?;
        }
        Ok(match open {
            true => protection::Choice::Open,
            false => protection::Choice::Held,
        })
    })?;
    if code == ExitCode::SUCCESS {
        match open {
            true => println!("The downloads are not protected."),
            false => println!("The downloads are stopped until you choose again."),
        }
    }
    Ok(code)
}

/// Writes a new choice and applies it.
fn choose(
    make: impl FnOnce(&SecretStore) -> Result<protection::Choice, String>,
) -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    let lock = for_name(&base)?;
    let (_, service) = downloads_service(&base)?;
    if downloads_start(&base, &lock)? == Some(OpState::Manual) {
        return Err(format!(
            "the downloads are turned off. First: sudo odiseus start {service}"
        ));
    }
    let secrets = SecretStore::open(&base.secrets(), 0).map_err(|e| e.to_string())?;
    // While they still answer: what the port of the company changed goes back.
    if let Ok(password) = secrets.get("admin.password")
        && let Err(e) = downloads::restore_port(&base.state(), &service, &password)
    {
        println!("NOTE: the port of the downloads stays as the VPN had it: {e}");
    }
    let choice = make(&secrets)?;
    choice.save(&base.state())?;
    downloads::Health::forget(&base.state());
    // Open ones stop now: whatever fails from here, they do not go on as they were.
    if choice.gate() != protection::Gate::Open {
        server::stop_if_open(&compose::container(&service))?;
    }
    drop(lock);
    let (base, _) = layout(None)?;
    let mut code = apply_name(&base)?;
    if code != ExitCode::SUCCESS {
        // Just after their network changes, the apps that use the downloads can fail to reach
        // them for a moment.
        println!("Trying once more in a moment.");
        std::thread::sleep(std::time::Duration::from_secs(20));
        let (base, _) = layout(None)?;
        code = apply_name(&base)?;
    }
    if code != ExitCode::SUCCESS {
        eprintln!("The choice is kept. When the above is solved: sudo odiseus install multimedia");
    }
    Ok(code)
}

fn downloads_status() -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    let (_, service) = downloads_service(&base)?;
    match downloads_choice(&base)? {
        protection::Choice::Unasked | protection::Choice::Open => {
            println!("Downloads: not protected.");
        }
        protection::Choice::Held => {
            println!("Downloads: stopped until you choose how.");
            let health = downloads::Health::read(&base.state());
            if health.problem == Some(downloads::Problem::HomeAddress) {
                println!("  The last VPN let them out with the address of the home.");
            }
        }
        protection::Choice::Vpn(vpn) => {
            let health = downloads::Health::read(&base.state());
            let seen =
                |a: Option<std::net::Ipv4Addr>| a.map_or("not known".to_owned(), |a| a.to_string());
            let old = health.is_old(names::now());
            if !old && health.protected() && downloads::joined(&service) {
                println!("Downloads: protected.");
            } else if !old && let Some(problem) = health.problem {
                println!(
                    "Downloads stopped: the protection is not connected ({}).",
                    problem.words()
                );
            } else {
                println!("Downloads: behind the VPN, not checked lately.");
            }
            println!("  VPN server: {}", vpn.host);
            println!("  Address others see: {}", seen(health.outside));
            println!("  Address of the home: {}", seen(health.home));
            match health.port {
                Some(port) => println!("  Open port: {port}"),
                None => println!("  No open port: downloads work, sometimes slower."),
            }
            println!("Searches still go out from the home.");
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Starts again downloads that lost the network of the VPN, puts the port the company opened in
/// them, and looks where they go out (R10, R13).
fn downloads_care() -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    if base.downloads == protection::Gate::Open {
        downloads::Health::forget(&base.state());
        return Ok(ExitCode::SUCCESS);
    }
    let Ok((pkg, service)) = downloads_service(&base) else {
        return Ok(ExitCode::SUCCESS);
    };
    // Something else is running: next time.
    let Ok(lock) = passing_lock(&base) else {
        return Ok(ExitCode::SUCCESS);
    };
    // Only downloads that were installed to the end and are on: an installation that stopped
    // half way, or an update to finish, is not for this look.
    match downloads_start(&base, &lock) {
        Ok(Some(OpState::Done)) => {}
        Ok(Some(OpState::Manual)) => {
            // Off because the user says so: nothing is wrong.
            downloads::Health::forget(&base.state());
            return Ok(ExitCode::SUCCESS);
        }
        _ => return Ok(ExitCode::SUCCESS),
    }
    // Nothing is started over a disk that is not there.
    data_disk_is_there(&base)?;
    same_data_disk(&base)?;
    // Read again under the lock.
    let (base, _) = layout(None)?;
    let choice = downloads_choice(&base)?;
    let secrets = Arc::new(SecretStore::open(&base.secrets(), 0).map_err(|e| e.to_string())?);
    if !downloads::joined(&service) {
        server::remove_container(&compose::container(&service))?;
        let runner = runner(&base, pkg, Arc::clone(&secrets));
        let l = runner.layout().ok_or("the odiseus user does not exist")?;
        match runner.up(&l, &service)? {
            Apply::Ok => {}
            Apply::Failed(why) | Apply::Refused(why) | Apply::RestartFailed(why) => {
                eprintln!("odiseus: {why}");
            }
            Apply::Interrupted => eprintln!("odiseus: the downloads were not started"),
        }
    }
    let protection::Choice::Vpn(mut vpn) = choice else {
        return Ok(ExitCode::SUCCESS);
    };
    let runs = downloads::joined(&service);
    let outside = runs.then(|| downloads::outside_address(&service)).flatten();
    let port = match vpn.company {
        protection::Company::Proton => downloads::forwarded_port(),
        _ => vpn.open_port,
    };
    if runs && let Some(port) = port {
        let password = secrets.get("admin.password").map_err(|e| e.to_string())?;
        if let Err(e) = downloads::set_port(&base.state(), &service, &password, port) {
            eprintln!("odiseus: the port could not be put in the downloads: {e}");
        }
    }
    let health = downloads::Health::after(
        &downloads::Health::read(&base.state()),
        names::now(),
        runs,
        outside,
        downloads::home_address(),
        port,
    );
    health.save(&base.state())?;
    // The firewall does not see this: a VPN whose server is in the home. They stop until another
    // choice is made.
    if health.problem == Some(downloads::Problem::HomeAddress) {
        eprintln!("odiseus: the downloads went out with the address of the home, so they stop");
        protection::Choice::Held.save(&base.state())?;
        server::remove_container(&compose::container(&service))?;
        drop(lock);
        let (base, _) = layout(None)?;
        return apply_name(&base);
    }
    // A company can move its server to another address.
    if health.problem == Some(downloads::Problem::NoAnswer)
        && let Ok(ip) = protection::address_of(&vpn.host, vpn.port)
        && ip != vpn.ip
    {
        vpn.ip = ip;
        secrets_of(&secrets, &mut vpn, None)?;
        protection::Choice::Vpn(vpn).save(&base.state())?;
        drop(lock);
        let (base, _) = layout(None)?;
        return apply_name(&base);
    }
    Ok(ExitCode::SUCCESS)
}

/// Looks without the lock, which others need; takes it only to do something.
/// The ports that Caddy publishes on this server.
fn published(base: &Layout) -> Result<Vec<u16>, String> {
    let dir = places(base).package_dir();
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let package = installed::server(&dir)
        .map_err(|_| format!("what is installed cannot be read in {}", dir.display()))?;
    Ok(compose::published_ports(&package, base.domain.as_deref()))
}

fn network_apply() -> Result<(), String> {
    let (base, _) = layout(None)?;
    odiseus::lan::apply(&base.state(), &published(&base)?)
}

fn network_show() -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    println!(
        "The apps and the panel answer only to the networks of the home:\n  private addresses, and the ones of a VPN such as Tailscale on this server"
    );
    for net in odiseus::lan::connected()? {
        println!("  {net}   this server is connected to it");
    }
    for net in odiseus::lan::added(&base.state())? {
        println!("  {net}   added by you");
    }
    println!("To let another one in: sudo odiseus network allow <range>");
    Ok(ExitCode::SUCCESS)
}

fn network_change(range: &str, allow: bool) -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    let range: odiseus::lan::Range = range.parse()?;
    if allow {
        make_state_dir(&base.state())?;
        odiseus::lan::allow(&base.state(), range)?;
    } else if !odiseus::lan::remove(&base.state(), range)? {
        println!("{range} was not added: nothing was changed.");
        return Ok(ExitCode::from(1));
    }
    network_apply()?;
    match allow {
        true => println!("{range} reaches the apps and the panel now."),
        false => println!("{range} was taken away."),
    }
    Ok(ExitCode::SUCCESS)
}

fn self_look(daily: bool) -> Result<(), String> {
    if !rustix::process::geteuid().is_root() {
        return Err("run this as root, with sudo".into());
    }
    look_out::configured(daily)
}

fn name_care() -> Result<ExitCode, String> {
    let (mut base, _) = layout(None)?;
    let Some(name) = names::read(&base.state())? else {
        return Ok(ExitCode::SUCCESS);
    };
    let address = names::home_address().ok();
    if !names::needs_care(&base, &name, address, names::now()) {
        return Ok(ExitCode::SUCCESS);
    }
    let Ok(_lock) = for_name(&base) else {
        return Ok(ExitCode::SUCCESS); // Something else is running: next time.
    };
    // Read again: it may have changed before the lock.
    let Some(mut name) = names::read(&base.state())? else {
        return Ok(ExitCode::SUCCESS);
    };
    if !names::needs_care(&base, &name, address, names::now()) {
        return Ok(ExitCode::SUCCESS);
    }
    let secrets = SecretStore::open(&base.secrets(), 0).map_err(|e| e.to_string())?;
    (base.uid, base.gid) = server::odiseus_ids().ok_or("the odiseus user does not exist")?;
    names::care(&base, &secrets, &mut name, address)?;
    match name.problem {
        Some(e) => Err(e),
        None => Ok(ExitCode::SUCCESS),
    }
}

/// Opens the same addresses away from home (spec: tunnel). Repeating it carries on.
fn outside_on() -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    if base.domain.is_none() {
        return Err(
            "to open your apps away from home, this server needs a name with HTTPS first: sudo odiseus name set <name>"
                .into(),
        );
    }
    can_change_name(&base, &for_name(&base)?)?;
    // One that cannot be read is written again.
    let before = tunnel::read(&base.root).unwrap_or(None);
    let terminal = std::io::stdout().is_terminal();
    if before.is_none() {
        println!(
            "Odiseus will start a tunnel of Tailscale, a company that offers it free for personal use.\nYou sign in with an account of yours, and then your devices open the same addresses away from\nhome. Tailscale knows which devices there are and when they connect. It cannot read what they\nsend. No port is opened to the internet, and only the apps are reached: nothing else of your home."
        );
        if std::io::stdin().is_terminal() && !confirm() {
            println!("Nothing was changed.");
            return Ok(ExitCode::from(1));
        }
    }
    println!("Getting the tunnel.");
    tunnel::fetch()?;
    let run_lock = for_name(&base)?;
    same_name(&base)?;
    can_change_name(&base, &run_lock)?;
    let named = names::read(&base.state())?.and_then(|n| n.address);
    let address = named.map_or_else(names::home_address, Ok)?;
    // Whoever it signs in with stays the same.
    let wanted = match before {
        Some(t) => tunnel::Tunnel { address, ..t },
        None => tunnel::Tunnel::new(address),
    };
    tunnel::save(&base.root, &wanted)?;
    drop(run_lock);
    println!("Opening its door in Caddy.");
    let again = "When the above is solved, run `sudo odiseus outside on` again.";
    if apply_name(&base)? != ExitCode::SUCCESS {
        return Err(format!("The tunnel is not ready. {again}"));
    }
    let _lock = for_name(&base)?;
    if tunnel::read(&base.root)?.as_ref() != Some(&wanted) {
        return Err("it was changed meanwhile. Run the same command again".into());
    }
    println!("Starting the tunnel.");
    wanted.start(&base.root)?;
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let seen = loop {
        let seen = tunnel::look();
        let soon = matches!(
            seen,
            tunnel::Seen::Stopped
                | tunnel::Seen::SignIn { link: None }
                | tunnel::Seen::Offline { .. }
        );
        if !soon || std::time::Instant::now() > until {
            break seen;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    };
    match &seen {
        tunnel::Seen::SignIn { link: Some(link) } if terminal => {
            println!(
                "\nOpen this and sign in to Tailscale, or make an account there. Whoever opens it gets this\nserver in their network, so do not send it to anyone:\n\n  {link}\n"
            );
            print_code(link);
            println!(
                "Then, at {}:\n  1. Choose `odiseus`, press \"Review\" in \"Subnets\", mark {address} and save. Without this\n     nothing opens.\n  2. In the menu of `odiseus` in the list, choose \"Disable key expiry\". Without this you have\n     to sign in again after some months.\nLast, install Tailscale on your phone and sign in with the same account. On a computer with\nLinux, also run there: sudo tailscale set --accept-routes\nA device with Tailscale on reaches only the apps, by name, also at home. To use anything else of\nthis server from it, such as SSH, turn Tailscale off on it.\nTo see if all is done: sudo odiseus doctor",
                tunnel::SITE
            );
        }
        // Who reads the output of a job is not only who can sign in.
        tunnel::Seen::SignIn { link: Some(_) } => {
            println!("The tunnel waits for you to sign in: open the panel.")
        }
        tunnel::Seen::SignIn { link: None } => {
            return Err(format!(
                "Tailscale gives no link to sign in yet. Check that this server has internet. {again}"
            ));
        }
        tunnel::Seen::Stopped => {
            return Err(format!(
                "The tunnel does not answer. `sudo docker logs --tail 50 {}` shows what it says. {again}",
                tunnel::CONTAINER
            ));
        }
        other => match tunnel::trouble(other) {
            Some((fact, remedy)) => println!("NOTE: {fact}: {remedy}"),
            None => println!("Your devices with Tailscale open the same addresses away from home."),
        },
    }
    Ok(ExitCode::SUCCESS)
}

fn outside_off() -> Result<ExitCode, String> {
    let (mut base, _) = layout(None)?;
    let run_lock = for_name(&base)?;
    // First of all, whatever happens with the rest.
    let still_there = tunnel::end(&base.root)?;
    odiseus::door::forget_entered(Path::new(notices::DIR));
    println!("The tunnel is closed.");
    if still_there {
        println!(
            "NOTE: Tailscale could not be told. If `odiseus` is still at {}, remove it there.",
            tunnel::SITE
        );
    }
    can_change_name(&base, &run_lock)?;
    drop(run_lock);
    base.outside = false;
    let code = apply_name(&base)?;
    if code == ExitCode::SUCCESS {
        tunnel::remove_network();
        println!("The apps open only at home, as before.");
    }
    Ok(code)
}

/// An upload that was cut leaves its bytes in a folder of the app, which does not take them away
/// by itself. After a day nobody goes on with it (spec: files-inside).
fn files_care() {
    let name = compose::container("opencloud");
    if !runs(&name) {
        return;
    }
    let ask = |more: &[&str]| {
        let mut args = vec![
            "exec",
            &name,
            "opencloud",
            "storage-users",
            "uploads",
            "sessions",
        ];
        args.extend(more);
        let limit = std::time::Duration::from_secs(60);
        let said = odiseus::system::run("docker", &args, None, limit).ok()?;
        said.ok().then_some(said.stdout)
    };
    let list = ask(&["--expired", "--json"]);
    let done = list.map(|list| {
        let cut = odiseus::files::cut(&list);
        cut.iter().all(|id| ask(&["--id", id, "--clean"]).is_some())
    });
    if done != Some(true) {
        eprintln!("what cut uploads left in the files was not cleaned");
    }
}

/// Tells the phones of the administrator that the data is not safe (spec: notices).
fn notices_care() -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    if let Err(e) = notices::tell_asked(Path::new(notices::DIR)) {
        eprintln!("odiseus: {e}");
    }
    let signs = unsafe_data(&base, names::now());
    notices::care(Path::new(notices::DIR), &signs).map(|()| ExitCode::SUCCESS)
}

/// The same signs as doctor, but only of what protects the data: this is looked at often.
fn unsafe_data(base: &Layout, now: u64) -> notices::Signs {
    let mut signs = notices::Signs::default();
    if matches!(base.downloads, protection::Gate::Vpn { .. })
        && downloads::Health::read(&base.state()).long_broken(now)
    {
        signs.there.insert("downloads");
    }
    if preflight::mount_of(&base.data_root).is_none() {
        signs
            .unsure
            .extend(["disk", "space", "stopped", "copies", "photos"]);
        return signs;
    }
    if data_disk_is_there(base).is_err() {
        // Then the space and the folders are of another disk.
        signs.there.insert("disk");
        signs
            .unsure
            .extend(["space", "stopped", "copies", "photos"]);
        return signs;
    }
    let free = [&base.root, &base.data_root].map(|f| preflight::free_bytes_if_known(f));
    let little = |f: &u64| doctor::low_space(*f, "").is_some();
    if free.iter().flatten().any(little) {
        signs.there.insert("space");
    } else if free.contains(&None) {
        signs.unsure.insert("space");
    }

    // While a backup goes on the apps are stopped, and its plan says that it was cut. Before and
    // after, because it can begin or end while this looks.
    let busy = || lock::is_busy(&base.state().join("lock"));
    let was_busy = busy();
    let stopped = places(base).apps_left_stopped();
    let plan = saving::read(&base.state());
    if was_busy || busy() {
        signs.unsure.extend(["stopped", "copies", "photos"]);
        return signs;
    }
    if stopped {
        signs.there.insert("stopped");
    }
    match plan {
        Err(_) => {
            signs.there.insert("copies");
        }
        Ok(None) => {}
        Ok(Some(mut plan)) => {
            plan.forget_deleted();
            if backup_trouble(&plan, now).is_some() {
                signs.there.insert("copies");
            }
            // It says that it is still to be made, or that it was cut, until it ends.
            let owed = plan.large.as_ref().and_then(|l| l.owed.as_ref());
            let soon = owed.is_some_and(|o| (o.since..o.since + 3600).contains(&now));
            if soon || large::is_running() {
                signs.unsure.insert("photos");
            } else if !photos_trouble(&plan, false).is_empty() {
                signs.there.insert("photos");
            }
        }
    }
    signs
}

/// The tunnel follows the address of this server, and the version of Odiseus.
fn outside_care() -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    if !base.outside {
        return Ok(ExitCode::SUCCESS);
    }
    let caddy = compose::container(compose::CADDY);
    let old = || -> Result<Option<tunnel::Tunnel>, String> {
        let Some(mut tunnel) = tunnel::read(&base.root)? else {
            return Ok(None);
        };
        // Where the phones go. The timer has just corrected it.
        let name = names::read(&base.state())?.and_then(|n| n.address);
        let moved = name.filter(|a| *a != tunnel.address);
        tunnel.address = moved.unwrap_or(tunnel.address);
        let old = moved.is_some() || tunnel.is_old(&base.root) || tunnel::is_out(&caddy);
        Ok(old.then_some(tunnel))
    };
    if old()?.is_none() {
        return Ok(ExitCode::SUCCESS);
    }
    tunnel::fetch()?;
    let Ok(run_lock) = for_name(&base) else {
        return Ok(ExitCode::SUCCESS); // Something else is running: next time.
    };
    if let Some(tunnel) = old()? {
        // One that is left to the user stays as they have it.
        if tunnel::is_out(&caddy) && can_change_name(&base, &run_lock).is_ok() {
            tunnel::let_in(&caddy)?;
        }
        let runs = tunnel.is_old(&base.root);
        tunnel::save(&base.root, &tunnel)?;
        if runs {
            tunnel.start(&base.root)?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn can_prompt_drift(yes: bool, input_terminal: bool, output_terminal: bool) -> bool {
    !yes && input_terminal && output_terminal
}

fn drift_choice(
    drift: &Drift,
    interactive: bool,
    input: &mut impl BufRead,
    output: &mut impl Write,
) -> Choice {
    if writeln!(
        output,
        "Changed: {}\n  Field: {:?}\n  Current: {:?}\n  Wanted: {:?}",
        drift.operation, drift.field, drift.current, drift.wanted
    )
    .is_err()
        || !interactive
    {
        return Choice::Stop;
    }
    loop {
        if write!(
            output,
            "[k]eep your version (manual), [o]verwrite with Odiseus's version, [s]top: "
        )
        .and_then(|()| output.flush())
        .is_err()
        {
            return Choice::Stop;
        }
        let mut line = String::new();
        if input.read_line(&mut line).is_err() || !line.ends_with('\n') {
            return Choice::Stop;
        }
        match line.trim().to_ascii_lowercase().as_str() {
            "k" => return Choice::Keep,
            "o" if drift.overwrite_supported => return Choice::Overwrite,
            "o" => {
                if writeln!(output, "{}", engine::OVERWRITE_UNSUPPORTED).is_err() {
                    return Choice::Stop;
                }
            }
            "s" | "" => return Choice::Stop,
            _ => {
                if writeln!(output, "Choose k, o or s.").is_err() {
                    return Choice::Stop;
                }
            }
        }
    }
}

/// Explains why an app does not load. Reads only (spec: doctor).
fn doctor_command(service: Option<&str>, json: bool) -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    let places = places(&base);
    let db = base.state().join("odiseus.db");
    std::fs::metadata(&db).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "nothing is installed yet".to_owned(),
        _ => format!("cannot read state: {e}; run as root"),
    })?;
    places.check_no_cut_restore()?;
    let opened = lock::acquire(&base.state().join("lock")).and_then(|l| {
        let state = State::open_to_look(&db, &l).map_err(|e| lock::LockError::Io(e.to_string()))?;
        Ok((l, state))
    });
    let (_run_lock, state) = match opened {
        Ok(o) => o,
        Err(e @ lock::LockError::Busy(_)) => return Err(e.to_string()),
        Err(lock::LockError::Io(e)) if !doctor::is_disk_trouble(&e) => return Err(e),
        Err(lock::LockError::Io(e)) => {
            let folder = base.state().display().to_string();
            let free = preflight::free_bytes(&base.state()) >> 20;
            println!(
                "Checked:\n  PROBLEM  Odiseus cannot use its own folder {folder}: {e}\n  {free} MB free there\n\nProbable cause (a guess, not checked):\n  the disk is full, or it went read-only because it is failing\n\nWhat to do:\n  free some space, or look for disk errors with `sudo dmesg`, then run `odiseus doctor` again"
            );
            return Ok(ExitCode::from(1));
        }
    };
    let package_dir = places.package_dir();
    let pkg = installed::server(&package_dir).map_err(|_| {
        "run `odiseus install <package>` once with the installed package first (and the same `--data-root`, if you used it)".to_owned()
    })?;
    if let Some(s) = service
        && !pkg.services.iter().any(|p| p.name == s)
    {
        let names: Vec<&str> = pkg.services.iter().map(|s| s.name.as_str()).collect();
        return Err(format!(
            "`{s}` is not installed. Apps: {}",
            names.join(", ")
        ));
    }
    if !json {
        println!("Looking, without changing anything. This can take a minute.");
    }

    let recorded = std::fs::read_to_string(base.state().join("data-root-device"))
        .ok()
        .and_then(|s| s.trim().parse().ok());
    let seen = preflight::gather(&base.data_root, false, recorded, &base.state().join("lock"));
    let mut facts = doctor::Facts::default();
    let data = base.data_root.display().to_string();
    if recorded.is_some() && seen.device_now != recorded {
        facts.first.push(Cause {
            kind: Kind::Disk,
            fact: format!("the disk with {data} is not mounted, or it is another disk"),
            remedy: format!(
                "connect and mount the disk of {data}, then run `odiseus doctor` again"
            ),
            action: Action::Words,
        });
    }
    facts
        .first
        .extend(doctor::low_space(seen.free_bytes, &data));
    let own_device = std::fs::metadata(&base.root)
        .ok()
        .map(|m| std::os::unix::fs::MetadataExt::dev(&m));
    if own_device != seen.device_now {
        let root = base.root.display().to_string();
        let free = preflight::free_bytes(&base.root);
        facts.first.extend(doctor::low_space(free, &root));
    }
    if let Some(u) = state.unfinished_update().map_err(|e| e.to_string())? {
        facts.first.push(Cause {
            kind: Kind::Update,
            fact: format!("the update of `{}` did not finish", u.service),
            remedy: update::unfinished_message(&u),
            action: Action::Update {
                app: u.service.clone(),
            },
        });
    }
    if let Some(n) = names::read(&base.state())? {
        facts.first.extend(name_trouble(&base, &n));
    }
    let tunnel = match tunnel::read(&base.root) {
        Ok(None) => None,
        Ok(Some(_)) => tunnel::trouble(&tunnel::look()),
        Err(e) => Some((
            format!("the settings of the access from outside home cannot be read: {e}"),
            "write them again: sudo odiseus outside on".to_owned(),
        )),
    };
    if let Some((fact, remedy)) = tunnel {
        facts.first.push(Cause {
            kind: Kind::Outside,
            fact,
            remedy,
            action: Action::Words,
        });
    }
    let repair = format!("sudo odiseus install {}", package_dir.display());
    if places.apps_left_stopped() {
        facts.first.push(Cause {
            kind: Kind::Backup,
            fact: "a backup was interrupted with the apps stopped".into(),
            remedy: format!("{repair}   (it starts them again)"),
            action: Action::Repair,
        });
    }
    let saved = saving::read(&base.state()).unwrap_or_else(|e| {
        facts.first.push(Cause {
            kind: Kind::Copies,
            fact: format!("the settings of the backups cannot be read: {e}"),
            remedy: "move that file away, and then: sudo odiseus backup key".into(),
            action: Action::Words,
        });
        None
    });
    let saved = saved.map(|mut plan| {
        plan.forget_deleted();
        plan
    });
    if let Some(plan) = &saved {
        facts.first.extend(backup_trouble(plan, names::now()));
        facts
            .first
            .extend(photos_trouble(plan, large::is_running()));
    }
    doctor::look_at_containers(&mut facts);
    let caddy = facts.caddy_runs();
    facts.ports_taken = doctor::taken(
        compose::published_ports(&pkg, base.domain.as_deref()),
        &seen.ports_in_use,
        &facts,
    );

    // Opened without creating it: a missing folder is a fact to report.
    let secrets = SecretStore::open_existing(&base.secrets(), 0).map_err(|e| {
        format!("PROBLEM  the folder with the apps' passwords cannot be read: {e}\nBring back {} from a backup; `install` would not know the old passwords.", base.secrets().display())
    })?;
    let secrets = Arc::new(secrets);
    let published = compose::published_ports(&pkg, base.domain.as_deref());
    if let Err(e) = odiseus::lan::check(&base.state(), &published) {
        facts.first.push(Cause {
            kind: Kind::Network,
            fact: format!("the rule that keeps the apps for the home is not right: {e}"),
            remedy: "sudo odiseus network apply".into(),
            action: Action::Words,
        });
    }
    let ports = odiseus::compose::web_ports(&pkg);
    let plan = plan::plan(&pkg);
    let off = state.off().map_err(|e| e.to_string())?;
    let records = state
        .operations()
        .map_err(|e| e.to_string())?
        .into_iter()
        .collect();
    let server = Arc::new(ServerRunner {
        package: Arc::new(pkg),
        base,
        secrets: Arc::clone(&secrets),
        caddy_running: caddy.into(),
        steps: None,
        off,
    });
    let runner: Arc<dyn Runner> = Arc::clone(&server) as Arc<dyn Runner>;
    let mut lines = doctor::check(&runner, &records, &plan, service, &|s| secrets.redact(s));
    doctor::through_caddy(&mut lines, &ports, &|service, port| match server
        .through_caddy(service, port)
    {
        Some((_, true)) => Ok(()),
        Some((status, false)) => Err(format!("Caddy answers HTTP {status}")),
        None => Err("no answer".into()),
    });
    doctor::look_at_logs(&mut facts, &lines);
    let r = doctor::report(&facts, &lines, &repair);
    if json {
        // Having looked is the success here; what was found is in it.
        println!("{}", serde_json::to_string(&r).map_err(|e| e.to_string())?);
        return Ok(ExitCode::SUCCESS);
    }
    for (title, items) in [
        ("Checked:", &r.checked),
        ("Probable cause (a guess, not checked):", &r.guesses),
        ("What to do:", &r.to_do),
    ] {
        if !items.is_empty() {
            println!("\n{title}");
            for i in items {
                println!("  {i}");
            }
        }
    }
    if saved.is_none_or(|p| p.every == saving::Every::Never) {
        println!(
            "\nNOTE: there are no backups by themselves. To have them: sudo odiseus backup key"
        );
    }
    match r.problems {
        0 => println!("\nNo problems found."),
        n => println!("\n{n} problem(s) found."),
    }
    Ok(ExitCode::from(u8::from(r.problems > 0)))
}

/// Waits until the step `ready` is right, or for some seconds.
fn answers(
    base: &Layout,
    pkg: package::Package,
    state: &State,
    ready: &str,
    seconds: u64,
) -> Result<bool, String> {
    let secrets = SecretStore::open_existing(&base.secrets(), 0).map_err(|e| e.to_string())?;
    let op = plan::plan(&pkg).into_iter().find(|o| o.id == ready);
    let Some(op) = op else {
        return Ok(true);
    };
    let record = state.operation(ready).map_err(|e| e.to_string())?;
    let runner = runner(base, pkg, Arc::new(secrets));
    // A login that was right once is not asked for again.
    let known = record.map_or_else(Known::default, |r| Known {
        resource_id: r.resource_id,
        fingerprint: r.fingerprint,
    });
    let until = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
    loop {
        if let Check::Correct { .. } = runner.check(op, &known) {
            return Ok(true);
        }
        if std::time::Instant::now() > until {
            return Ok(false);
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
}

/// Without its disk, an app would start with an empty library.
fn same_data_disk(base: &Layout) -> Result<(), String> {
    let recorded = std::fs::read_to_string(base.state().join("data-root-device")).ok();
    let recorded: Option<u64> = recorded.and_then(|s| s.trim().parse().ok());
    let now = std::fs::metadata(&base.data_root).ok();
    let now = now.map(|m| std::os::unix::fs::MetadataExt::dev(&m));
    match recorded.is_some() && recorded != now {
        true => Err(format!(
            "the disk with {} is not mounted, or it is another disk. Nothing was changed.",
            base.data_root.display()
        )),
        false => Ok(()),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Turn {
    Off,
    On,
    Again,
}

/// Turns an app off or on, or both (spec: panel-services). Off is its container in manual
/// mode and stopped, so nothing else in Odiseus starts it.
fn turn(app: &str, how: Turn) -> Result<ExitCode, String> {
    let (base, _) = layout(None)?;
    let places = places(&base);
    let db = base.state().join("odiseus.db");
    if !db.exists() {
        return Err("nothing is installed, or this needs sudo".into());
    }
    let run_lock = lock::acquire(&base.state().join("lock")).map_err(|e| e.to_string())?;
    finish_interrupted(&base)?;
    let pkg = installed::server(&places.package_dir())
        .map_err(|_| "cannot read the installed package".to_owned())?;
    // The steps are named after the app, and the container after the service.
    let service = pkg.services.iter().find(|s| s.name == app);
    if service.is_none() && !(app == compose::CADDY && how == Turn::Again) {
        return Err(format!("`{app}` is not installed"));
    }
    if let Some(s) = service.filter(|s| how != Turn::Again && adapters::is_helper(&s.app)) {
        let mut of = pkg.services.iter();
        let of = of.find(|o| adapters::helpers(&o.app).contains(&s.app.as_str()));
        return Err(format!(
            "`{app}` only works for `{0}`, and goes with it: sudo odiseus stop|start {0}",
            of.map_or("its app", |o| o.name.as_str())
        ));
    }
    // Its database and the like, in the order in which they start.
    let helpers: Vec<&package::Service> = service
        .map(|s| adapters::helpers(&s.app))
        .unwrap_or_default()
        .iter()
        .filter_map(|h| pkg.services.iter().find(|s| s.app == *h))
        .collect();
    let mut state = State::open(&db, &run_lock).map_err(|e| e.to_string())?;
    if let Some(u) = state.unfinished_update().map_err(|e| e.to_string())? {
        return Err(update::unfinished_message(&u));
    }
    let step = |what: &str| service.map(|s| format!("{}.{what}", s.app));
    let start = step("start").unwrap_or_else(|| "host.caddy_start".into());
    let ready = step("ready");
    let record = state.operation(&start).map_err(|e| e.to_string())?;
    let off = record.is_some_and(|r| r.state == OpState::Manual);
    let name = compose::container(app);
    let docker = |args: &[&str]| -> Result<(), String> {
        let limit = std::time::Duration::from_secs(180);
        let o = odiseus::system::run("docker", args, None, limit).map_err(|e| e.to_string())?;
        match o.ok() {
            true => Ok(()),
            false => Err(format!("Docker refused: {}", o.stderr.trim())),
        }
    };
    let apps = Containers::new(places.clone());
    // With its helpers, after it.
    let turn_off = |state: &mut State| -> Result<(), String> {
        let helpers = helpers.iter().rev().copied();
        for s in service.into_iter().chain(helpers) {
            state
                .set_manual(&format!("{}.start", s.app), true)
                .map_err(|e| e.to_string())?;
            docker(&["stop", "-t", "60", &compose::container(&s.name)])?;
        }
        Ok(())
    };
    match how {
        Turn::Off => {
            // Before its login is set, only Odiseus's order of the steps keeps it closed.
            let all = state.operations().map_err(|e| e.to_string())?;
            let mine = step("").unwrap_or_default();
            let done = |r: &OpRecord| {
                matches!(r.state, OpState::Done | OpState::Manual | OpState::Changed)
            };
            if !off && all.iter().any(|(id, r)| id.starts_with(&mine) && !done(r)) {
                return Err(format!(
                    "`{app}` is not completely installed yet. Finish that first: sudo odiseus install {}",
                    places.package_dir().display()
                ));
            }
            // Before anything else: if this is cut, nothing turns it on again.
            apps.leave_stopped(&name)?;
            state.set_manual(&start, true).map_err(|e| e.to_string())?;
            println!("Turning {app} off.");
            docker(&["stop", "-t", "60", &name])?;
            for h in helpers.iter().rev() {
                let name = compose::container(&h.name);
                apps.leave_stopped(&name)?;
                state
                    .set_manual(&format!("{}.start", h.app), true)
                    .map_err(|e| e.to_string())?;
                docker(&["stop", "-t", "60", &name])?;
            }
            println!("Done. It stays off until `sudo odiseus start {app}`.");
            return Ok(ExitCode::SUCCESS);
        }
        Turn::On => {
            same_data_disk(&base)?;
            // Only this command, which looks at its login, starts it.
            apps.leave_stopped(&name)?;
            // First, and all of them: if this is cut, a repair starts them.
            for app in helpers
                .iter()
                .map(|h| &h.app)
                .chain(service.map(|s| &s.app))
            {
                state
                    .set_manual(&format!("{app}.start"), false)
                    .map_err(|e| e.to_string())?;
            }
            // Also those that this server does without now: they come back with the app.
            if let Some(s) = service {
                for h in adapters::helpers(&s.app) {
                    let id = format!("{h}.start");
                    if !pkg.services.iter().any(|s| s.app == *h)
                        && state.operation(&id).map_err(|e| e.to_string())?.is_some()
                    {
                        state.set_manual(&id, false).map_err(|e| e.to_string())?;
                    }
                }
            }
            println!("Turning {app} on.");
            let secrets =
                SecretStore::open_existing(&base.secrets(), 0).map_err(|e| e.to_string())?;
            let runner = runner(&base, pkg.clone(), Arc::new(secrets));
            let layout = runner.layout().ok_or("the odiseus user does not exist")?;
            // Not the container as it was left: other packages may have changed what it sees.
            let up = |name: &str| match runner.up(&layout, name)? {
                Apply::Ok => Ok(()),
                Apply::Interrupted => Err("interrupted".to_owned()),
                Apply::Failed(e) | Apply::Refused(e) | Apply::RestartFailed(e) => Err(format!(
                    "{e}\nTo set it up again, with its data: sudo odiseus install {}",
                    places.package_dir().display()
                )),
            };
            for s in helpers.iter().copied().chain(service) {
                apps.leave_stopped(&compose::container(&s.name))?;
                up(&s.name)?;
                // With whatever compose.override.yaml says now, which nobody looked at.
                let id = format!("{}.start", s.app);
                let known = state.operation(&id).map_err(|e| e.to_string())?;
                let known = known.map_or_else(Known::default, |r| Known {
                    resource_id: r.resource_id,
                    fingerprint: r.fingerprint,
                });
                let op = plan::plan(&pkg).into_iter().find(|o| o.id == id);
                match op.map(|op| runner.check(op, &known)) {
                    Some(Check::Changed { .. }) => {
                        turn_off(&mut state)?;
                        return Err(format!(
                            "`{app}` is off again, because the container of `{}` is not as Odiseus makes it: compose.override.yaml may change its image or publish a port. Take that out, and then: sudo odiseus start {app}",
                            s.name
                        ));
                    }
                    // It may be another container than the one that `install` made.
                    Some(Check::Correct {
                        resource_id,
                        fingerprint,
                    }) => state
                        .set_operation(
                            &id,
                            OpState::Done,
                            resource_id.as_deref(),
                            Some(&fingerprint),
                            None,
                        )
                        .map_err(|e| e.to_string())?,
                    _ => {}
                }
                if s.name == app {
                    break;
                }
                let id = format!("{}.ready", s.app);
                let id = adapters::find(&s.app)
                    .and_then(|a| a.operations.iter().find(|o| o.id == id))
                    .map(|o| o.id);
                if let Some(id) = id
                    && !matches!(answers(&base, pkg.clone(), &state, id, 120), Ok(true))
                {
                    return Err(format!(
                        "`{}`, which `{app}` needs, does not answer",
                        s.name
                    ));
                }
            }
        }
        Turn::Again if off => {
            return Err(format!(
                "`{app}` is off, or left to you. To turn it on and give it back: sudo odiseus start {app}"
            ));
        }
        Turn::Again => {
            if app != compose::CADDY {
                same_data_disk(&base)?;
            }
            println!("Restarting {app}.");
            server::reconnect(&name)?;
            docker(&["restart", "-t", "60", &name])?;
            apps.leave_stopped(&name)?;
        }
    }
    // Nobody checked it while it was off: without its login it must not stay open.
    let logins = adapters::LOGINS.iter().copied();
    let logins = logins.filter(|id| step("").is_some_and(|app| id.starts_with(&app)));
    let checks = ready.as_deref().into_iter().chain(logins);
    // What the user said that is his own is not looked at.
    let checks: Vec<&str> = checks
        .filter(|id| {
            let left = state.operation(id).ok().flatten();
            left.is_none_or(|r| r.state != OpState::Manual)
        })
        .collect();
    if how == Turn::On {
        // Also when it does not answer: it may do so later, with nobody looking.
        let right = |id: &&str| matches!(answers(&base, pkg.clone(), &state, id, 120), Ok(true));
        if let Some(id) = checks.into_iter().find(|id| !right(id)) {
            let id = id.to_owned();
            turn_off(&mut state)?;
            // Each of them was made manual, and `install` needs them all.
            let give_back = helpers.iter().copied().chain(service);
            let give_back = give_back.map(|s| format!("sudo odiseus manual {}.start off", s.app));
            let give_back = give_back.collect::<Vec<_>>().join(", ");
            return Err(format!(
                "`{app}` is off again, because `{id}` is not right: it does not answer, or its login is not the one that Odiseus set.\nIf you changed the login yourself: sudo odiseus manual {id} on, and then sudo odiseus start {app}\nTo let Odiseus set it up: {give_back}, and then sudo odiseus install {}",
                places.package_dir().display()
            ));
        }
    } else if let Some(ready) = &ready
        && !answers(&base, pkg.clone(), &state, ready, 120)?
    {
        return Err(format!(
            "{app} was started, but it does not answer yet. Look again in some minutes"
        ));
    }
    if how == Turn::On && service.is_some_and(|s| s.app == "immich") {
        let secrets = SecretStore::open_existing(&base.secrets(), 0).map_err(|e| e.to_string())?;
        if let Err(e) = server::keep_faces(&base.state(), &pkg, &secrets) {
            eprintln!("NOTE: the settings of the photos app were not changed: {e}");
        }
    }
    println!("Done.");
    Ok(ExitCode::SUCCESS)
}

/// Shows stored state, or marks an operation as left to the user. Only the second changes the file.
fn state_command(manual: Option<(&str, bool)>) -> ExitCode {
    let base = Layout::standard(0, 0, "Etc/UTC");
    let result = (|| -> Result<(), String> {
        let path = base.state().join("odiseus.db");
        match std::fs::metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if manual.is_some() {
                    return Err("no operations recorded; install a package first".into());
                }
                println!("No operations recorded.");
                return Ok(());
            }
            Err(e) => return Err(format!("cannot read state: {e}; run as root")),
            Ok(_) => {}
        }
        let run_lock = lock::acquire(&base.state().join("lock")).map_err(|e| e.to_string())?;
        let mut state = match manual {
            Some(_) => State::open(&path, &run_lock),
            None => State::open_to_look(&path, &run_lock),
        }
        .map_err(|e| e.to_string())?;
        if let Some((id, enabled)) = manual {
            state.set_manual(id, enabled).map_err(|e| e.to_string())?;
            if enabled {
                println!("{id}: manual (will not be checked or applied)");
            } else {
                println!(
                    "{id}: manual off (the next install checks again; drift still needs consent)"
                );
            }
        } else {
            if let Some(u) = state.unfinished_update().map_err(|e| e.to_string())? {
                println!("! UNFINISHED: {}", update::unfinished_message(&u));
            }
            if places(&base).apps_left_stopped() {
                println!(
                    "! STOPPED: a backup was interrupted with the apps stopped. Run it again, or `odiseus install`, to start them."
                );
            }
            println!("Recorded operations (last known state; no live checks):");
            for (id, r) in state.operations().map_err(|e| e.to_string())? {
                println!("{id:<42} {}", status_label(&r));
            }
        }
        Ok(())
    })();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}

fn status_label(record: &OpRecord) -> String {
    match record.state {
        OpState::Manual => "! MANUAL".into(),
        OpState::Changed => "! CHANGED".into(),
        OpState::Failed => "! FAILED".into(),
        other => match record.last_error.as_deref() {
            Some(e) if e.starts_with("PlannedUpdate") => {
                format!("{} (planned update)", other.as_str())
            }
            Some(_) => format!("! FAILED ({})", other.as_str()),
            None => other.as_str().into(),
        },
    }
}

/// Creates the state folder (mode 700) if missing. Refuses a link or a file; never
/// changes an existing folder.
fn make_state_dir(dir: &Path) -> Result<(), String> {
    use std::os::unix::fs::DirBuilderExt;
    match std::fs::symlink_metadata(dir) {
        Ok(m) if m.file_type().is_symlink() || !m.is_dir() => {
            Err(format!("{} must be a real folder", dir.display()))
        }
        Ok(_) => Ok(()),
        Err(_) => {
            let err = |e: std::io::Error| format!("cannot create {}: {e}", dir.display());
            if let Some(parent) = dir.parent() {
                std::fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o755)
                    .create(parent)
                    .map_err(err)?;
            }
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(dir)
                .map_err(err)
        }
    }
}

/// How to open each app and log in (installer R11, R12). The password is printed once,
/// on a terminal only.
fn finish_message(pkg: &package::Package, secrets: &SecretStore) {
    // The IPv4 address used to reach the network: the one other devices see.
    let ip = odiseus::system::run(
        "ip",
        &["-4", "route", "get", "1.1.1.1"],
        None,
        std::time::Duration::from_secs(5),
    )
    .ok()
    .and_then(|o| {
        let words: Vec<String> = o.stdout.split_whitespace().map(str::to_owned).collect();
        words
            .iter()
            .position(|w| w == "src")
            .and_then(|i| words.get(i + 1).cloned())
    })
    .unwrap_or_else(|| "<this server>".into());
    println!("\nOpen the apps from any device on your network:");
    let domain = names::open_domain(&Layout::standard(0, 0, "Etc/UTC").state());
    let domain = domain.ok().flatten();
    for (svc, port) in odiseus::compose::web_ports(pkg) {
        let mut services = pkg.services.iter();
        let app = services.find(|s| s.name == svc).map_or("", |s| &s.app);
        match domain.as_ref().filter(|_| adapters::needs_name(app)) {
            Some(domain) => println!("  {svc:<12} https://{svc}.{domain}"),
            None => println!("  {svc:<12} http://{ip}:{port}"),
        }
    }
    println!("\nOne login opens all of them. User: admin");
    if let Some(s) = pkg.services.iter().find(|s| s.app == "immich") {
        let user = odiseus::media::IMMICH_USER;
        println!(
            "In {} the user is a mail, although nothing is sent to it: {user}",
            s.name
        );
        let domain = names::read(&Layout::standard(0, 0, "Etc/UTC").state());
        let address = match domain.ok().flatten() {
            Some(n) if n.stage == names::Stage::Open => format!("https://{}.{}", s.name, n.domain),
            _ => format!("http://{ip}:{}", s.web_port.unwrap_or_default()),
        };
        println!(
            "On the phone: install the Immich app, write {address} and that user and password,\nand choose the albums to save in the cloud with a cloud icon. In its settings you can make\nan account for each one of the family."
        );
    }
    let marker = Layout::standard(0, 0, "Etc/UTC")
        .state()
        .join("password-shown");
    if std::io::stdout().is_terminal() && !marker.exists() {
        if let Ok(p) = secrets.get("admin.password") {
            println!("Password: {p}");
            println!(
                "This is shown only once. Keep it safe; `sudo odiseus password` shows it again."
            );
            let _ = std::fs::write(&marker, "");
        }
    } else {
        println!("Password: run `sudo odiseus password` on a terminal to see it.");
    }
    println!(
        "\nNote: these ports are open to your whole local network. Docker's published ports are not\nfiltered by UFW. Do not forward them on your router."
    );
}

fn confirm() -> bool {
    print!("Go ahead? [y/N] ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).is_ok()
        && line.ends_with('\n')
        && matches!(
            line.trim().to_ascii_lowercase().as_str(),
            "y" | "yes" | "s" | "si" | "sí"
        )
}

fn timezone() -> String {
    std::fs::read_to_string("/etc/timezone")
        .map(|s| s.trim().to_owned())
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Etc/UTC".to_owned())
}

/// Shows the admin password, on a terminal only (installer R12).
fn password() -> ExitCode {
    let base = Layout::standard(0, 0, "Etc/UTC");
    let store = match SecretStore::open(&base.secrets(), 0) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}\nRun it as root.");
            return ExitCode::from(1);
        }
    };
    if !std::io::stdout().is_terminal() {
        eprintln!("The password is only shown on a terminal, not in a redirected output.");
        return ExitCode::from(1);
    }
    match store.get("admin.password") {
        Ok(p) => {
            println!("User: admin\nPassword: {p}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_backup_never_opens_downloads_that_had_a_vpn() {
        use protection::Choice;
        for choice in [Choice::Held, Choice::Open] {
            let kept = kept_choice(&choice).unwrap();
            assert_eq!(restored_choice(kept.as_deref(), false), Ok(choice));
        }
        assert_eq!(kept_choice(&Choice::Unasked), Ok(None));
        assert_eq!(restored_choice(None, false), Ok(Choice::Unasked));
        assert_eq!(restored_choice(None, true), Ok(Choice::Held));
        assert!(restored_choice(Some("{"), false).is_err());
    }

    #[test]
    fn the_file_of_a_vpn_takes_its_company_and_its_port() {
        use protection::Company;
        let parse = |a: &[&'static str]| Command::parse(a);
        assert!(matches!(
            parse(&["downloads", "protect", "a.conf"]),
            Ok(Command::DownloadsProtect("a.conf", Company::Other, None))
        ));
        assert!(matches!(
            parse(&[
                "downloads",
                "protect",
                "a.conf",
                "--port",
                "4000",
                "--company",
                "airvpn"
            ]),
            Ok(Command::DownloadsProtect(
                "a.conf",
                Company::Airvpn,
                Some(4000)
            ))
        ));
        for bad in [
            &["downloads", "protect"][..],
            &["downloads", "protect", "a.conf", "--port", "0"],
            &["downloads", "protect", "a.conf", "--company", "x"],
            &["downloads", "protect", "a.conf", "--port"],
        ] {
            assert!(Command::parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn an_update_that_was_finished_does_not_bring_back_a_removed_package() {
        let d = tempfile::tempdir().unwrap();
        let mut base = Layout::standard(0, 0, "Etc/UTC");
        base.root = d.path().to_owned();
        std::fs::create_dir(base.state()).unwrap();
        let dir = places(&base).package_dir();
        let official = |name| {
            let text = package::official(name).unwrap();
            (package::check(text).unwrap(), text.to_owned())
        };
        let gone = official("multimedia");
        let text = gone.1.replace("name = \"multimedia\"", "name = \"other\"");
        let stays = (package::check(&text).unwrap(), text);
        for one in [&gone, &stays] {
            installed::save(&dir, one).unwrap();
        }
        let run_lock = lock::acquire(&base.state().join("lock")).unwrap();
        let mut state = State::open(&base.state().join("odiseus.db"), &run_lock).unwrap();
        note_packages(&mut state, &[gone.clone(), stays]).unwrap();
        backup::save_package(&places(&base).update_package_dir(), &gone.1).unwrap();
        let names = || {
            let all = there(&base).unwrap();
            all.into_iter().map(|(p, _)| p.name).collect::<Vec<_>>()
        };

        installed::take_out(&dir, "multimedia", &base.state().join(REMOVING)).unwrap();
        settle_package(&base, Some(&run_lock)).unwrap();
        assert_eq!(names(), ["other"]);
        // Without a removal, a copy that is missing is put back.
        std::fs::remove_file(base.state().join(REMOVING)).unwrap();
        settle_package(&base, Some(&run_lock)).unwrap();
        assert_eq!(names(), ["multimedia", "other"]);
    }

    #[test]
    fn the_copy_of_what_was_removed_is_made_only_when_asked_for() {
        let d = tempfile::tempdir().unwrap();
        let mut base = Layout::standard(0, 0, "Etc/UTC");
        base.root = d.path().to_owned();
        base.data_root = d.path().join("data");
        std::fs::create_dir(base.state()).unwrap();
        let text = package::official("multimedia").unwrap();
        let one = (package::check(text).unwrap(), text.to_owned());
        installed::save(&places(&base).package_dir(), &one).unwrap();
        let one = removed::Removed {
            name: "photos".into(),
            since: 1,
            package: package::official("photos").unwrap().to_owned(),
            deleting: Vec::new(),
            copy: false,
            copied: None,
            copied_in: None,
            failed: false,
        };
        removed::add(&base.state(), one).unwrap();
        assert!(copies_asked(&base).unwrap().is_empty());
        let set = |copy, copied| {
            removed::change(&base.state(), "photos", |mut r| {
                (r.copy, r.copied) = (copy, copied);
                Some(r)
            })
            .unwrap();
        };
        set(true, None);
        // Not without its folder: there is nothing to copy.
        assert!(copies_asked(&base).unwrap().is_empty());
        std::fs::create_dir_all(base.data_root.join("photos")).unwrap();
        let asked = copies_asked(&base).unwrap();
        // Its photos, and nothing of the package that stays.
        assert_eq!(asked[0].1, [base.data_root.join("photos")]);
        set(true, Some(9));
        assert!(copies_asked(&base).unwrap().is_empty());
        // Copied, but no backup of the apps went with it: it is not a copy, and it is told.
        set(true, None);
        let asked = copies_asked(&base).unwrap();
        settle_copies(&base, &asked, true, Some(None)).unwrap();
        let one = &removed::read(&base.state()).unwrap()[0];
        assert!(!one.copy && one.failed && one.copied.is_none());
        // With none asking for it, it stays pending.
        set(true, None);
        settle_copies(&base, &asked, true, None).unwrap();
        assert!(removed::read(&base.state()).unwrap()[0].copy);
    }

    #[test]
    fn what_stays_and_where_the_data_is_after_removing() {
        let d = tempfile::tempdir().unwrap();
        let mut base = Layout::standard(0, 0, "Etc/UTC");
        base.root = d.path().to_owned();
        std::fs::create_dir(base.state()).unwrap();
        let dir = places(&base).package_dir();
        let text = package::official("multimedia").unwrap();
        installed::save(&dir, &(package::check(text).unwrap(), text.to_owned())).unwrap();

        // The last one: what is left is the server without apps.
        let removal = Removal::look(&base, "multimedia").unwrap();
        let (goes, shared) = removal.apps();
        assert_eq!((goes.len(), shared.len()), (7, 0));
        save_no_apps(&dir, &removal.rest).unwrap();
        // Cut here, it is still there; and cut after the next line, its data is still known.
        assert!(!no_data_yet(&base));
        installed::take_out(&dir, "multimedia", &base.state().join(REMOVING)).unwrap();
        assert!(no_apps_yet(&base) && !no_data_yet(&base));
        let one = removed::Removed {
            name: "multimedia".into(),
            since: 1,
            package: text.to_owned(),
            deleting: Vec::new(),
            copy: false,
            copied: None,
            copied_in: None,
            failed: false,
        };
        removed::add(&base.state(), one).unwrap();
        std::fs::remove_file(base.state().join(REMOVING)).unwrap();
        assert!(!no_data_yet(&base));
    }

    #[test]
    fn the_only_package_of_an_old_server_is_not_written_over() {
        let d = tempfile::tempdir().unwrap();
        let (dir, going) = (d.path().join("package"), d.path().join(REMOVING));
        let text = package::official("multimedia").unwrap();
        backup::save_package(&dir, text).unwrap();
        let (_, rest) = installed::without(installed::read(&dir).unwrap(), "multimedia").unwrap();
        save_no_apps(&dir, &rest).unwrap();
        assert_eq!(installed::read(&dir).unwrap()[0].1, text);
        installed::take_out(&dir, "multimedia", &going).unwrap();
        assert_eq!(std::fs::read_to_string(&going).unwrap(), text);
        assert!(installed::server(&dir).unwrap().services.is_empty());
    }

    #[test]
    fn settings_of_the_user_for_an_app_are_seen_however_they_are_written() {
        for text in [
            "  radarr:",
            "  \"radarr\":",
            "  'radarr' : {mem_limit: 1g}",
            "radarr: # mine",
        ] {
            assert!(is_about(text, "radarr"), "{text}");
        }
        for text in [
            "  # radarr:",
            "  radarr-2:",
            "  image: radarr",
            "services: {}",
        ] {
            assert!(!is_about(text, "radarr"), "{text}");
        }
    }

    #[test]
    fn parses_self_look() {
        assert_eq!(Command::parse(&["self", "look"]), Ok(Command::SelfLook));
        assert!(Command::parse(&["self", "look", "extra"]).is_err());
    }

    #[test]
    fn parses_status_manual_and_existing_install_flags() {
        assert_eq!(Command::parse(&["status"]), Ok(Command::Status));
        assert_eq!(
            Command::parse(&["manual", "host.compose_file", "on"]),
            Ok(Command::Manual("host.compose_file", true))
        );
        assert_eq!(
            Command::parse(&["manual", "host.compose_file", "off"]),
            Ok(Command::Manual("host.compose_file", false))
        );
        assert_eq!(
            Command::parse(&[
                "install",
                "packages/multimedia",
                "--yes",
                "--data-root",
                "/data"
            ]),
            Ok(Command::Install(
                "packages/multimedia",
                InstallArgs {
                    yes: true,
                    data_root: Some(PathBuf::from("/data")),
                    quiet: false,
                    ask: false,
                    rollback: false,
                    finish: false,
                    second_copy: None,
                    without_photos: false,
                    unencrypted: false,
                    replace: None,
                    seen: None,
                    plan: false,
                    key_file: None,
                }
            ))
        );
        assert_eq!(
            Command::parse(&["update", "radarr", "pkg", "--rollback"]),
            Ok(Command::Update(
                "radarr",
                "pkg",
                InstallArgs {
                    rollback: true,
                    ..InstallArgs::default()
                }
            ))
        );
        assert!(InstallArgs::parse(&["-y"]).unwrap().yes);
    }

    #[test]
    fn rejects_incomplete_and_extra_arguments() {
        for args in [
            vec!["status", "extra"],
            vec!["manual"],
            vec!["manual", "host.compose_file"],
            vec!["manual", "host.compose_file", "yes"],
            vec!["manual", "host.compose_file", "on", "extra"],
            vec!["manual", "", "off"],
            vec!["install", "pkg", "--data-root"],
            vec!["install", "pkg", "--overwrite"],
            vec!["install", "pkg", "--rollback"],
            vec!["doctor", "--fix"],
            vec!["doctor", "radarr", "sonarr"],
            vec!["backup"],
            vec!["backup", "--yes"],
            vec!["backup", "/a", "/b"],
            vec!["backup", "every"],
            vec!["backup", "every", "hour"],
            vec!["backup", "every", "day", "/a", "/b"],
            vec!["install", "pkg", "--key-file", "/k"],
            vec!["restore"],
            vec!["restore", "f.tar", "--rollback"],
            vec!["install", "dir", "--unencrypted"],
            vec!["update", "radarr"],
            vec!["update", "--yes", "pkg"],
        ] {
            assert!(Command::parse(&args).is_err(), "{args:?}");
        }
    }

    fn drift() -> Drift {
        Drift {
            operation: "host.compose_file",
            field: "compose.yaml".into(),
            current: "current fingerprint".into(),
            wanted: "wanted fingerprint".into(),
            overwrite_supported: true,
            seen: String::new(),
        }
    }

    #[test]
    fn yes_or_redirected_io_never_reads_drift_consent() {
        for yes in [false, true] {
            for input_terminal in [false, true] {
                for output_terminal in [false, true] {
                    let allowed = can_prompt_drift(yes, input_terminal, output_terminal);
                    assert_eq!(allowed, !yes && input_terminal && output_terminal);
                    if !allowed {
                        let mut input = &b"o\n"[..];
                        let mut output = Vec::new();
                        assert_eq!(
                            drift_choice(&drift(), allowed, &mut input, &mut output),
                            Choice::Stop
                        );
                        assert_eq!(input, b"o\n");
                        let output = String::from_utf8(output).unwrap();
                        assert!(output.contains("host.compose_file"));
                        assert!(output.contains("current fingerprint"));
                        assert!(output.contains("wanted fingerprint"));
                        assert!(!output.contains("[o]"));
                    }
                }
            }
        }
    }

    #[test]
    fn terminal_choices_and_eof_are_safe() {
        for (text, expected) in [
            ("k\n", Choice::Keep),
            ("O\n", Choice::Overwrite),
            ("s\n", Choice::Stop),
            ("\n", Choice::Stop),
            ("", Choice::Stop),
            ("o", Choice::Stop),
            ("k", Choice::Stop),
            ("o\r\n", Choice::Overwrite),
            ("yes\nk\n", Choice::Keep),
        ] {
            assert_eq!(
                drift_choice(&drift(), true, &mut text.as_bytes(), &mut Vec::new()),
                expected
            );
        }
        let mut d = drift();
        d.overwrite_supported = false;
        let mut output = Vec::new();
        assert_eq!(
            drift_choice(&d, true, &mut &b"o\nk\n"[..], &mut output),
            Choice::Keep
        );
        assert!(
            String::from_utf8(output)
                .unwrap()
                .contains("not supported yet, keep or stop")
        );
    }

    #[test]
    fn status_highlights_attention_states_without_printing_errors() {
        for (state, expected) in [
            (OpState::Changed, "! CHANGED"),
            (OpState::Manual, "! MANUAL"),
            (OpState::Failed, "! FAILED"),
        ] {
            let record = OpRecord {
                state,
                resource_id: None,
                fingerprint: None,
                last_error: Some("not for display".into()),
                finished: false,
            };
            assert_eq!(status_label(&record), expected);
        }
        let mut record = OpRecord {
            state: OpState::Done,
            resource_id: None,
            fingerprint: None,
            last_error: None,
            finished: true,
        };
        assert_eq!(status_label(&record), "done");
        record.last_error = Some("CannotCheck(\"offline\")".into());
        assert_eq!(status_label(&record), "! FAILED (done)");
    }

    #[test]
    fn a_login_left_to_the_user_does_not_keep_the_restored_server_closed() {
        let pkg = package::check_dir(Path::new("packages/photos")).unwrap();
        let plan = plan::plan(&pkg);
        let made = |id: &str| backup::Made {
            id: id.into(),
            resource_id: None,
            fingerprint: None,
        };
        let set = |manual: &[&str], ids: &[&str]| {
            let made: Vec<_> = ids.iter().map(|id| made(id)).collect();
            logins_already_set(&plan, manual, &made)
        };
        assert_eq!(set(&["immich.ready"], &["immich.ready"]), ["immich.ready"]);
        assert_eq!(
            set(&["immich.ready"], &["immich.first_run"]),
            ["immich.ready"]
        );
        assert_eq!(set(&["immich.start"], &["immich.ready"]), ["immich.ready"]);
        // Nobody ever set it, or it is looked at as always.
        assert!(set(&["immich.ready"], &["sonarr.login"]).is_empty());
        assert!(set(&[], &["immich.ready"]).is_empty());
    }

    #[test]
    fn a_backup_needs_the_passwords_of_what_was_set_up() {
        let pkg = package::check_dir(Path::new("packages/multimedia")).unwrap();
        let with = |ids: &[&str]| needed_secrets(&pkg, |id| ids.contains(&id));
        assert!(with(&[]).is_empty());
        assert_eq!(with(&["qbittorrent.config"]), ["admin.password"]);
        assert_eq!(with(&["sonarr.ready"]), ["sonarr.api_key", "sonarr.env"]);
    }

    #[test]
    fn a_backup_that_should_be_there_is_missed() {
        let day = 24 * 3600;
        let mut plan = saving::Plan {
            every: saving::Every::Day,
            since: 90 * day,
            ..Default::default()
        };
        assert_eq!(backup_trouble(&plan, 91 * day), None);
        let fact = |p: &saving::Plan| backup_trouble(p, 99 * day).unwrap().fact;
        assert_eq!(fact(&plan), "there is no backup yet");
        plan.problem = Some("no room".into());
        assert!(fact(&plan).ends_with("no room"));
        plan.every = saving::Every::Never;
        assert_eq!(backup_trouble(&plan, 99 * day), None);
        // The photos are told all the same.
        assert!(photos_trouble(&plan, false).is_empty());
        plan.large.get_or_insert_default().owe(None, 1);
        assert_eq!(photos_trouble(&plan, false).len(), 1);
        assert!(photos_trouble(&plan, true).is_empty());
        plan.large.as_mut().unwrap().damaged = true;
        assert_eq!(photos_trouble(&plan, true).len(), 1);
    }

    #[test]
    fn a_backup_without_encryption_has_to_be_asked_for() {
        assert!(may_restore(true, true, false).is_ok());
        assert!(may_restore(false, false, false).is_err());
        assert!(may_restore(false, false, true).is_ok());
        // Not even then, if it should have been encrypted.
        assert!(may_restore(false, true, true).is_err());
    }
}
