//! Encrypted and scheduled backups (spec: docs/specs/scheduled-backups.md).
//!
//! This server keeps only the half of the key that encrypts. The half that opens a backup is
//! shown once and never written here.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::{Duration, Instant};

use age::pq;
use age::secrecy::ExposeSecret;
use serde::{Deserialize, Serialize};

use crate::lock;
use crate::system;
use crate::update::{make_private_dir, real_dir};

/// Of the scheduled backups, how many stay.
pub const KEPT: usize = 7;
/// Of those after which some app did not work.
const KEPT_ODD: usize = 3;
/// The start of every file made with age.
const MAGIC: &[u8] = b"age-encryption.org/v1";
/// The folder on the chosen disk.
const FOLDER: &str = "odiseus-backups";
/// How many characters of the key a person types to show that it was saved.
pub const PROOF: usize = 6;
const DAY: u64 = 24 * 3600;
pub const RETRY: u64 = 2 * 3600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Every {
    Day,
    Week,
    #[default]
    Never,
}

/// A backup that was made in the chosen folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Made {
    pub file: PathBuf,
    pub at: u64,
    pub size: u64,
    /// Every app worked after it. The ones that are not so are counted apart, and never take
    /// the place of a good one.
    #[serde(default = "yes")]
    pub clean: bool,
}

fn yes() -> bool {
    true
}

/// `/srv/odiseus/state/backup.json`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Plan {
    /// The half of the key that encrypts.
    pub recipient: String,
    #[serde(default)]
    pub every: Every,
    #[serde(default)]
    pub folder: PathBuf,
    /// Where the disk of `folder` is mounted. If it is not there, `folder` is another place.
    #[serde(default)]
    pub mount: String,
    /// When the schedule was chosen.
    #[serde(default)]
    pub since: u64,
    /// When the last one began.
    #[serde(default)]
    pub tried: u64,
    /// Why the last one did not end well.
    #[serde(default)]
    pub problem: Option<String>,
    /// Oldest first. Only these are ever deleted.
    #[serde(default)]
    pub made: Vec<Made>,
    /// By removed package, the backup that goes with the copy of its photos or files. It is not
    /// deleted: after they are, it is the one that brings them back.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub held: BTreeMap<String, String>,
    /// The copies of the large folders, if this server has any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub large: Option<crate::large::Large>,
    /// By repository of large folders, also the ones on other disks.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub checks: BTreeMap<String, crate::large::Checked>,
}

impl Plan {
    /// `night` is the last time that it was four in the morning.
    pub fn due(&self, now: u64, night: u64) -> bool {
        // The clock was wrong when that was written.
        let past = |at: u64| if at > now { 0 } else { at };
        let last = self.made.last().map_or(0, |m| past(m.at));
        let wanted = match self.every {
            Every::Never => return false,
            Every::Day => last < night,
            Every::Week => last < night.saturating_sub(6 * DAY),
        };
        let tried = past(self.tried);
        // Never the same day that it was chosen. And after a failure, not over and over: the
        // apps stop each time.
        wanted && past(self.since) < night && (tried < night || now >= tried + RETRY)
    }

    /// Something was written later than `now`, so the clock is wrong, or it was.
    pub fn from_the_future(&self, now: u64) -> bool {
        let last = self.made.last().map_or(0, |m| m.at);
        last.max(self.tried).max(self.since) > now
    }

    /// Is `folder` on the same disk as the apps?
    pub fn on_own_disk(&self, own: &Path) -> bool {
        let disk = |p: &Path| fs::metadata(p).map(|m| std::os::unix::fs::MetadataExt::dev(&m));
        match (disk(&self.folder), disk(own)) {
            (Ok(a), Ok(b)) => a == b,
            _ => self.folder.starts_with(own),
        }
    }

    /// There should be a newer one.
    pub fn late(&self, now: u64) -> bool {
        let patience = match self.every {
            Every::Never => return false,
            Every::Day => 3 * DAY,
            Every::Week => 10 * DAY,
        };
        let past = |at: u64| if at > now { 0 } else { at };
        let last = self.made.last().map_or(0, |m| past(m.at));
        last.max(past(self.since)) + patience < now
    }

    /// Forgets the files that somebody deleted. Not when the whole disk is away.
    pub fn forget_deleted(&mut self) {
        if real_dir(&self.folder).unwrap_or(false) {
            self.made.retain(|m| fs::symlink_metadata(&m.file).is_ok());
        }
    }
}

fn file(state: &Path) -> PathBuf {
    state.join("backup.json")
}

pub fn read(state: &Path) -> Result<Option<Plan>, String> {
    let path = file(state);
    match fs::read(&path) {
        Ok(text) => serde_json::from_slice(&text)
            .map(Some)
            .map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Changes the plan. The panel and a backup may both want to.
pub fn change<T>(
    state: &Path,
    f: impl FnOnce(&mut Option<Plan>) -> Result<T, String>,
) -> Result<T, String> {
    let until = Instant::now() + Duration::from_secs(5);
    let _lock = loop {
        match lock::acquire(&state.join("backup.lock")) {
            Err(lock::LockError::Busy(_)) if Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(20));
            }
            other => break other.map_err(|e| e.to_string())?,
        }
    };
    let mut plan = read(state)?;
    let result = f(&mut plan)?;
    if let Some(plan) = plan {
        let text = serde_json::to_string(&plan).map_err(|e| e.to_string())?;
        crate::names::put(&file(state), &text, None)?;
    }
    Ok(result)
}

/// A new key: the half that opens, which is only for the user, and the half that encrypts.
pub fn new_key() -> (String, String) {
    let key = pq::Identity::generate();
    let recipient = key.to_public().to_string();
    (key.to_string().expose_secret().to_owned(), recipient)
}

/// Did the person who typed `end` see `key`?
pub fn proves(key: &str, end: &str) -> bool {
    let end = end.trim().to_uppercase();
    end.len() == PROOF && key.to_uppercase().ends_with(&end)
}

/// From now on backups are for this key. The ones made before still need theirs.
pub fn use_key(state: &Path, recipient: &str) -> Result<(), String> {
    pq::Recipient::from_str(recipient).map_err(|_| "that is not a key")?;
    change(state, |plan| {
        plan.get_or_insert_default().recipient = recipient.to_owned();
        Ok(())
    })
}

/// Chooses when, and where: another disk, or the server's own.
pub fn schedule(
    state: &Path,
    own: &Path,
    disk: Option<&Path>,
    every: Every,
    now: u64,
) -> Result<(), String> {
    change(state, |plan| {
        let plan = plan
            .as_mut()
            .ok_or("make the key first: sudo odiseus backup key")?;
        if every == Every::Never {
            plan.every = every;
            plan.problem = None;
            return Ok(());
        }
        let folder = match disk {
            Some(disk) => disk.join(FOLDER),
            None => own.join("backups"),
        };
        let root = disk.unwrap_or(own);
        if !real_dir(root)? {
            return Err(format!("{} does not exist", root.display()));
        }
        // An empty folder where a disk should be: the backups would go to the system's disk.
        if let Some(disk) = disk
            && Path::new(&mount_of(disk)?) != disk
        {
            return Err(format!(
                "no disk is mounted in {}. Write the folder where the disk is mounted",
                disk.display()
            ));
        }
        make_private_dir(&folder)?;
        if folder != plan.folder {
            // The ones in the other folder are the user's now.
            plan.made.clear();
            // Where the photos are does not change with it.
            plan.large = plan.large.take().map(|l| crate::large::Large {
                sources: l.sources,
                ..Default::default()
            });
        }
        plan.mount = mount_of(&folder)?;
        plan.folder = folder;
        plan.every = every;
        plan.since = now;
        plan.problem = None;
        Ok(())
    })
}

fn mount_of(path: &Path) -> Result<String, String> {
    let path = path.to_string_lossy();
    let args = ["-n", "-o", "TARGET", "-T", &path];
    crate::update::command("findmnt", &args, Duration::from_secs(10)).map(|o| o.trim().to_owned())
}

/// The folder, if its disk is there.
pub fn folder(plan: &Plan) -> Result<PathBuf, String> {
    let away = || {
        format!(
            "the disk for the backups is not mounted in {}: connect it, or choose another",
            plan.mount
        )
    };
    if plan.folder.as_os_str().is_empty() {
        return Err("choose where first: sudo odiseus backup every day <disk>".into());
    }
    if !real_dir(&plan.folder)? || mount_of(&plan.folder)? != plan.mount {
        return Err(away());
    }
    Ok(plan.folder.clone())
}

/// Before a backup in the chosen folder. If it is killed, this is what stays.
pub fn begins(state: &Path, now: u64) -> Result<(), String> {
    change(state, |plan| {
        if let Some(plan) = plan {
            plan.tried = now;
            plan.problem = Some("the last backup was cut before it ended".into());
        }
        Ok(())
    })
}

/// After it, with the plan that it followed. `after` is what went wrong when
/// the file was already good. The oldest ones go. `photos`: this server has some, and their copy
/// comes next.
pub fn ended(
    state: &Path,
    used: &Plan,
    result: Result<&Path, &str>,
    after: Option<&str>,
    photos: bool,
    now: u64,
) -> Result<(), String> {
    change(state, |plan| {
        let Some(plan) = plan else { return Ok(()) };
        if photos {
            // The one in another folder does not go with the copies in this one.
            let here = result.ok().filter(|_| plan.folder == used.folder);
            let file = here.and_then(|p| p.file_name());
            let file = file.map(|n| n.to_string_lossy().into_owned());
            plan.large.get_or_insert_default().owe(file, now);
        }
        if (&plan.folder, &plan.recipient) != (&used.folder, &used.recipient) {
            plan.problem = Some(
                "the key or the place changed while the last backup was being made: make another"
                    .into(),
            );
            return Ok(());
        }
        let path = match result {
            Err(why) => {
                plan.problem = Some(why.to_owned());
                return Ok(());
            }
            Ok(path) => path,
        };
        plan.problem = after.map(str::to_owned);
        let size = fs::metadata(path).map_err(|e| e.to_string())?.len();
        plan.made.push(Made {
            file: path.to_owned(),
            at: now,
            size,
            clean: after.is_none(),
        });
        plan.forget_deleted();
        // The last one whose photos are all copied stays until there is another.
        let pair = plan.large.as_ref().and_then(|l| l.pair.clone());
        let is_pair = |m: &Made| {
            let name = m.file.file_name().map(|n| n.to_string_lossy());
            let held = |n: &str| plan.held.values().any(|h| h == n);
            name.as_deref()
                .is_some_and(|n| pair.as_deref() == Some(n) || held(n))
        };
        let extra = |made: &[Made]| {
            let of = |clean, kept| {
                let same = (0..made.len()).filter(|i| made[*i].clean == clean);
                let same: Vec<usize> = same.collect();
                let more = same.len() > kept;
                same.into_iter().find(|i| more && !is_pair(&made[*i]))
            };
            of(true, KEPT).or_else(|| of(false, KEPT_ODD))
        };
        while let Some(at) = extra(&plan.made) {
            let old = plan.made.remove(at);
            // Only the very file that Odiseus wrote there.
            let same =
                fs::symlink_metadata(&old.file).is_ok_and(|m| m.is_file() && m.len() == old.size);
            if same && old.file.parent() == Some(plan.folder.as_path()) {
                let _ = fs::remove_file(&old.file);
            }
        }
        Ok(())
    })
}

/// The last time that it was four in the morning here.
pub fn last_night(now: u64) -> Option<u64> {
    // Not 24 hours less: some days have 23 or 25.
    ["today 04:00", "yesterday 04:00"]
        .iter()
        .filter_map(|when| {
            let args = ["-d", when, "+%s"];
            let out = system::run("date", &args, None, Duration::from_secs(5)).ok()?;
            out.stdout.trim().parse().ok()
        })
        .find(|four| *four <= now)
}

fn broken(e: impl std::fmt::Display) -> String {
    format!("cannot encrypt: {e}")
}

/// A key that lives only while a backup is written, to read it back and compare it.
pub struct Witness(pq::Identity);

/// Encrypts into `to` what `fill` writes, for the user's key and for a witness.
pub fn encrypt(
    recipient: &str,
    to: &mut dyn Write,
    fill: impl FnOnce(&mut dyn Write) -> Result<(), String>,
) -> Result<Witness, String> {
    let witness = pq::Identity::generate();
    let user = pq::Recipient::from_str(recipient).map_err(broken)?;
    let own = witness.to_public();
    let both: [&dyn age::Recipient; 2] = [&user, &own];
    let encryptor = age::Encryptor::with_recipients(both.into_iter()).map_err(broken)?;
    let mut out = encryptor.wrap_output(to).map_err(broken)?;
    fill(&mut out)?;
    out.finish().map_err(broken)?;
    Ok(Witness(witness))
}

/// What opens a backup.
pub enum Key<'a> {
    User(&'a str),
    Witness(&'a Witness),
}

pub fn decrypt<'a>(from: impl Read + 'a, key: Key) -> Result<impl Read + 'a, String> {
    let user;
    let identity = match key {
        Key::Witness(w) => &w.0,
        Key::User(text) => {
            user = parse_key(text)?;
            &user
        }
    };
    let bad = |e: age::DecryptError| match e {
        age::DecryptError::NoMatchingKeys => "that key does not open this backup".to_owned(),
        e => format!("the backup is damaged: {e}"),
    };
    let decryptor = age::Decryptor::new(from).map_err(bad)?;
    decryptor
        .decrypt(std::iter::once(identity as &dyn age::Identity))
        .map_err(bad)
}

/// As a person types it, or the file that the panel gives, with its explanation.
fn parse_key(text: &str) -> Result<pq::Identity, String> {
    let line = text
        .lines()
        .find(|l| l.trim().to_uppercase().starts_with("AGE-SECRET-KEY-"))
        .ok_or("that is not a backup key: it begins with AGE-SECRET-KEY-")?;
    let clean: String = line.split_whitespace().collect();
    pq::Identity::from_str(&clean.to_uppercase())
        .map_err(|_| "the key is not complete, or has a mistake".into())
}

/// Finds a wrong key before anything else is done.
pub fn check_key(text: &str) -> Result<(), String> {
    parse_key(text).map(drop)
}

/// A backup that is on some disk.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Found {
    pub file: PathBuf,
    /// As it is in its name: `20261223-140007`.
    pub made: String,
    /// The same moment in seconds. The name has the hour of the server, and who looks may have another.
    pub at: Option<u64>,
    pub size: u64,
    /// There are copies of large folders beside it.
    pub photos: bool,
}

/// The backups in the folder that Odiseus makes on each of these disks, the newest first.
pub fn found(disks: &[PathBuf]) -> Vec<Found> {
    let mut all = Vec::new();
    for disk in disks {
        let folder = disk.join(FOLDER);
        let photos = crate::vault::is_there(&folder);
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let made = name.strip_prefix("odiseus-backup-");
            let made = made.and_then(|n| n.strip_suffix(".tar.age"));
            // The panel makes a date of it.
            let good = |m: &&str| {
                let (day, time) = m.split_once('-').unwrap_or_default();
                let digits = |t: &str, n| t.len() == n && t.bytes().all(|b| b.is_ascii_digit());
                digits(day, 8) && digits(time, 6)
            };
            let size = entry.metadata().ok().filter(|m| m.is_file());
            if let (Some(made), Some(m)) = (made.filter(good), size) {
                let (file, made, size) = (entry.path(), made.to_owned(), m.len());
                all.push(Found {
                    file,
                    made,
                    at: None,
                    size,
                    photos,
                });
            }
        }
    }
    all.sort_by(|a, b| (&b.made, &a.file).cmp(&(&a.made, &b.file)));
    let at = moments(&all.iter().map(|f| f.made.as_str()).collect::<Vec<_>>());
    for (one, at) in all.iter_mut().zip(at) {
        one.at = Some(at);
    }
    all
}

/// `20261223-140007` in the hour of the server, in seconds. All of them, or none.
fn moments(names: &[&str]) -> Vec<u64> {
    let line = |m: &&str| {
        let (day, time) = m.split_once('-').unwrap_or_default();
        format!("{day} {}:{}:{}\n", &time[..2], &time[2..4], &time[4..])
    };
    let asked: String = names.iter().map(line).collect();
    if asked.is_empty() {
        return Vec::new();
    }
    let limit = std::time::Duration::from_secs(5);
    let said = crate::system::run("date", &["-f", "-", "+%s"], Some(&asked), limit);
    let said = said.map(|o| o.stdout).unwrap_or_default();
    let all: Vec<u64> = said.lines().filter_map(|l| l.parse().ok()).collect();
    if all.len() == names.len() {
        all
    } else {
        Vec::new()
    }
}

pub fn is_encrypted(path: &Path) -> Result<bool, String> {
    let bad = |e: std::io::Error| format!("{}: {e}", path.display());
    let mut start = Vec::new();
    let file = fs::File::open(path).map_err(bad)?;
    file.take(MAGIC.len() as u64)
        .read_to_end(&mut start)
        .map_err(bad)?;
    Ok(start == MAGIC)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_backups_of_the_disks_are_found() {
        let d = tempfile::tempdir().unwrap();
        let (one, two) = (d.path().join("one"), d.path().join("two"));
        for (disk, name) in [
            (&one, "odiseus-backup-20261222-040000.tar.age"),
            (&one, "odiseus-backup-20261223-040000.tar.age"),
            (&one, ".odiseus-backup-abc.partial"),
            (&one, "odiseus-backup-mine.tar.age"),
            (&one, "odiseus-backup-1.tar.age"),
            (&two, "odiseus-backup-20261224-040000.tar.age"),
        ] {
            fs::create_dir_all(disk.join(FOLDER)).unwrap();
            fs::write(disk.join(FOLDER).join(name), "abc").unwrap();
        }
        let copies = one.join(FOLDER).join(crate::vault::REPO);
        fs::create_dir(&copies).unwrap();
        fs::write(copies.join("config"), "x").unwrap();
        let got = found(&[one, two, d.path().join("three")]);
        let seen: Vec<_> = got.iter().map(|f| (f.made.as_str(), f.photos)).collect();
        assert_eq!(
            seen,
            [
                ("20261224-040000", false),
                ("20261223-040000", true),
                ("20261222-040000", true)
            ]
        );
        assert_eq!(got[0].size, 3);
        // The hour of the server, whatever it is: a day between each two.
        let at: Vec<u64> = got.iter().filter_map(|f| f.at).collect();
        assert_eq!(at.len(), 3);
        assert!(
            at.windows(2)
                .all(|w| (82_800..=90_000).contains(&(w[0] - w[1])))
        );
        // One that is not a date leaves all of them without it, and none moves to another.
        assert!(moments(&["20261224-040000", "20269924-040000"]).is_empty());
        assert!(moments(&[]).is_empty());
    }

    fn plan(every: Every, since: u64, made: &[u64]) -> Plan {
        let made = made.iter().map(|at| Made {
            file: "/x".into(),
            at: *at,
            size: 1,
            clean: true,
        });
        Plan {
            every,
            since,
            made: made.collect(),
            ..Plan::default()
        }
    }

    #[test]
    fn one_each_night_or_each_week_and_the_first_one_the_first_night() {
        let night = 100 * DAY;
        let now = night + 600;
        assert!(!plan(Every::Never, 0, &[]).due(now, night));
        assert!(plan(Every::Week, night - 10, &[]).due(now, night));
        assert!(
            !plan(Every::Day, night + 10, &[]).due(now, night),
            "chosen today"
        );
        assert!(plan(Every::Day, 0, &[night - 10]).due(now, night));
        assert!(!plan(Every::Day, 0, &[night + 10]).due(now, night));
        assert!(!plan(Every::Week, 0, &[night - 5 * DAY]).due(now, night));
        assert!(plan(Every::Week, 0, &[night - 7 * DAY + 60]).due(now, night));
    }

    #[test]
    fn after_a_failure_it_waits_before_stopping_the_apps_again() {
        let night = 100 * DAY;
        let mut p = plan(Every::Day, 0, &[night - DAY]);
        p.tried = night + 60;
        assert!(!p.due(night + 700, night));
        assert!(p.due(night + 60 + RETRY, night));
    }

    #[test]
    fn it_says_when_there_is_no_recent_one() {
        assert!(!plan(Every::Never, 0, &[]).late(50 * DAY));
        assert!(!plan(Every::Day, 0, &[48 * DAY]).late(50 * DAY));
        assert!(plan(Every::Day, 0, &[46 * DAY]).late(50 * DAY));
        assert!(plan(Every::Day, 40 * DAY, &[]).late(50 * DAY));
        assert!(!plan(Every::Week, 0, &[42 * DAY]).late(50 * DAY));
    }

    #[test]
    fn only_the_right_key_opens_it_and_a_cut_file_is_noticed() {
        let (key, recipient) = new_key();
        let text = vec![7u8; 200_000];
        let mut file = Vec::new();
        let witness = encrypt(&recipient, &mut file, |w| {
            w.write_all(&text).map_err(|e| e.to_string())
        })
        .unwrap();
        let read = |file: &[u8], key: Key| -> Result<Vec<u8>, String> {
            let mut out = Vec::new();
            let mut r = decrypt(std::io::Cursor::new(file.to_vec()), key)?;
            r.read_to_end(&mut out).map_err(|e| e.to_string())?;
            Ok(out)
        };
        assert_eq!(read(&file, Key::User(&key)).unwrap(), text);
        assert_eq!(read(&file, Key::Witness(&witness)).unwrap(), text);
        let as_file = format!("# Odiseus\r\n  {} \r\n", key.to_lowercase());
        assert_eq!(read(&file, Key::User(&as_file)).unwrap(), text);
        let other = new_key().0;
        assert!(
            read(&file, Key::User(&other))
                .unwrap_err()
                .contains("does not open")
        );
        assert!(read(&file, Key::User("hello")).is_err());
        assert!(read(&file[..file.len() - 100], Key::User(&key)).is_err());
        assert!(read(&file[..150_000], Key::User(&key)).is_err());
    }

    #[test]
    fn the_end_of_the_key_shows_that_it_was_saved() {
        let (key, _) = new_key();
        let end = &key[key.len() - PROOF..];
        assert!(proves(&key, &format!(" {} ", end.to_lowercase())));
        assert!(!proves(&key, ""));
        assert!(!proves(&key, &end[1..]));
        assert!(!proves(&key, "zzzzzz"));
    }

    #[test]
    fn the_oldest_go_and_nothing_else_is_deleted() {
        let d = tempfile::tempdir().unwrap();
        let (state, own) = (d.path().join("state"), d.path().join("own"));
        fs::create_dir_all(&state).unwrap();
        fs::create_dir_all(&own).unwrap();
        let every = Every::Day;
        assert!(
            schedule(&state, &own, None, every, 5).is_err(),
            "no key yet"
        );
        let (key, recipient) = new_key();
        use_key(&state, &recipient).unwrap();
        schedule(&state, &own, None, every, 5).unwrap();
        let folder = folder(&read(&state).unwrap().unwrap()).unwrap();
        assert!(read(&state).unwrap().unwrap().on_own_disk(&own));
        fs::write(folder.join("mine.txt"), "x").unwrap();
        for i in 0..KEPT as u64 + 3 {
            let file = folder.join(format!("b{i}"));
            fs::write(&file, "backup").unwrap();
            if i == 1 {
                // Somebody put another thing in its place.
                fs::write(folder.join("b0"), "something else").unwrap();
            }
            begins(&state, 10 + i).unwrap();
            let used = read(&state).unwrap().unwrap();
            assert!(read(&state).unwrap().unwrap().problem.is_some());
            ended(&state, &used, Ok(&file), None, false, 10 + i).unwrap();
        }
        let plan = read(&state).unwrap().unwrap();
        assert_eq!((plan.made.len(), &plan.problem), (KEPT, &None));
        let there = |n: &str| folder.join(n).exists();
        assert!(there("mine.txt") && there("b0") && there("b3") && there("b9"));
        assert!(!there("b1") && !there("b2"));
        ended(&state, &plan, Err("no room"), None, false, 99).unwrap();
        let text = fs::read_to_string(file(&state)).unwrap();
        assert!(text.contains("no room"));
        assert!(!text.contains(&key) && !text.contains("SECRET"));

        // The apps do not work after some: they take no good one away, and they do not pile up.
        let now_ = read(&state).unwrap().unwrap();
        for i in 0..5 {
            let file = folder.join(format!("odd{i}"));
            fs::write(&file, "backup").unwrap();
            ended(
                &state,
                &now_,
                Ok(&file),
                Some("sonarr does not answer"),
                false,
                100,
            )
            .unwrap();
        }
        let mut plan = read(&state).unwrap().unwrap();
        assert!(there("b3") && there("b9") && !there("odd1") && there("odd2") && there("odd4"));
        assert_eq!(plan.problem.as_deref(), Some("sonarr does not answer"));
        for i in 2..5 {
            fs::remove_file(folder.join(format!("odd{i}"))).unwrap();
        }
        plan.forget_deleted();

        // One stays instead of a newer one: the last whose photos are all copied.
        let mut paired = read(&state).unwrap();
        let of = paired.as_mut().unwrap();
        of.large = Some(crate::large::Large {
            pair: Some("b3".into()),
            ..Default::default()
        });
        crate::names::put(
            &super::file(&state),
            serde_json::to_string(&paired).unwrap(),
            None,
        )
        .unwrap();
        let used = read(&state).unwrap().unwrap();
        fs::write(folder.join("more"), "backup").unwrap();
        ended(&state, &used, Ok(&folder.join("more")), None, true, 100).unwrap();
        let now_ = read(&state).unwrap().unwrap();
        assert!(there("b3") && !there("b4"));
        assert_eq!(now_.made.iter().filter(|m| m.clean).count(), KEPT);
        fs::write(folder.join("b4"), "backup").unwrap();
        let owed = now_.large.unwrap().owed.unwrap();
        assert_eq!(owed.backup.as_deref(), Some("more"));
        change(&state, |p| {
            *p = Some(plan.clone());
            Ok(())
        })
        .unwrap();

        // Somebody deletes four: the ones that are left are not too many.
        for n in 3..7 {
            fs::remove_file(folder.join(format!("b{n}"))).unwrap();
        }
        fs::write(folder.join("new"), "backup").unwrap();
        ended(&state, &plan, Ok(&folder.join("new")), None, false, 100).unwrap();
        assert!(there("b7") && there("b8") && there("b9"));
        assert_eq!(read(&state).unwrap().unwrap().made.len(), 4);

        // The key changes while one is being made.
        use_key(&state, &new_key().1).unwrap();
        ended(&state, &plan, Ok(&folder.join("new")), None, false, 101).unwrap();
        let after = read(&state).unwrap().unwrap();
        assert_eq!(after.made.len(), 4);
        assert!(after.problem.unwrap().contains("make another"));
    }

    #[test]
    fn a_disk_that_is_not_there_is_not_replaced_by_the_folder_below() {
        let d = tempfile::tempdir().unwrap();
        let mut p = Plan {
            folder: d.path().into(),
            mount: mount_of(d.path()).unwrap(),
            ..Plan::default()
        };
        assert!(folder(&p).is_ok());
        p.mount = "/mnt/usb".into();
        assert!(folder(&p).unwrap_err().contains("not mounted"));
        // Nor chosen: this is a folder of the system's disk.
        let state = d.path().join("state");
        let usb = d.path().join("usb");
        fs::create_dir_all(&state).unwrap();
        fs::create_dir_all(&usb).unwrap();
        use_key(&state, &new_key().1).unwrap();
        let got = schedule(&state, d.path(), Some(&usb), Every::Day, 5);
        assert!(got.unwrap_err().contains("no disk is mounted"));
        assert!(!usb.join(FOLDER).exists());
    }

    #[test]
    fn a_clock_that_was_wrong_or_an_old_backup_do_not_confuse_it() {
        let night = 100 * DAY;
        let now = night + 600;
        // Written when the clock was years ahead.
        let mut p = plan(Every::Day, 9000 * DAY, &[9000 * DAY]);
        p.tried = 9000 * DAY;
        assert!(p.due(now, night) && p.late(now) && p.from_the_future(now));
        // Turned on again today, with an old one there.
        let p = plan(Every::Day, now - 60, &[50 * DAY]);
        assert!(!p.due(now, night) && !p.late(now) && !p.from_the_future(now));
        assert!(p.due(now + DAY, night + DAY));
    }
}
