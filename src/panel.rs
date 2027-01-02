//! The door of the web panel (spec: docs/specs/panel-entry.md): passkeys, recovery codes and
//! sessions. Caddy brings the visitors to its socket; nothing here opens a network port.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::io::Write;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path as UrlPath, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use flate2::Compression;
use flate2::write::GzEncoder;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;
use webauthn_rs::prelude::{
    Passkey, PasskeyAuthentication, PasskeyRegistration, PublicKeyCredential,
    RegisterPublicKeyCredential, Url, Uuid, Webauthn, WebauthnBuilder,
};

use crate::door::{DEVICE, Door};
use crate::files::{self, Files};
use crate::photos::{self, How, Only, Photos, Trouble};
use crate::service::{Job, JobState, Jobs, Order, Refused, now, write_json};
use crate::{compose, installed, lost, names, notices, package, removed, saving, tunnel, video};

const LINK_LIFE: Duration = Duration::from_secs(15 * 60);
const SESSION_LIFE: Duration = Duration::from_secs(12 * 3600);
/// Entering counts as recent for this long (R5).
const RECENT: Duration = Duration::from_secs(5 * 60);
/// The names of what others lost are seen for longer, to look for something without hurry.
const SEEING: Duration = Duration::from_secs(30 * 60);
/// Downloads at once, and how long a browser can stop reading.
static DOWNLOADS: Semaphore = Semaphore::const_new(3);
const STILL: Duration = Duration::from_secs(5 * 60);
/// A phone that goes out of range does not keep its place for long.
const SENDING: Duration = Duration::from_secs(60);
/// To answer with the fingerprint.
const ANSWER_LIFE: Duration = Duration::from_secs(5 * 60);
const CODES: usize = 10;
/// Of each kind that a visitor can make us remember. The oldest goes first.
const REMEMBERED: usize = 64;
/// How many visitors are attended at once, without a session and with one: strangers in a hurry
/// must not keep the administrator out.
const AT_ONCE: usize = 3;
/// To save a new backup key and say how it ends.
const KEY_LIFE: Duration = Duration::from_secs(30 * 60);
/// Asking Docker takes some seconds, so it is not asked at each visit of the page.
const OTHERS_LIFE: Duration = Duration::from_secs(60);
const OTHERS_RETRY: Duration = Duration::from_secs(2);
const PATIENCE: Duration = Duration::from_secs(5);
/// The small photos of a page, which come all at once, in a line of their own.
const PHOTOS_AT_ONCE: usize = 6;
const PHOTOS_PATIENCE: Duration = Duration::from_secs(30);
/// A video that is stopped keeps its place for a while.
static VIDEOS: Semaphore = Semaphore::const_new(8);
/// The files that are seen, and those that come down, which can take hours.
static OPENED: Semaphore = Semaphore::const_new(8);
static COMING: Semaphore = Semaphore::const_new(8);
/// The page sends them one by one. Two, for who has it open in two places.
static UPLOADS: Semaphore = Semaphore::const_new(2);
/// Out of a backup, one at a time: pressing twice would leave two.
static BRINGING: Semaphore = Semaphore::const_new(1);
/// The end of the year 9999, in seconds.
const LAST_DATE: u64 = 253_402_300_799;
/// What a photo that comes must leave free: the apps need some to go on.
const LEFT_FREE: u64 = crate::preflight::MIN_FREE_INSTALLED;
/// More than any picture that the app prepares to be seen.
const PICTURE: u64 = 16 << 20;
const COOKIE: &str = "__Host-odiseus";

/// What must survive a restart. No secrets: public keys and hashes.
#[derive(Default, Serialize, Deserialize)]
struct Saved {
    /// The passkeys only work for this name.
    domain: String,
    user: Uuid,
    devices: Vec<Device>,
    codes: Vec<String>,
}

/// Whether somebody can already enter. With any doubt, yes: only the first one comes in without telling others.
pub fn has_devices(file: &Path, domain: &str) -> bool {
    match fs::read(file) {
        Ok(text) => serde_json::from_slice::<Saved>(&text)
            .map_or(true, |s| s.domain == domain && !s.devices.is_empty()),
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Device {
    id: Uuid,
    name: String,
    added: u64,
    used: u64,
    /// The last count of uses that it told, if it keeps one. A lower one is a copy.
    #[serde(default)]
    count: u32,
    key: Passkey,
}

struct Session {
    token: String,
    /// The name of the device, for the log.
    who: String,
    began: Instant,
}

/// A question waiting for the answer of a device.
struct Waiting {
    id: Uuid,
    since: Instant,
    what: Question,
}

enum Question {
    Enter {
        state: PasskeyAuthentication,
        /// From somebody who is in and has to confirm it.
        again: bool,
    },
    Add {
        state: PasskeyRegistration,
        name: String,
        allowed: Allowed,
    },
}

/// What lets a device be added. Both are hashes.
enum Allowed {
    Link(String),
    Session(String),
}

struct Link {
    hash: String,
    until: Instant,
    /// Made with sudo: everything else may be lost, so it also gives new codes.
    sudo: bool,
}

/// Six digits that a person copies to a computer (start-on-a-computer, R7 to R10). Only its hash
/// is kept, and it is never in a log.
struct Number {
    hash: String,
    until: Instant,
    /// As in `Link`.
    sudo: bool,
    wrong: u8,
    state: NumberState,
}

/// What became of the last number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NumberState {
    /// It is waiting to be written.
    Alive,
    Used,
    /// Five wrong ones were written.
    Cancelled,
    /// Its time ended, another way in took its place, or there was none.
    Gone,
}

/// From anybody.
const WRONG: u8 = 5;

#[derive(Default)]
struct Live {
    /// All of this is for this name only.
    domain: String,
    /// Only one of the two is alive at a time.
    link: Option<Link>,
    number: Option<Number>,
    sessions: VecDeque<Session>,
    waiting: VecDeque<Waiting>,
    new_key: Option<NewKey>,
    player_tickets: VecDeque<player_entry::Ticket>,
}

/// A key for the backups that was shown, but nobody has said yet that it is saved.
struct NewKey {
    /// Who saw it.
    token: String,
    end: String,
    recipient: String,
    since: Instant,
}

pub struct Panel {
    /// Where `Saved` is.
    file: PathBuf,
    /// The state folder of Odiseus: the name and the installed package.
    state: PathBuf,
    live: Mutex<Live>,
    /// Held while a key is put where the job looks for it.
    bringing: Mutex<()>,
    jobs: Arc<Jobs>,
    strangers: Arc<Semaphore>,
    known: Arc<Semaphore>,
    seeing: Arc<Semaphore>,
    photos: Photos,
    files: Files,
    /// The size of the photos that are on their way.
    held: Mutex<u64>,
    /// What somebody chose to download together: a browser only downloads an address.
    chosen: Mutex<Vec<(String, Instant, Vec<String>)>>,
    /// Held while the look of the player is written.
    styling: Mutex<()>,
    /// Serializes viewer creation and the temporary administrator sessions for entry.
    player_entry: Mutex<()>,
    /// For the player's settings file, which anyone asks for.
    settings: Arc<Semaphore>,
    /// The same of the files, and how each zip is called.
    packed: Mutex<Vec<(String, Instant, Packed)>>,
    tunnel: Arc<Mutex<Watched>>,
    door: Arc<Door>,
    /// What Odiseus did not make, as it was a moment ago.
    others: Mutex<Option<(Instant, Value)>>,
    /// One at a time asks Docker, so that a slow one does not hold the rest of the panel.
    asking_others: Mutex<()>,
    /// The last address that was looked at: only that one can be downloaded.
    seen_video: Mutex<Option<video::Found>>,
    looking_video: Mutex<()>,
}

type Packed = (Vec<String>, String);

/// The tunnel as it was a moment ago. Asking it can take long, and the page does not wait.
#[derive(Default)]
struct Watched {
    last: Option<(Instant, tunnel::Seen)>,
    asking: bool,
    /// While nobody has signed in: does this server get to who gives the link?
    internet: Option<bool>,
    /// When another link was asked for.
    again: Option<Instant>,
    /// How many times: what was asked before one says the link that does not serve any more.
    links: u64,
}

/// The tunnel is asked again after this, while somebody looks.
const ASK_AGAIN: Duration = Duration::from_secs(3);
/// Another link takes some seconds: whoever insists does not begin it again.
const ANOTHER: Duration = Duration::from_secs(15);
/// What it said before this says nothing about now.
const FORGET: Duration = Duration::from_secs(20);

#[derive(Deserialize)]
struct NewNotices {
    name: String,
    lang: String,
    to: notices::Subscription,
}

#[derive(Deserialize)]
struct OldNotices {
    id: String,
}

/// A step of the assistant for the access from outside.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Skip {
    step: u8,
    skip: bool,
}

/// Who enters from outside.
#[derive(Deserialize)]
#[serde(tag = "what", rename_all = "lowercase", deny_unknown_fields)]
enum Choice {
    Person {
        person: String,
        apps: BTreeSet<String>,
    },
    Device {
        device: String,
        blocked: bool,
    },
    StartOver {},
}

/// What the page is told when something is refused. The page has the words.
#[derive(Debug, PartialEq, Eq)]
enum No {
    /// There is no session, or it ended.
    Enter,
    /// There is one, but the passkey is needed again.
    Again,
    Link,
    Number,
    Code,
    /// Those are not the last characters of the new key.
    Key,
    Device,
    LastDevice,
    /// That text is not the key of a backup.
    BackupKey,
    /// That browser has no notices that this server can send.
    Notices,
    /// Too many devices get them.
    ManyNotices,
    /// Something is being done already.
    Busy,
    /// The app of the photos does not answer, or is not there.
    Photos,
    /// Somebody changed its password.
    PhotosKey,
    /// The same two, of the app of the files.
    Files,
    FilesKey,
    /// Too many come down at once.
    Many,
    /// It is not a photo nor a video.
    Kind,
    /// It does not fit in the disk.
    Full,
    /// The photos app has no trash.
    Binless,
    /// A file cannot be called that, or too many are, or a folder does not go there.
    Name,
    Taken,
    PlayerNumber,
    Inside,
    /// Why the file of a VPN is not used.
    Vpn(crate::protection::Refused),
    /// Something broke; the reason is in the log.
    Failed(String),
}

impl IntoResponse for No {
    fn into_response(self) -> Response {
        match self {
            No::Link => log("a link was refused: used, old or wrong"),
            No::Number => log("a number was refused"),
            No::Code => log("a recovery code was refused"),
            No::Device => log("an entry or a new device was refused"),
            _ => {}
        }
        let (status, why) = match self {
            No::Enter => (StatusCode::UNAUTHORIZED, "enter"),
            No::Again => (StatusCode::FORBIDDEN, "again"),
            No::Link => (StatusCode::FORBIDDEN, "link"),
            No::Number => (StatusCode::FORBIDDEN, "number"),
            No::Code => (StatusCode::FORBIDDEN, "code"),
            No::Key => (StatusCode::CONFLICT, "key"),
            No::Device => (StatusCode::FORBIDDEN, "device"),
            No::LastDevice => (StatusCode::CONFLICT, "last_device"),
            No::BackupKey => (StatusCode::CONFLICT, "backup_key"),
            No::Notices => (StatusCode::CONFLICT, "notices"),
            No::ManyNotices => (StatusCode::CONFLICT, "notices_many"),
            No::Busy => (StatusCode::CONFLICT, "busy"),
            No::Photos => (StatusCode::SERVICE_UNAVAILABLE, "photos"),
            No::PhotosKey => (StatusCode::SERVICE_UNAVAILABLE, "photos_key"),
            No::Files => (StatusCode::SERVICE_UNAVAILABLE, "files"),
            No::Many => (StatusCode::TOO_MANY_REQUESTS, "many"),
            No::FilesKey => (StatusCode::SERVICE_UNAVAILABLE, "files_key"),
            No::Kind => (StatusCode::UNSUPPORTED_MEDIA_TYPE, "kind"),
            No::Full => (StatusCode::INSUFFICIENT_STORAGE, "full"),
            No::Binless => (StatusCode::CONFLICT, "no_bin"),
            No::Name => (StatusCode::UNPROCESSABLE_ENTITY, "name"),
            No::Taken => (StatusCode::CONFLICT, "taken"),
            No::PlayerNumber => (StatusCode::UNPROCESSABLE_ENTITY, "player_number"),
            No::Inside => (StatusCode::CONFLICT, "inside"),
            No::Vpn(why) => {
                use crate::protection::Refused;
                let why = match why {
                    Refused::NotOne => "vpn_not_one",
                    Refused::Orders => "vpn_orders",
                    Refused::Incomplete(_) => "vpn_incomplete",
                    Refused::Wrong(_) => "vpn_wrong",
                    Refused::ManyServers => "vpn_servers",
                    Refused::NoIpv4 => "vpn_ipv4",
                };
                (StatusCode::UNPROCESSABLE_ENTITY, why)
            }
            No::Failed(e) => {
                log(&format!("failed: {e}"));
                (StatusCode::INTERNAL_SERVER_ERROR, "failed")
            }
        };
        (status, Json(json!({ "error": why }))).into_response()
    }
}

/// To the system log (R11).
fn log(what: &str) {
    eprintln!("panel: {what}");
}

fn hash(secret: &str) -> String {
    Sha256::digest(secret.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Random text of 32 letters and digits that cannot be confused: 5 bits each.
fn random(length: usize) -> Result<String, No> {
    use std::io::Read;
    let mut bytes = vec![0; length];
    fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|e| No::Failed(format!("/dev/urandom: {e}")))?;
    let letters = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    Ok(bytes
        .iter()
        .map(|b| letters[usize::from(b % 32)] as char)
        .collect())
}

/// Each of the million as likely as the others.
fn six_digits() -> Result<String, No> {
    use std::io::Read;
    let mut source =
        fs::File::open("/dev/urandom").map_err(|e| No::Failed(format!("/dev/urandom: {e}")))?;
    loop {
        let mut bytes = [0; 4];
        source
            .read_exact(&mut bytes)
            .map_err(|e| No::Failed(format!("/dev/urandom: {e}")))?;
        let n = u32::from_le_bytes(bytes);
        // Above this, some numbers would come more often.
        if n < u32::MAX / 1_000_000 * 1_000_000 {
            return Ok(format!("{:06}", n % 1_000_000));
        }
    }
}

/// As a person may copy it by hand: spaces, small letters, O for 0.
fn tidy(code: &str) -> String {
    code.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        })
        .collect()
}

/// The name of a device goes to the log and to the page.
fn device_name(text: &str) -> String {
    let name: String = text
        .chars()
        .filter(|c| !c.is_control())
        .take(40)
        .collect::<String>()
        .trim()
        .to_owned();
    if name.is_empty() { "?".into() } else { name }
}

fn webauthn(domain: &str) -> Result<Webauthn, No> {
    let failed = |e: String| No::Failed(e);
    let origin = Url::parse(&format!("https://{domain}")).map_err(|e| failed(e.to_string()))?;
    // Only this exact page: not the apps under the same name (R7).
    WebauthnBuilder::new(domain, &origin)
        .and_then(|b| b.rp_name("Odiseus").build())
        .map_err(|e| failed(e.to_string()))
}

fn remember<T>(list: &mut VecDeque<T>, one: T) {
    while list.len() >= REMEMBERED {
        list.pop_front();
    }
    list.push_back(one);
}

/// Taken as begun: with the name it is for.
struct Entry {
    token: String,
    codes: Option<Vec<String>>,
}

impl Panel {
    pub fn new(file: PathBuf, state: PathBuf, jobs: Arc<Jobs>) -> Self {
        let chosen = file.with_file_name("outside.json");
        Panel {
            door: Arc::new(Door::new(chosen, Box::new(tunnel::status))),
            file,
            state,
            live: Mutex::default(),
            bringing: Mutex::default(),
            jobs,
            strangers: Arc::new(Semaphore::new(AT_ONCE)),
            known: Arc::new(Semaphore::new(AT_ONCE)),
            seeing: Arc::new(Semaphore::new(PHOTOS_AT_ONCE)),
            photos: Photos::default(),
            styling: Mutex::default(),
            player_entry: Mutex::default(),
            settings: Arc::new(Semaphore::new(4)),
            files: Files::default(),
            held: Mutex::default(),
            chosen: Mutex::default(),
            packed: Mutex::default(),
            tunnel: Arc::default(),
            others: Mutex::default(),
            asking_others: Mutex::default(),
            seen_video: Mutex::default(),
            looking_video: Mutex::default(),
        }
    }

    pub fn door(&self) -> Arc<Door> {
        Arc::clone(&self.door)
    }

    fn live(&self) -> MutexGuard<'_, Live> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// With another name, whoever was in is out.
    fn live_of(&self, domain: &str) -> MutexGuard<'_, Live> {
        let mut live = self.live();
        if live.domain != domain {
            *live = Live {
                domain: domain.to_owned(),
                ..Live::default()
            };
        }
        live
    }

    fn domain(&self) -> Result<Option<String>, String> {
        names::open_domain(&self.state)
    }

    /// Call it with `live` locked if something will be saved after.
    fn read(&self, domain: &str) -> Result<Saved, No> {
        let failed = |e: String| No::Failed(format!("{}: {e}", self.file.display()));
        let saved: Saved = match fs::read(&self.file) {
            Ok(text) => serde_json::from_slice(&text).map_err(|e| failed(e.to_string()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Saved::default(),
            Err(e) => return Err(failed(e.to_string())),
        };
        if saved.domain == domain {
            return Ok(saved);
        }
        Ok(Saved {
            domain: domain.to_owned(),
            user: Uuid::new_v4(),
            ..Saved::default()
        })
    }

    fn save(&self, saved: &Saved) -> Result<(), No> {
        write_json(&self.file, saved).map_err(No::Failed)
    }

    /// The address that adds the first device, or a new one when all is lost (R2).
    pub fn link(&self) -> Result<String, String> {
        let domain = self.domain()?.ok_or(
            "the panel needs a name with HTTPS first: sudo odiseus name set <name>.duckdns.org",
        )?;
        let link = Self::new_link(&mut self.live_of(&domain), &domain, true, Instant::now());
        log("a link to add a device was made with sudo");
        link.map_err(|_| "cannot make the link".to_owned())
    }

    /// The number that a person writes on a computer, and the address where (R12).
    pub fn number(&self) -> Result<(String, String), String> {
        let domain = self.domain()?.ok_or(
            "the panel needs a name with HTTPS first: sudo odiseus name set <name>.duckdns.org",
        )?;
        let number = Self::new_number(&mut self.live_of(&domain), true, Instant::now())
            .map_err(|_| "cannot make the number".to_owned())?;
        log("a number to add a device was made with sudo");
        Ok((number, format!("https://{domain}")))
    }

    /// What became of this number. Gone if another way in took its place.
    pub fn number_state(&self, number: &str) -> Result<NumberState, String> {
        let Some(domain) = self.domain()? else {
            return Ok(NumberState::Gone);
        };
        let live = self.live_of(&domain);
        let of_this = live.number.as_ref().filter(|n| n.hash == hash(number));
        Ok(match of_this {
            Some(n) if n.state == NumberState::Alive && Instant::now() >= n.until => {
                NumberState::Gone
            }
            Some(n) => n.state,
            None => NumberState::Gone,
        })
    }

    /// The last way in is the only one that works.
    fn new_number(live: &mut Live, sudo: bool, now: Instant) -> Result<String, No> {
        let digits = six_digits()?;
        Self::cancel_way_in(live, now);
        live.number = Some(Number {
            hash: hash(&digits),
            until: now + LINK_LIFE,
            sudo,
            wrong: 0,
            state: NumberState::Alive,
        });
        Ok(digits)
    }

    /// Whatever number or link is waiting stops working.
    fn cancel_way_in(live: &mut Live, now: Instant) {
        let number = live.number.take();
        if number.is_some_and(|n| n.state == NumberState::Alive && now < n.until) {
            log("the number before was cancelled");
        }
        if live.link.take().is_some_and(|l| now < l.until) {
            log("the link before was cancelled");
        }
    }

    /// The right number becomes a link that only this browser gets, with the time that was left
    /// (R9). The wrong ones count for everybody (R8).
    fn enter_number(&self, domain: &str, written: &str, now: Instant) -> Result<Value, No> {
        let written: String = written.chars().filter(|c| !c.is_whitespace()).collect();
        // What cannot be one does not count: it guesses nothing.
        if written.len() != 6 || !written.bytes().all(|b| b.is_ascii_digit()) {
            return Err(No::Number);
        }
        let mut live = self.live_of(domain);
        let alive = |n: &&mut Number| n.state == NumberState::Alive && now < n.until;
        let Some(number) = live.number.as_mut().filter(alive) else {
            return Err(No::Number);
        };
        if number.hash != hash(&written) {
            number.wrong += 1;
            if number.wrong >= WRONG {
                number.state = NumberState::Cancelled;
                log("the number was cancelled after five wrong ones");
            } else {
                log("a wrong number was written");
            }
            return Err(No::Number);
        }
        number.state = NumberState::Used;
        let (until, sudo) = (number.until, number.sudo);
        let secret = random(32)?;
        live.link = Some(Link {
            hash: hash(&secret),
            until,
            sudo,
        });
        log("the number was used");
        Ok(json!({ "link": secret }))
    }

    /// For another computer, from a device that is in.
    fn share_number(&self, domain: &str, token: Option<&str>, now: Instant) -> Result<Value, No> {
        let mut live = self.live_of(domain);
        Self::recent(&live, token, now)?;
        let number = Self::new_number(&mut live, false, now)?;
        log("a number to add a device was made in the panel");
        Ok(json!({ "number": number, "address": format!("https://{domain}") }))
    }

    /// The last link is the only one that works.
    fn new_link(live: &mut Live, domain: &str, sudo: bool, now: Instant) -> Result<String, No> {
        let secret = random(32)?;
        Self::cancel_way_in(live, now);
        live.link = Some(Link {
            hash: hash(&secret),
            until: now + LINK_LIFE,
            sudo,
        });
        // After #, so that it is not sent, nor kept in any log.
        Ok(format!("https://{domain}/#link={secret}"))
    }

    /// For another device, from one that is in.
    fn share(&self, domain: &str, token: Option<&str>, now: Instant) -> Result<Value, No> {
        let mut live = self.live_of(domain);
        Self::recent(&live, token, now)?;
        let link = Self::new_link(&mut live, domain, false, now)?;
        log("a link to add a device was made in the panel");
        Self::with_code(&link)
    }

    /// A link and its QR.
    fn with_code(link: &str) -> Result<Value, No> {
        let code = qrcode::QrCode::new(link).map_err(|e| No::Failed(e.to_string()))?;
        let dark: String = code
            .to_colors()
            .iter()
            .map(|c| if *c == qrcode::Color::Dark { '1' } else { '0' })
            .collect();
        Ok(json!({ "link": link, "width": code.width(), "dark": dark }))
    }

    /// Where the panel keeps its own files.
    fn folder(&self) -> &Path {
        self.file.parent().unwrap_or(&self.file)
    }

    /// Notices for the device that is looking. It sends one to try it.
    fn notices_on(
        &self,
        domain: &str,
        token: Option<&str>,
        n: NewNotices,
        try_it: impl Fn(&str) -> Result<(), String>,
        at: Instant,
    ) -> Result<(), No> {
        // Held, so that two at once do not step on each other.
        let live = self.live_of(domain);
        Self::session(&live, token, at)?;
        let name = device_name(&n.name);
        let id = notices::add(self.folder(), &name, &n.lang, n.to).map_err(|e| match e {
            notices::Wrong::Device => No::Notices,
            notices::Wrong::Many => No::ManyNotices,
            notices::Wrong::Failed(e) => No::Failed(e),
        })?;
        drop(live);
        log(&format!("`{name}` gets notices"));
        // It gets them, also if this one is not sent.
        if let Err(e) = try_it(&id) {
            eprintln!("panel: the notice to try it was not sent: {e}");
        }
        Ok(())
    }

    fn notices_off(
        &self,
        domain: &str,
        token: Option<&str>,
        id: &str,
        at: Instant,
    ) -> Result<(), No> {
        let live = self.live_of(domain);
        Self::session(&live, token, at)?;
        notices::remove(self.folder(), id).map_err(No::Failed)?;
        log("a device gets no more notices");
        Ok(())
    }

    /// What a browser needs to accept notices of this server.
    fn notices_key(&self, domain: &str, token: Option<&str>, at: Instant) -> Result<Value, No> {
        let live = self.live_of(domain);
        Self::session(&live, token, at)?;
        let key = notices::key(self.folder()).map_err(No::Failed)?;
        Ok(json!({ "key": key }))
    }

    /// How the access from outside home is. Null: off. `device`: where who asks comes from, if it
    /// is through the tunnel.
    fn outside(&self, domain: &str, device: Option<IpAddr>) -> Result<Value, No> {
        let (seen, address) = match tunnel::read(self.root()) {
            Ok(None) => {
                let mut w = self.watched();
                (w.last, w.internet, w.again) = (None, None, None);
                return Ok(Value::Null);
            }
            Ok(Some(on)) => (self.watch(&on.control), Some(on.address)),
            // Turning it on writes it again. The rest of the page still works.
            Err(_) => (Some(tunnel::Seen::Stopped), None),
        };
        let mut said = seen
            .as_ref()
            .map_or(json!({ "stage": "asking" }), |s| json!(s));
        said["address"] = json!(address);
        said["site"] = json!(tunnel::SITE);
        said["who"] = self.door.list();
        said["get"] = Self::with_code(tunnel::GET)?;
        said["invite"] = json!(tunnel::INVITE);
        said["panel"] = Self::with_code(&format!("https://{domain}/"))?;
        said["skipped"] = json!(self.door.skipped());
        said["here"] = json!(device.and_then(|a| self.door.whose(a)));
        // If they cannot be read, to repair them is not what it needs.
        let caddy = std::fs::read_to_string(self.root().join("apps/caddy/caddy.json"));
        said["sees"] = json!(caddy.map_or(true, |c| compose::tells_the_device(&c)));
        if let Some(tunnel::Seen::SignIn { .. }) = &seen {
            said["internet"] = json!(self.watched().internet);
        }
        if let Some(tunnel::Seen::SignIn { link: Some(link) }) = &seen {
            // Only which one it is. Whoever has it decides whose network this server is in.
            said["link"] = json!(compose::fingerprint(link));
        }
        Ok(said)
    }

    fn watched(&self) -> MutexGuard<'_, Watched> {
        self.tunnel.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What the tunnel said last, and asks it again for the next time.
    fn watch(&self, control: &str) -> Option<tunnel::Seen> {
        let mut w = self.watched();
        w.last.take_if(|(at, _)| at.elapsed() > FORGET);
        if !w.asking
            && w.last
                .as_ref()
                .is_none_or(|(at, _)| at.elapsed() > ASK_AGAIN)
        {
            w.asking = true;
            let (shared, door) = (Arc::clone(&self.tunnel), Arc::clone(&self.door));
            let (control, links) = (control.to_owned(), w.links);
            std::thread::spawn(move || {
                let status = tunnel::status();
                if let Some(status) = &status {
                    door.learn(status);
                }
                let seen = tunnel::look_at(status.as_ref());
                let waits = matches!(seen, tunnel::Seen::SignIn { .. });
                let lock = || shared.lock().unwrap_or_else(PoisonError::into_inner);
                {
                    let mut w = lock();
                    if w.links == links {
                        w.last = Some((Instant::now(), seen));
                    }
                }
                // Apart: without internet it takes longer.
                let internet = waits.then(|| tunnel::reaches(&control)).flatten();
                let mut w = lock();
                w.internet = internet;
                w.asking = false;
            });
        }
        w.last.as_ref().map(|(_, seen)| seen.clone())
    }

    /// The link to sign in to Tailscale. Only for who has just proved who they are.
    fn tunnel_link(&self, domain: &str, token: Option<&str>, at: Instant) -> Result<Value, No> {
        Self::recent(&self.live_of(domain), token, at)?;
        let on = tunnel::read(self.root()).ok().flatten();
        match on.and_then(|on| self.watch(&on.control)) {
            Some(tunnel::Seen::SignIn { link: Some(link) }) => Self::with_code(&link),
            _ => Err(No::Failed("there is no link to sign in now".into())),
        }
    }

    /// The access from outside is not being opened nor closed now.
    fn still(&self) -> Result<(), No> {
        let moving =
            |j: &Job| j.state == JobState::Running && matches!(j.order, Order::Outside { .. });
        match self.jobs.list().iter().any(moving) {
            true => Err(No::Busy),
            false => Ok(()),
        }
    }

    /// Another link to sign in, if the one there is got old. It comes some seconds later.
    fn another_link(&self, domain: &str, token: Option<&str>, at: Instant) -> Result<(), No> {
        Self::session(&self.live_of(domain), token, at)?;
        self.still()?;
        if !matches!(tunnel::read(self.root()), Ok(Some(_))) {
            return Ok(());
        }
        {
            let mut w = self.watched();
            if w.again.is_some_and(|a| a.elapsed() < ANOTHER) {
                return Ok(());
            }
            w.again = Some(Instant::now());
        }
        let done = tunnel::another_link();
        let mut w = self.watched();
        match done {
            // The one it said before does not serve any more.
            Ok(true) => {
                w.last = None;
                w.links += 1;
            }
            _ => w.again = None,
        }
        done.map(|_| ()).map_err(No::Failed)
    }

    /// A step of the assistant is left for later, or not any more.
    fn skip(&self, domain: &str, token: Option<&str>, s: Skip, at: Instant) -> Result<(), No> {
        Self::session(&self.live_of(domain), token, at)?;
        self.still()?;
        let on = !matches!(tunnel::read(self.root()), Ok(None));
        match on && self.door.skip(s.step, s.skip).map_err(No::Failed)? {
            true => Ok(()),
            false => Err(No::Failed("that step cannot be left for later".into())),
        }
    }

    /// What a person opens from outside, one device, or everything from the beginning.
    fn choose(&self, domain: &str, token: Option<&str>, c: Choice, at: Instant) -> Result<(), No> {
        Self::session(&self.live_of(domain), token, at).map(|_| ())?;
        let gives = match &c {
            Choice::Person { person, apps } => self.door.gives(person, apps),
            Choice::Device { blocked, .. } => !blocked,
            Choice::StartOver {} => true,
        };
        if gives {
            Self::recent(&self.live_of(domain), token, at)?;
        }
        let (done, what) = match c {
            Choice::Person { person, apps } => {
                let there = installed::read(&self.state.join("package")).unwrap_or_default();
                let ports = |p| compose::web_ports(p).into_iter().map(|(name, _)| name);
                let all: BTreeSet<String> = there.iter().flat_map(|(p, _)| ports(p)).collect();
                let what = format!("{person} opens from outside: {apps:?}");
                (
                    apps.is_subset(&all) && self.door.choose(&person, apps).map_err(No::Failed)?,
                    what,
                )
            }
            Choice::Device { device, blocked } => (
                self.door.block(&device, blocked).map_err(No::Failed)?,
                format!("the device {device} is blocked outside: {blocked}"),
            ),
            Choice::StartOver {} => {
                self.door.start_over().map_err(No::Failed)?;
                (true, "who enters from outside starts over".into())
            }
        };
        if !done {
            return Err(No::Failed("that person, device or app is not there".into()));
        }
        log(&what);
        Ok(())
    }

    fn link_is_good(live: &Live, link: &str, now: Instant) -> bool {
        matches!(&live.link, Some(l) if l.hash == link && now < l.until)
    }

    fn session<'a>(live: &'a Live, token: Option<&str>, now: Instant) -> Result<&'a Session, No> {
        let token = hash(token.ok_or(No::Enter)?);
        live.sessions
            .iter()
            .find(|s| s.token == token && now.duration_since(s.began) < SESSION_LIFE)
            .ok_or(No::Enter)
    }

    fn recent(live: &Live, token: Option<&str>, now: Instant) -> Result<(), No> {
        Self::since(live, token, now, RECENT)
    }

    fn since(live: &Live, token: Option<&str>, now: Instant, life: Duration) -> Result<(), No> {
        let session = Self::session(live, token, now)?;
        if now.duration_since(session.began) < life {
            Ok(())
        } else {
            Err(No::Again)
        }
    }

    /// A new session, in place of the one this browser had.
    fn begin(live: &mut Live, before: Option<&str>, who: &str, now: Instant) -> Result<String, No> {
        let token = random(52)?;
        Self::end(live, before);
        live.sessions
            .retain(|s| now.duration_since(s.began) < SESSION_LIFE);
        let began = now;
        remember(
            &mut live.sessions,
            Session {
                token: hash(&token),
                who: who.to_owned(),
                began,
            },
        );
        Ok(token)
    }

    fn end(live: &mut Live, token: Option<&str>) {
        if let Some(token) = token.map(hash) {
            live.sessions.retain(|s| s.token != token);
        }
    }

    fn ask(live: &mut Live, what: Question, now: Instant) -> Uuid {
        let id = Uuid::new_v4();
        let since = now;
        // Each kind on its own: a stranger can only make the panel forget other strangers.
        let entering = |w: &Question| matches!(w, Question::Enter { again: false, .. });
        let same = |w: &Waiting| entering(&w.what) == entering(&what);
        while live.waiting.iter().filter(|w| same(w)).count() >= REMEMBERED {
            let oldest = live.waiting.iter().position(same);
            oldest.and_then(|i| live.waiting.remove(i));
        }
        live.waiting.push_back(Waiting { id, since, what });
        id
    }

    /// A question is answered once, rightly or not.
    fn answered(live: &mut Live, id: Uuid, now: Instant) -> Result<Question, No> {
        let i = live.waiting.iter().position(|w| w.id == id);
        i.and_then(|i| live.waiting.remove(i))
            .filter(|w| now.duration_since(w.since) < ANSWER_LIFE)
            .map(|w| w.what)
            .ok_or(No::Device)
    }

    fn enter_start(&self, domain: &str, token: Option<&str>, now: Instant) -> Result<Value, No> {
        let saved = self.read(domain)?;
        if saved.devices.is_empty() {
            return Err(No::Device);
        }
        let keys: Vec<Passkey> = saved.devices.into_iter().map(|d| d.key).collect();
        let (question, state) = webauthn(domain)?
            .start_passkey_authentication(&keys)
            .map_err(|e| No::Failed(e.to_string()))?;
        let mut live = self.live_of(domain);
        let again = Self::session(&live, token, now).is_ok();
        let id = Self::ask(&mut live, Question::Enter { state, again }, now);
        Ok(json!({ "id": id, "question": question }))
    }

    fn enter_finish(
        &self,
        domain: &str,
        before: Option<&str>,
        id: Uuid,
        answer: &PublicKeyCredential,
        now_: Instant,
    ) -> Result<Entry, No> {
        let mut live = self.live_of(domain);
        let Question::Enter { state, .. } = Self::answered(&mut live, id, now_)? else {
            return Err(No::Device);
        };
        let result = webauthn(domain)?
            .finish_passkey_authentication(answer, &state)
            .map_err(|e| {
                log(&format!("a device was refused: {e}"));
                No::Device
            })?;
        // Read now: the device may have been removed since the question.
        let mut saved = self.read(domain)?;
        let device = saved
            .devices
            .iter_mut()
            .find(|d| d.key.cred_id() == result.cred_id())
            .ok_or(No::Device)?;
        if !result.user_verified() {
            return Err(No::Device);
        }
        // Against what is known now, not when the question was made.
        if (result.counter() > 0 || device.count > 0) && result.counter() <= device.count {
            log(&format!(
                "the device {:?} was refused: its passkey seems copied",
                device.name
            ));
            return Err(No::Device);
        }
        device.count = result.counter();
        device.key.update_credential(&result);
        device.used = now();
        let name = device.name.clone();
        self.save(&saved)?;
        let token = Self::begin(&mut live, before, &name, now_)?;
        log(&format!("entered with the device {name:?}"));
        Ok(Entry { token, codes: None })
    }

    fn enter_code(
        &self,
        domain: &str,
        before: Option<&str>,
        code: &str,
        now: Instant,
    ) -> Result<Entry, No> {
        let mut live = self.live_of(domain);
        let mut saved = self.read(domain)?;
        let code = hash(&tidy(code));
        let Some(i) = saved.codes.iter().position(|c| *c == code) else {
            return Err(No::Code);
        };
        // Used up before it opens anything.
        saved.codes.remove(i);
        self.save(&saved)?;
        let token = Self::begin(&mut live, before, "a recovery code", now)?;
        log(&format!(
            "entered with a recovery code; {} left",
            saved.codes.len()
        ));
        Ok(Entry { token, codes: None })
    }

    fn device_start(
        &self,
        domain: &str,
        token: Option<&str>,
        link: Option<&str>,
        name: &str,
        now: Instant,
    ) -> Result<Value, No> {
        let mut live = self.live_of(domain);
        let allowed = match link.map(|l| hash(&tidy(l))) {
            Some(l) if Self::link_is_good(&live, &l, now) => Allowed::Link(l),
            Some(_) => return Err(No::Link),
            None => {
                Self::recent(&live, token, now)?;
                Allowed::Session(Self::session(&live, token, now)?.token.clone())
            }
        };
        let saved = self.read(domain)?;
        let known = saved
            .devices
            .iter()
            .map(|d| d.key.cred_id().clone())
            .collect();
        let (question, state) = webauthn(domain)?
            .start_passkey_registration(saved.user, "admin", "Odiseus", Some(known))
            .map_err(|e| No::Failed(e.to_string()))?;
        // The passkey is tied to this id, so a new one is kept from the first question.
        self.save(&saved)?;
        let name = device_name(name);
        let what = Question::Add {
            state,
            name,
            allowed,
        };
        let id = Self::ask(&mut live, what, now);
        Ok(json!({ "id": id, "question": question }))
    }

    /// Adds the device. With a link, it also enters, and gives new recovery codes if the link
    /// was made with sudo.
    fn device_finish(
        &self,
        domain: &str,
        token: Option<&str>,
        id: Uuid,
        answer: &RegisterPublicKeyCredential,
        now_: Instant,
    ) -> Result<Option<Entry>, No> {
        let mut live = self.live_of(domain);
        let Question::Add {
            state,
            name,
            allowed,
        } = Self::answered(&mut live, id, now_)?
        else {
            return Err(No::Device);
        };
        // Again: the link may have been used, or the session closed, since the question.
        match &allowed {
            Allowed::Link(l) if Self::link_is_good(&live, l, now_) => {}
            Allowed::Link(_) => return Err(No::Link),
            Allowed::Session(s) if Self::session(&live, token, now_)?.token == *s => {}
            Allowed::Session(_) => return Err(No::Enter),
        }
        let key = webauthn(domain)?
            .finish_passkey_registration(answer, &state)
            .map_err(|e| {
                log(&format!("a new device was refused: {e}"));
                No::Device
            })?;
        let mut saved = self.read(domain)?;
        if saved
            .devices
            .iter()
            .any(|d| d.key.cred_id() == key.cred_id())
        {
            return Err(No::Device);
        }
        saved.devices.push(Device {
            id: Uuid::new_v4(),
            name: name.clone(),
            added: now(),
            used: now(),
            count: 0,
            key,
        });
        if matches!(allowed, Allowed::Session(_)) {
            self.save(&saved)?;
            log(&format!("the device {name:?} was added"));
            return Ok(None);
        }
        // Used up before it opens anything.
        let sudo = live.link.take().is_some_and(|l| l.sudo);
        let codes = if sudo {
            Some(new_codes(&mut saved)?)
        } else {
            None
        };
        self.save(&saved)?;
        let token = Self::begin(&mut live, token, &name, now_)?;
        log(&format!("the device {name:?} was added with a link"));
        Ok(Some(Entry { token, codes }))
    }

    fn device_remove(
        &self,
        domain: &str,
        token: Option<&str>,
        id: Uuid,
        now: Instant,
    ) -> Result<(), No> {
        let mut live = self.live_of(domain);
        Self::recent(&live, token, now)?;
        let mut saved = self.read(domain)?;
        let i = saved.devices.iter().position(|d| d.id == id);
        let i = i.ok_or(No::Device)?;
        if saved.devices.len() == 1 {
            return Err(No::LastDevice);
        }
        let gone = saved.devices.remove(i);
        self.save(&saved)?;
        // It may be a lost one with a session open.
        let mine = token.map(hash);
        live.sessions.retain(|s| Some(&s.token) == mine.as_ref());
        live.waiting.clear();
        // Nor a way in that it asked for.
        Self::cancel_way_in(&mut live, now);
        log(&format!("the device {:?} was removed", gone.name));
        Ok(())
    }

    fn renew_codes(
        &self,
        domain: &str,
        token: Option<&str>,
        now: Instant,
    ) -> Result<Vec<String>, No> {
        let live = self.live_of(domain);
        Self::recent(&live, token, now)?;
        let mut saved = self.read(domain)?;
        let codes = new_codes(&mut saved)?;
        self.save(&saved)?;
        log("new recovery codes were made");
        Ok(codes)
    }

    fn leave(&self, domain: &str, token: Option<&str>, all: bool, now: Instant) -> Result<(), No> {
        let mut live = self.live_of(domain);
        if all {
            Self::recent(&live, token, now)?;
            live.sessions.clear();
            live.waiting.clear();
            Self::cancel_way_in(&mut live, now);
            log("all the sessions were closed");
        } else {
            Self::end(&mut live, token);
        }
        Ok(())
    }

    /// What the page shows. Without a session, only whether there is a way in (R6).
    fn look(
        &self,
        domain: &str,
        token: Option<&str>,
        tunnel: bool,
        now: Instant,
    ) -> Result<Value, No> {
        let saved = self.read(domain)?;
        let live = self.live_of(domain);
        if Self::session(&live, token, now).is_err() {
            return Ok(json!({ "entered": false, "ready": !saved.devices.is_empty() }));
        }
        let devices: Vec<Value> = saved
            .devices
            .iter()
            .map(|d| json!({ "id": d.id, "name": d.name, "added": d.added, "used": d.used }))
            .collect();
        let recent = Self::recent(&live, token, now).is_ok();
        drop(live);
        let apps: Vec<Value> = installed::server(&self.state.join("package"))
            .map(|p| compose::web_ports(&p))
            .unwrap_or_default()
            .into_iter()
            .map(|(name, _)| json!({ "url": format!("https://{name}.{domain}"), "name": name }))
            .collect();
        Ok(json!({
            "entered": true,
            "recent": recent,
            "version": env!("CARGO_PKG_VERSION"),
            "devices": devices,
            "codes": saved.codes.len(),
            "apps": apps,
            "player_entry": (!tunnel && self.player_entry_available())
                .then(|| self.player_entry_state()),
        }))
    }
}

/// All that the panel can ask for (spec: docs/specs/panel-state.md, R7).
#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "lowercase", deny_unknown_fields)]
enum Want {
    Look {},
    Repair {},
    Restart {
        app: String,
    },
    Keep {
        id: String,
    },
    Release {
        id: String,
    },
    Replace {
        id: String,
        seen: String,
    },
    /// What installing would do; `disk` is where the films would go.
    Plan {
        package: String,
        disk: Option<String>,
    },
    Install {
        package: String,
        disk: Option<String>,
        /// If what it keeps goes in the second copy. Nothing: as it was chosen before.
        #[serde(default)]
        copies: Option<bool>,
    },
    /// What removing would do.
    RemovePlan {
        package: String,
    },
    /// Takes a package away. Its data stays.
    Remove {
        package: String,
    },
    /// What there is left of what was removed.
    DataList {},
    /// A backup with its photos or files too, before deleting them.
    Copy {
        package: String,
    },
    /// Deletes it for ever. `word` is what the person wrote to say so.
    Delete {
        package: String,
        items: Vec<String>,
        word: String,
    },
    /// What to keep, the first time.
    Prepare {
        packages: Vec<String>,
    },
    Stop {
        app: String,
    },
    Start {
        app: String,
    },
    /// Every app of a package that has a newer version in this Odiseus.
    Update {
        package: String,
    },
    /// Only the update that was cut.
    Finish {
        app: String,
    },
    Rollback {
        app: String,
    },
    /// The language of films and series.
    Language {
        language: String,
        subtitles: Option<String>,
    },
    /// Of one title that is not in the language: search it now, or leave it.
    Title {
        app: String,
        id: i64,
        search: bool,
    },
    /// A backup now, where the schedule says.
    Save {},
    /// The downloads without a VPN, stopped, or looked at now.
    Unprotected {},
    StopDownloads {},
    CheckDownloads {},
    /// Adds the function of downloading a video, or takes it away.
    VideoAdd {},
    VideoRemove {},
    /// The access from outside home.
    Outside {
        on: bool,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Address {
    url: String,
    #[serde(default)]
    again: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VideoChoice {
    /// The one that was shown, so that the yes is to it.
    url: String,
    sound: bool,
}

fn video_said(said: video::Said) -> Result<Value, No> {
    match said {
        video::Said::Done => Ok(json!({})),
        video::Said::No(why) => Ok(json!({ "error": why })),
        video::Said::Found(found) => Ok(json!({ "found": found })),
        video::Said::Broke(e) => Err(No::Failed(e)),
    }
}

/// An update that was cut goes on with the package it began with: this one only has to have
/// the app.
fn package_of(app: &str) -> String {
    let has = |name: &&&str| {
        let found = package::official(name).and_then(|t| package::check(t).ok());
        found.is_some_and(|p| p.services.iter().any(|s| s.name == app))
    };
    let found = package::OFFICIAL.iter().find(has);
    (*found.unwrap_or(&package::OFFICIAL[0])).to_owned()
}

impl From<Want> for Order {
    fn from(w: Want) -> Order {
        match w {
            Want::Look {} => Order::Doctor {},
            Want::Repair {} => Order::Repair {},
            Want::Restart { app } => Order::Restart { app },
            Want::Keep { id } => Order::Keep { id },
            Want::Release { id } => Order::Release { id },
            Want::Replace { id, seen } => Order::Replace { id, seen },
            Want::Plan { package, disk } => Order::Plan {
                package,
                data_root: disk,
            },
            Want::Install {
                package,
                disk,
                copies,
            } => Order::Install {
                package,
                data_root: disk,
                second_copy: copies,
            },
            Want::RemovePlan { package } => Order::RemovePlan { package },
            Want::Remove { package } => Order::Remove { package },
            Want::DataList {} => Order::DataList {},
            Want::Delete { package, items, .. } => Order::DeleteData { package, items },
            Want::Copy { package } => Order::CopyData { package },
            Want::Prepare { packages } => Order::Prepare { packages },
            Want::Language {
                language,
                subtitles,
            } => Order::Language {
                language,
                subtitles,
            },
            Want::Title { app, id, search } => Order::LanguageTitle { app, id, search },
            Want::Save {} => Order::Save {},
            Want::Unprotected {} => Order::Unprotected {},
            Want::StopDownloads {} => Order::StopDownloads {},
            Want::CheckDownloads {} => Order::CheckDownloads {},
            Want::VideoAdd {} => Order::VideoAdd {},
            Want::VideoRemove {} => Order::VideoRemove {},
            Want::Outside { on } => Order::Outside { on },
            Want::Stop { app } => Order::Stop { app },
            Want::Start { app } => Order::Start { app },
            Want::Update { package } => Order::Update {
                service: "all".into(),
                package,
            },
            Want::Finish { app } => Order::Finish {
                package: package_of(&app),
                app,
            },
            Want::Rollback { app } => Order::Rollback {
                package: package_of(&app),
                app,
            },
        }
    }
}

/// A look older than this is made again when somebody opens the panel.
const LOOK_LIFE: u64 = 5 * 60;
/// How a job ended is said for this long, also to who was not there.
const RECENT_WORK: u64 = 10 * 60;
/// Of what a job printed, for the details.
const SHOWN: usize = 4000;

fn is_look(job: &Job) -> bool {
    job.order == Order::Doctor {}
}

fn users_in(plan: &[&crate::adapters::Operation]) -> BTreeMap<String, BTreeSet<String>> {
    let app = |id: &str| id.split('.').next().unwrap_or(id).to_owned();
    let mut found: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for op in plan {
        for used in op.depends_on.iter().map(|d| app(d)) {
            if used != app(op.id) && used != "host" && app(op.id) != "host" {
                found.entry(used).or_default().insert(app(op.id));
            }
        }
    }
    found
}

/// The JSON that a job printed, among other lines.
fn said_json(output: &str) -> Option<Value> {
    let line = output.lines().rev().find(|l| l.starts_with('{'))?;
    serde_json::from_str(line).ok()
}

/// The last `[3/52] sonarr: container` that a job printed.
fn step(output: &str) -> Option<Value> {
    output.lines().rev().find_map(|l| {
        let (numbers, what) = l.strip_prefix('[')?.split_once("] ")?;
        let (at, of) = numbers.split_once('/')?;
        let (about, _) = what.split_once(": ")?;
        Some(
            json!({ "at": at.parse::<u32>().ok()?, "of": of.parse::<u32>().ok()?, "about": about }),
        )
    })
}

/// What is asked about the first time, when the server is empty. The others are added one by one.
const FIRST: [&str; 3] = ["multimedia", "photos", "files"];

fn choices_in(memory: u64) -> Vec<Vec<&'static str>> {
    (1..1 << FIRST.len())
        .map(|n: usize| {
            let there = FIRST.iter().enumerate();
            there
                .filter(move |(i, _)| n >> i & 1 == 1)
                .map(|(_, name)| *name)
        })
        .map(Iterator::collect::<Vec<_>>)
        .filter(|names| crate::adapters::fits(memory, &package::apps(names)))
        .collect()
}

fn tail(output: &str) -> &str {
    let from = output.len().saturating_sub(SHOWN);
    let from = (from..=output.len()).find(|i| output.is_char_boundary(*i));
    &output[from.unwrap_or(0)..]
}

impl Panel {
    /// How the server is, and what is being done.
    fn state(
        &self,
        domain: &str,
        token: Option<&str>,
        device: Option<IpAddr>,
        at: Instant,
    ) -> Result<Value, No> {
        Self::session(&self.live_of(domain), token, at)?;
        let jobs = self.jobs.list();
        let busy = jobs.iter().any(|j| j.state == JobState::Running);
        let output = |j: &Job| self.jobs.get(j.id).map(|(_, o)| o).unwrap_or_default();
        let look = jobs.iter().rfind(|j| is_look(j));
        let good = jobs
            .iter()
            .rfind(|j| is_look(j) && j.state == JobState::Done);
        let report = good.and_then(|j| said_json(&output(j)));
        let plan = jobs.iter().rfind(|j| matches!(j.order, Order::Plan { .. }));
        let plan = plan.filter(|j| j.state == JobState::Done);
        let plan = plan.and_then(|j| {
            let mut said = said_json(&output(j))?;
            if let Order::Plan { package, .. } = &j.order {
                said["package"] = json!(package);
            }
            Some(said)
        });
        let removal = jobs
            .iter()
            .rfind(|j| matches!(j.order, Order::RemovePlan { .. }));
        let removal = removal.filter(|j| j.state == JobState::Done);
        let removal = removal.and_then(|j| said_json(&output(j)));
        // Only what was listed after the last change.
        let left = jobs.iter().rfind(|j| matches!(j.order, Order::DataList {}));
        let left = left.filter(|l| {
            l.state == JobState::Done && !jobs.iter().any(|j| j.id > l.id && j.order.touches_apps())
        });
        let leftovers = left.and_then(|j| said_json(&output(j)));
        let work = jobs.iter().rfind(|j| j.order.touches_apps()).map(|j| {
            let said = output(j);
            json!({
                "order": j.order, "state": j.state, "ended": j.ended,
                "recent": j.ended.unwrap_or(j.started) + RECENT_WORK > now(),
                "step": step(&said), "said": tail(&said)
            })
        });
        // One that failed is not repeated at once, or it would never end.
        // While the photos are copied the page asks all the time, for hours.
        let life = match crate::large::progress(&self.state) {
            Some(_) => 60 * 60,
            None => LOOK_LIFE,
        };
        let old = look.is_none_or(|l| {
            l.ended.unwrap_or(l.started) + life < now()
                || jobs.iter().any(|j| j.id > l.id && j.order.touches_apps())
        });
        let failed = look.filter(|l| matches!(l.state, JobState::Failed | JobState::Interrupted));
        Ok(json!({
            "busy": busy,
            // Nothing changes on the server while this goes.
            "taking": jobs.iter().any(|j| {
                j.state == JobState::Running && matches!(j.order, Order::Lost {} | Order::Hand { .. })
            }),
            "looking": look.is_some_and(|l| l.state == JobState::Running),
            "old": old && !busy,
            "report": report,
            "looked": good.and_then(|j| j.ended),
            "look_failed": failed.map(|l| tail(&output(l)).to_owned()),
            "work": work,
            "plan": plan,
            "removal": removal,
            "leftovers": leftovers,
            // What a removal that has not ended is of, whatever was done since.
            "removing": std::fs::read_to_string(self.state.join("removing.toml"))
                .ok()
                .and_then(|t| package::check(&t).ok())
                .map(|p| p.name),
            // None: the list cannot be read, which is not the same as nothing.
            "removed": self.removed(),
            "updates": self.updates(),
            "offers": self.offers(),
            "tight": self.tight(),
            "choices": self.choices(),
            "without_faces": crate::adapters::leaves_out_faces(
                crate::preflight::memory(),
                &package::apps(&["multimedia", "photos"]),
            ),
            "users": self.users(),
            "language": self.language(),
            "downloads": self.downloads(),
            "video": { "added": video::added(&self.layout()) },
            "backup": self.backup()?,
            "outside": self.outside(domain, device)?,
            "notices": notices::list(self.folder()).unwrap_or_default()
        }))
    }

    /// What is said of the language of films and series, where there are films and series.
    fn language(&self) -> Option<Value> {
        let there = installed::read(&self.state.join("package")).unwrap_or_default();
        there.iter().any(|(p, _)| p.name == "multimedia").then(|| {
            // Nobody has answered while there is no such file.
            let said = fs::read(self.state.join(crate::shown::FILE)).ok();
            said.and_then(|text| serde_json::from_slice(&text).ok())
                .unwrap_or_else(|| json!(crate::shown::Shown::default()))
        })
    }

    /// How the downloads are protected, where there are downloads. Nothing of the keys, and
    /// nothing of the file of the VPN.
    fn downloads(&self) -> Option<Value> {
        let there = installed::read(&self.state.join("package")).unwrap_or_default();
        let has = there
            .iter()
            .any(|(p, _)| p.services.iter().any(|s| s.app == "qbittorrent"));
        has.then(|| {
            use crate::protection::Choice;
            let health = crate::downloads::Health::read(&self.state);
            let fresh = !health.is_old(crate::names::now());
            let (choice, company) = match Choice::read(&self.state) {
                Ok(Choice::Unasked) => ("unasked", None),
                Ok(Choice::Open) => ("open", None),
                Ok(Choice::Vpn(v)) => ("vpn", Some(v.company)),
                // One that cannot be read keeps the downloads stopped.
                Ok(Choice::Held) | Err(_) => ("held", None),
            };
            json!({
                "choice": choice,
                "company": company,
                "protected": choice == "vpn" && fresh && health.protected(),
                "problem": health.problem.filter(|_| fresh || choice == "held"),
                "since": health.since,
                "outside": health.outside,
                "home": health.home,
                "port": health.port,
            })
        })
    }

    /// Leaves the file of a VPN for the job that reads it. It is checked before, so that what is
    /// wrong with it is said at once.
    fn protect(
        &self,
        domain: &str,
        token: Option<&str>,
        v: VpnFile,
        file: &Path,
        at: Instant,
    ) -> Result<(), No> {
        let who = Self::session(&self.live_of(domain), token, at)?.who.clone();
        // Who changes the VPN that is in place chooses where the downloads go.
        self.confirm_if_protected(domain, token, at)?;
        if v.config.len() > 16 * 1024 {
            return Err(No::Vpn(crate::protection::Refused::NotOne));
        }
        crate::protection::read(&v.config).map_err(No::Vpn)?;
        let order = Order::Protect {
            company: v.company,
            port: v.port,
        };
        order.args().map_err(No::Failed)?;
        // One at a time: the file of a job that runs is not replaced.
        let _one = self.bringing.lock().unwrap_or_else(PoisonError::into_inner);
        let jobs = self.jobs.list();
        if jobs.iter().any(|j| j.state == JobState::Running) {
            return Err(No::Busy);
        }
        crate::names::put(file, v.config, None).map_err(No::Failed)?;
        log(&format!("{who:?} gave the file of a VPN"));
        self.jobs.begin(order).map(drop).map_err(|e| {
            let _ = fs::remove_file(file);
            match e {
                Refused::Busy(_) => No::Busy,
                Refused::Invalid(e) | Refused::Failed(e) => No::Failed(e),
            }
        })
    }

    /// Taking the protection off, or changing it, asks for the passkey (protected-downloads,
    /// R14).
    fn confirm_if_protected(
        &self,
        domain: &str,
        token: Option<&str>,
        at: Instant,
    ) -> Result<(), No> {
        use crate::protection::{Choice, FILE, PRIVATE_KEY};
        // As the engine reads it: keys without a choice are of one that was lost. And one that
        // cannot be read may be a VPN.
        let lost = !self.state.join(FILE).exists()
            && self
                .state
                .with_file_name("secrets")
                .join(PRIVATE_KEY)
                .exists();
        let open = matches!(
            Choice::read(&self.state),
            Ok(Choice::Unasked | Choice::Open | Choice::Held)
        );
        if lost || !open {
            Self::recent(&self.live_of(domain), token, at)?;
        }
        Ok(())
    }

    /// Leaves the account of OpenSubtitles.com for the job that keeps it.
    fn account(
        &self,
        domain: &str,
        token: Option<&str>,
        a: Account,
        file: &Path,
        at: Instant,
    ) -> Result<(), No> {
        let who = Self::session(&self.live_of(domain), token, at)?.who.clone();
        let short = |text: &str| !text.trim().is_empty() && text.len() <= 200;
        if !short(&a.user) || !short(&a.password) {
            return Err(No::Failed("that is not an account".into()));
        }
        // One at a time: the account of a job that runs is not replaced.
        let _one = self.bringing.lock().unwrap_or_else(PoisonError::into_inner);
        let jobs = self.jobs.list();
        if jobs.iter().any(|j| j.state == JobState::Running) {
            return Err(No::Busy);
        }
        let text = json!({ "user": a.user.trim(), "password": a.password }).to_string();
        crate::names::put(file, text, None).map_err(No::Failed)?;
        log(&format!("{who:?} gave the account for the subtitles"));
        self.jobs
            .begin(Order::LanguageAccount {})
            .map(drop)
            .map_err(|e| {
                let _ = fs::remove_file(file);
                match e {
                    Refused::Busy(_) => No::Busy,
                    Refused::Invalid(e) | Refused::Failed(e) => No::Failed(e),
                }
            })
    }

    /// Which apps have a step that needs each app: what one is told before turning it off.
    fn users(&self) -> BTreeMap<String, BTreeSet<String>> {
        match installed::server(&self.state.join("package")) {
            Ok(installed) => users_in(&crate::plan::plan(&installed)),
            Err(_) => BTreeMap::new(),
        }
    }

    /// The official packages that are not here yet, to be offered.
    fn offers(&self) -> Vec<&'static str> {
        let there = installed::read(&self.state.join("package")).unwrap_or_default();
        let mut all = package::OFFICIAL.to_vec();
        all.retain(|name| !there.iter().any(|(p, _)| p.name == *name));
        all
    }

    /// The offered packages that this machine has no memory for, with the GB it has, the GB
    /// they need with what is here, and if there is something here.
    fn tight(&self) -> BTreeMap<&'static str, Value> {
        let there = installed::read(&self.state.join("package")).unwrap_or_default();
        self.tight_in(crate::preflight::memory(), &there)
    }

    /// The groups of packages that this machine can have together, while it has none.
    fn choices(&self) -> Vec<Vec<&'static str>> {
        match installed::apps(&self.state.join("package")) {
            Ok(there) if there.is_empty() => choices_in(crate::preflight::memory()),
            _ => vec![],
        }
    }

    fn tight_in(&self, memory: u64, there: &[installed::One]) -> BTreeMap<&'static str, Value> {
        use crate::preflight::{machine_for, sold_as};
        let here: Vec<&package::Service> = there.iter().flat_map(|(p, _)| &p.services).collect();
        let mut found = BTreeMap::new();
        for name in self.offers() {
            let new = package::official(name).and_then(|t| package::check(t).ok());
            let new = new.map(|p| p.services).unwrap_or_default();
            let need = |apps: Vec<&package::Service>| {
                crate::adapters::memory(apps.iter().map(|s| s.app.as_str()))
            };
            let both: Vec<&package::Service> = here.iter().copied().chain(&new).collect();
            let apps: Vec<&str> = both.iter().map(|s| s.app.as_str()).collect();
            if !crate::adapters::fits(memory, &apps) {
                let all = need(both);
                let with = !here.is_empty();
                let v = json!({ "has": sold_as(memory), "needs": machine_for(all), "with": with });
                found.insert(name, v);
            }
        }
        found
    }

    /// The apps with a newer version in this Odiseus: package, name, version now and after.
    fn updates(&self) -> Vec<Value> {
        let there = installed::read(&self.state.join("package")).unwrap_or_default();
        let version = |image: &str| {
            let short = crate::update::short_image(image);
            short.rsplit(':').next().unwrap_or(short).to_owned()
        };
        let mut found: Vec<Value> = Vec::new();
        for (now, _) in &there {
            let new = package::official(&now.name).and_then(|t| package::check(t).ok());
            let Some(new) = new.filter(|n| n.version > now.version) else {
                continue;
            };
            for s in &new.services {
                if let Some(old) = now.services.iter().find(|o| o.name == s.name)
                    && old.image != s.image
                {
                    found.push(json!({
                        "package": new.name, "app": s.name,
                        "from": version(&old.image), "to": version(&s.image)
                    }));
                }
            }
        }
        found
    }

    /// What the page says about the backups. Nothing without apps.
    fn backup(&self) -> Result<Value, No> {
        if !self.state.join("package").exists() {
            return Ok(Value::Null);
        }
        // Before the plan: one that ends meanwhile must not look like one that was cut.
        let running = crate::large::progress(&self.state);
        let plan = saving::read(&self.state).unwrap_or_else(|e| {
            // The rest of the page still works.
            Some(saving::Plan {
                every: saving::Every::Day,
                problem: Some(e),
                ..Default::default()
            })
        });
        let has_key = plan.is_some();
        let mut plan = plan.unwrap_or_default();
        plan.forget_deleted();
        Ok(json!({
            "key": has_key,
            "every": plan.every,
            "folder": plan.folder,
            "own_disk": plan.on_own_disk(self.root()),
            "nights": nights(&plan),
            "last": plan.made.last().map(|m| json!({ "at": m.at, "size": m.size, "clean": m.clean })),
            "kept": saving::KEPT,
            "problem": plan.problem,
            "late": plan.late(now()),
            // What was chosen to be left out of the second copy, so that it is said (R14).
            "left_out": crate::large::left_out(&self.root().join("apps")),
            "photos": self.photos(&plan, running)
        }))
    }

    /// The second copy of the photos. Nothing if no app keeps any.
    fn photos(&self, plan: &saving::Plan, running: Option<crate::vault::Progress>) -> Value {
        let installed = installed::server(&self.state.join("package"));
        let asked =
            removed::read(&self.state).is_ok_and(|all| all.iter().any(|r| r.copy || r.failed));
        let off = crate::large::left_out(&self.root().join("apps"));
        let kept = |p: package::Package| crate::large::without(&p, &off).folders;
        if !asked && !installed.is_ok_and(|p| kept(p).iter().any(|f| f.is_kept())) {
            return Value::Null;
        }
        let large = plan.large.clone().unwrap_or_default();
        // Asked for a moment ago: it is about to begin.
        let soon = large.owed.as_ref();
        let soon = soon.is_some_and(|o| now().abs_diff(o.since) < 60) && running.is_none();
        json!({
            "last": (large.at > 0).then_some(large.at),
            "size": large.size,
            // While it runs, it says that it was cut.
            "problem": large.problem.filter(|_| running.is_none() && !soon),
            "damaged": large.damaged,
            "running": running,
            "soon": soon
        })
    }

    /// What was taken away and still has data. Nothing if the list cannot be read.
    fn removed(&self) -> Option<Vec<Value>> {
        let plan = saving::read(&self.state).ok().flatten();
        let id = plan.and_then(|p| p.large).map(|l| l.id);
        let all = removed::read(&self.state).ok()?;
        let one = |r: &removed::Removed| {
            // A copy on other disks than the ones of now is not one to count on.
            let copied = r.copied.filter(|_| r.copied_in == id);
            json!({ "package": r.name, "since": r.since, "copy": r.copy, "copied": copied, "failed": r.failed })
        };
        // One from a folder has no screen: it is left to the terminal.
        let drawn = all
            .iter()
            .filter(|r| package::OFFICIAL.contains(&r.name.as_str()));
        Some(drawn.map(one).collect())
    }

    /// `/srv/odiseus`.
    fn root(&self) -> &Path {
        self.state.parent().unwrap_or(&self.state)
    }

    fn layout(&self) -> compose::Layout {
        compose::Layout {
            root: self.root().to_path_buf(),
            ..compose::Layout::standard(0, 0, "Etc/UTC")
        }
    }

    /// The function of downloading a video: the one that goes or the last one, and which
    /// version of the piece there is (video-download, R17).
    fn video(&self, domain: &str, token: Option<&str>, at: Instant) -> Result<Value, No> {
        Self::session(&self.live_of(domain), token, at)?;
        let base = self.layout();
        let files = installed::server(&self.state.join("package"))
            .is_ok_and(|p| p.services.iter().any(|s| s.app == "opencloud"));
        Ok(json!({
            "added": video::added(&base),
            "files": files,
            "engine": video::engine::read(&video::isolate::engine_folder(&base.root)),
            "job": video::job(&base),
            "reserve": video::RESERVE,
        }))
    }

    /// What the address has, before anything is downloaded. `again` looks first for a newer
    /// version of the piece (R8).
    fn look_video(
        &self,
        domain: &str,
        token: Option<&str>,
        a: Address,
        at: Instant,
    ) -> Result<Value, No> {
        Self::session(&self.live_of(domain), token, at)?;
        let Ok(_one) = self.looking_video.try_lock() else {
            return Err(No::Busy);
        };
        let ask = video::Ask::Look {
            url: a.url,
            again: a.again,
        };
        let seen = |f: Option<video::Found>| {
            *self
                .seen_video
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = f;
        };
        seen(None);
        match video::apart(&ask, crate::service::PROGRAM).map_err(No::Failed)? {
            video::Said::Found(found) => {
                seen(Some(found.clone()));
                Ok(json!({ "found": found }))
            }
            said => video_said(said),
        }
    }

    /// The yes to what was shown.
    fn get_video(
        &self,
        domain: &str,
        token: Option<&str>,
        c: VideoChoice,
        at: Instant,
    ) -> Result<Value, No> {
        Self::session(&self.live_of(domain), token, at)?;
        let seen = self
            .seen_video
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // Held until it begins: a second yes finds the first one running.
        let Some(found) = seen.as_ref().filter(|f| f.url == c.url) else {
            return Ok(json!({ "error": video::Why::Address }));
        };
        let ask = video::Ask::Get {
            found: found.clone(),
            sound: c.sound,
        };
        video_said(video::apart(&ask, crate::service::PROGRAM).map_err(No::Failed)?)
    }

    fn stop_video(&self, domain: &str, token: Option<&str>, at: Instant) -> Result<(), No> {
        Self::session(&self.live_of(domain), token, at)?;
        let ask = video::Ask::Stop {};
        video_said(video::apart(&ask, crate::service::PROGRAM).map_err(No::Failed)?).map(drop)
    }

    /// Without Files, what was downloaded is saved on the device (R5).
    fn video_file(&self, domain: &str, token: Option<&str>, at: Instant) -> Result<Response, No> {
        static PLACES: Semaphore = Semaphore::const_new(2);
        Self::session(&self.live_of(domain), token, at)?;
        let Some((path, name)) = video::waiting(&self.layout()) else {
            return Ok(StatusCode::NOT_FOUND.into_response());
        };
        let Ok(turn) = PLACES.try_acquire() else {
            return Err(No::Many);
        };
        let file = fs::File::open(&path).map_err(|e| No::Failed(e.to_string()))?;
        let mut headers = HeaderMap::new();
        let plain = HeaderValue::from_static("application/octet-stream");
        headers.insert(header::CONTENT_TYPE, plain);
        if let Ok(data) = file.metadata() {
            headers.insert(header::CONTENT_LENGTH, data.len().into());
        }
        if let Ok(name) = HeaderValue::from_str(&attachment(&name)) {
            headers.insert(header::CONTENT_DISPOSITION, name);
        }
        Ok((headers, in_pieces(file, turn)).into_response())
    }

    /// What is in the server and Odiseus did not make. There is nothing to do with it but to
    /// see it (not-managed, R3).
    fn others(&self, domain: &str, token: Option<&str>, at: Instant) -> Result<Value, No> {
        Self::session(&self.live_of(domain), token, at)?;
        let last = || self.others.lock().unwrap_or_else(PoisonError::into_inner);
        let old = last().clone();
        if let Some((when, said)) = &old {
            // A failure is soon asked again: somebody may be waiting to look once more.
            let failed = said["failed"] == true;
            if when.elapsed() < if failed { OTHERS_RETRY } else { OTHERS_LIFE } {
                return Ok(said.clone());
            }
        }
        let Ok(_asking) = self.asking_others.try_lock() else {
            return Ok(old.map_or_else(|| json!({ "looking": true }), |(_, said)| said));
        };
        let said = match crate::others::look(self.root()) {
            Ok(groups) => json!({ "groups": groups }),
            Err(crate::others::Unknown) => json!({ "failed": true }),
        };
        *last() = Some((Instant::now(), said.clone()));
        Ok(said)
    }

    /// Shows a new key once. It is used when the same person says how it ends.
    fn key_new(&self, domain: &str, token: Option<&str>, at: Instant) -> Result<Value, No> {
        let mut live = self.live_of(domain);
        Self::recent(&live, token, at)?;
        if !self.state.join("package").exists() {
            return Err(No::Failed("a backup key before there are apps".into()));
        }
        let (key, recipient) = saving::new_key();
        let who = Self::session(&live, token, at)?.who.clone();
        live.new_key = Some(NewKey {
            token: hash(token.ok_or(No::Enter)?),
            end: key[key.len() - saving::PROOF..].to_owned(),
            recipient,
            since: at,
        });
        log(&format!("{who:?} asked for a new key for the backups"));
        Ok(json!({ "key": key }))
    }

    fn key_keep(
        &self,
        domain: &str,
        token: Option<&str>,
        end: &str,
        at: Instant,
    ) -> Result<(), No> {
        let live = self.live_of(domain);
        let who = Self::session(&live, token, at)?.who.clone();
        let mine = hash(token.ok_or(No::Enter)?);
        let new = live.new_key.as_ref().filter(|k| {
            k.token == mine && at.duration_since(k.since) < KEY_LIFE && saving::proves(&k.end, end)
        });
        let new = new.ok_or(No::Key)?;
        let recipient = new.recipient.clone();
        drop(live);
        self.done_now(Order::UseKey {
            recipient: recipient.clone(),
        })?;
        // Meanwhile somebody else may have asked for another.
        let mut live = self.live_of(domain);
        if live
            .new_key
            .as_ref()
            .is_some_and(|k| k.recipient == recipient)
        {
            live.new_key = None;
        }
        log(&format!("{who:?} changed the key of the backups"));
        Ok(())
    }

    /// The backups on the disks that are connected, and where the films can go.
    fn found(&self, domain: &str, token: Option<&str>, at: Instant) -> Result<Value, No> {
        // As `bring`, so that nobody writes the key to be told to enter again.
        Self::recent(&self.live_of(domain), token, at)?;
        let disks = crate::preflight::other_disks();
        let at: Vec<PathBuf> = disks.iter().map(|d| (&d.path).into()).collect();
        Ok(json!({
            "found": saving::found(&at),
            "own": crate::preflight::free_bytes(self.root()),
            "disks": disks
        }))
    }

    /// Brings a backup back. Only for who has just proved who they are: it can put anything here.
    fn bring(
        &self,
        domain: &str,
        token: Option<&str>,
        b: Bring,
        key_file: &Path,
        at: Instant,
    ) -> Result<(), No> {
        let who = {
            let live = self.live_of(domain);
            Self::recent(&live, token, at)?;
            Self::session(&live, token, at)?.who.clone()
        };
        if !installed::read(&self.state.join("package"))
            .unwrap_or_default()
            .iter()
            .all(|(p, _)| p.services.is_empty())
        {
            return Err(No::Failed("a restore on a server with apps".into()));
        }
        if saving::check_key(&b.key).is_err() {
            return Err(No::BackupKey);
        }
        let disks = crate::preflight::other_disks();
        let at: Vec<PathBuf> = disks.iter().map(|d| (&d.path).into()).collect();
        if !saving::found(&at).iter().any(|f| f.file == b.file) {
            return Err(No::Failed("that backup is not there".into()));
        }
        if b.disk
            .as_ref()
            .is_some_and(|d| !disks.iter().any(|o| o.path == *d))
        {
            return Err(No::Failed("that disk is not mounted".into()));
        }
        // One at a time: the key of a job that runs is not replaced.
        let _one = self.bringing.lock().unwrap_or_else(PoisonError::into_inner);
        if self
            .jobs
            .list()
            .iter()
            .any(|j| j.state == JobState::Running)
        {
            return Err(No::Busy);
        }
        crate::names::put(key_file, b.key.as_bytes(), None).map_err(No::Failed)?;
        let file = b.file.to_string_lossy().into_owned();
        log(&format!("{who:?} asked to bring back {file}"));
        let order = Order::Bring {
            file,
            data_root: b.disk,
        };
        self.jobs.begin(order).map(drop).map_err(|e| {
            let _ = fs::remove_file(key_file);
            match e {
                Refused::Busy(_) => No::Busy,
                Refused::Invalid(e) | Refused::Failed(e) => No::Failed(e),
            }
        })
    }

    /// Where backups can go.
    fn places(&self, domain: &str, token: Option<&str>, at: Instant) -> Result<Value, No> {
        Self::session(&self.live_of(domain), token, at)?;
        Ok(json!({
            "own": crate::preflight::free_bytes(self.root()),
            "disks": crate::preflight::other_disks()
        }))
    }

    fn schedule(
        &self,
        domain: &str,
        token: Option<&str>,
        s: Schedule,
        at: Instant,
    ) -> Result<(), No> {
        let who = Self::session(&self.live_of(domain), token, at)?.who.clone();
        if let Some(disk) = &s.disk
            && !crate::preflight::other_disks()
                .iter()
                .any(|d| d.path == *disk)
        {
            return Err(No::Failed(format!("{disk:?} is not a mounted disk")));
        }
        log(&format!("{who:?} chose backups: {s:?}"));
        self.done_now(Order::Every {
            every: s.every,
            disk: s.disk,
        })
    }

    fn stop_photos(&self, domain: &str, token: Option<&str>, at: Instant) -> Result<(), No> {
        let who = Self::session(&self.live_of(domain), token, at)?.who.clone();
        log(&format!("{who:?} stopped the copy of the photos"));
        self.done_now(Order::StopPhotos {})
    }

    /// The folder of what is taken out of the copies.
    fn back(&self) -> PathBuf {
        self.folder().join("back")
    }

    /// Finds what is gone, or takes some of it out of the copies. It opens what is of others
    /// too, so it is only for who has just proved who they are.
    fn take_back(
        &self,
        domain: &str,
        token: Option<&str>,
        order: Order,
        at: Instant,
    ) -> Result<(), No> {
        let who = {
            let live = self.live_of(domain);
            Self::recent(&live, token, at)?;
            Self::session(&live, token, at)?.who.clone()
        };
        match &order {
            Order::Hand { path, .. } => log(&format!("{who:?} asked for {path:?} of a copy")),
            _ => log(&format!("{who:?} looked for what is gone in the copies")),
        }
        match self.jobs.begin(order) {
            Ok(_) => Ok(()),
            Err(Refused::Busy(_)) => Err(No::Busy),
            Err(Refused::Invalid(e) | Refused::Failed(e)) => Err(No::Failed(e)),
        }
    }

    /// What was found, and what is ready to be downloaded.
    fn gone(&self, domain: &str, token: Option<&str>, w: &Words, at: Instant) -> Result<Value, No> {
        let live = self.live_of(domain);
        Self::session(&live, token, at)?;
        let sees = Self::since(&live, token, at, SEEING).is_ok();
        drop(live);
        let jobs = self.jobs.list();
        let mine = |j: &&Job| matches!(j.order, Order::Lost {} | Order::Hand { .. });
        let last = jobs.iter().rfind(mine);
        let running = last.is_some_and(|j| j.state == JobState::Running);
        let failed = last.filter(|j| matches!(j.state, JobState::Failed | JobState::Interrupted));
        let failed = failed.map(|j| self.jobs.get(j.id).map(|(_, o)| o).unwrap_or_default());
        // While it is written there is nothing to say of it.
        let dir = self.back();
        let handed = lost::handed(&dir).filter(|_| !running);
        let found = match running {
            true => lost::Found::default(),
            false => lost::search(&dir, &w.text, w.old, w.skip).map_err(No::Failed)?,
        };
        if !sees && (found.at.is_some() || handed.is_some() || failed.is_some()) {
            return Err(No::Again);
        }
        Ok(json!({
            "running": running,
            "failed": failed.map(|said| tail(&said).to_owned()),
            "found": found,
            "handed": handed
        }))
    }

    /// The file itself, in pieces: it can be bigger than the memory. Its id is only known by who
    /// saw the list, so a long download does not ask for the passkey in the middle.
    fn download(
        &self,
        domain: &str,
        token: Option<&str>,
        id: &str,
        at: Instant,
    ) -> Result<Response, No> {
        Self::session(&self.live_of(domain), token, at)?;
        let Some((what, file)) = lost::open(&self.back(), id) else {
            return Ok(StatusCode::NOT_FOUND.into_response());
        };
        let Ok(turn) = DOWNLOADS.try_acquire() else {
            return Ok(StatusCode::SERVICE_UNAVAILABLE.into_response());
        };
        let headers = [
            (header::CONTENT_TYPE, picture_kind(&what.name).to_owned()),
            (header::CONTENT_LENGTH, what.size.to_string()),
            (header::CONTENT_DISPOSITION, attachment(&what.name)),
        ];
        Ok((headers, in_pieces(file, turn)).into_response())
    }

    /// The service itself cannot write in Odiseus's folders, so this is a job too, but one
    /// that takes no time.
    fn done_now(&self, order: Order) -> Result<(), No> {
        let id = match self.jobs.begin(order) {
            Ok(job) => job.id,
            Err(Refused::Busy(_)) => return Err(No::Busy),
            Err(Refused::Invalid(e) | Refused::Failed(e)) => return Err(No::Failed(e)),
        };
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            let (job, said) = self
                .jobs
                .get(id)
                .ok_or_else(|| No::Failed("the job left no record".into()))?;
            match job.state {
                JobState::Done => return Ok(()),
                JobState::Running if Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                _ => return Err(No::Failed(tail(&said).to_owned())),
            }
        }
    }

    fn app_password(&self) -> Result<String, String> {
        let folder = self.state.with_file_name("secrets");
        let owner = fs::metadata("/proc/self").map_err(|e| e.to_string())?;
        let owner = std::os::unix::fs::MetadataExt::uid(&owner);
        let store = crate::secrets::SecretStore::open_existing(&folder, owner);
        let store = store.map_err(|e| e.to_string())?;
        store.get("admin.password").map_err(|e| e.to_string())
    }

    /// Asks for something of the photos, for who is in.
    fn of_photos<T>(
        &self,
        domain: &str,
        token: Option<&str>,
        at: Instant,
        ask: impl FnOnce(&Photos, &photos::App) -> Result<T, Trouble>,
    ) -> Result<Result<T, StatusCode>, No> {
        Self::session(&self.live_of(domain), token, at)?;
        let there = installed::server(&self.state.join("package")).map_err(No::Failed)?;
        let app = there.services.iter().find(|s| s.app == "immich");
        let port = app.and_then(|s| s.web_port).ok_or(No::Photos)?;
        let password = || self.app_password();
        let app = photos::App {
            port,
            password: &password,
        };
        told(ask(&self.photos, &app), No::Photos, No::PhotosKey)
    }

    /// The same, of the files.
    fn of_files<T>(
        &self,
        domain: &str,
        token: Option<&str>,
        at: Instant,
        ask: impl FnOnce(&Files, &files::App) -> Result<T, Trouble>,
    ) -> Result<Result<T, StatusCode>, No> {
        Self::session(&self.live_of(domain), token, at)?;
        told(self.with_files(domain, ask)?, No::Files, No::FilesKey)
    }

    fn with_files<T>(
        &self,
        domain: &str,
        ask: impl FnOnce(&Files, &files::App) -> Result<T, Trouble>,
    ) -> Result<Result<T, Trouble>, No> {
        let there = installed::server(&self.state.join("package")).map_err(No::Failed)?;
        let app = there.services.iter().find(|s| s.app == "opencloud");
        let (port, name) = app
            .and_then(|s| Some((s.web_port?, format!("{}.{domain}", s.name))))
            .ok_or(No::Files)?;
        let password = || self.app_password();
        let app = files::App {
            port,
            name,
            password: &password,
        };
        Ok(ask(&self.files, &app))
    }

    /// The trash of the files empties itself (R9). Says how many went away. `now` has to be right.
    pub fn clear_files(&self, now: u64) -> Result<usize, String> {
        let Some(domain) = self.domain()? else {
            return Ok(0);
        };
        match self.with_files(&domain, |f, app| f.clear(app, now)) {
            Ok(Ok(n)) => Ok(n),
            // There is no such app here.
            Err(No::Files) => Ok(0),
            Ok(Err(why)) => Err(format!("{why:?}")),
            Err(_) => Err("the packages cannot be read".into()),
        }
    }

    /// A file that was taken out of a backup goes to where it was (R10).
    fn bring_file(
        &self,
        domain: &str,
        token: Option<&str>,
        id: &str,
        at: Instant,
    ) -> Result<Response, No> {
        Self::session(&self.live_of(domain), token, at)?;
        let Some((what, file)) = lost::open(&self.back(), id) else {
            return Ok(gone());
        };
        // A folder is handed over as a zip: that is only to download.
        let whole = what.path.file_name().is_some_and(|n| *n == *what.name);
        let path = what.path.to_str().filter(|_| whole).ok_or(No::Kind)?;
        let _one = BRINGING.try_acquire().map_err(|_| No::Busy)?;
        let _held = self.hold(what.size)?;
        let ask = |f: &Files, app: &files::App| f.bring(app, path, what.size, file);
        let back = self.of_files(domain, token, at, ask)?;
        Ok(or_gone(back.map(
            |(name, folder)| json!({ "name": name, "folder": folder }),
        )))
    }

    /// What has to be done before the service stops.
    pub fn close(&self) {
        self.files.close();
    }

    fn see_file(
        &self,
        domain: &str,
        token: Option<&str>,
        id: &str,
        range: Option<&str>,
        at: Instant,
    ) -> Result<Response, No> {
        let seen = self.of_files(domain, token, at, |f, app| f.see(app, id, range))?;
        let (from, kind) = match seen {
            Ok(got) => got,
            Err(status) => return Ok(status.into_response()),
        };
        let Ok(turn) = OPENED.try_acquire() else {
            return Err(No::Many);
        };
        let mut headers = pieces_of(&from);
        headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
        let status = match from.status() {
            206 => StatusCode::PARTIAL_CONTENT,
            _ => StatusCode::OK,
        };
        Ok((status, headers, in_pieces(from.into_reader(), turn)).into_response())
    }

    fn get_file(
        &self,
        domain: &str,
        token: Option<&str>,
        id: &str,
        at: Instant,
    ) -> Result<Response, No> {
        match self.of_files(domain, token, at, |f, app| f.get(app, id))? {
            Ok((from, name)) => to_keep(from, &name, &COMING).ok_or(No::Many),
            Err(status) => Ok(status.into_response()),
        }
    }

    fn pack(
        &self,
        domain: &str,
        token: Option<&str>,
        (folder, ids): (&str, &[String]),
        at: Instant,
    ) -> Result<Response, No> {
        // A browser does not say why a download fails, so it is asked before.
        let some = match self.of_files(domain, token, at, |f, app| f.takes(app, folder, ids))? {
            Ok(some) => some,
            Err(StatusCode::NOT_FOUND) => return Ok(gone()),
            Err(status) => return Ok(status.into_response()),
        };
        if COMING.available_permits() == 0 {
            return Err(No::Many);
        }
        let id = keep(&self.packed, some, at);
        Ok(Json(json!({ "id": id })).into_response())
    }

    fn packed(
        &self,
        domain: &str,
        token: Option<&str>,
        id: &str,
        at: Instant,
    ) -> Result<Response, No> {
        Self::session(&self.live_of(domain), token, at)?;
        let Some((ids, name)) = kept(&self.packed, id, at) else {
            return Ok(StatusCode::NOT_FOUND.into_response());
        };
        match self.of_files(domain, token, at, |f, app| f.zip(app, &ids))? {
            Ok(from) => to_keep(from, &name, &COMING).ok_or(No::Many),
            Err(status) => Ok(status.into_response()),
        }
    }

    fn photo(
        &self,
        domain: &str,
        token: Option<&str>,
        (how, id): (How, &str),
        range: Option<&str>,
        at: Instant,
    ) -> Result<Response, No> {
        let seen = self.of_photos(domain, token, at, |p, app| p.see(app, id, how, range))?;
        let from = match seen {
            Ok(from) => from,
            Err(status) => return Ok(status.into_response()),
        };
        if how != How::Video {
            let kind = from.content_type().to_owned();
            let mut all = Vec::new();
            let mut whole = std::io::Read::take(from.into_reader(), PICTURE);
            return match std::io::Read::read_to_end(&mut whole, &mut all) {
                Ok(_) => Ok(([(header::CONTENT_TYPE, kind)], all).into_response()),
                Err(_) => Err(No::Photos),
            };
        }
        // Long ones wait for nobody.
        let Ok(turn) = VIDEOS.try_acquire() else {
            return Err(No::Photos);
        };
        let headers = pieces_of(&from);
        let status = match from.status() {
            206 => StatusCode::PARTIAL_CONTENT,
            _ => StatusCode::OK,
        };
        Ok((status, headers, in_pieces(from.into_reader(), turn)).into_response())
    }

    fn original(
        &self,
        domain: &str,
        token: Option<&str>,
        id: &str,
        at: Instant,
    ) -> Result<Response, No> {
        let (from, name) = match self.of_photos(domain, token, at, |p, app| p.original(app, id))? {
            Ok(got) => got,
            Err(status) => return Ok(status.into_response()),
        };
        to_keep(from, &name, &VIDEOS).ok_or(No::Photos)
    }

    fn together(
        &self,
        domain: &str,
        token: Option<&str>,
        ids: Vec<String>,
        at: Instant,
    ) -> Result<Response, No> {
        // A browser does not say why a download fails, so it is asked before.
        if let Err(status) = self.of_photos(domain, token, at, |p, app| p.takes(app, &ids))? {
            return Ok(status.into_response());
        }
        if VIDEOS.available_permits() == 0 {
            return Err(No::Photos);
        }
        let id = keep(&self.chosen, ids, at);
        Ok(Json(json!({ "id": id })).into_response())
    }

    fn zip(
        &self,
        domain: &str,
        token: Option<&str>,
        id: &str,
        at: Instant,
    ) -> Result<Response, No> {
        Self::session(&self.live_of(domain), token, at)?;
        let Some(ids) = kept(&self.chosen, id, at) else {
            return Ok(StatusCode::NOT_FOUND.into_response());
        };
        let from = match self.of_photos(domain, token, at, |p, app| p.zip(app, &ids))? {
            Ok(from) => from,
            Err(status) => return Ok(status.into_response()),
        };
        let Ok(turn) = VIDEOS.try_acquire() else {
            return Err(No::Photos);
        };
        let headers = [
            (header::CONTENT_TYPE, "application/zip".to_owned()),
            (header::CONTENT_DISPOSITION, attachment("odiseus.zip")),
        ];
        Ok((headers, in_pieces(from.into_reader(), turn)).into_response())
    }

    fn add_photo(
        &self,
        domain: &str,
        token: Option<&str>,
        new: &photos::New,
        from: impl std::io::Read,
        at: Instant,
    ) -> Result<Response, No> {
        Self::session(&self.live_of(domain), token, at)?;
        let _held = self.hold(new.size)?;
        let added = self.of_photos(domain, token, at, |p, app| p.add(app, new, from))?;
        let added = added.map(|(new, id)| Json(json!({ "new": new, "id": id })));
        Ok(added.into_response())
    }

    fn add_file(
        &self,
        domain: &str,
        token: Option<&str>,
        new: &files::New,
        from: impl std::io::Read,
        at: Instant,
    ) -> Result<Response, No> {
        Self::session(&self.live_of(domain), token, at)?;
        let _held = self.hold(new.size)?;
        let added = self.of_files(domain, token, at, |f, app| f.add(app, new, from))?;
        Ok(or_gone(
            added.map(|(id, name)| json!({ "id": id, "name": name })),
        ))
    }

    /// The folder of the music or of the audiobooks, if that app is here.
    fn library(&self, app: &str) -> Result<PathBuf, No> {
        let role = crate::library::LIBRARIES.iter().find(|l| l.0 == app);
        let there = installed::server(&self.state.join("package")).map_err(No::Failed)?;
        let folder = role.and_then(|(app, role)| {
            there.services.iter().find(|s| s.app == *app)?;
            there.folders.iter().find(|f| f.role == *role)
        });
        let disk = fs::read_to_string(self.state.join("data-root"));
        let disk = disk.map_or_else(|_| self.root().join("data"), PathBuf::from);
        folder
            .map(|f| disk.join(f.default.trim_end_matches('/')))
            .ok_or_else(|| No::Failed("there is no such library here".into()))
    }

    /// How much there is in a library (R12).
    fn in_library(
        &self,
        domain: &str,
        token: Option<&str>,
        app: &str,
        at: Instant,
    ) -> Result<Value, No> {
        Self::session(&self.live_of(domain), token, at)?;
        let songs = crate::library::sounds(&self.library(app)?);
        Ok(json!({ "songs": songs }))
    }

    /// Only to know if the server answers, without looking through the whole library.
    fn has_library(
        &self,
        domain: &str,
        token: Option<&str>,
        app: &str,
        at: Instant,
    ) -> Result<Value, No> {
        Self::session(&self.live_of(domain), token, at)?;
        self.library(app)?;
        Ok(json!({}))
    }

    /// One file more for a library (R9, R10).
    fn add_to_library(
        &self,
        domain: &str,
        token: Option<&str>,
        (app, path, size): &(String, String, u64),
        from: impl std::io::Read,
        at: Instant,
    ) -> Result<Response, No> {
        use crate::library::Took;
        Self::session(&self.live_of(domain), token, at)?;
        let library = self.library(app)?;
        let _held = self.hold(*size)?;
        let path = crate::library::within(app, path);
        let answer = crate::library::send(&library, &path, *size, from).map_err(No::Failed)?;
        match answer.took {
            Took::New | Took::Same => Ok(Json(
                json!({ "name": answer.name, "new": answer.took == Took::New }),
            )
            .into_response()),
            Took::Kind => Err(No::Kind),
            Took::Full => Err(No::Full),
            Took::Name => Err(No::Name),
            Took::Cut => Err(No::Failed("a file did not arrive whole".into())),
        }
    }

    /// Room for one that begins now, kept until it ends.
    fn hold(&self, size: u64) -> Result<Held<'_>, No> {
        let mut all = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        self.fits(all.saturating_add(size))?;
        *all = all.saturating_add(size);
        Ok(Held(&self.held, size))
    }

    fn fits(&self, size: u64) -> Result<(), No> {
        // One that cannot be read is where it always was.
        let disk = fs::read_to_string(self.state.join("data-root"));
        let disk = disk.map_or_else(|_| self.root().join("data"), PathBuf::from);
        match crate::preflight::free_bytes_if_known(&disk) {
            Some(free) if free < size.saturating_add(LEFT_FREE) => Err(No::Full),
            _ => Ok(()),
        }
    }

    /// The login that opens every app. Only for who has just proved who they are.
    fn password(&self, domain: &str, token: Option<&str>, at: Instant) -> Result<Value, No> {
        let who = {
            let live = self.live_of(domain);
            Self::recent(&live, token, at)?;
            Self::session(&live, token, at)?.who.clone()
        };
        let password = self.app_password().map_err(No::Failed)?;
        log(&format!("{who:?} saw the password of the apps"));
        let there = installed::server(&self.state.join("package"));
        let immich = there.is_ok_and(|p| p.services.iter().any(|s| s.app == "immich"));
        Ok(json!({
            "user": "admin", "password": password,
            "mail": immich.then_some(crate::media::IMMICH_USER)
        }))
    }

    fn ask_for(&self, domain: &str, token: Option<&str>, w: Want, at: Instant) -> Result<(), No> {
        let who = Self::session(&self.live_of(domain), token, at)?.who.clone();
        // It opens a way in, so only for who has just proved who they are.
        // And to take something away (remove, R6).
        if matches!(
            w,
            Want::Outside { on: true } | Want::Remove { .. } | Want::Delete { .. }
        ) {
            Self::recent(&self.live_of(domain), token, at)?;
        }
        if matches!(w, Want::Unprotected {} | Want::StopDownloads {}) {
            self.confirm_if_protected(domain, token, at)?;
        }
        // Only what the page offers.
        if let Want::Plan { package, .. }
        | Want::Install { package, .. }
        | Want::Update { package }
        | Want::Remove { package }
        | Want::RemovePlan { package }
        | Want::Copy { package } = &w
            && !package::OFFICIAL.contains(&package.as_str())
        {
            return Err(No::Failed(format!(
                "{package:?} is not a package of Odiseus"
            )));
        }
        // Deleting is for ever, so the word is checked here too (remove, R10).
        if let Want::Delete { package, word, .. } = &w
            && (!package::OFFICIAL.contains(&package.as_str())
                || !matches!(word.as_str(), "BORRAR" | "DELETE"))
        {
            return Err(No::Failed("that is not how one deletes".into()));
        }
        if let Want::Prepare { packages } = &w
            && (packages.is_empty() || packages.len() > package::OFFICIAL.len())
        {
            return Err(No::Failed("that is nothing to prepare".into()));
        }
        if let Want::Plan {
            disk: Some(disk), ..
        }
        | Want::Install {
            disk: Some(disk), ..
        } = &w
            && !crate::preflight::other_disks()
                .iter()
                .any(|d| d.path == *disk)
        {
            return Err(No::Failed(format!("{disk:?} is not a mounted disk")));
        }
        let order = Order::from(w);
        let what = format!("{order:?}");
        match self.jobs.begin(order) {
            Ok(job) => {
                log(&format!("{who:?} asked for {what}: job {}", job.id));
                Ok(())
            }
            Err(Refused::Busy(_)) => Err(No::Busy),
            Err(Refused::Invalid(e) | Refused::Failed(e)) => Err(No::Failed(e)),
        }
    }
}

/// New recovery codes in place of the old ones, as a person will write them.
fn new_codes(saved: &mut Saved) -> Result<Vec<String>, No> {
    let codes = (0..CODES)
        .map(|_| random(20))
        .collect::<Result<Vec<_>, _>>()?;
    saved.codes = codes.iter().map(|c| hash(c)).collect();
    Ok(codes
        .iter()
        .map(|c| [&c[..5], &c[5..10], &c[10..15], &c[15..]].join("-"))
        .collect())
}

/// Who asks: the name of the server and the session that the browser says.
#[derive(Clone)]
struct Visit {
    domain: String,
    token: Option<String>,
    /// The device in the tunnel that it comes from. Caddy takes it away from what comes otherwise.
    device: Option<IpAddr>,
    tunnel: bool,
}

fn cookie(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|c| c.trim().split_once('='))
        .find(|(name, _)| *name == COOKIE)
        .map(|(_, value)| value.to_owned())
}

/// For every request: only for this name, orders only from its own page, and headers that
/// leave other pages and other sites out.
async fn guard(State(panel): State<Arc<Panel>>, mut request: Request, next: Next) -> Response {
    // Asked by the player through Caddy, with its own name: it says nothing but the button.
    if request.uri().path() == crate::compose::PLAYER_SETTINGS {
        return next.run(request).await;
    }
    // The sample of the player's look goes inside its page, with the styles it brings.
    let sample = request.uri().path().starts_with("/look/sample/");
    // A PDF opens inside the page. The page itself goes inside nothing.
    let inside = request.uri().path().starts_with("/api/files/see/");
    let player = request.uri().path() == crate::compose::PLAYER_ENTRY;
    let ticket = request.uri().path() == player_entry::ISSUE;
    let number = request.uri().path() == player_entry::NUMBER;
    let headers = request.headers();
    let says = |h: header::HeaderName| headers.get(h).and_then(|v| v.to_str().ok());
    let mut response = match panel.domain() {
        Ok(Some(domain)) => {
            let host = if player {
                format!("jellyfin.{domain}")
            } else {
                domain.clone()
            };
            let origin = format!("https://{host}");
            let safe = request.method() == Method::GET || request.method() == Method::HEAD;
            let tunnel = headers.contains_key(DEVICE);
            if says(header::HOST) != Some(host.as_str()) {
                StatusCode::MISDIRECTED_REQUEST.into_response()
            } else if (number || !safe && (player || ticket)) && tunnel
                || !safe && says(header::ORIGIN) != Some(&origin)
            {
                StatusCode::FORBIDDEN.into_response()
            } else {
                let token = cookie(headers);
                let device = headers.get(DEVICE).and_then(|v| v.to_str().ok());
                let device = device.and_then(|v| v.parse().ok());
                request.extensions_mut().insert(Visit {
                    domain,
                    token,
                    device,
                    tunnel,
                });
                next.run(request).await
            }
        }
        Ok(None) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
        Err(e) => No::Failed(e).into_response(),
    };
    let headers = response.headers_mut();
    for (name, value) in [
        (
            "content-security-policy",
            if player {
                player_entry::csp()
            } else if sample {
                "default-src 'none'; script-src 'self'; style-src 'unsafe-inline'; img-src data:; font-src data:; base-uri 'none'; form-action 'none'; frame-ancestors 'self'"
            } else if inside {
                "default-src 'none'; frame-ancestors 'self'"
            } else {
                "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; media-src 'self'; connect-src 'self'; worker-src 'self'; manifest-src 'self'; font-src 'self'; base-uri 'none'; form-action 'none'; frame-src 'self'; frame-ancestors 'none'"
            },
        ),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        ("cross-origin-opener-policy", "same-origin"),
        ("cross-origin-resource-policy", "same-origin"),
        (
            "permissions-policy",
            "publickey-credentials-get=(self), publickey-credentials-create=(self)",
        ),
        ("cache-control", "no-store"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}

/// Disk and mathematics, away from the other answers.
async fn apart(
    panel: Arc<Panel>,
    visit: Visit,
    f: impl FnOnce(&Panel, &str, Option<&str>) -> Result<Response, No> + Send + 'static,
) -> Response {
    let known = {
        let live = panel.live_of(&visit.domain);
        Panel::session(&live, visit.token.as_deref(), Instant::now()).is_ok()
    };
    let line = if known {
        &panel.known
    } else {
        &panel.strangers
    };
    in_line(Arc::clone(line), PATIENCE, panel, visit, f).await
}

/// What is going to be sent: the SHA-1 of each file, and the size of the greatest.
#[derive(Deserialize)]
struct Asked {
    sums: Vec<String>,
    size: u64,
}

/// What a visitor sends, for who reads it from a thread.
struct Coming {
    from: tokio::sync::mpsc::Receiver<axum::body::Bytes>,
    piece: axum::body::Bytes,
}

impl std::io::Read for Coming {
    fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
        while self.piece.is_empty() {
            match self.from.blocking_recv() {
                Some(piece) => self.piece = piece,
                None => return Ok(0),
            }
        }
        let n = self.piece.len().min(to.len());
        to[..n].copy_from_slice(&self.piece.split_to(n));
        Ok(n)
    }
}

/// Gives back the room when the upload ends, however it ends.
struct Held<'a>(&'a Mutex<u64>, u64);

impl Drop for Held<'_> {
    fn drop(&mut self) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        *all = all.saturating_sub(self.1);
    }
}

/// What a browser says of a file that it sends: its name and its size.
fn sent(headers: &HeaderMap) -> Option<(String, u64)> {
    let line = format!("n={}", headers.get("x-name")?.to_str().ok()?);
    let name = url::form_urlencoded::parse(line.as_bytes()).next()?;
    let name = Some(name.1.into_owned()).filter(|n| !n.is_empty() && n.len() <= 1000)?;
    let size = headers.get(header::CONTENT_LENGTH)?.to_str().ok()?;
    Some((name, size.parse().ok()?))
}

fn new_photo(headers: &HeaderMap) -> Option<photos::New> {
    let (name, size) = sent(headers)?;
    let taken = headers.get("x-taken")?.to_str().ok()?.to_owned();
    (size > 0 && photos::is_moment(&taken)).then_some(photos::New { name, taken, size })
}

fn new_file(headers: &HeaderMap, folder: String) -> Option<files::New> {
    let (name, size) = sent(headers)?;
    let says = |name: &str| headers.get(name).map(|v| v.to_str().ok());
    let sum = match says("x-sum") {
        Some(sum) => Some(sum.filter(|s| photos::is_sum(s))?.to_owned()),
        None => None,
    };
    // One that the app would not know how to write is left out: the file matters more.
    let changed = says("x-changed").flatten().and_then(|n| n.parse().ok());
    let changed = changed.filter(|n| *n <= LAST_DATE);
    Some(files::New {
        folder,
        name,
        size,
        sum,
        changed,
    })
}

/// A file comes: it goes to the app piece by piece, and is never whole here.
async fn coming<T: Send + 'static>(
    panel: Arc<Panel>,
    visit: Visit,
    request: Request,
    what: impl FnOnce(&HeaderMap) -> Option<T>,
    add: impl FnOnce(&Panel, (&str, Option<&str>), &T, Coming) -> Result<Response, No> + Send + 'static,
) -> Response {
    let known = {
        let live = panel.live_of(&visit.domain);
        Panel::session(&live, visit.token.as_deref(), Instant::now()).map(|_| ())
    };
    if let Err(no) = known {
        return no.into_response();
    }
    let (head, body) = request.into_parts();
    let Some(new) = what(&head.headers) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Ok(Ok(turn)) = tokio::time::timeout(PHOTOS_PATIENCE, UPLOADS.acquire()).await else {
        return No::Busy.into_response();
    };
    let (tx, rx) = tokio::sync::mpsc::channel(4);
    let work = tokio::task::spawn_blocking(move || {
        let _turn = turn;
        let from = Coming {
            from: rx,
            piece: axum::body::Bytes::new(),
        };
        add(&panel, (&visit.domain, visit.token.as_deref()), &new, from)
            .unwrap_or_else(IntoResponse::into_response)
    });
    use futures_util::StreamExt;
    let mut body = body.into_data_stream();
    // It ends too if the browser stops sending, or if the app wants no more.
    while let Ok(Some(Ok(piece))) = tokio::time::timeout(SENDING, body.next()).await {
        if tx.send(piece).await.is_err() {
            break;
        }
    }
    drop(tx);
    let failed = |_| No::Failed("a request broke".into()).into_response();
    work.await.unwrap_or_else(failed)
}

/// The same for the photos, which wait only for other photos. Nothing of them is for strangers.
async fn seeing(
    panel: Arc<Panel>,
    visit: Visit,
    f: impl FnOnce(&Panel, &str, Option<&str>) -> Result<Response, No> + Send + 'static,
) -> Response {
    let known = {
        let live = panel.live_of(&visit.domain);
        Panel::session(&live, visit.token.as_deref(), Instant::now()).map(|_| ())
    };
    if let Err(no) = known {
        return no.into_response();
    }
    let line = Arc::clone(&panel.seeing);
    in_line(line, PHOTOS_PATIENCE, panel, visit, f).await
}

async fn in_line(
    line: Arc<Semaphore>,
    patience: Duration,
    panel: Arc<Panel>,
    visit: Visit,
    f: impl FnOnce(&Panel, &str, Option<&str>) -> Result<Response, No> + Send + 'static,
) -> Response {
    let Ok(Ok(turn)) = tokio::time::timeout(patience, line.acquire_owned()).await else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    tokio::task::spawn_blocking(move || {
        // Kept until the work ends, even if the visitor goes away.
        let _turn = turn;
        f(&panel, &visit.domain, visit.token.as_deref()).unwrap_or_else(IntoResponse::into_response)
    })
    .await
    .unwrap_or_else(|_| No::Failed("a request broke".into()).into_response())
}

fn with_cookie(value: &str, life: u64, body: Value) -> Response {
    let cookie =
        format!("{COOKIE}={value}; Path=/; Max-Age={life}; Secure; HttpOnly; SameSite=Strict");
    ([(header::SET_COOKIE, cookie)], Json(body)).into_response()
}

fn entered(entry: Entry) -> Response {
    let body = json!({ "codes": entry.codes });
    with_cookie(&entry.token, SESSION_LIFE.as_secs(), body)
}

fn done() -> Response {
    Json(json!({})).into_response()
}

type Shared = State<Arc<Panel>>;
type Who = Extension<Visit>;

#[derive(Deserialize)]
struct Answer<T> {
    id: Uuid,
    answer: T,
}

#[derive(Deserialize)]
struct Written {
    number: String,
}

#[derive(Deserialize)]
struct Code {
    code: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct End {
    end: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Schedule {
    every: saving::Every,
    disk: Option<String>,
}

/// Not `Debug`: it has the key.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Bring {
    file: PathBuf,
    disk: Option<String>,
    key: String,
}

/// Not `Debug`: it has a password.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Account {
    user: String,
    password: String,
}

/// Not `Debug`: it has the keys of the VPN.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VpnFile {
    config: String,
    company: String,
    port: Option<u16>,
}

#[derive(Deserialize)]
struct NewDevice {
    name: String,
    link: Option<String>,
}

/// What is looked for among what is gone.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Words {
    text: String,
    old: bool,
    #[serde(default)]
    skip: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Taken {
    copy: String,
    path: String,
    folder: bool,
}

/// Only pictures say what they are, to be seen in the page. The rest is never opened there.
fn picture_kind(name: &str) -> &'static str {
    let end = name.rsplit('.').next().unwrap_or_default();
    match end.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "heic" | "heif" => "image/heic",
        _ => "application/octet-stream",
    }
}

/// The last backups that are in the folder now, the newest first. None if its disk is away.
fn nights(plan: &saving::Plan) -> Vec<Value> {
    let here = |m: &&saving::Made| fs::symlink_metadata(&m.file).is_ok();
    (plan.made.iter().rev().filter(here).take(saving::KEPT))
        .map(|m| json!({ "at": m.at, "size": m.size, "clean": m.clean }))
        .collect()
}

/// The header with its name, whatever letters it has.
fn attachment(name: &str) -> String {
    let mut safe = String::new();
    for b in name.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'-' | b'_' => safe.push(b.into()),
            _ => safe.push_str(&format!("%{b:02X}")),
        }
    }
    format!("attachment; filename*=UTF-8''{safe}")
}

fn gone() -> Response {
    (StatusCode::NOT_FOUND, Json(json!({ "error": "gone" }))).into_response()
}

/// What a folder or a file of somebody answers. One that is not there says so.
fn or_gone(said: Result<Value, StatusCode>) -> Response {
    match said {
        Ok(all) => Json(all).into_response(),
        Err(StatusCode::NOT_FOUND) => gone(),
        Err(status) => status.into_response(),
    }
}

/// How the page is told what an app said.
fn told<T>(said: Result<T, Trouble>, away: No, key: No) -> Result<Result<T, StatusCode>, No> {
    match said {
        Ok(got) => Ok(Ok(got)),
        Err(Trouble::None) => Ok(Err(StatusCode::NOT_FOUND)),
        Err(Trouble::Part) => Ok(Err(StatusCode::RANGE_NOT_SATISFIABLE)),
        Err(Trouble::Away | Trouble::Soon) => Err(away),
        Err(Trouble::Key) => Err(key),
        Err(Trouble::Kind) => Err(No::Kind),
        Err(Trouble::NoBin) => Err(No::Binless),
        Err(Trouble::Name) => Err(No::Name),
        Err(Trouble::Taken) => Err(No::Taken),
        Err(Trouble::Inside) => Err(No::Inside),
        // Nobody is there to be told.
        Err(Trouble::Cut) => Ok(Err(StatusCode::BAD_REQUEST)),
        Err(Trouble::Broken(why)) => Err(No::Failed(why)),
    }
}

type Kept<T> = Mutex<Vec<(String, Instant, T)>>;

fn keep<T>(all: &Kept<T>, one: T, at: Instant) -> String {
    let id = Uuid::new_v4().to_string();
    let mut all = all.lock().unwrap_or_else(PoisonError::into_inner);
    all.retain(|(_, when, _)| at.duration_since(*when) < STILL);
    // The last ones are enough.
    let extra = all.len().saturating_sub(9);
    all.drain(..extra);
    all.push((id.clone(), at, one));
    id
}

fn kept<T: Clone>(all: &Kept<T>, id: &str, at: Instant) -> Option<T> {
    let all = all.lock().unwrap_or_else(PoisonError::into_inner);
    all.iter()
        .find(|(i, when, _)| i == id && at.duration_since(*when) < STILL)
        .map(|(_, _, one)| one.clone())
}

/// What a browser needs to know to ask for a part.
fn pieces_of(from: &ureq::Response) -> HeaderMap {
    let mut headers = HeaderMap::new();
    for name in [
        header::CONTENT_TYPE,
        header::CONTENT_LENGTH,
        header::CONTENT_RANGE,
        header::ACCEPT_RANGES,
    ] {
        let value = from.header(name.as_str());
        if let Some(value) = value.and_then(|v| HeaderValue::from_str(v).ok()) {
            headers.insert(name, value);
        }
    }
    headers
}

/// Whatever it is, it is kept and not opened. Nothing if too many come down already.
fn to_keep(from: ureq::Response, name: &str, places: &'static Semaphore) -> Option<Response> {
    let turn = places.try_acquire().ok()?;
    let mut headers = HeaderMap::new();
    let plain = HeaderValue::from_static("application/octet-stream");
    headers.insert(header::CONTENT_TYPE, plain);
    let size = from.header("content-length").map(HeaderValue::from_str);
    if let Some(Ok(size)) = size {
        headers.insert(header::CONTENT_LENGTH, size);
    }
    if let Ok(name) = HeaderValue::from_str(&attachment(name)) {
        headers.insert(header::CONTENT_DISPOSITION, name);
    }
    Some((headers, in_pieces(from.into_reader(), turn)).into_response())
}

fn in_pieces(
    mut file: impl std::io::Read + Send + 'static,
    turn: tokio::sync::SemaphorePermit<'static>,
) -> axum::body::Body {
    let (tx, rx) = tokio::sync::mpsc::channel::<std::io::Result<Vec<u8>>>(4);
    let run = tokio::runtime::Handle::current();
    // It ends when the browser goes away too, or stops reading: nobody is there to receive.
    std::thread::spawn(move || {
        let _turn = turn;
        loop {
            let mut piece = vec![0; 256 * 1024];
            let got = file.read(&mut piece).map(|n| {
                piece.truncate(n);
                piece
            });
            let last = !got.as_ref().is_ok_and(|p| !p.is_empty());
            if last && got.is_ok() {
                return;
            }
            let sent = run.block_on(async { tx.send_timeout(got, STILL).await });
            if sent.is_err() || last {
                return;
            }
        }
    });
    axum::body::Body::from_stream(futures_util::stream::unfold(rx, |mut rx| async {
        rx.recv().await.map(|piece| (piece, rx))
    }))
}

#[derive(Deserialize)]
struct Which {
    id: Uuid,
}

#[derive(Deserialize)]
struct Leave {
    all: bool,
}

async fn of_months(panel: Arc<Panel>, visit: Visit, only: Option<Only>) -> Response {
    let Some(only) = only else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    seeing(panel, visit, move |p, d, t| {
        let ask = |all: &Photos, app: &photos::App| match only {
            Only::Bin => {
                Ok(json!({ "days": all.bin_days(app)?, "months": all.months(app, only)? }))
            }
            _ => all.months(app, only),
        };
        let all = p.of_photos(d, t, Instant::now(), ask)?;
        Ok(all.map(Json).into_response())
    })
    .await
}

async fn of_month(panel: Arc<Panel>, visit: Visit, month: String, only: Option<Only>) -> Response {
    let Some(only) = only else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    seeing(panel, visit, move |p, d, t| {
        let ask = |all: &Photos, app: &photos::App| all.month(app, &month, only);
        let all = p.of_photos(d, t, Instant::now(), ask)?;
        Ok(all.map(Json).into_response())
    })
    .await
}

#[derive(Deserialize)]
struct Several {
    ids: Vec<String>,
}

#[derive(Deserialize)]
struct Liked {
    ids: Vec<String>,
    on: bool,
}

/// Which photos an address asks for. None: something unknown.
fn wanted(address: &Uri) -> Option<Only> {
    match address.query() {
        None => Some(Only::All),
        Some("only=videos") => Some(Only::Videos),
        Some("only=favorites") => Some(Only::Favorites),
        Some(_) => None,
    }
}

#[derive(Deserialize)]
struct Inside {
    folder: String,
    ids: Vec<String>,
}

#[derive(Deserialize)]
struct Make {
    folder: String,
    name: String,
    /// The one that is there with that name does.
    #[serde(default)]
    join: bool,
}

/// Another folder, another name, or both.
#[derive(Deserialize)]
struct Put {
    id: String,
    to: Option<String>,
    name: Option<String>,
}

#[derive(Deserialize)]
struct There {
    folder: String,
    name: String,
    size: u64,
    sum: String,
}

#[derive(Deserialize)]
struct Text {
    text: String,
}

type Doing = fn(&Photos, &photos::App, &[String]) -> Result<(), Trouble>;

fn photos_do(what: Doing) -> axum::routing::MethodRouter<Arc<Panel>> {
    post(
        move |State(p): Shared, Extension(v): Who, Json(some): Json<Several>| {
            to_photos(p, v, move |all, app| what(all, app, &some.ids))
        },
    )
}

async fn to_photos(
    panel: Arc<Panel>,
    visit: Visit,
    what: impl FnOnce(&Photos, &photos::App) -> Result<(), Trouble> + Send + 'static,
) -> Response {
    seeing(panel, visit, move |p, d, t| {
        let done = p.of_photos(d, t, Instant::now(), what)?;
        Ok(match done {
            Ok(()) => Json(json!({})).into_response(),
            // One of them is not there: the app does nothing with the others either.
            Err(StatusCode::NOT_FOUND) => gone(),
            Err(status) => status.into_response(),
        })
    })
    .await
}

fn photo_of(how: How) -> axum::routing::MethodRouter<Arc<Panel>> {
    get(
        move |State(p): Shared,
              Extension(v): Who,
              UrlPath(id): UrlPath<String>,
              headers: HeaderMap| {
            let range = headers.get(header::RANGE).and_then(|r| r.to_str().ok());
            let range = range.map(str::to_owned);
            seeing(p, v, move |p, d, t| {
                p.photo(d, t, (how, &id), range.as_deref(), Instant::now())
            })
        },
    )
}

/// Only for the files of the panel, which are the same for everybody. An answer with data or with a
/// session is never compressed: its size could tell what is inside.
fn squeezed(all: &[u8]) -> Bytes {
    let mut out = GzEncoder::new(Vec::new(), Compression::best());
    out.write_all(all)
        .and_then(|()| out.finish())
        .expect("writing to memory does not fail")
        .into()
}

/// A file of code or of style without its indentation, its empty lines and the lines that are
/// only a comment, so that it weighs less as it travels (panel-design, R26). No text of the panel
/// goes over several lines, which a test keeps.
fn lean(text: &str) -> String {
    let whole = |l: &str| l.starts_with("//") || (l.starts_with("/*") && l.ends_with("*/"));
    let mut out = String::with_capacity(text.len());
    for line in text.lines().map(str::trim) {
        if !line.is_empty() && !whole(line) {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn takes_gzip(headers: &HeaderMap) -> bool {
    headers
        .get_all(header::ACCEPT_ENCODING)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|one| {
            let (name, how) = one.split_once(';').unwrap_or((one, ""));
            let much = how.trim().strip_prefix(['q', 'Q']).unwrap_or("=1");
            let much = much.strip_prefix('=').unwrap_or("0");
            name.trim().eq_ignore_ascii_case("gzip") && much.parse().is_ok_and(|q: f32| q > 0.0)
        })
}

#[path = "panel_look.rs"]
mod look_page;
#[path = "panel_player_entry.rs"]
mod player_entry;

/// What Caddy reaches. Nothing of the root's socket is here (R8).
pub fn router(panel: Arc<Panel>) -> Router {
    let file = |kind: &'static str, text: &'static str| {
        let small: Arc<OnceLock<(Bytes, Bytes)>> = Arc::default();
        get(move |headers: HeaderMap| async move {
            let said = [
                (header::CONTENT_TYPE, kind),
                (header::VARY, "Accept-Encoding"),
            ];
            let (text, small) = small.get_or_init(|| {
                let code = kind.starts_with("text/javascript") || kind.starts_with("text/css");
                let text = if code { lean(text) } else { text.to_owned() };
                let small = squeezed(text.as_bytes());
                (text.into(), small)
            });
            if !takes_gzip(&headers) {
                return (said, text.clone()).into_response();
            }
            (said, [(header::CONTENT_ENCODING, "gzip")], small.clone()).into_response()
        })
    };
    let picture = |all: &'static [u8]| {
        get(move || async move { ([(header::CONTENT_TYPE, "image/png")], all) })
    };
    Router::new()
        .route(
            "/",
            file("text/html; charset=utf-8", include_str!("panel/index.html")),
        )
        .route(
            "/app.js",
            file(
                "text/javascript; charset=utf-8",
                include_str!("panel/app.js"),
            ),
        )
        .route(
            "/shell.js",
            file(
                "text/javascript; charset=utf-8",
                include_str!("panel/shell.js"),
            ),
        )
        .route(
            "/look.js",
            file(
                "text/javascript; charset=utf-8",
                include_str!("panel/look.js"),
            ),
        )
        .route(
            "/kinds.js",
            file(
                "text/javascript; charset=utf-8",
                include_str!("panel/kinds.js"),
            ),
        )
        .route(
            "/ship.js",
            file(
                "text/javascript; charset=utf-8",
                include_str!("panel/ship.js"),
            ),
        )
        .route(
            "/vpn.js",
            file(
                "text/javascript; charset=utf-8",
                include_str!("panel/vpn.js"),
            ),
        )
        .route(
            "/video.js",
            file(
                "text/javascript; charset=utf-8",
                include_str!("panel/video.js"),
            ),
        )
        .route(
            "/library.js",
            file(
                "text/javascript; charset=utf-8",
                include_str!("panel/library.js"),
            ),
        )
        .route(
            "/others.js",
            file(
                "text/javascript; charset=utf-8",
                include_str!("panel/others.js"),
            ),
        )
        .route(
            "/downloads.js",
            file(
                "text/javascript; charset=utf-8",
                include_str!("panel/downloads.js"),
            ),
        )
        .route(
            "/sea.js",
            file(
                "text/javascript; charset=utf-8",
                include_str!("panel/sea.js"),
            ),
        )
        .route(
            "/away.js",
            file(
                "text/javascript; charset=utf-8",
                include_str!("panel/away.js"),
            ),
        )
        .route(
            "/language.js",
            file(
                "text/javascript; charset=utf-8",
                include_str!("panel/language.js"),
            ),
        )
        .route(
            "/removing.js",
            file(
                "text/javascript; charset=utf-8",
                include_str!("panel/removing.js"),
            ),
        )
        .route(
            "/scenes.js",
            file(
                "text/javascript; charset=utf-8",
                include_str!("panel/scenes.js"),
            ),
        )
        .route(
            "/send.js",
            file(
                "text/javascript; charset=utf-8",
                include_str!("panel/send.js"),
            ),
        )
        .route(
            "/files.js",
            file(
                "text/javascript; charset=utf-8",
                include_str!("panel/files.js"),
            ),
        )
        .route(
            "/photos.js",
            file(
                "text/javascript; charset=utf-8",
                include_str!("panel/photos.js"),
            ),
        )
        .route(
            "/words.js",
            file(
                "text/javascript; charset=utf-8",
                include_str!("panel/words.js"),
            ),
        )
        .route(
            "/host-grotesk.woff2",
            get(|| async {
                let font = include_bytes!("panel/host-grotesk.woff2");
                ([(header::CONTENT_TYPE, "font/woff2")], &font[..])
            }),
        )
        .route(
            "/jetbrains-mono.woff2",
            get(|| async {
                let font = include_bytes!("panel/jetbrains-mono.woff2");
                ([(header::CONTENT_TYPE, "font/woff2")], &font[..])
            }),
        )
        .route(
            "/app.css",
            file("text/css; charset=utf-8", include_str!("panel/app.css")),
        )
        .route(
            "/sw.js",
            file(
                "text/javascript; charset=utf-8",
                include_str!("panel/sw.js"),
            ),
        )
        .route(
            "/app.webmanifest",
            file(
                "application/manifest+json",
                include_str!("panel/app.webmanifest"),
            ),
        )
        .route(
            "/icon-180.png",
            picture(include_bytes!("panel/icon-180.png")),
        )
        .route(
            "/icon-512.png",
            picture(include_bytes!("panel/icon-512.png")),
        )
        .route(
            "/icon.svg",
            file("image/svg+xml", include_str!("panel/icon.svg")),
        )
        .route(
            "/api/look",
            get(|State(p): Shared, Extension(v): Who| {
                let tunnel = v.tunnel;
                apart(p, v, move |p, d, t| {
                    Ok(Json(p.look(d, t, tunnel, Instant::now())?).into_response())
                })
            }),
        )
        .route(
            "/api/state",
            get(|State(p): Shared, Extension(v): Who| {
                let device = v.device;
                apart(p, v, move |p, d, t| {
                    let state = p.state(d, t, device, Instant::now())?;
                    if let Some(address) = device {
                        p.door.enters(address);
                    }
                    Ok(Json(state).into_response())
                })
            }),
        )
        .route(
            "/api/do",
            post(|State(p): Shared, Extension(v): Who, Json(w): Json<Want>| {
                apart(p, v, move |p, d, t| {
                    p.ask_for(d, t, w, Instant::now()).map(|()| done())
                })
            }),
        )
        .route(
            "/api/others",
            get(|State(p): Shared, Extension(v): Who| {
                apart(p, v, |p, d, t| {
                    Ok(Json(p.others(d, t, Instant::now())?).into_response())
                })
            }),
        )
        .route(
            "/api/video",
            get(|State(p): Shared, Extension(v): Who| {
                apart(p, v, |p, d, t| {
                    Ok(Json(p.video(d, t, Instant::now())?).into_response())
                })
            }),
        )
        .route(
            "/api/video/look",
            post(
                |State(p): Shared, Extension(v): Who, Json(a): Json<Address>| {
                    apart(p, v, move |p, d, t| {
                        Ok(Json(p.look_video(d, t, a, Instant::now())?).into_response())
                    })
                },
            ),
        )
        .route(
            "/api/video/get",
            post(
                |State(p): Shared, Extension(v): Who, Json(c): Json<VideoChoice>| {
                    apart(p, v, move |p, d, t| {
                        Ok(Json(p.get_video(d, t, c, Instant::now())?).into_response())
                    })
                },
            ),
        )
        .route(
            "/api/video/stop",
            post(|State(p): Shared, Extension(v): Who| {
                apart(p, v, |p, d, t| {
                    p.stop_video(d, t, Instant::now()).map(|()| done())
                })
            }),
        )
        .route(
            "/api/video/file",
            get(|State(p): Shared, Extension(v): Who| {
                seeing(p, v, |p, d, t| p.video_file(d, t, Instant::now()))
            }),
        )
        .route(
            "/api/password",
            post(|State(p): Shared, Extension(v): Who| {
                apart(p, v, |p, d, t| {
                    Ok(Json(p.password(d, t, Instant::now())?).into_response())
                })
            }),
        )
        .route(
            "/api/outside/again",
            post(|State(p): Shared, Extension(v): Who| {
                apart(p, v, |p, d, t| {
                    p.another_link(d, t, Instant::now()).map(|()| done())
                })
            }),
        )
        .route(
            "/api/outside/skip",
            post(|State(p): Shared, Extension(v): Who, Json(s): Json<Skip>| {
                apart(p, v, move |p, d, t| {
                    p.skip(d, t, s, Instant::now()).map(|()| done())
                })
            }),
        )
        .route(
            "/api/outside/who",
            post(
                |State(p): Shared, Extension(v): Who, Json(c): Json<Choice>| {
                    apart(p, v, move |p, d, t| {
                        p.choose(d, t, c, Instant::now()).map(|()| done())
                    })
                },
            ),
        )
        .route(
            "/api/outside/visits",
            post(|State(p): Shared, Extension(v): Who| {
                apart(p, v, |p, d, t| {
                    Panel::session(&p.live_of(d), t, Instant::now()).map(|_| ())?;
                    Ok(Json(p.door.visits()).into_response())
                })
            }),
        )
        .route(
            "/api/notices/key",
            post(|State(p): Shared, Extension(v): Who| {
                apart(p, v, |p, d, t| {
                    Ok(Json(p.notices_key(d, t, Instant::now())?).into_response())
                })
            }),
        )
        .route(
            "/api/notices/on",
            post(
                |State(p): Shared, Extension(v): Who, Json(n): Json<NewNotices>| {
                    apart(p, v, move |p, d, t| {
                        let try_it = |id: &str| notices::start_test(crate::service::PROGRAM, id);
                        p.notices_on(d, t, n, try_it, Instant::now())
                            .map(|()| done())
                    })
                },
            ),
        )
        .route(
            "/api/notices/off",
            post(
                |State(p): Shared, Extension(v): Who, Json(n): Json<OldNotices>| {
                    apart(p, v, move |p, d, t| {
                        p.notices_off(d, t, &n.id, Instant::now()).map(|()| done())
                    })
                },
            ),
        )
        .route(
            "/api/outside/link",
            post(|State(p): Shared, Extension(v): Who| {
                apart(p, v, |p, d, t| {
                    Ok(Json(p.tunnel_link(d, t, Instant::now())?).into_response())
                })
            }),
        )
        .route(
            "/api/backup/key",
            post(|State(p): Shared, Extension(v): Who| {
                apart(p, v, |p, d, t| {
                    Ok(Json(p.key_new(d, t, Instant::now())?).into_response())
                })
            }),
        )
        .route(
            "/api/backup/key/keep",
            post(|State(p): Shared, Extension(v): Who, Json(k): Json<End>| {
                apart(p, v, move |p, d, t| {
                    p.key_keep(d, t, &k.end, Instant::now()).map(|()| done())
                })
            }),
        )
        .route(
            "/api/backup/places",
            post(|State(p): Shared, Extension(v): Who| {
                apart(p, v, |p, d, t| {
                    Ok(Json(p.places(d, t, Instant::now())?).into_response())
                })
            }),
        )
        .route(
            "/api/backup/found",
            post(|State(p): Shared, Extension(v): Who| {
                apart(p, v, |p, d, t| {
                    Ok(Json(p.found(d, t, Instant::now())?).into_response())
                })
            }),
        )
        .route(
            "/api/backup/bring",
            post(
                |State(p): Shared, Extension(v): Who, Json(b): Json<Bring>| {
                    apart(p, v, move |p, d, t| {
                        let key = Path::new(crate::service::KEY);
                        p.bring(d, t, b, key, Instant::now()).map(|()| done())
                    })
                },
            ),
        )
        .route(
            "/api/language/account",
            post(
                |State(p): Shared, Extension(v): Who, Json(a): Json<Account>| {
                    apart(p, v, move |p, d, t| {
                        let file = Path::new(crate::service::ACCOUNT);
                        p.account(d, t, a, file, Instant::now()).map(|()| done())
                    })
                },
            ),
        )
        .route(
            "/api/downloads",
            post(
                |State(p): Shared, Extension(v): Who, Json(f): Json<VpnFile>| {
                    apart(p, v, move |p, d, t| {
                        let file = Path::new(crate::service::DOWNLOADS);
                        p.protect(d, t, f, file, Instant::now()).map(|()| done())
                    })
                },
            ),
        )
        .route(
            "/api/backup/every",
            post(
                |State(p): Shared, Extension(v): Who, Json(s): Json<Schedule>| {
                    apart(p, v, move |p, d, t| {
                        p.schedule(d, t, s, Instant::now()).map(|()| done())
                    })
                },
            ),
        )
        .route(
            "/api/backup/photos/stop",
            post(|State(p): Shared, Extension(v): Who| {
                apart(p, v, |p, d, t| {
                    p.stop_photos(d, t, Instant::now()).map(|()| done())
                })
            }),
        )
        .route(
            "/api/back/look",
            post(|State(p): Shared, Extension(v): Who| {
                apart(p, v, |p, d, t| {
                    p.take_back(d, t, Order::Lost {}, Instant::now())
                        .map(|()| done())
                })
            }),
        )
        .route(
            "/api/back/hand",
            post(
                |State(p): Shared, Extension(v): Who, Json(w): Json<Taken>| {
                    apart(p, v, move |p, d, t| {
                        let order = Order::Hand {
                            copy: w.copy,
                            path: w.path,
                            folder: w.folder,
                        };
                        p.take_back(d, t, order, Instant::now()).map(|()| done())
                    })
                },
            ),
        )
        .route(
            "/api/back/gone",
            post(
                |State(p): Shared, Extension(v): Who, Json(w): Json<Words>| {
                    apart(p, v, move |p, d, t| {
                        Ok(Json(p.gone(d, t, &w, Instant::now())?).into_response())
                    })
                },
            ),
        )
        .route(
            "/api/back/file/{id}",
            get(
                |State(p): Shared, Extension(v): Who, UrlPath(id): UrlPath<String>| {
                    apart(p, v, move |p, d, t| p.download(d, t, &id, Instant::now()))
                },
            ),
        )
        .route(
            "/api/photos/months",
            get(|State(p): Shared, Extension(v): Who, address: Uri| {
                of_months(p, v, wanted(&address))
            }),
        )
        .route(
            "/api/photos/bin/months",
            get(|State(p): Shared, Extension(v): Who| of_months(p, v, Some(Only::Bin))),
        )
        .route(
            "/api/photos/month/{month}",
            get(
                |State(p): Shared, Extension(v): Who, UrlPath(m): UrlPath<String>, address: Uri| {
                    of_month(p, v, m, wanted(&address))
                },
            ),
        )
        .route(
            "/api/photos/bin/month/{month}",
            get(
                |State(p): Shared, Extension(v): Who, UrlPath(m): UrlPath<String>| {
                    of_month(p, v, m, Some(Only::Bin))
                },
            ),
        )
        .route(
            "/api/files/folder/{id}",
            get(
                |State(p): Shared, Extension(v): Who, UrlPath(id): UrlPath<String>| {
                    seeing(p, v, move |p, d, t| {
                        let all = p.of_files(d, t, Instant::now(), |f, app| f.folder(app, &id))?;
                        Ok(or_gone(all))
                    })
                },
            ),
        )
        .route(
            "/api/files/see/{id}",
            get(
                |State(p): Shared,
                 Extension(v): Who,
                 UrlPath(id): UrlPath<String>,
                 headers: HeaderMap| {
                    let range = headers.get(header::RANGE).and_then(|r| r.to_str().ok());
                    let range = range.filter(|r| photos::is_range(r)).map(str::to_owned);
                    seeing(p, v, move |p, d, t| {
                        p.see_file(d, t, &id, range.as_deref(), Instant::now())
                    })
                },
            ),
        )
        .route(
            "/api/files/get/{id}",
            get(
                |State(p): Shared, Extension(v): Who, UrlPath(id): UrlPath<String>| {
                    seeing(p, v, move |p, d, t| p.get_file(d, t, &id, Instant::now()))
                },
            ),
        )
        .route(
            "/api/files/zip",
            post(
                |State(p): Shared, Extension(v): Who, Json(some): Json<Inside>| {
                    seeing(p, v, move |p, d, t| {
                        p.pack(d, t, (&some.folder, &some.ids), Instant::now())
                    })
                },
            ),
        )
        .route(
            "/api/files/zip/{id}",
            get(
                |State(p): Shared, Extension(v): Who, UrlPath(id): UrlPath<String>| {
                    seeing(p, v, move |p, d, t| p.packed(d, t, &id, Instant::now()))
                },
            ),
        )
        .route(
            "/api/files/make",
            post(
                |State(p): Shared, Extension(v): Who, Json(new): Json<Make>| {
                    seeing(p, v, move |p, d, t| {
                        let ask = |f: &Files, app: &files::App| {
                            f.make(app, (&new.folder, &new.name), new.join)
                        };
                        let made = p.of_files(d, t, Instant::now(), ask)?;
                        Ok(or_gone(made.map(
                            |(id, name, new)| json!({ "id": id, "name": name, "new": new }),
                        )))
                    })
                },
            ),
        )
        .route(
            "/api/files/put",
            post(
                |State(p): Shared, Extension(v): Who, Json(new): Json<Put>| {
                    seeing(p, v, move |p, d, t| {
                        let ask = |f: &Files, app: &files::App| {
                            f.put(app, &new.id, new.to.as_deref(), new.name.as_deref())
                        };
                        let put = p.of_files(d, t, Instant::now(), ask)?;
                        Ok(or_gone(put.map(|name| json!({ "name": name }))))
                    })
                },
            ),
        )
        .route(
            "/api/files/have",
            post(
                |State(p): Shared, Extension(v): Who, Json(new): Json<There>| {
                    seeing(p, v, move |p, d, t| {
                        let ask = |f: &Files, app: &files::App| {
                            f.have(app, (&new.folder, &new.name), (new.size, &new.sum))
                        };
                        let there = p.of_files(d, t, Instant::now(), ask)?;
                        // Said before it is sent: a browser may not hear it in the middle.
                        if there == Ok(None) {
                            p.fits(new.size)?;
                        }
                        Ok(or_gone(there.map(|name| json!({ "name": name }))))
                    })
                },
            ),
        )
        .route(
            "/api/library/{app}",
            get(
                |State(p): Shared, Extension(v): Who, UrlPath(app): UrlPath<String>| {
                    apart(p, v, move |p, d, t| {
                        p.in_library(d, t, &app, Instant::now())
                            .map(|v| Json(v).into_response())
                    })
                },
            ),
        )
        .route(
            "/api/library/{app}/here",
            get(
                |State(p): Shared, Extension(v): Who, UrlPath(app): UrlPath<String>| {
                    apart(p, v, move |p, d, t| {
                        p.has_library(d, t, &app, Instant::now())
                            .map(|v| Json(v).into_response())
                    })
                },
            ),
        )
        .route(
            "/api/library/{app}/add",
            post(
                |State(p): Shared, Extension(v): Who, UrlPath(app): UrlPath<String>, r: Request| {
                    let what = |h: &HeaderMap| sent(h).map(|(path, size)| (app, path, size));
                    coming(p, v, r, what, |p, (d, t), new, from| {
                        p.add_to_library(d, t, new, from, Instant::now())
                    })
                },
            ),
        )
        .route(
            "/api/files/add/{folder}",
            post(
                |State(p): Shared,
                 Extension(v): Who,
                 UrlPath(folder): UrlPath<String>,
                 r: Request| {
                    let what = |h: &HeaderMap| new_file(h, folder);
                    coming(p, v, r, what, |p, (d, t), new, from| {
                        p.add_file(d, t, new, from, Instant::now())
                    })
                },
            ),
        )
        .route(
            "/api/files/delete",
            post(
                |State(p): Shared, Extension(v): Who, Json(one): Json<Which>| {
                    seeing(p, v, move |p, d, t| {
                        let id = one.id.to_string();
                        let ask = |f: &Files, app: &files::App| f.delete(app, &id);
                        let gone = p.of_files(d, t, Instant::now(), ask)?;
                        Ok(or_gone(gone.map(|()| json!({}))))
                    })
                },
            ),
        )
        .route(
            "/api/files/bin",
            get(|State(p): Shared, Extension(v): Who| {
                seeing(p, v, |p, d, t| {
                    Ok(or_gone(p.of_files(d, t, Instant::now(), Files::bin)?))
                })
            }),
        )
        .route(
            "/api/files/restore",
            post(
                |State(p): Shared, Extension(v): Who, Json(one): Json<Which>| {
                    seeing(p, v, move |p, d, t| {
                        let id = one.id.to_string();
                        let ask = |f: &Files, app: &files::App| f.restore(app, &id);
                        let back = p.of_files(d, t, Instant::now(), ask)?;
                        Ok(or_gone(back.map(
                            |(name, folder)| json!({ "name": name, "folder": folder }),
                        )))
                    })
                },
            ),
        )
        .route(
            "/api/files/search",
            post(
                |State(p): Shared, Extension(v): Who, Json(one): Json<Text>| {
                    seeing(p, v, move |p, d, t| {
                        let ask = |f: &Files, app: &files::App| f.search(app, &one.text);
                        Ok(or_gone(p.of_files(d, t, Instant::now(), ask)?))
                    })
                },
            ),
        )
        .route(
            "/api/files/bring",
            post(
                |State(p): Shared, Extension(v): Who, Json(one): Json<Which>| {
                    seeing(p, v, move |p, d, t| {
                        p.bring_file(d, t, &one.id.to_string(), Instant::now())
                    })
                },
            ),
        )
        .route("/api/photos/delete", photos_do(Photos::delete))
        .route("/api/photos/restore", photos_do(Photos::restore))
        .route(
            "/api/photos/favorite",
            post(
                |State(p): Shared, Extension(v): Who, Json(what): Json<Liked>| {
                    to_photos(p, v, move |all, app| all.favorite(app, &what.ids, what.on))
                },
            ),
        )
        .route(
            "/api/photos/zip",
            post(
                |State(p): Shared, Extension(v): Who, Json(what): Json<Several>| {
                    seeing(p, v, move |p, d, t| {
                        p.together(d, t, what.ids, Instant::now())
                    })
                },
            ),
        )
        .route(
            "/api/photos/zip/{id}",
            get(
                |State(p): Shared, Extension(v): Who, UrlPath(id): UrlPath<String>| {
                    seeing(p, v, move |p, d, t| p.zip(d, t, &id, Instant::now()))
                },
            ),
        )
        .route(
            "/api/photos/about/{id}",
            get(
                |State(p): Shared, Extension(v): Who, UrlPath(id): UrlPath<String>| {
                    seeing(p, v, move |p, d, t| {
                        let ask = |all: &Photos, app: &photos::App| all.month_of(app, &id);
                        let about = p.of_photos(d, t, Instant::now(), ask)?;
                        Ok(about.map(Json).into_response())
                    })
                },
            ),
        )
        .route("/api/photos/small/{id}", photo_of(How::Small))
        .route("/api/photos/large/{id}", photo_of(How::Large))
        .route("/api/photos/video/{id}", photo_of(How::Video))
        .route(
            "/api/photos/original/{id}",
            get(
                |State(p): Shared, Extension(v): Who, UrlPath(id): UrlPath<String>| {
                    seeing(p, v, move |p, d, t| p.original(d, t, &id, Instant::now()))
                },
            ),
        )
        .route(
            "/api/photos/have",
            post(
                |State(p): Shared, Extension(v): Who, Json(new): Json<Asked>| {
                    seeing(p, v, move |p, d, t| {
                        let ask = |all: &Photos, app: &photos::App| all.have(app, &new.sums);
                        let all = p.of_photos(d, t, Instant::now(), ask)?;
                        // Said before it is sent: a browser may not hear it in the middle.
                        if all.as_ref().is_ok_and(|a| {
                            a.as_array().is_some_and(|a| a.iter().any(|x| x == "no"))
                        }) {
                            p.fits(new.size)?;
                        }
                        Ok(all.map(Json).into_response())
                    })
                },
            ),
        )
        .route(
            "/api/photos/add",
            post(|State(p): Shared, Extension(v): Who, r: Request| {
                coming(p, v, r, new_photo, |p, (d, t), new, from| {
                    p.add_photo(d, t, new, from, Instant::now())
                })
            }),
        )
        .route(
            "/api/enter/start",
            post(|State(p): Shared, Extension(v): Who| {
                apart(p, v, |p, d, t| {
                    Ok(Json(p.enter_start(d, t, Instant::now())?).into_response())
                })
            }),
        )
        .route(
            "/api/enter/finish",
            post(
                |State(p): Shared,
                 Extension(v): Who,
                 Json(a): Json<Answer<PublicKeyCredential>>| {
                    apart(p, v, move |p, d, t| {
                        p.enter_finish(d, t, a.id, &a.answer, Instant::now())
                            .map(entered)
                    })
                },
            ),
        )
        .route(
            "/api/enter/number",
            post(
                |State(p): Shared, Extension(v): Who, Json(n): Json<Written>| {
                    apart(p, v, move |p, d, _| {
                        Ok(Json(p.enter_number(d, &n.number, Instant::now())?).into_response())
                    })
                },
            ),
        )
        .route(
            "/api/enter/code",
            post(|State(p): Shared, Extension(v): Who, Json(c): Json<Code>| {
                apart(p, v, move |p, d, t| {
                    p.enter_code(d, t, &c.code, Instant::now()).map(entered)
                })
            }),
        )
        .route(
            "/api/device/start",
            post(
                |State(p): Shared, Extension(v): Who, Json(n): Json<NewDevice>| {
                    apart(p, v, move |p, d, t| {
                        p.device_start(d, t, n.link.as_deref(), &n.name, Instant::now())
                            .map(|q| Json(q).into_response())
                    })
                },
            ),
        )
        .route(
            "/api/device/finish",
            post(
                |State(p): Shared,
                 Extension(v): Who,
                 Json(a): Json<Answer<RegisterPublicKeyCredential>>| {
                    apart(p, v, move |p, d, t| {
                        p.device_finish(d, t, a.id, &a.answer, Instant::now())
                            .map(|e| e.map_or_else(done, entered))
                    })
                },
            ),
        )
        .route(
            "/api/device/link",
            post(|State(p): Shared, Extension(v): Who| {
                apart(p, v, |p, d, t| {
                    Ok(Json(p.share(d, t, Instant::now())?).into_response())
                })
            }),
        )
        .route(
            "/api/device/number",
            post(|State(p): Shared, Extension(v): Who| {
                apart(p, v, |p, d, t| {
                    Ok(Json(p.share_number(d, t, Instant::now())?).into_response())
                })
            }),
        )
        .route(
            "/api/device/remove",
            post(
                |State(p): Shared, Extension(v): Who, Json(w): Json<Which>| {
                    apart(p, v, move |p, d, t| {
                        p.device_remove(d, t, w.id, Instant::now()).map(|()| done())
                    })
                },
            ),
        )
        .route(
            "/api/codes",
            post(|State(p): Shared, Extension(v): Who| {
                apart(p, v, |p, d, t| {
                    let codes = p.renew_codes(d, t, Instant::now())?;
                    Ok(Json(json!({ "codes": codes })).into_response())
                })
            }),
        )
        .route(
            "/api/leave",
            post(
                |State(p): Shared, Extension(v): Who, Json(l): Json<Leave>| {
                    apart(p, v, move |p, d, t| {
                        p.leave(d, t, l.all, Instant::now())?;
                        Ok(with_cookie("", 0, json!({})))
                    })
                },
            ),
        )
        .merge(look_page::routes())
        .merge(player_entry::routes())
        .layer(DefaultBodyLimit::max(64 * 1024))
        .layer(middleware::from_fn_with_state(Arc::clone(&panel), guard))
        .with_state(panel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use tower::ServiceExt;
    use webauthn_authenticator_rs::WebauthnAuthenticator;
    use webauthn_authenticator_rs::softpasskey::SoftPasskey;
    use webauthn_rs::prelude::{CreationChallengeResponse, RequestChallengeResponse};

    const NAME: &str = "h.duckdns.org";

    /// A browser: its passkeys, its cookie and the page it is on.
    struct Browser {
        keys: SoftPasskey,
        cookie: Option<String>,
        origin: String,
    }

    impl Browser {
        fn new() -> Self {
            Browser {
                keys: SoftPasskey::new(true),
                cookie: None,
                origin: format!("https://{NAME}"),
            }
        }

        async fn send(&mut self, p: &Arc<Panel>, path: &str, body: Option<Value>) -> (u16, Value) {
            let mut request = Request::builder().uri(path).header("Host", NAME);
            request = request.header("Accept-Encoding", "gzip");
            if let Some(c) = &self.cookie {
                request = request.header("Cookie", format!("other=1; {COOKIE}={c}"));
            }
            let request = match body {
                None => request.body(Body::empty()),
                Some(b) => request
                    .method("POST")
                    .header("Origin", &self.origin)
                    .header("Content-Type", "application/json")
                    .body(Body::from(b.to_string())),
            };
            let answer = router(Arc::clone(p))
                .oneshot(request.unwrap())
                .await
                .unwrap();
            if let Some(c) = answer.headers().get("set-cookie") {
                let c = c.to_str().unwrap();
                assert!(c.ends_with("; Secure; HttpOnly; SameSite=Strict"), "{c}");
                let value = c.split(['=', ';']).nth(1).unwrap();
                self.cookie = Some(value.to_owned());
            }
            let status = answer.status().as_u16();
            // It asked for it compressed, and an answer with data never is.
            assert!(!answer.headers().contains_key("content-encoding"), "{path}");
            let body = to_bytes(answer.into_body(), usize::MAX).await.unwrap();
            (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
        }

        async fn add(&mut self, p: &Arc<Panel>, link: Option<&str>) -> (u16, Value) {
            let ask = json!({ "name": "My phone", "link": link });
            let (status, q) = self.send(p, "/api/device/start", Some(ask)).await;
            if status != 200 {
                return (status, q);
            }
            let question: CreationChallengeResponse =
                serde_json::from_value(q["question"].clone()).unwrap();
            let origin = Url::parse(&self.origin).unwrap();
            let answer = self.keys.do_registration(origin, question).unwrap();
            let body = json!({ "id": q["id"], "answer": answer });
            self.send(p, "/api/device/finish", Some(body)).await
        }

        /// The answer to a question of the panel, made at `page`.
        async fn sign(&mut self, p: &Arc<Panel>, page: &str) -> Value {
            let (status, q) = self.send(p, "/api/enter/start", Some(json!({}))).await;
            assert_eq!(status, 200, "{q}");
            let question: RequestChallengeResponse =
                serde_json::from_value(q["question"].clone()).unwrap();
            let page = Url::parse(page).unwrap();
            let answer = self.keys.do_authentication(page, question).unwrap();
            json!({ "id": q["id"], "answer": answer })
        }

        async fn enter(&mut self, p: &Arc<Panel>) -> (u16, Value) {
            let body = self.sign(p, &format!("https://{NAME}")).await;
            self.send(p, "/api/enter/finish", Some(body)).await
        }

        async fn look(&mut self, p: &Arc<Panel>) -> Value {
            let (status, body) = self.send(p, "/api/look", None).await;
            assert_eq!(status, 200);
            body
        }
    }

    fn panel(d: &std::path::Path) -> Arc<Panel> {
        let mut name = names::Name::new(NAME);
        name.stage = names::Stage::Open;
        names::save(d, &name).unwrap();
        let jobs = Jobs::new(d.join("jobs"), Box::new(|_| Ok(())));
        Arc::new(Panel::new(
            d.join("panel.json"),
            d.to_owned(),
            Arc::new(jobs),
        ))
    }

    #[tokio::test]
    async fn the_look_of_the_player_is_only_for_who_is_in() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let mut b = Browser::new();
        let choices = json!({"choices": {}, "lang": "en"});
        for (path, body) in [
            ("/api/player", json!({})),
            ("/api/player/preview", choices.clone()),
            ("/api/player/save", choices.clone()),
            ("/api/player/remove", json!({})),
        ] {
            assert_eq!(
                b.send(&p, path, Some(body)).await,
                (401, NO("enter")),
                "{path}"
            );
        }
        let link = secret(&p.link().unwrap());
        assert_eq!(b.add(&p, Some(&link)).await.0, 200);
        // No player installed here.
        let (status, said) = b.send(&p, "/api/player", Some(json!({}))).await;
        assert_eq!((status, said), (200, json!({"trouble": "none"})));
        let (status, said) = b.send(&p, "/api/player/preview", Some(choices)).await;
        assert_eq!(status, 200);
        assert!(said["css"].as_str().unwrap().starts_with("/* Odiseus"));
        let odd = json!({"choices": {"ground": "green"}, "lang": "en"});
        let (status, _) = b.send(&p, "/api/player/preview", Some(odd)).await;
        assert_eq!(status, 422);
        let odd = json!({"choices": {"name": "a\"}"}, "lang": "en"});
        let (_, said) = b.send(&p, "/api/player/preview", Some(odd)).await;
        assert_eq!(said, json!({"trouble": "bad_name"}));
    }

    #[tokio::test]
    async fn the_page_of_the_look_and_its_samples() {
        use tower::ServiceExt;
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let get = |path: &str, host: &str| {
            let request = axum::http::Request::get(path)
                .header("host", host)
                .header("accept-encoding", "gzip")
                .body(axum::body::Body::empty())
                .unwrap();
            router(Arc::clone(&p)).oneshot(request)
        };
        for path in [
            "/look",
            "/look/page.js",
            "/look/page.css",
            "/look/frame.js",
            "/look/logo-n.svg",
            "/look/logo-p.svg",
        ] {
            assert_eq!(get(path, NAME).await.unwrap().status(), 200, "{path}");
        }
        for device in ["pc", "movil", "tele"] {
            for screen in ["inicio", "peli", "pelis", "ver", "entrada"] {
                let path = format!("/look/sample/{device}-{screen}.html");
                let r = get(&path, NAME).await.unwrap();
                assert_eq!(r.status(), 200, "{path}");
                let policy = r.headers()["content-security-policy"].to_str().unwrap();
                assert!(policy.contains("frame-ancestors 'self'"), "{path}");
            }
        }
        let other = get("/look/sample/..%2F..%2Fsecrets.html", NAME)
            .await
            .unwrap();
        assert_eq!(other.status(), 404);
        assert_eq!(get("/look", "other").await.unwrap().status(), 421);
        // The player asks with its own name. With no player there is nothing to give.
        let r = get("/web/config.json", "jellyfin.home").await.unwrap();
        assert_eq!(r.status(), 502);
    }

    fn secret(link: &str) -> String {
        link.split_once("#link=").unwrap().1.to_owned()
    }

    /// Makes everything that is remembered older.
    fn age(p: &Panel, by: Duration) {
        let mut live = p.live();
        for s in &mut live.sessions {
            s.began -= by;
        }
        for w in &mut live.waiting {
            w.since -= by;
        }
        if let Some(link) = &mut live.link {
            link.until -= by;
        }
    }

    const NO: fn(&str) -> Value = |why| json!({ "error": why });

    #[tokio::test]
    async fn the_downloads_are_told_without_keys_and_taking_the_vpn_off_asks_who_it_is() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        assert_eq!(p.downloads(), None);
        std::fs::create_dir_all(d.path().join("package")).unwrap();
        let media = package::official("multimedia").unwrap();
        std::fs::write(d.path().join("package/multimedia.toml"), media).unwrap();
        assert_eq!(p.downloads().unwrap()["choice"], "unasked");
        let vpn = json!({ "mode": "vpn", "company": "proton", "public_key": "PUBLIC", "addresses": ["10.2.0.2/32"],
            "host": "vpn.example", "ip": "198.51.100.7", "port": 51820, "stamp": 0 });
        std::fs::write(d.path().join(crate::protection::FILE), vpn.to_string()).unwrap();
        let told = p.downloads().unwrap();
        assert_eq!(
            (&told["choice"], &told["company"]),
            (&json!("vpn"), &json!("proton"))
        );
        // Not checked yet, so it is not said to be protected.
        assert_eq!(told["protected"], false);
        assert!(!told.to_string().contains("PUBLIC"));

        let mut b = Browser::new();
        b.add(&p, Some(&secret(&p.link().unwrap()))).await;
        age(&p, RECENT);
        for what in ["stopdownloads", "unprotected"] {
            let got = b.send(&p, "/api/do", Some(json!({ "do": what }))).await;
            assert_eq!(got, (403, NO("again")), "{what}");
        }
        let file = json!({ "config": "[Interface]", "company": "other", "port": null });
        let got = b.send(&p, "/api/downloads", Some(file)).await;
        assert_eq!(got, (403, NO("again")));
        // What is wrong with a file is said, with nothing of the file.
        std::fs::remove_file(d.path().join(crate::protection::FILE)).unwrap();
        let file = json!({ "config": "PrivateKey = x\nPostUp = rm", "company": "other" });
        let got = b.send(&p, "/api/downloads", Some(file)).await;
        assert_eq!(got.0, 422);
        assert!(
            got.1["error"].as_str().unwrap().starts_with("vpn_"),
            "{}",
            got.1
        );
        // Looking again changes nothing, and asks nothing.
        let got = b
            .send(&p, "/api/do", Some(json!({ "do": "checkdownloads" })))
            .await;
        assert_ne!(got.0, 403, "{}", got.1);
    }

    #[test]
    fn the_orders_of_the_downloads_are_the_commands_of_a_terminal() {
        let args = |want: Value| {
            Order::from(serde_json::from_value::<Want>(want).unwrap())
                .args()
                .unwrap()
                .join(" ")
        };
        assert_eq!(args(json!({ "do": "stopdownloads" })), "downloads stop");
        assert_eq!(
            args(json!({ "do": "unprotected" })),
            "downloads unprotected"
        );
        assert_eq!(args(json!({ "do": "checkdownloads" })), "downloads check");
        assert_eq!(args(json!({ "do": "videoadd" })), "video add");
        assert_eq!(args(json!({ "do": "videoremove" })), "video remove");
        let protect = |company: &str| {
            Order::Protect {
                company: company.into(),
                port: Some(4000),
            }
            .args()
        };
        assert_eq!(
            protect("airvpn").unwrap().join(" "),
            "downloads protect /run/odiseus/vpn.conf --company airvpn --port 4000"
        );
        assert!(protect("--yes").is_err());
        // The file of a VPN is not one of the things that can be asked for in an order.
        assert!(
            serde_json::from_value::<Want>(json!({ "do": "protect", "company": "other" })).is_err()
        );
    }

    #[test]
    fn the_language_is_asked_and_told_as_the_page_says_it() {
        let order = |want: Value| Order::from(serde_json::from_value::<Want>(want).unwrap());
        let chosen = order(json!({ "do": "language", "language": "es-ES" }));
        assert_eq!(chosen.args().unwrap().join(" "), "language set es-ES");
        let left = order(json!({ "do": "title", "app": "sonarr", "id": 3, "search": false }));
        assert_eq!(left.args().unwrap().join(" "), "language leave sonarr 3");
        // A password is not one of the things that can be asked for in an order.
        assert!(serde_json::from_value::<Want>(json!({ "do": "languageaccount" })).is_err());
        let d = tempfile::tempdir().unwrap();
        assert_eq!(panel(d.path()).language(), None);
    }

    #[tokio::test]
    async fn a_link_adds_the_first_device_and_then_it_enters() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let mut b = Browser::new();
        assert_eq!(
            b.look(&p).await,
            json!({ "entered": false, "ready": false })
        );
        let (status, no) = b.send(&p, "/api/enter/start", Some(json!({}))).await;
        assert_eq!((status, no), (403, NO("device")));

        let link = secret(&p.link().unwrap());
        let (status, body) = b.add(&p, Some(&link)).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["codes"].as_array().unwrap().len(), CODES);
        let seen = b.look(&p).await;
        assert_eq!(seen["entered"], true);
        assert_eq!(seen["devices"][0]["name"], "My phone");
        assert_eq!(seen["codes"], CODES);

        // The link is used up, also for another browser.
        assert_eq!(Browser::new().add(&p, Some(&link)).await, (403, NO("link")));

        let before = b.cookie.clone();
        assert_eq!(
            b.send(&p, "/api/leave", Some(json!({"all": false})))
                .await
                .0,
            200
        );
        assert_eq!(b.look(&p).await["entered"], false);
        assert_eq!(b.enter(&p).await.0, 200);
        assert_eq!(b.look(&p).await["entered"], true);
        // The old session does not come back.
        b.cookie = before;
        assert_eq!(b.look(&p).await["entered"], false);

        // Nothing that opens the door is on the disk.
        let kept = fs::read_to_string(d.path().join("panel.json")).unwrap();
        let code = body["codes"][0].as_str().unwrap();
        for secret in [link.as_str(), code, &tidy(code)] {
            assert!(!kept.contains(secret));
        }
    }

    #[tokio::test]
    async fn one_device_lets_another_in_and_the_codes_stay() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let mut b = Browser::new();
        b.add(&p, Some(&secret(&p.link().unwrap()))).await;
        let kept = p.read(NAME).unwrap().codes;
        let (status, share) = b.send(&p, "/api/device/link", Some(json!({}))).await;
        assert_eq!(status, 200);
        let width = share["width"].as_u64().unwrap() as usize;
        assert_eq!(share["dark"].as_str().unwrap().len(), width * width);
        let link = secret(share["link"].as_str().unwrap());
        let mut phone = Browser::new();
        let (status, body) = phone.add(&p, Some(&link)).await;
        assert_eq!((status, &body["codes"]), (200, &Value::Null));
        assert_eq!(phone.look(&p).await["entered"], true);
        assert_eq!(p.read(NAME).unwrap().codes, kept);
        assert_eq!(Browser::new().add(&p, Some(&link)).await, (403, NO("link")));
    }

    #[tokio::test]
    async fn an_answer_counts_once_and_only_from_the_panels_page() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let mut b = Browser::new();
        b.add(&p, Some(&secret(&p.link().unwrap()))).await;

        // An app under the same name asks for the passkey and brings the answer.
        let stolen = b.sign(&p, &format!("https://sonarr.{NAME}")).await;
        let got = b.send(&p, "/api/enter/finish", Some(stolen)).await;
        assert_eq!(got, (403, NO("device")));

        let good = b.sign(&p, &format!("https://{NAME}")).await;
        let again = good.clone();
        assert_eq!(b.send(&p, "/api/enter/finish", Some(good)).await.0, 200);
        let got = b.send(&p, "/api/enter/finish", Some(again)).await;
        assert_eq!(got, (403, NO("device")));

        let late = b.sign(&p, &format!("https://{NAME}")).await;
        age(&p, ANSWER_LIFE);
        let got = b.send(&p, "/api/enter/finish", Some(late)).await;
        assert_eq!(got, (403, NO("device")));

        // Another passkey, that nobody added.
        let mut other = Browser::new();
        let d2 = tempfile::tempdir().unwrap();
        let p2 = panel(d2.path());
        other.add(&p2, Some(&secret(&p2.link().unwrap()))).await;
        let theirs = other.sign(&p2, &format!("https://{NAME}")).await;
        let (_, q) = b.send(&p, "/api/enter/start", Some(json!({}))).await;
        let mixed = json!({ "id": q["id"], "answer": theirs["answer"] });
        let got = b.send(&p, "/api/enter/finish", Some(mixed)).await;
        assert_eq!(got, (403, NO("device")));
    }

    #[tokio::test]
    async fn each_code_enters_once_and_new_ones_cancel_the_old() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let mut b = Browser::new();
        let (_, body) = b.add(&p, Some(&secret(&p.link().unwrap()))).await;
        let code = |i: usize| body["codes"][i].as_str().unwrap().to_lowercase();
        let mut lost = Browser::new();
        let mut try_ = async |code: String| {
            lost.send(&p, "/api/enter/code", Some(json!({ "code": code })))
                .await
        };
        assert_eq!(try_(code(0)).await.0, 200);
        assert_eq!(try_(code(0)).await, (403, NO("code")));
        assert_eq!(try_(String::new()).await, (403, NO("code")));
        let (status, new) = b.send(&p, "/api/codes", Some(json!({}))).await;
        assert_eq!(status, 200);
        assert_eq!(try_(code(1)).await, (403, NO("code")));
        let new = new["codes"][0].as_str().unwrap().to_owned();
        assert_eq!(try_(new).await.0, 200);
        assert_eq!(lost.look(&p).await["codes"], CODES - 1);
        // One who entered with a code can add a device.
        assert_eq!(lost.add(&p, None).await.0, 200);
        assert_eq!(lost.look(&p).await["devices"].as_array().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn who_gets_in_through_the_tunnel_is_known() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        p.door.learn(&json!({
            "BackendState": "Running", "Self": { "UserID": 1 },
            "Peer": { "k": { "ID": "n2", "UserID": 1, "TailscaleIPs": ["100.64.0.2"] } }
        }));
        let entered = || p.door.list()["people"][0]["devices"][0]["entered"].is_u64();
        let mut b = Browser::new();
        let from = async |cookie: Option<String>| {
            let request = Request::builder().uri("/api/state").header("Host", NAME);
            let request = request.header(DEVICE, "100.64.0.2");
            let cookie = format!("{COOKIE}={}", cookie.unwrap_or_default());
            let request = request.header("Cookie", cookie).body(Body::empty());
            let answer = router(Arc::clone(&p)).oneshot(request.unwrap()).await;
            answer.unwrap().status().as_u16()
        };
        assert_eq!(from(None).await, 401);
        assert!(!entered());
        let link = secret(&p.link().unwrap());
        assert_eq!(b.add(&p, Some(&link)).await.0, 200);
        // At home nobody says the device.
        assert_eq!(b.send(&p, "/api/state", None).await.0, 200);
        assert!(!entered());
        assert_eq!(from(b.cookie.clone()).await, 200);
        assert!(entered());
    }

    #[tokio::test]
    async fn the_assistant_knows_where_one_is() {
        let d = tempfile::tempdir().unwrap();
        // Where the tunnel is, the folder of the state is inside.
        let state = d.path().join("state");
        std::fs::create_dir(&state).unwrap();
        let p = panel(&state);
        let mut b = Browser::new();
        let link = secret(&p.link().unwrap());
        assert_eq!(b.add(&p, Some(&link)).await.0, 200);
        let skip = |step: u8| Some(json!({ "step": step, "skip": true }));
        // Closed: there is nothing to say, to ask again nor to leave for later.
        assert_eq!(
            b.send(&p, "/api/state", None).await.1["outside"],
            Value::Null
        );
        let again = b.send(&p, "/api/outside/again", Some(json!({}))).await;
        assert_eq!(again.0, 200);
        assert_eq!(b.send(&p, "/api/outside/skip", skip(4)).await.0, 500);

        tunnel::save(d.path(), &tunnel::Tunnel::new([192, 168, 1, 10].into())).unwrap();
        // So that nobody asks Docker here.
        let sign_in = tunnel::Seen::SignIn {
            link: Some("https://login.example/a/1".into()),
        };
        let says = |seen: tunnel::Seen| {
            let mut w = p.watched();
            (w.asking, w.internet) = (true, Some(false));
            w.last = Some((Instant::now(), seen));
        };
        says(sign_in);
        assert_eq!(b.send(&p, "/api/outside/skip", skip(4)).await.0, 200);
        assert_eq!(b.send(&p, "/api/outside/skip", skip(2)).await.0, 500);
        let said = b.send(&p, "/api/state", None).await.1["outside"].take();
        assert_eq!(said["stage"], "signin");
        assert_eq!(said["internet"], false);
        assert_eq!(said["skipped"], json!([4]));
        assert_eq!(said["panel"]["link"], format!("https://{NAME}/"));
        assert_eq!(said["here"], Value::Null);
        assert_eq!(said["sees"], true);
        assert!(!said.to_string().contains("login.example"));
        says(tunnel::Seen::Approve {
            account: "ana".into(),
            needs: tunnel::Needs::Address,
        });
        let caddy = d.path().join("apps/caddy");
        std::fs::create_dir_all(&caddy).unwrap();
        std::fs::write(caddy.join("caddy.json"), "{}").unwrap();
        let said = b.send(&p, "/api/state", None).await.1["outside"].take();
        assert_eq!(said["needs"], "address");
        assert_eq!(said["sees"], false);
        assert!(said.get("internet").is_none());
    }

    #[tokio::test]
    async fn sessions_end_and_what_matters_needs_a_recent_one() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let mut b = Browser::new();
        b.add(&p, Some(&secret(&p.link().unwrap()))).await;
        let id = b.look(&p).await["devices"][0]["id"].clone();
        let remove = json!({ "id": id });
        let got = b.send(&p, "/api/device/remove", Some(remove.clone())).await;
        assert_eq!(got, (409, NO("last_device")));

        age(&p, RECENT);
        assert_eq!(b.look(&p).await["recent"], false);
        assert_eq!(b.add(&p, None).await, (403, NO("again")));
        for (path, body) in [
            ("/api/codes", json!({})),
            ("/api/device/link", json!({})),
            ("/api/password", json!({})),
            (player_entry::NUMBER, json!({"code": "123 456", "name": "Ana"})),
            ("/api/outside/link", json!({})),
            ("/api/outside/who", json!({ "what": "startover" })),
            ("/api/backup/key", json!({})),
            ("/api/device/remove", remove.clone()),
            ("/api/leave", json!({ "all": true })),
        ] {
            assert_eq!(b.send(&p, path, Some(body)).await, (403, NO("again")));
        }
        let outside = json!({ "do": "outside", "on": true });
        let got = b.send(&p, "/api/do", Some(outside)).await;
        assert_eq!(got, (403, NO("again")), "it opens a way in");
        for taken in [
            json!({ "do": "remove", "package": "photos" }),
            json!({ "do": "delete", "package": "photos", "items": ["photos"], "word": "DELETE" }),
        ] {
            let got = b.send(&p, "/api/do", Some(taken)).await;
            assert_eq!(got, (403, NO("again")), "it takes something away");
        }
        assert_eq!(b.enter(&p).await.0, 200);
        // Deleting is for ever: without the word, or of what is not a package, nothing is asked.
        for (package, word) in [("photos", "delete it"), ("/srv", "DELETE")] {
            let bad =
                json!({ "do": "delete", "package": package, "items": ["photos"], "word": word });
            assert_ne!(
                b.send(&p, "/api/do", Some(bad)).await.0,
                200,
                "{package} {word}"
            );
        }

        // Removing a device closes the sessions of the others.
        let mut second = Browser::new();
        let link = secret(&p.link().unwrap());
        assert_eq!(second.add(&p, Some(&link)).await.0, 200);
        assert_eq!(
            second.send(&p, "/api/device/remove", Some(remove)).await.0,
            200
        );
        assert_eq!(b.look(&p).await["entered"], false);
        assert_eq!(second.look(&p).await["entered"], true);

        age(&p, SESSION_LIFE);
        assert_eq!(second.look(&p).await["entered"], false);
        let old = secret(&p.link().unwrap());
        age(&p, LINK_LIFE);
        assert_eq!(b.add(&p, Some(&old)).await, (403, NO("link")));
    }

    #[tokio::test]
    async fn what_is_taken_out_of_a_copy_is_downloaded() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let mut b = Browser::new();
        b.add(&p, Some(&secret(&p.link().unwrap()))).await;
        let words = json!({ "text": "", "old": false });
        let (status, got) = b.send(&p, "/api/back/gone", Some(words)).await;
        assert_eq!((status, &got["found"]["at"]), (200, &Value::Null));

        let dir = d.path().join("back");
        fs::create_dir(&dir).unwrap();
        // More than one piece.
        let bytes: Vec<u8> = (0..700_000u32).map(|i| (i % 251) as u8).collect();
        fs::write(dir.join("file"), &bytes).unwrap();
        let what = json!({ "id": "5", "name": "año \"1\".svg", "size": bytes.len(), "copy": "c", "path": "files/a" });
        fs::write(dir.join("what.json"), what.to_string()).unwrap();
        let ask = |id: &str, cookie: &str| {
            let request = Request::builder()
                .uri(format!("/api/back/file/{id}"))
                .header("Host", NAME)
                .header("Cookie", format!("{COOKIE}={cookie}"));
            router(Arc::clone(&p)).oneshot(request.body(Body::empty()).unwrap())
        };
        let mine = b.cookie.clone().unwrap();
        assert_eq!(ask("5", "other").await.unwrap().status(), 401);
        assert_eq!(ask("6", &mine).await.unwrap().status(), 404);
        let answer = ask("5", &mine).await.unwrap();
        assert_eq!(answer.status(), 200);
        let head = |name: &str| answer.headers()[name].to_str().unwrap().to_owned();
        assert_eq!(head("content-type"), "application/octet-stream");
        assert_eq!(
            head("content-disposition"),
            "attachment; filename*=UTF-8''a%C3%B1o%20%221%22.svg"
        );
        assert!(to_bytes(answer.into_body(), usize::MAX).await.unwrap() == bytes);

        // It opens what is of others too.
        age(&p, RECENT);
        let words = json!({ "text": "", "old": false, "skip": 60 });
        let seen = b.send(&p, "/api/back/gone", Some(words.clone())).await;
        assert_eq!((seen.0, &seen.1["handed"]["id"]), (200, &json!("5")));
        age(&p, SEEING);
        assert_eq!(
            b.send(&p, "/api/back/gone", Some(words)).await,
            (403, NO("again"))
        );
        let one = json!({ "copy": "a", "path": "files/a", "folder": false });
        assert_eq!(
            b.send(&p, "/api/back/hand", Some(one)).await,
            (403, NO("again"))
        );
        assert_eq!(b.enter(&p).await.0, 200);
        let bad = json!({ "copy": "a", "path": "../secrets/a", "folder": false });
        assert_eq!(b.send(&p, "/api/back/hand", Some(bad)).await.0, 500);
    }

    #[tokio::test]
    async fn without_a_session_nothing_is_said_or_done() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let mut b = Browser::new();
        b.add(&p, Some(&secret(&p.link().unwrap()))).await;
        let mut stranger = Browser::new();
        stranger.cookie = Some("made-up".into());
        assert_eq!(
            stranger.look(&p).await,
            json!({ "entered": false, "ready": true })
        );
        let id = Uuid::new_v4();
        for (path, body) in [
            ("/api/device/start", json!({ "name": "x" })),
            ("/api/device/remove", json!({ "id": id })),
            ("/api/device/link", json!({})),
            ("/api/codes", json!({})),
            ("/api/leave", json!({ "all": true })),
            ("/api/do", json!({ "do": "repair" })),
            ("/api/password", json!({})),
            ("/api/outside/link", json!({})),
            ("/api/notices/key", json!({})),
            ("/api/notices/off", json!({ "id": "x" })),
            ("/api/outside/visits", json!({})),
            ("/api/back/look", json!({})),
            ("/api/back/gone", json!({ "text": "", "old": false })),
            (
                "/api/back/hand",
                json!({ "copy": "a", "path": "files/a", "folder": false }),
            ),
            ("/api/outside/again", json!({})),
            ("/api/outside/skip", json!({ "step": 4, "skip": true })),
            ("/api/outside/who", json!({ "what": "startover" })),
            ("/api/backup/key", json!({})),
            ("/api/backup/photos/stop", json!({})),
            ("/api/video/look", json!({ "url": "https://example.org/" })),
            (
                "/api/video/get",
                json!({ "url": "https://example.org/", "sound": false }),
            ),
            ("/api/video/stop", json!({})),
        ] {
            let got = stranger.send(&p, path, Some(body)).await;
            assert_eq!(got, (401, NO("enter")), "{path}");
        }
        assert_eq!(
            stranger.send(&p, "/api/state", None).await,
            (401, NO("enter"))
        );
        assert_eq!(
            stranger.send(&p, "/api/others", None).await,
            (401, NO("enter"))
        );
        for path in ["/api/video", "/api/video/file"] {
            assert_eq!(stranger.send(&p, path, None).await.0, 401, "{path}");
        }
        // What Odiseus did not make is only seen: there is no order for it (not-managed, R3).
        assert_eq!(b.send(&p, "/api/others", Some(json!({}))).await.0, 405);
        // The orders of the root's socket are not here.
        for path in ["/v1/jobs", "/v1/health", "/v1/panel/link"] {
            assert_eq!(b.send(&p, path, None).await.0, 404, "{path}");
            assert_eq!(b.send(&p, path, Some(json!({}))).await.0, 404, "{path}");
        }

        // With the session of the owner, but from another page.
        for origin in [
            format!("https://sonarr.{NAME}"),
            format!("http://{NAME}"),
            format!("https://{NAME}.example.org"),
            "null".into(),
        ] {
            b.origin = origin;
            assert_eq!(b.send(&p, "/api/codes", Some(json!({}))).await.0, 403);
        }
        assert_eq!(b.look(&p).await["codes"], CODES);
    }

    #[tokio::test]
    async fn only_answers_to_its_name_and_no_page_can_hold_it() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let ask = async |host: &str, path: &str| {
            let r = Request::builder().uri(path).header("Host", host);
            router(Arc::clone(&p))
                .oneshot(r.body(Body::empty()).unwrap())
                .await
                .unwrap()
        };
        for path in [
            "/",
            "/app.js",
            "/shell.js",
            "/look.js",
            "/kinds.js",
            "/ship.js",
            "/sea.js",
            "/files.js",
            "/photos.js",
            "/away.js",
            "/scenes.js",
            "/send.js",
            "/words.js",
            "/host-grotesk.woff2",
            "/jetbrains-mono.woff2",
            "/app.css",
            "/icon.svg",
            "/api/look",
            "/no",
        ] {
            let r = ask(NAME, path).await;
            let policy = r.headers()["content-security-policy"].to_str().unwrap();
            assert!(policy.contains("frame-ancestors 'none'"), "{path}");
            assert!(!policy.contains("unsafe"), "{path}");
            assert_eq!(r.headers()["cache-control"], "no-store");
        }
        assert_eq!(ask("evil.example.org", "/").await.status(), 421);
        names::forget(d.path()).unwrap();
        assert_eq!(ask(NAME, "/").await.status(), 503);
        assert!(p.link().unwrap_err().contains("name set"));
    }

    #[tokio::test]
    async fn player_entry_checks_the_origin_and_tunnel_before_the_ticket() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let player = "jellyfin.h.duckdns.org";
        let entry = crate::compose::PLAYER_ENTRY;
        let ask = async |method, path, host, origin, tunnel| {
            let mut r = Request::builder()
                .method(method)
                .uri(path)
                .header(header::HOST, host)
                .header(header::ORIGIN, origin);
            if tunnel {
                r = r.header(DEVICE, "unknown");
            }
            let body = if path == entry {
                "0123456789ABCDEFGHJKMNPQRSTVWXYZ"
            } else {
                "{}"
            };
            router(Arc::clone(&p))
                .oneshot(r.body(Body::from(body)).unwrap())
                .await
                .unwrap()
        };
        let r = ask(Method::GET, entry, player, "null", false).await;
        assert_eq!(r.status(), 200);
        assert_eq!(r.headers()[header::CACHE_CONTROL], "no-store");
        assert_eq!(r.headers()[header::REFERRER_POLICY], "no-referrer");
        let policy = r.headers()[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap();
        assert!(policy.contains("script-src 'sha256-"));
        assert!(policy.contains("frame-ancestors 'none'"));
        assert_eq!(
            ask(Method::GET, entry, NAME, "null", false).await.status(),
            421
        );

        let origin = "https://jellyfin.h.duckdns.org";
        for (origin, tunnel) in [
            ("https://h.duckdns.org", false),
            (origin, true),
            (origin, false),
        ] {
            let r = ask(Method::POST, entry, player, origin, tunnel).await;
            assert_eq!(r.status(), 403);
            assert!(to_bytes(r.into_body(), 1024).await.unwrap().is_empty());
        }
        let issue = player_entry::ISSUE;
        let origin = "https://h.duckdns.org";
        assert_eq!(
            ask(Method::POST, issue, NAME, origin, true).await.status(),
            403
        );
        assert_eq!(
            ask(Method::POST, issue, NAME, origin, false).await.status(),
            401
        );
        for method in [Method::GET, Method::POST] {
            let path = player_entry::NUMBER;
            assert_eq!(
                ask(method.clone(), path, NAME, origin, true).await.status(),
                403
            );
            assert_eq!(ask(method, path, NAME, origin, false).await.status(), 401);
        }
    }

    #[tokio::test]
    async fn the_files_are_only_for_who_is_in() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let id = Uuid::new_v4();
        let all = [
            "folder/top".to_owned(),
            format!("folder/{id}"),
            format!("see/{id}"),
            format!("get/{id}"),
            "bin".to_owned(),
        ];
        let some = || Some(json!({"folder": "top", "ids": [id]}));
        let zip = format!("/api/files/zip/{id}");
        let mut b = Browser::new();
        for what in &all {
            let got = b.send(&p, &format!("/api/files/{what}"), None).await;
            assert_eq!(got, (401, NO("enter")), "{what}");
        }
        assert_eq!(b.send(&p, &zip, None).await, (401, NO("enter")));
        let got = b.send(&p, "/api/files/zip", some()).await;
        assert_eq!(got, (401, NO("enter")));
        let doing = [
            ("make", json!({"folder": "top", "name": "a"})),
            ("put", json!({"id": id, "name": "a"})),
            (
                "have",
                json!({"folder": "top", "name": "a", "size": 1, "sum": "0".repeat(40)}),
            ),
            ("delete", json!({ "id": id })),
            ("restore", json!({ "id": id })),
            ("search", json!({"text": "a"})),
            ("bring", json!({ "id": id })),
            ("add/top", json!({})),
        ];
        for (what, body) in &doing {
            let path = format!("/api/files/{what}");
            let got = b.send(&p, &path, Some(body.clone()));
            assert_eq!(got.await, (401, NO("enter")), "{what}");
        }
        b.add(&p, Some(&secret(&p.link().unwrap()))).await;
        assert_eq!(b.send(&p, &zip, None).await.0, 404, "nobody chose it");
        for what in &all {
            let (status, _) = b.send(&p, &format!("/api/files/{what}"), None).await;
            assert!(status >= 500, "there is no such app here: {what}");
        }
        assert!(b.send(&p, "/api/files/zip", some()).await.0 >= 500);
        for (what, body) in &doing {
            let path = format!("/api/files/{what}");
            let got = b.send(&p, &path, Some(body.clone()));
            let status = got.await.0;
            // One that is sent without saying its name is not taken.
            assert!(
                status >= 500
                    || *what == "add/top" && status == 400
                    || *what == "bring" && status == 404,
                "{what}"
            );
        }
        for other in ["/api/files/users", "/api/files/get/a/b"] {
            assert_eq!(b.send(&p, other, None).await.0, 404, "{other}");
        }
    }

    #[test]
    fn the_nights_are_the_backups_that_are_there() {
        let d = tempfile::tempdir().unwrap();
        let mut plan = saving::Plan::default();
        assert!(nights(&plan).is_empty());
        for at in 1..=9 {
            let file = d.path().join(format!("{at}.age"));
            fs::write(&file, "x").unwrap();
            let (size, clean) = (at * 10, at != 9);
            plan.made.push(saving::Made {
                file,
                at,
                size,
                clean,
            });
        }
        fs::remove_file(d.path().join("8.age")).unwrap();
        let all = nights(&plan);
        assert_eq!(all[0], json!({"at": 9, "size": 90, "clean": false}));
        let when: Vec<_> = all.iter().filter_map(|n| n["at"].as_u64()).collect();
        assert_eq!(when, [9, 7, 6, 5, 4, 3, 2]);
        // Its disk is away.
        fs::remove_dir_all(d.path()).unwrap();
        assert!(nights(&plan).is_empty());
    }

    #[test]
    fn a_file_that_comes_says_what_it_is() {
        let of = |all: &[(&'static str, &str)]| {
            let mut h = HeaderMap::new();
            for (name, value) in all {
                h.insert(*name, HeaderValue::from_str(value).unwrap());
            }
            new_file(&h, "top".into())
        };
        let (name, size) = (
            ("x-name", "a%20%22%C3%B1%22%2B.txt"),
            ("content-length", "0"),
        );
        let one = of(&[name, size]).unwrap();
        assert_eq!((one.name.as_str(), one.size), ("a \"ñ\"+.txt", 0));
        assert!(one.sum.is_none() && one.changed.is_none());
        let sum = "ab".repeat(20);
        let one = of(&[name, size, ("x-sum", &sum), ("x-changed", "1600000000")]).unwrap();
        assert_eq!((one.sum, one.changed), (Some(sum), Some(1_600_000_000)));
        assert!(of(&[name]).is_none() && of(&[size]).is_none());
        assert!(of(&[name, size, ("x-sum", "abc")]).is_none());
        for when in ["-1", "now", "253402300800"] {
            let one = of(&[name, size, ("x-changed", when)]).unwrap();
            assert_eq!(one.changed, None, "{when}");
        }
    }

    #[tokio::test]
    async fn the_photos_are_only_for_who_is_in() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let id = Uuid::new_v4();
        let all = [
            "months".to_owned(),
            "month/2026-12".to_owned(),
            format!("small/{id}"),
            format!("large/{id}"),
            format!("video/{id}"),
            format!("original/{id}"),
            format!("about/{id}"),
            "bin/months".to_owned(),
            "bin/month/2026-12".to_owned(),
            "months?only=videos".to_owned(),
            "month/2026-12?only=favorites".to_owned(),
        ];
        let mut b = Browser::new();
        for what in &all {
            let got = b.send(&p, &format!("/api/photos/{what}"), None).await;
            assert_eq!(got, (401, NO("enter")), "{what}");
        }
        for what in ["have", "add"] {
            let some = Some(json!({"sums": [], "size": 1}));
            let got = b.send(&p, &format!("/api/photos/{what}"), some).await;
            assert_eq!(got, (401, NO("enter")), "{what}");
        }
        for what in ["delete", "restore", "zip", "favorite"] {
            let some = Some(json!({"ids": [id], "on": true}));
            let got = b.send(&p, &format!("/api/photos/{what}"), some).await;
            assert_eq!(got, (401, NO("enter")), "{what}");
        }
        let zip = format!("/api/photos/zip/{id}");
        assert_eq!(b.send(&p, &zip, None).await, (401, NO("enter")));
        b.add(&p, Some(&secret(&p.link().unwrap()))).await;
        assert_eq!(b.send(&p, &zip, None).await.0, 404, "nobody chose it");
        for what in ["delete", "restore", "favorite"] {
            let some = Some(json!({"ids": [id], "on": true}));
            let (status, _) = b.send(&p, &format!("/api/photos/{what}"), some).await;
            assert!(status >= 500, "there is no such app here: {what}");
        }
        for what in &all {
            let (status, _) = b.send(&p, &format!("/api/photos/{what}"), None).await;
            assert!(status >= 500, "there is no such app here: {what}");
        }
        let odd = b.send(&p, "/api/photos/months?only=hidden", None).await;
        assert_eq!(odd.0, 400);
        let other = b.send(&p, "/api/photos/users/me", None).await;
        assert_eq!(other.0, 404);
    }

    #[test]
    fn two_uploads_do_not_share_the_same_room() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        fs::create_dir_all(d.path().join("data")).unwrap();
        let first = p.hold(1).ok().unwrap();
        assert!(p.hold(u64::MAX).is_err());
        assert_eq!(*p.held.lock().unwrap(), 1, "what is refused holds nothing");
        drop(first);
        assert_eq!(*p.held.lock().unwrap(), 0);
    }

    #[tokio::test]
    async fn only_the_files_of_the_panel_travel_compressed() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let ask = async |path: &str, takes: Option<&str>| {
            let mut r = Request::get(path).header("Host", NAME);
            if let Some(takes) = takes {
                r = r.header("Accept-Encoding", takes);
            }
            let r = r.body(Body::empty()).unwrap();
            let r = router(Arc::clone(&p)).oneshot(r).await.unwrap();
            let how = r.headers().get(header::CONTENT_ENCODING).cloned();
            let all = to_bytes(r.into_body(), usize::MAX).await.unwrap();
            (how, all)
        };
        let whole = lean(include_str!("panel/app.js")).into_bytes();
        let whole = whole.as_slice();
        for takes in ["gzip", "br, GZIP;q=0.5", "deflate, gzip, zstd"] {
            let (how, all) = ask("/app.js", Some(takes)).await;
            assert_eq!(how.unwrap(), "gzip", "{takes}");
            assert!(all.len() < whole.len() / 2);
            let mut back = Vec::new();
            let mut from = flate2::read::GzDecoder::new(&all[..]);
            std::io::Read::read_to_end(&mut from, &mut back).unwrap();
            assert!(back == whole);
        }
        for takes in [None, Some("br"), Some("gzip;q=0"), Some("gzip; Q=0.0")] {
            let (how, all) = ask("/app.js", takes).await;
            assert!(how.is_none() && all == whole, "{takes:?}");
        }
        for path in [
            "/api/look",
            "/api/state",
            "/icon-180.png",
            "/host-grotesk.woff2",
        ] {
            assert!(ask(path, Some("gzip")).await.0.is_none(), "{path}");
        }
    }

    #[test]
    fn the_page_is_light_and_writes_nothing_as_page_code() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/panel");
        let mut all = 0;
        for file in fs::read_dir(folder).unwrap() {
            let file = file.unwrap();
            let name = file.file_name().into_string().unwrap();
            if name.ends_with(".txt") {
                continue; // The license, which is not served.
            }
            // As it travels: a letter or a picture is small already and goes as it is.
            let whole = fs::read(file.path()).unwrap();
            let code = name.ends_with(".js") || name.ends_with(".css");
            all += if name.ends_with(".woff2") || name.ends_with(".png") {
                whole.len()
            } else if code {
                squeezed(lean(std::str::from_utf8(&whole).unwrap()).as_bytes()).len()
            } else {
                squeezed(&whole).len()
            };
            if name.ends_with(".js") {
                let code = fs::read_to_string(file.path()).unwrap();
                for bad in [
                    "innerHTML",
                    "outerHTML",
                    "insertAdjacentHTML",
                    "document.write",
                    "eval(",
                ] {
                    assert!(!code.contains(bad), "{name}: {bad}");
                }
                // An app opens in another tab, so nobody loses the panel.
                for (at, _) in code.match_indices("apps.get(") {
                    let (before, after) = code.split_at(at);
                    if before.ends_with("href: ") || before.ends_with("href: k.") {
                        let tag = after.split('}').next().unwrap();
                        assert!(tag.contains(r#"target: "_blank""#), "{name}: {tag}");
                    }
                }
                // A text over several lines would lose its spaces in `lean`.
                for line in lean(&code).lines() {
                    assert!(line.matches('`').count() % 2 == 0, "{name}: {line}");
                }
            }
        }
        assert!(all < 230 * 1024, "{all}");
    }

    /// Nobody has to know an app to understand the panel (docs/specs/plain-names.md).
    #[test]
    fn the_words_name_an_app_only_where_one_has_to_look_for_it() {
        let words = include_str!("panel/words.js");
        // In a shop, and the engine that is installed with the apps.
        let fine = [
            "store it is called Immich.",
            "tienda se llama Immich.",
            "store it is called OpenCloud.",
            "tienda se llama OpenCloud.",
            "It is called OpenCloud.",
            "Se llama OpenCloud.",
            "Docker, the program",
            "Docker, el programa",
        ];
        let rest = fine.iter().fold(words.to_owned(), |w, f| {
            assert!(w.contains(f), "not needed any more: {f}");
            w.replace(f, "")
        });
        for name in [
            "Immich",
            "OpenCloud",
            "Jellyfin",
            "Seerr",
            "Radarr",
            "Sonarr",
            "Prowlarr",
            "qBittorrent",
            "Bazarr",
            "Caddy",
            "Docker",
            "Valkey",
            "PostgreSQL",
        ] {
            let line = rest.lines().position(|l| l.contains(name));
            assert_eq!(line, None, "{name}, in the line after this one");
        }
    }

    #[tokio::test]
    async fn another_name_starts_again_and_memory_does_not_grow() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let mut b = Browser::new();
        b.add(&p, Some(&secret(&p.link().unwrap()))).await;
        for _ in 0..REMEMBERED + 5 {
            b.send(&p, "/api/enter/start", Some(json!({}))).await;
        }
        assert_eq!(p.live().waiting.len(), REMEMBERED);
        // The administrator's own question is still there after that many strangers.
        let ask = json!({ "name": "Tablet" });
        let (_, q) = b.send(&p, "/api/device/start", Some(ask)).await;
        for _ in 0..REMEMBERED + 5 {
            Browser::new()
                .send(&p, "/api/enter/start", Some(json!({})))
                .await;
        }
        let waits = |w: &Waiting| json!(w.id) == q["id"];
        assert!(p.live().waiting.iter().any(waits));
        assert!(p.read("other.duckdns.org").unwrap().devices.is_empty());
        assert_eq!(p.read(NAME).unwrap().devices.len(), 1);
    }

    #[tokio::test]
    async fn a_new_name_puts_everybody_out() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let mut b = Browser::new();
        b.add(&p, Some(&secret(&p.link().unwrap()))).await;
        p.link().unwrap();
        let token = b.cookie.as_deref();
        let seen =
            |name: &str| p.look(name, token, false, Instant::now()).unwrap()["entered"] == true;
        assert!(seen(NAME));
        assert!(!seen("other.duckdns.org"));
        assert!(!seen(NAME), "it does not come back with the name");
        assert!(p.live().link.is_none());
    }

    #[tokio::test]
    async fn a_device_is_added_only_by_the_session_that_asked() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let mut b = Browser::new();
        b.add(&p, Some(&secret(&p.link().unwrap()))).await;
        let mut phone = Browser::new();
        phone.add(&p, Some(&secret(&p.link().unwrap()))).await;
        let ask = json!({ "name": "x" });
        let (_, q) = b.send(&p, "/api/device/start", Some(ask)).await;
        let question = serde_json::from_value(q["question"].clone()).unwrap();
        let origin = Url::parse(&b.origin).unwrap();
        let answer = SoftPasskey::new(true);
        let answer = WebauthnAuthenticator::do_registration(&mut { answer }, origin, question);
        let body = json!({ "id": q["id"], "answer": answer.unwrap() });
        let got = phone.send(&p, "/api/device/finish", Some(body)).await;
        assert_eq!(got, (401, NO("enter")));
    }

    #[tokio::test]
    async fn a_passkey_that_counts_backwards_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let mut b = Browser::new();
        b.add(&p, Some(&secret(&p.link().unwrap()))).await;
        assert_eq!(b.enter(&p).await.0, 200);
        // As if its copy had been used many times.
        let mut saved = p.read(NAME).unwrap();
        saved.devices[0].count = 1000;
        p.save(&saved).unwrap();
        assert_eq!(b.enter(&p).await, (403, NO("device")));
    }

    /// A job that ended, as its own process leaves it.
    fn job(d: &std::path::Path, id: u64, order: &str, code: i32, ended: u64, output: &str) {
        let dir = d.join("jobs").join(id.to_string());
        fs::create_dir_all(&dir).unwrap();
        let begun = format!(r#"{{"order":{order},"started":{ended}}}"#);
        fs::write(dir.join("job.json"), begun).unwrap();
        let end = format!(r#"{{"code":{code},"ended":{ended}}}"#);
        fs::write(dir.join("result.json"), end).unwrap();
        fs::write(dir.join("output"), output).unwrap();
    }

    #[tokio::test]
    async fn says_how_the_server_is_and_when_to_look_again() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let mut b = Browser::new();
        b.add(&p, Some(&secret(&p.link().unwrap()))).await;
        let state = async |b: &mut Browser| b.send(&p, "/api/state", None).await.1;
        let s = state(&mut b).await;
        assert_eq!((&s["old"], &s["report"]), (&json!(true), &Value::Null));

        let look = r#"{"do":"doctor"}"#;
        job(d.path(), 1, look, 0, now(), "NOTE: x\n{\"problems\":1}\n");
        let s = state(&mut b).await;
        assert_eq!(
            (&s["old"], &s["report"]["problems"]),
            (&json!(false), &json!(1))
        );
        // Something was done after that look.
        let said = "[3/52] sonarr: container\nStopped\n";
        job(d.path(), 2, r#"{"do":"repair"}"#, 1, now(), said);
        let s = state(&mut b).await;
        assert_eq!((&s["old"], &s["busy"]), (&json!(true), &json!(false)));
        assert_eq!(s["work"]["state"], "failed");
        assert_eq!(
            s["work"]["step"],
            json!({ "at": 3, "of": 52, "about": "sonarr" })
        );
        // A look that fails is said, and not repeated at once. The last good one stays.
        job(d.path(), 3, look, 1, now(), "busy\n");
        let s = state(&mut b).await;
        assert_eq!(
            (&s["old"], &s["look_failed"]),
            (&json!(false), &json!("busy\n"))
        );
        assert_eq!(s["report"]["problems"], 1);
        job(d.path(), 3, look, 0, now() - LOOK_LIFE - 1, "{}");
        assert_eq!(state(&mut b).await["old"], true);
        let _held = crate::lock::acquire(&d.path().join("large.lock")).unwrap();
        assert_eq!(state(&mut b).await["old"], false, "the photos are copied");
    }

    #[tokio::test]
    async fn only_what_is_on_the_list_can_be_asked_for() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let mut b = Browser::new();
        b.add(&p, Some(&secret(&p.link().unwrap()))).await;
        for bad in [
            json!({ "do": "backup", "folder": "/tmp" }),
            json!({ "do": "doctor" }),
            json!({ "do": "repair", "package": "/tmp/x" }),
            json!({ "do": "restart" }),
            json!({ "do": "install", "package": "photos", "disk": null, "data_root": "/" }),
        ] {
            let (status, _) = b.send(&p, "/api/do", Some(bad.clone())).await;
            assert_eq!(status, 422, "{bad}");
        }
        for odd in [
            json!({ "do": "install", "package": "/tmp/mine", "disk": null }),
            json!({ "do": "update", "package": "../x" }),
            json!({ "do": "plan", "package": "--yes", "disk": null }),
            json!({ "do": "restart", "app": "--help" }),
            json!({ "do": "prepare", "packages": [] }),
            json!({ "do": "prepare", "packages": ["files", "/tmp/mine"] }),
            json!({ "do": "prepare", "packages": vec!["files"; package::OFFICIAL.len() + 1] }),
            json!({ "do": "stop", "app": "../x" }),
            json!({ "do": "install", "package": "photos", "disk": "/etc" }),
        ] {
            assert_eq!(b.send(&p, "/api/do", Some(odd)).await.0, 500);
        }
        assert!(p.jobs.list().is_empty());
    }

    #[test]
    fn what_can_be_kept_together() {
        // As the stick says it: with 4 GB, the files and one of the other two.
        let small = choices_in(3900);
        assert!(small.contains(&vec!["multimedia", "files"]));
        assert!(small.contains(&vec!["photos", "files"]));
        assert!(!small.contains(&vec!["multimedia", "photos"]));
        assert!(!small.contains(&FIRST.to_vec()));
        assert_eq!(choices_in(7400).len(), 7);

        // Only while there are no apps: its name alone leaves a package without any.
        let d = tempfile::tempdir().unwrap();
        let (p, dir) = (panel(d.path()), d.path().join("package"));
        assert!(!p.choices().is_empty());
        crate::backup::save_package(&dir, package::EMPTY).unwrap();
        assert!(!p.choices().is_empty());
        crate::backup::save_package(&dir, package::official("files").unwrap()).unwrap();
        assert!(p.choices().is_empty());
        fs::write(dir.join("files.toml"), "?").unwrap();
        assert!(p.choices().is_empty());
    }

    #[tokio::test]
    async fn a_backup_is_not_brought_over_apps_nor_without_its_key() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let mut b = Browser::new();
        b.add(&p, Some(&secret(&p.link().unwrap()))).await;
        let (status, got) = b.send(&p, "/api/backup/found", Some(json!({}))).await;
        assert_eq!((status, got["found"].is_array()), (200, true));
        let path = "/api/backup/bring";
        let (key, _) = saving::new_key();
        let ask = |key: &str| json!({ "file": "/mnt/x/a.tar.age", "disk": null, "key": key });
        let (status, why) = b.send(&p, path, Some(ask("hello"))).await;
        assert_eq!((status, &why["error"]), (409, &json!("backup_key")));
        // A file that is not one of those found.
        assert_eq!(b.send(&p, path, Some(ask(&key))).await.0, 500);
        let photos = package::official("photos").unwrap();
        crate::backup::save_package(&d.path().join("package"), photos).unwrap();
        assert_eq!(b.send(&p, path, Some(ask("hello"))).await.0, 500);
        assert!(p.jobs.list().is_empty());
        assert!(!Path::new(crate::service::KEY).exists());
    }

    #[test]
    fn it_offers_what_is_not_there_and_updates_what_is() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        assert_eq!(p.offers(), package::OFFICIAL);
        let films = package::official("multimedia").unwrap();
        let films = package::check(films).unwrap();
        let dir = d.path().join("package");
        crate::backup::save_package(&dir, package::official("photos").unwrap()).unwrap();
        assert_eq!(
            p.offers(),
            ["multimedia", "files", "music", "audiobooks", "recipes"]
        );
        let there = installed::read(&dir).unwrap();
        let tight = p.tight_in(3900, &there);
        let films_need = json!({ "has": 4, "needs": 8, "with": true });
        assert_eq!(tight, BTreeMap::from([("multimedia", films_need)]));
        assert!(p.tight_in(7400, &there).is_empty());
        assert!(p.tight_in(3900, &[]).is_empty());
        assert_eq!(p.tight_in(1900, &[])["multimedia"]["needs"], 4);
        assert!(p.updates().is_empty());
        assert_eq!(package_of("immich"), "photos");
        assert_eq!(package_of("radarr"), films.name);
    }

    #[test]
    fn before_turning_an_app_off_the_apps_that_use_it_are_known() {
        let text = package::official("multimedia").unwrap();
        let package = package::check(text).unwrap();
        let users = users_in(&crate::plan::plan(&package));
        assert!(users["sonarr"].contains("seerr"), "{users:?}");
        assert!(users["qbittorrent"].contains("sonarr"), "{users:?}");
        assert!(!users.contains_key("host"));
        assert!(users.iter().all(|(app, by)| !by.contains(app)));
    }

    #[tokio::test]
    async fn a_backup_key_is_used_only_when_who_saw_it_has_it() {
        let d = tempfile::tempdir().unwrap();
        panel(d.path());
        // Instead of Odiseus, something that writes what it was asked.
        let (program, asked) = (d.path().join("program"), d.path().join("asked"));
        fs::write(
            &program,
            format!("#!/bin/sh\necho \"$@\" >> {}\n", asked.display()),
        )
        .unwrap();
        let mode = std::os::unix::fs::PermissionsExt::from_mode(0o700);
        fs::set_permissions(&program, mode).unwrap();
        let dir = d.path().join("jobs");
        let launch = {
            let dir = dir.clone();
            move |id| {
                let (dir, program) = (dir.clone(), program.clone());
                std::thread::spawn(move || crate::service::run_job(&dir, id, &program));
                Ok(())
            }
        };
        let jobs = Arc::new(Jobs::new(dir, Box::new(launch)));
        let p = Panel::new(d.path().join("panel.json"), d.path().to_owned(), jobs);
        let p = Arc::new(p);
        let mut b = Browser::new();
        b.add(&p, Some(&secret(&p.link().unwrap()))).await;
        assert_eq!(b.send(&p, "/api/backup/key", Some(json!({}))).await.0, 500);
        let package = p.state.join("package");
        fs::create_dir_all(&package).unwrap();
        fs::write(
            package.join("package.toml"),
            package::official("multimedia").unwrap(),
        )
        .unwrap();
        let (status, got) = b.send(&p, "/api/backup/key", Some(json!({}))).await;
        assert_eq!(status, 200);
        let key = got["key"].as_str().unwrap().to_owned();
        let keep = |end: &str| Some(json!({ "end": end }));
        let path = "/api/backup/key/keep";
        assert_eq!(b.send(&p, path, keep("000000")).await, (409, NO("key")));
        assert!(!asked.exists());
        let end = &key[key.len() - saving::PROOF..];
        assert_eq!(b.send(&p, path, keep(end)).await.0, 200);
        assert_eq!(b.send(&p, path, keep(end)).await, (409, NO("key")), "once");
        let said = fs::read_to_string(&asked).unwrap();
        assert!(said.starts_with("backup use-key age1"), "{said}");
        assert!(!said.contains(&key.to_lowercase()));
        let stop = "/api/backup/photos/stop";
        assert_eq!(b.send(&p, stop, Some(json!({}))).await.0, 200);
        assert!(
            fs::read_to_string(&asked)
                .unwrap()
                .ends_with("photos stop\n")
        );
        for place in ["/etc", "/srv/odiseus", "/mnt/nothing"] {
            let odd = json!({ "every": "day", "disk": place });
            assert_eq!(b.send(&p, "/api/backup/every", Some(odd)).await.0, 500);
        }
    }

    #[test]
    fn the_photos_are_told_only_if_there_are_any() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let mut plan = saving::Plan::default();
        assert_eq!(
            p.photos(&plan, crate::large::progress(d.path())),
            Value::Null
        );
        let text = package::official("multimedia").unwrap();
        crate::backup::save_package(&d.path().join("package"), text).unwrap();
        assert_eq!(
            p.photos(&plan, crate::large::progress(d.path())),
            Value::Null,
            "films can be downloaded again"
        );
        let more = "\n[[folder]]\nrole = \"photos\"\ndefault = \"photos\"\n";
        let text = format!("{text}{more}");
        crate::backup::save_package(&d.path().join("package"), &text).unwrap();
        plan.large.get_or_insert_default().owe(None, 1);
        let said = p.photos(&plan, crate::large::progress(d.path()));
        assert_eq!(
            (&said["last"], &said["running"]),
            (&Value::Null, &Value::Null)
        );
        assert!(said["problem"].is_string());
        let _held = crate::lock::acquire(&d.path().join("large.lock")).unwrap();
        let said = p.photos(&plan, crate::large::progress(d.path()));
        assert_eq!(said["running"]["total"], 0);
        assert_eq!(said["problem"], Value::Null, "it is being made");
        plan.large.get_or_insert_default().owe(None, now());
        let said = p.photos(&plan, None);
        assert_eq!(said["soon"], true);
        assert_eq!(said["problem"], Value::Null, "it is about to begin");
    }

    #[test]
    fn codes_can_be_copied_by_hand() {
        assert_eq!(tidy(" ab0-oIl "), "AB00".to_owned() + "11");
        assert_eq!(random(20).unwrap_or_default().len(), 20);
        assert_eq!(device_name("a\nb\u{1b}[31m "), "ab[31m");
        assert_eq!(device_name(""), "?");
    }

    /// A number that is not the right one.
    fn other_than(number: &str) -> String {
        format!("{:06}", (number.parse::<u32>().unwrap() + 1) % 1_000_000)
    }

    async fn write_number(p: &Arc<Panel>, b: &mut Browser, number: &str) -> (u16, Value) {
        b.send(p, "/api/enter/number", Some(json!({ "number": number })))
            .await
    }

    #[tokio::test]
    async fn the_right_number_adds_the_first_computer_once() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let (number, address) = p.number().unwrap();
        assert_eq!(address, format!("https://{NAME}"));
        assert_eq!(number.len(), 6);
        assert!(number.bytes().all(|b| b.is_ascii_digit()));
        assert_eq!(p.number_state(&number), Ok(NumberState::Alive));

        let mut b = Browser::new();
        // As a person writes it, in two groups.
        let written = format!("{} {}", &number[..3], &number[3..]);
        let (status, got) = write_number(&p, &mut b, &written).await;
        assert_eq!(status, 200, "{got}");
        assert_eq!(p.number_state(&number), Ok(NumberState::Used));
        // Not for another one, not even for the same browser again.
        for who in [&mut b, &mut Browser::new()] {
            assert_eq!(write_number(&p, who, &number).await, (403, NO("number")));
        }
        let link = got["link"].as_str().unwrap().to_owned();
        let (status, got) = b.add(&p, Some(&link)).await;
        assert_eq!(status, 200, "{got}");
        // The number came from the server.
        assert_eq!(got["codes"].as_array().unwrap().len(), CODES);
        assert_eq!(b.look(&p).await["entered"], true);
    }

    #[tokio::test]
    async fn five_wrong_numbers_from_anybody_cancel_it() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let (number, _) = p.number().unwrap();
        let wrong = other_than(&number);
        // What cannot be a number does not count.
        for not in ["", "12345", "1234567", "abcdef", &"1".repeat(100)] {
            write_number(&p, &mut Browser::new(), not).await;
        }
        let tries = (0..5).map(|_| {
            let (p, wrong) = (Arc::clone(&p), wrong.clone());
            tokio::spawn(async move { write_number(&p, &mut Browser::new(), &wrong).await })
        });
        for one in tries.collect::<Vec<_>>() {
            assert_eq!(one.await.unwrap(), (403, NO("number")));
        }
        assert_eq!(p.number_state(&number), Ok(NumberState::Cancelled));
        assert_eq!(
            write_number(&p, &mut Browser::new(), &number).await,
            (403, NO("number"))
        );
        // Another one is made when a person asks for it.
        let (number, _) = p.number().unwrap();
        assert_eq!(write_number(&p, &mut Browser::new(), &number).await.0, 200);
    }

    #[tokio::test]
    async fn four_wrong_numbers_leave_the_right_one_alive() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let (number, _) = p.number().unwrap();
        for _ in 0..4 {
            write_number(&p, &mut Browser::new(), &other_than(&number)).await;
        }
        assert_eq!(write_number(&p, &mut Browser::new(), &number).await.0, 200);
    }

    #[test]
    fn an_old_number_is_not_taken_and_the_link_keeps_the_time_left() {
        let mut live = Live::default();
        let began = Instant::now();
        live.domain = NAME.into();
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let number = Panel::new_number(&mut live, true, began).unwrap();
        *p.live() = live;
        let late = began + LINK_LIFE;
        assert_eq!(p.enter_number(NAME, &number, late), Err(No::Number));
        let soon = late - Duration::from_secs(1);
        assert!(p.enter_number(NAME, &number, soon).is_ok());
        let live = p.live();
        let link = live.link.as_ref().unwrap();
        assert_eq!((link.until, link.sudo), (began + LINK_LIFE, true));
    }

    #[tokio::test]
    async fn two_browsers_with_the_same_number_one_gets_in() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let (number, _) = p.number().unwrap();
        let both = [0, 1].map(|_| {
            let (p, number) = (Arc::clone(&p), number.clone());
            tokio::spawn(async move { write_number(&p, &mut Browser::new(), &number).await.0 })
        });
        let mut got = [0, 0];
        for (i, one) in both.into_iter().enumerate() {
            got[i] = one.await.unwrap();
        }
        got.sort();
        assert_eq!(got, [200, 403]);
    }

    #[tokio::test]
    async fn only_one_way_in_is_alive() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        // A number cancels the link before it.
        let link = secret(&p.link().unwrap());
        let (number, _) = p.number().unwrap();
        assert_eq!(Browser::new().add(&p, Some(&link)).await, (403, NO("link")));
        // A link cancels the number before it, and the link that a number gave.
        let (_, got) = write_number(&p, &mut Browser::new(), &number).await;
        let from_number = got["link"].as_str().unwrap().to_owned();
        let (number, _) = p.number().unwrap();
        assert_eq!(
            Browser::new().add(&p, Some(&from_number)).await,
            (403, NO("link"))
        );
        p.link().unwrap();
        assert_eq!(p.number_state(&number), Ok(NumberState::Gone));
        assert_eq!(
            write_number(&p, &mut Browser::new(), &number).await,
            (403, NO("number"))
        );
    }

    #[tokio::test]
    async fn a_number_from_the_panel_asks_for_the_passkey_and_gives_no_codes() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        assert_eq!(
            Browser::new()
                .send(&p, "/api/device/number", Some(json!({})))
                .await,
            (401, NO("enter"))
        );
        let mut first = Browser::new();
        let link = secret(&p.link().unwrap());
        assert_eq!(first.add(&p, Some(&link)).await.0, 200);
        let (status, got) = first.send(&p, "/api/device/number", Some(json!({}))).await;
        assert_eq!(status, 200, "{got}");
        let number = got["number"].as_str().unwrap().to_owned();
        let mut second = Browser::new();
        let (_, got) = write_number(&p, &mut second, &number).await;
        let link = got["link"].as_str().unwrap().to_owned();
        let (status, got) = second.add(&p, Some(&link)).await;
        assert_eq!(status, 200, "{got}");
        assert_eq!(got["codes"], Value::Null);
    }

    #[tokio::test]
    async fn a_number_is_only_taken_from_the_page_of_the_panel() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let (number, _) = p.number().unwrap();
        let mut neighbour = Browser::new();
        neighbour.origin = format!("https://sonarr.{NAME}");
        assert_eq!(write_number(&p, &mut neighbour, &number).await.0, 403);
        assert_eq!(p.number_state(&number), Ok(NumberState::Alive));
    }

    #[tokio::test]
    async fn closing_everything_or_removing_a_device_leaves_no_way_in() {
        let d = tempfile::tempdir().unwrap();
        let p = panel(d.path());
        let mut first = Browser::new();
        let link = secret(&p.link().unwrap());
        assert_eq!(first.add(&p, Some(&link)).await.0, 200);
        let mut second = Browser::new();
        let link = secret(&p.link().unwrap());
        assert_eq!(second.add(&p, Some(&link)).await.0, 200);
        let seen = second.look(&p).await;
        let other = seen["devices"][0]["id"].clone();

        let (number, _) = p.number().unwrap();
        let removed = json!({ "id": other });
        let got = second.send(&p, "/api/device/remove", Some(removed)).await;
        assert_eq!(got.0, 200, "{got:?}");
        assert_eq!(p.number_state(&number), Ok(NumberState::Gone));

        let (number, _) = p.number().unwrap();
        let all = json!({ "all": true });
        assert_eq!(second.send(&p, "/api/leave", Some(all)).await.0, 200);
        assert_eq!(
            write_number(&p, &mut Browser::new(), &number).await,
            (403, NO("number"))
        );
    }
}
