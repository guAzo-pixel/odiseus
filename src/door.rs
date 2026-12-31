//! Who comes in from outside home, and what each one opens (spec: docs/specs/who-enters.md).
//! Caddy asks here about each request that the tunnel brings.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::net::IpAddr;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::State;
use axum::extract::connect_info::{ConnectInfo, Connected};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::service::{now, write_json};
use crate::tunnel;

/// In the folder that Caddy sees.
pub const SOCKET: &str = "door.sock";
/// What Caddy says of each request.
pub const DEVICE: &str = "X-Odiseus-Device";
pub const APP: &str = "X-Odiseus-App";
/// Which devices got into the panel from outside.
const ENTERED: &str = "entered.json";
/// The steps of the assistant that the administrator left for later.
const SKIPPED: &str = "skipped.json";
/// When the last tunnel was closed.
const CLOSED: &str = "closed.json";
/// The panel, as an app. No app can have a name with `_`.
pub const PANEL: &str = "_panel";

/// The tunnel is asked again after this, without making anybody wait.
const ASK_AGAIN: Duration = Duration::from_secs(10);
/// What it said before this is not believed any more.
const FORGET: Duration = Duration::from_secs(20);
/// An unknown device cannot make us ask more often.
const PAUSE: Duration = Duration::from_secs(2);

/// Who has a device with a tag: nobody.
const TAGGED: &str = "tagged";

/// Requests with less time than this between them are one visit, in seconds.
const VISIT: u64 = 30 * 60;
const KEPT: u64 = 90 * 86400;
const MOST: usize = 1000;
/// How many the page shows.
const SHOWN: usize = 100;
/// So long can a visit wait to be written.
const WRITE: Duration = Duration::from_secs(60);

/// Everybody in the network of the tunnel.
#[derive(Debug, Default, PartialEq)]
struct Net {
    /// Which network it is, and whose.
    name: String,
    owner: String,
    /// The login of each person, by their number.
    people: BTreeMap<String, String>,
    devices: Vec<Device>,
}

#[derive(Debug, PartialEq)]
struct Device {
    id: String,
    name: String,
    system: String,
    person: String,
    addresses: Vec<IpAddr>,
    online: bool,
    seen: Option<i64>,
}

fn net(status: &Value) -> Option<Net> {
    let me = &status["Self"];
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    if status["BackendState"] != "Running" || !me["UserID"].is_number() {
        return None;
    }
    let owner = me["UserID"].to_string();
    let device = |p: &Value| Device {
        id: text(&p["ID"]),
        // As it is called on the website. A phone says that it is `localhost`.
        name: match p["DNSName"].as_str().and_then(|n| n.split('.').next()) {
            Some(name) if !name.is_empty() => name.to_owned(),
            _ => text(&p["HostName"]),
        },
        system: text(&p["OS"]),
        // One with a tag is of nobody, whoever added it.
        person: match p["Tags"].as_array().is_none_or(Vec::is_empty) {
            true => p["UserID"].to_string(),
            false => TAGGED.into(),
        },
        addresses: serde_json::from_value(p["TailscaleIPs"].clone()).unwrap_or_default(),
        online: p["Online"] == true,
        seen: p["LastSeen"]
            .as_str()
            .and_then(tunnel::seconds)
            .filter(|at| *at > 0),
    };
    let people = status["User"].as_object().into_iter().flatten();
    let peers = status["Peer"].as_object().into_iter().flatten();
    Some(Net {
        name: format!(
            "{owner} {}",
            text(&status["CurrentTailnet"]["MagicDNSSuffix"])
        ),
        owner,
        people: people
            .map(|(id, u)| (id.clone(), text(&u["LoginName"])))
            .collect(),
        devices: peers
            .map(|(_, p)| device(p))
            .filter(|d| !d.id.is_empty())
            .collect(),
    })
}

/// What the administrator chose.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Rules {
    /// The network where `people` was chosen: in another one these numbers are other people.
    net: String,
    /// The apps that each person opens.
    people: BTreeMap<String, BTreeSet<String>>,
    /// These stay whatever the network is called now, and also while they are not in it.
    blocked: BTreeSet<String>,
}

#[derive(Debug, PartialEq)]
enum Answer<'a> {
    Yes(&'a Device),
    No(&'a Device),
    /// It is not in the network, or what was chosen cannot be read.
    Unknown,
}

/// `rules`: None if they cannot be read. Then nobody enters: one of them may be blocked.
fn answer<'a>(net: &'a Net, rules: Option<&Rules>, address: IpAddr, app: &str) -> Answer<'a> {
    let device = net.devices.iter().find(|d| d.addresses.contains(&address));
    let (Some(device), Some(rules)) = (device, rules) else {
        return Answer::Unknown;
    };
    let blocked = rules.blocked.contains(&device.id);
    let apps = rules.people.get(&device.person);
    let apps = apps.filter(|_| rules.net == net.name);
    let may =
        device.person == net.owner || app != PANEL && apps.is_some_and(|apps| apps.contains(app));
    match may && !blocked {
        true => Answer::Yes(device),
        false => Answer::No(device),
    }
}

/// A device that used an app for a while, or could not (spec: docs/specs/visits.md).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Visit {
    device: String,
    /// As they were then: the device may be gone when somebody looks.
    name: String,
    person: String,
    app: String,
    from: u64,
    to: u64,
    refused: bool,
}

/// The oldest first.
#[derive(Default, Serialize, Deserialize)]
#[serde(transparent)]
struct Visits(VecDeque<Visit>);

impl Visits {
    fn add(&mut self, new: Visit) {
        let same =
            |v: &&mut Visit| v.device == new.device && v.app == new.app && v.refused == new.refused;
        // One in the future: the clock was wrong.
        let near = |v: &&mut Visit| v.to <= new.to && new.to - v.to < VISIT;
        match self.0.iter_mut().rev().find(same).filter(near) {
            Some(v) => v.to = new.to,
            None => {
                let oldest = new.to.saturating_sub(KEPT);
                let refused = new.refused;
                self.0.push_back(new);
                self.0.retain(|v| v.to >= oldest);
                // Each kind has its own places: nobody can hide a visit by insisting.
                let alike = |v: &&Visit| v.refused == refused;
                if self.0.iter().filter(alike).count() > MOST {
                    let first = self.0.iter().position(|v| v.refused == refused);
                    first.and_then(|i| self.0.remove(i));
                }
            }
        }
    }
}

/// Another tunnel has to prove itself again, also with the same devices.
pub fn forget_entered(folder: &std::path::Path) {
    for file in [ENTERED, SKIPPED] {
        if let Err(e) = fs::remove_file(folder.join(file))
            && e.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!("door: {e}");
        }
    }
    if let Err(e) = write_json(&folder.join(CLOSED), &now()) {
        eprintln!("door: {e}");
    }
}

#[derive(Default)]
struct Book {
    /// Once read.
    visits: Option<Visits>,
    /// Somebody will write it soon.
    soon: bool,
}

#[derive(Default)]
struct Known {
    net: Option<(Instant, Arc<Net>)>,
    asked: Option<Instant>,
    /// Once read, with the file it was. The inner None: it cannot be read.
    rules: Option<(Stamp, Option<Rules>)>,
}

/// Which file it is. It is written whole, as another one, also by a command (`forget_apps`).
type Stamp = Option<(u64, i64, i64)>;

fn stamp(file: &Path) -> Stamp {
    let meta = fs::metadata(file).ok()?;
    Some((meta.ino(), meta.mtime(), meta.mtime_nsec()))
}

/// Nobody opens `apps` any more from outside, until it is chosen again (spec: remove, R8).
pub fn forget_apps(file: &Path, apps: &[&str]) -> Result<(), String> {
    let mut rules: Rules = match fs::read(file) {
        Ok(text) => match serde_json::from_slice(&text) {
            Ok(rules) => rules,
            // What cannot be read opens nothing.
            Err(_) => return Ok(()),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("cannot read {}: {e}", file.display())),
    };
    let before = rules.clone();
    for theirs in rules.people.values_mut() {
        theirs.retain(|app| !apps.contains(&app.as_str()));
    }
    rules.people.retain(|_, theirs| !theirs.is_empty());
    match rules == before {
        true => Ok(()),
        false => write_json(file, &rules),
    }
}

type Ask = dyn Fn() -> Option<Value> + Send + Sync;

pub struct Door {
    file: PathBuf,
    known: Mutex<Known>,
    book: Mutex<Book>,
    /// Only one at a time writes who got into the panel.
    entering: Mutex<()>,
    /// Only one asks the tunnel at a time: it can take long.
    turn: Arc<tokio::sync::Mutex<()>>,
    /// Whoever changes the rules holds it, and not `known`, while the disk writes.
    changing: Mutex<()>,
    ask: Box<Ask>,
}

impl Door {
    pub fn new(file: PathBuf, ask: Box<Ask>) -> Self {
        Door {
            file,
            known: Mutex::default(),
            book: Mutex::default(),
            entering: Mutex::default(),
            turn: Arc::default(),
            changing: Mutex::default(),
            ask,
        }
    }

    fn known(&self) -> MutexGuard<'_, Known> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What was chosen. None: it cannot be read.
    fn rules(&self, known: &mut Known) -> Option<Rules> {
        let read = || match fs::read(&self.file) {
            Ok(text) => serde_json::from_slice(&text).ok(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Rules::default()),
            Err(_) => None,
        };
        let now = stamp(&self.file);
        match &known.rules {
            Some((then, rules)) if *then == now => rules.clone(),
            _ => {
                let rules = read();
                known.rules = Some((now, rules.clone()));
                rules
            }
        }
    }

    /// The tunnel has just said this.
    pub fn learn(&self, status: &Value) {
        let mut known = self.known();
        known.net = net(status).map(|n| (Instant::now(), Arc::new(n)));
    }

    fn last(&self) -> Option<(Instant, Arc<Net>)> {
        let net = self.known().net.clone();
        net.filter(|(at, _)| at.elapsed() < FORGET)
    }

    /// The network, and this address in it if it can be.
    async fn look_for(self: &Arc<Self>, address: IpAddr) -> Option<Arc<Net>> {
        let there = |n: &Net| n.devices.iter().any(|d| d.addresses.contains(&address));
        let last = || self.last().filter(|(_, n)| there(n));
        if let Some((at, net)) = last() {
            if at.elapsed() > ASK_AGAIN {
                let door = Arc::clone(self);
                tokio::spawn(async move {
                    if let Ok(turn) = Arc::clone(&door.turn).try_lock_owned() {
                        door.refresh(turn).await;
                    }
                });
            }
            return Some(net);
        }
        let turn = Arc::clone(&self.turn).lock_owned().await;
        if last().is_none() {
            self.refresh(turn).await;
        }
        self.last().map(|(_, net)| net)
    }

    /// The turn ends with the question, also if who asked for it has left.
    async fn refresh(self: &Arc<Self>, turn: tokio::sync::OwnedMutexGuard<()>) {
        let door = Arc::clone(self);
        let asked = tokio::task::spawn_blocking(move || {
            let _turn = turn;
            let asked = door.known().asked;
            if asked.is_none_or(|at| at.elapsed() >= PAUSE) {
                door.ask_now();
                door.known().asked = Some(Instant::now());
            }
        });
        let _ = asked.await;
    }

    /// It can take long.
    fn ask_now(&self) {
        if let Some(status) = (self.ask)() {
            self.learn(&status);
        }
    }

    /// For the panel: who there is and what they open. Null: not known yet.
    pub fn list(&self) -> Value {
        let Some((_, net)) = self.last() else {
            return Value::Null;
        };
        let rules = self.rules(&mut self.known());
        let damaged = rules.is_none();
        let mut rules = rules.unwrap_or_default();
        if rules.net != net.name {
            rules.people.clear();
        }
        let entered = self.entered();
        // One in the future: the clock was wrong.
        let closed = Some(self.kept(CLOSED)).filter(|at: &u64| *at <= now());
        let closed = closed.unwrap_or_default();
        // The last time of each one: with any app, and with the page of the panel, got in or not.
        let (mut last, mut reached) = (BTreeMap::new(), BTreeMap::new());
        for v in &self.book().visits.get_or_insert_default().0 {
            let newer = |at: &mut u64| *at = v.to.max(*at);
            if !v.refused {
                newer(last.entry(v.device.clone()).or_default());
                // Through a tunnel that is closed proves nothing of this one.
                if v.app == PANEL && v.to > closed {
                    newer(reached.entry(v.device.clone()).or_default());
                }
            }
        }
        let mut people: Vec<Value> = Vec::new();
        let mut ids: Vec<&String> = net.devices.iter().map(|d| &d.person).collect();
        // The administrator goes first.
        ids.sort_by_key(|id| (**id != net.owner, net.people.get(*id), *id));
        ids.dedup();
        for id in ids {
            let mut devices: Vec<&Device> =
                net.devices.iter().filter(|d| d.person == *id).collect();
            devices.sort_by_key(|d| (&d.name, &d.id));
            // The tunnel may say who somebody is much later than that their device is here. Until
            // then they are called as it: without a name nobody would see that they wait.
            let known = net.people.get(id).filter(|login| !login.is_empty());
            let login = known.or(devices.first().map(|d| &d.name).filter(|_| *id != TAGGED));
            let devices: Vec<Value> = devices
                .iter()
                .map(|d| {
                    json!({ "id": d.id, "name": d.name, "system": d.system, "online": d.online,
                        "seen": d.seen, "blocked": rules.blocked.contains(&d.id),
                        "entered": entered.get(&d.id), "reached": reached.get(&d.id),
                        "last": last.get(&d.id) })
                })
                .collect();
            people.push(json!({
                "id": id, "login": login, "named": known.is_some(), "mine": *id == net.owner,
                "apps": rules.people.get(id).cloned().unwrap_or_default(), "devices": devices
            }));
        }
        json!({ "people": people, "damaged": damaged })
    }

    fn entered_file(&self) -> PathBuf {
        self.file.with_file_name(ENTERED)
    }

    /// When each device of the administrator first got into the panel through the tunnel. Read
    /// each time: closing the tunnel, which another process does, takes the file away. Without it
    /// the page only asks to try again.
    fn entered(&self) -> BTreeMap<String, u64> {
        self.kept(ENTERED)
    }

    /// What one of the files beside the rules says. Nothing, if it cannot be read.
    fn kept<T: serde::de::DeserializeOwned + Default>(&self, file: &str) -> T {
        let text = fs::read(self.file.with_file_name(file)).unwrap_or_default();
        serde_json::from_slice(&text).unwrap_or_default()
    }

    /// The steps of the assistant that were left for later.
    pub fn skipped(&self) -> BTreeSet<u8> {
        self.kept(SKIPPED)
    }

    /// False: that step cannot be left.
    pub fn skip(&self, step: u8, skip: bool) -> Result<bool, String> {
        if !(4..=6).contains(&step) {
            return Ok(false);
        }
        let _alone = self.entering.lock().unwrap_or_else(PoisonError::into_inner);
        let mut all = self.skipped();
        let changed = match skip {
            true => all.insert(step),
            false => all.remove(&step),
        };
        if changed {
            write_json(&self.file.with_file_name(SKIPPED), &all)?;
        }
        Ok(true)
    }

    /// Which device of the administrator comes from this address.
    pub fn whose(&self, address: IpAddr) -> Option<String> {
        let (_, net) = self.last()?;
        let mine = |d: &&Device| d.person == net.owner && d.addresses.contains(&address);
        net.devices.iter().find(mine).map(|d| d.id.clone())
    }

    /// Somebody with a session is in the panel, and the tunnel says that they come from here.
    pub fn enters(&self, address: IpAddr) {
        let Some((_, net)) = self.last() else {
            return;
        };
        let Some(device) = self.whose(address) else {
            return;
        };
        let _alone = self.entering.lock().unwrap_or_else(PoisonError::into_inner);
        let mut all = self.entered();
        if all.contains_key(&device) {
            return;
        }
        all.insert(device, now());
        all.retain(|id, _| net.devices.iter().any(|d| d.id == *id));
        if let Err(e) = write_json(&self.entered_file(), &all) {
            eprintln!("door: {e}");
        }
    }

    /// Changes what was chosen. `change` says if it can be done. `late`: what was known of the
    /// network is enough, however old.
    fn change(
        &self,
        late: bool,
        change: impl FnOnce(&mut Rules, &Net) -> bool,
    ) -> Result<bool, String> {
        let _alone = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        let before = self.known().net.clone();
        // Nobody asks while a person only reads the page.
        if self.last().is_none() {
            self.ask_now();
        }
        let net = self.last().or(before.filter(|_| late));
        let (_, net) = net.ok_or("the tunnel does not say who there is")?;
        let rules = self.rules(&mut self.known());
        let mut rules = rules.ok_or("what was chosen cannot be read")?;
        if rules.net != net.name {
            rules.net = net.name.clone();
            rules.people.clear();
        }
        if !change(&mut rules, &net) {
            return Ok(false);
        }
        write_json(&self.file, &rules)?;
        self.known().rules = Some((stamp(&self.file), Some(rules)));
        Ok(true)
    }

    /// Would this person open something that they do not open now? It can take long.
    pub fn gives(&self, person: &str, apps: &BTreeSet<String>) -> bool {
        // An old list may be of another network.
        if self.last().is_none() {
            self.ask_now();
        }
        let net = self.last().map(|(_, net)| net);
        let rules = self.rules(&mut self.known());
        let rules = rules.filter(|r| net.is_some_and(|n| n.name == r.net));
        let now = rules.as_ref().and_then(|r| r.people.get(person));
        !apps.is_subset(now.unwrap_or(&BTreeSet::new()))
    }

    /// False: there is no such person, or it is the administrator.
    pub fn choose(&self, person: &str, apps: BTreeSet<String>) -> Result<bool, String> {
        self.change(false, |rules, net| {
            if person == net.owner || !net.devices.iter().any(|d| d.person == person) {
                return false;
            }
            match apps.is_empty() {
                true => rules.people.remove(person),
                false => rules.people.insert(person.to_owned(), apps),
            };
            true
        })
    }

    /// False: there is no such device.
    pub fn block(&self, device: &str, blocked: bool) -> Result<bool, String> {
        self.change(blocked, |rules, net| {
            match blocked {
                true => rules.blocked.insert(device.to_owned()),
                false => rules.blocked.remove(device),
            };
            net.devices.iter().any(|d| d.id == device)
        })
    }

    /// Forgets what was chosen, also when it cannot be read.
    pub fn start_over(&self) -> Result<(), String> {
        let _alone = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        write_json(&self.file, &Rules::default())?;
        self.known().rules = None;
        Ok(())
    }

    fn book_file(&self) -> PathBuf {
        self.file.with_file_name("visits.json")
    }

    fn book(&self) -> MutexGuard<'_, Book> {
        let mut book = self.book.lock().unwrap_or_else(PoisonError::into_inner);
        book.visits.get_or_insert_with(|| {
            let file = self.book_file();
            let read = fs::read(&file).map_err(|e| (e.kind(), e.to_string()));
            let read = read.and_then(|text| {
                serde_json::from_slice(&text)
                    .map_err(|e| (std::io::ErrorKind::Other, e.to_string()))
            });
            read.unwrap_or_else(|(kind, e)| {
                if kind != std::io::ErrorKind::NotFound {
                    eprintln!("door: the visits cannot be read: {}: {e}", file.display());
                    // Not written over: somebody may want to look at it.
                    let _ = fs::rename(&file, file.with_extension("json.damaged"));
                }
                Visits::default()
            })
        });
        book
    }

    fn write_down(self: &Arc<Self>, net: &Net, device: &Device, app: &str, refused: bool) {
        let at = now();
        let mut book = self.book();
        book.visits.get_or_insert_default().add(Visit {
            device: device.id.clone(),
            name: device.name.clone(),
            person: net.people.get(&device.person).cloned().unwrap_or_default(),
            app: app.to_owned(),
            from: at,
            to: at,
            refused,
        });
        if std::mem::replace(&mut book.soon, true) {
            return;
        }
        let door = Arc::clone(self);
        tokio::spawn(async move {
            tokio::time::sleep(WRITE).await;
            let _ = tokio::task::spawn_blocking(move || door.save_visits()).await;
        });
    }

    fn save_visits(&self) {
        let text = {
            let mut book = self.book();
            book.soon = false;
            json!(book.visits)
        };
        if let Err(e) = write_json(&self.book_file(), &text) {
            eprintln!("door: {e}");
        }
    }

    /// The last ones that entered and the last ones that could not, the newest first.
    pub fn visits(&self) -> Value {
        let mut book = self.book();
        let all = &book.visits.get_or_insert_default().0;
        let oldest = now().saturating_sub(KEPT);
        let mut all: Vec<&Visit> = all.iter().filter(|v| v.to >= oldest).collect();
        all.sort_by_key(|v| std::cmp::Reverse(v.to));
        let mut left = [SHOWN; 2];
        all.retain(|v| {
            let left = &mut left[usize::from(v.refused)];
            let shown = *left > 0;
            *left = left.saturating_sub(1);
            shown
        });
        json!(all)
    }

    async fn ask(self: Arc<Self>, headers: HeaderMap) -> Response {
        let said = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
        let address = said(DEVICE).and_then(|a| a.parse().ok());
        let (Some(address), Some(app)) = (address, said(APP)) else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        let net = self.look_for(address).await;
        let rules = self.rules(&mut self.known());
        let device = match &net {
            None => None,
            Some(net) => match answer(net, rules.as_ref(), address, app) {
                Answer::Yes(device) => {
                    self.write_down(net, device, app, false);
                    return StatusCode::OK.into_response();
                }
                Answer::No(device) => {
                    self.write_down(net, device, app, true);
                    Some(device.name.as_str())
                }
                Answer::Unknown => None,
            },
        };
        let spanish = said("Accept-Language").is_some_and(|l| l.starts_with("es"));
        let kind = [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ];
        (StatusCode::FORBIDDEN, kind, page(device, spanish)).into_response()
    }
}

/// What who is refused sees.
fn page(device: Option<&str>, spanish: bool) -> String {
    let (lang, title, why, name) = match spanish {
        true => (
            "es",
            "Este dispositivo no puede abrir esto",
            "Pide a quien lleva este servidor que lo permita en su página de Odiseus, en «Fuera de casa».",
            "Nombre del dispositivo",
        ),
        false => (
            "en",
            "This device cannot open this",
            "Ask whoever runs this server to allow it in their Odiseus page, under \"Away from home\".",
            "Name of the device",
        ),
    };
    let device = device.map(|d| {
        // It is what the device says of itself.
        let clean = d
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        format!("<p>{name}: <b>{clean}</b></p>")
    });
    format!(
        "<!doctype html><html lang=\"{lang}\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>{title}</title><style>:root{{color-scheme:light dark}}body{{font:17px/1.5 system-ui,sans-serif;max-width:34rem;margin:15vh auto;padding:0 1.25rem}}h1{{font-size:1.5rem;line-height:1.25}}</style><h1>{title}</h1><p>{why}</p>{}</html>",
        device.unwrap_or_default()
    )
}

/// The user of whoever speaks on the socket.
#[derive(Debug, Clone, Copy)]
pub struct Caller(Option<u32>);

impl Connected<axum::serve::IncomingStream<'_, tokio::net::UnixListener>> for Caller {
    fn connect_info(stream: axum::serve::IncomingStream<'_, tokio::net::UnixListener>) -> Self {
        Caller(stream.io().peer_cred().ok().map(|c| c.uid()))
    }
}

/// `caddy`: the user that Caddy runs as. It is asked each time because an installation makes it.
pub fn guarded(door: Arc<Door>, caddy: fn() -> Option<u32>) -> Router {
    use axum::middleware::{Next, from_fn};
    let only = move |ConnectInfo(Caller(who)): ConnectInfo<Caller>,
                     request: axum::extract::Request,
                     next: Next| async move {
        match who.is_some() && who == caddy() {
            true => next.run(request).await,
            false => StatusCode::FORBIDDEN.into_response(),
        }
    };
    router(door).layer(from_fn(only))
}

pub fn router(door: Arc<Door>) -> Router {
    Router::new()
        .fallback(|State(door): State<Arc<Door>>, headers: HeaderMap| door.ask(headers))
        .with_state(door)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tower::ServiceExt;

    /// As version 1.106 answers, without what is not read.
    fn status() -> Value {
        let peer = |id: &str, user: i64, end: u8| {
            json!({"ID": id, "HostName": format!("<{id}>"), "OS": "iOS", "UserID": user,
                "TailscaleIPs": [format!("100.64.0.{end}"), format!("fd7a:115c:a1e0::{end}")],
                "Online": end == 2, "LastSeen": "0001-01-01T00:00:00Z"})
        };
        let mut tagged = peer("n4", 11, 4);
        tagged["Tags"] = json!(["tag:tv"]);
        json!({
            "BackendState": "Running",
            "CurrentTailnet": {"MagicDNSSuffix": "tail1.ts.net"},
            "Self": {"ID": "n1", "UserID": 11},
            "User": {"11": {"LoginName": "ana@example.com"}, "22": {"LoginName": "leo@example.com"}},
            "Peer": {"k2": peer("n2", 11, 2), "k3": peer("n3", 22, 3), "k4": tagged}
        })
    }

    fn apps(all: &[&str]) -> BTreeSet<String> {
        all.iter().map(|a| (*a).to_owned()).collect()
    }

    fn door(dir: &tempfile::TempDir) -> Arc<Door> {
        let file = dir.path().join("outside.json");
        Arc::new(Door::new(file, Box::new(|| Some(status()))))
    }

    async fn ask(door: &Arc<Door>, address: &str, app: &str) -> (u16, String) {
        let r = axum::http::Request::get("/")
            .header(DEVICE, address)
            .header(APP, app)
            .body(axum::body::Body::empty());
        let r = router(Arc::clone(door)).oneshot(r.unwrap()).await.unwrap();
        let status = r.status().as_u16();
        let body = axum::body::to_bytes(r.into_body(), 9999).await.unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn what_a_command_takes_away_is_not_opened_any_more() {
        let dir = tempfile::tempdir().unwrap();
        let d = door(&dir);
        let other = "100.64.0.3";
        forget_apps(&dir.path().join("outside.json"), &["immich"]).unwrap();
        assert!(!dir.path().join("outside.json").exists());
        assert!(d.choose("22", apps(&["immich", "jellyfin"])).unwrap());
        assert_eq!(ask(&d, other, "immich").await.0, 200);
        // Another process writes the file: the door that runs sees it.
        forget_apps(&dir.path().join("outside.json"), &["immich"]).unwrap();
        assert_eq!(ask(&d, other, "immich").await.0, 403);
        assert_eq!(ask(&d, other, "jellyfin").await.0, 200);
        forget_apps(&dir.path().join("outside.json"), &["jellyfin"]).unwrap();
        assert_eq!(ask(&d, other, "jellyfin").await.0, 403);
    }

    #[tokio::test]
    async fn each_one_opens_what_was_chosen() {
        let dir = tempfile::tempdir().unwrap();
        let d = door(&dir);
        let (mine, other, tagged) = ("100.64.0.2", "100.64.0.3", "100.64.0.4");
        // At first, only the administrator, by any of their addresses.
        for app in ["immich", PANEL] {
            assert_eq!(ask(&d, mine, app).await.0, 200);
            assert_eq!(ask(&d, "fd7a:115c:a1e0::2", app).await.0, 200);
            assert_eq!(ask(&d, tagged, app).await.0, 403);
            let (status, page) = ask(&d, other, app).await;
            assert_eq!(status, 403);
            assert!(page.contains("&lt;n3&gt;") && !page.contains("<n3>"));
        }
        for wrong in ["100.64.0.9", "192.168.1.5"] {
            assert_eq!(ask(&d, wrong, "immich").await.0, 403);
        }
        assert_eq!(ask(&d, "nobody", "immich").await.0, 400);

        assert!(d.gives("22", &apps(&["immich"])));
        assert!(d.choose("22", apps(&["immich", "jellyfin"])).unwrap());
        assert!(!d.gives("22", &apps(&["immich"])) && !d.gives("22", &apps(&[])));
        assert_eq!(ask(&d, other, "immich").await.0, 200);
        assert_eq!(ask(&d, other, "sonarr").await.0, 403);
        assert_eq!(ask(&d, other, PANEL).await.0, 403);
        // Neither who is not there nor the administrator, who always opens everything.
        assert!(!d.choose("33", apps(&["immich"])).unwrap());
        assert!(!d.choose("11", apps(&[])).unwrap());

        assert!(!d.block("n9", true).unwrap());
        for (device, address) in [("n2", mine), ("n3", other)] {
            assert!(d.block(device, true).unwrap());
            assert_eq!(ask(&d, address, "immich").await.0, 403);
            // Also after starting again.
            assert_eq!(ask(&door(&dir), address, "immich").await.0, 403);
            assert!(d.block(device, false).unwrap());
            assert_eq!(ask(&d, address, "immich").await.0, 200);
        }
        assert!(d.choose("22", apps(&[])).unwrap());
        assert_eq!(ask(&d, other, "immich").await.0, 403);
    }

    #[test]
    fn a_visit_goes_on_while_it_is_used() {
        let mut all = Visits::default();
        let mut add = |device: &str, app: &str, at: u64, refused| {
            all.add(Visit {
                device: device.into(),
                name: "phone".into(),
                person: "ana@example.com".into(),
                app: app.into(),
                from: at,
                to: at,
                refused,
            });
            let last = |v: &Visit| (v.from, v.to);
            (all.0.len(), all.0.back().map(last).unwrap())
        };
        let day = 86400;
        assert_eq!(add("n2", "immich", day, false), (1, (day, day)));
        assert_eq!(
            add("n2", "immich", day + 1700, false),
            (1, (day, day + 1700))
        );
        assert_eq!(
            add("n2", "immich", day + 3400, false),
            (1, (day, day + 3400))
        );
        // Another app, another device, refused, or later: another visit.
        assert_eq!(add("n2", "jellyfin", day + 3400, false).0, 2);
        assert_eq!(add("n3", "immich", day + 3400, false).0, 3);
        assert_eq!(add("n2", "immich", day + 3400, true).0, 4);
        assert_eq!(add("n2", "immich", day + 5200, false).0, 5);
        // The clock went back.
        assert_eq!(add("n2", "immich", day, false).0, 6);
        assert_eq!(add("n2", "immich", 92 * day, false).0, 1);
        for i in 0..1100 {
            add("n2", "immich", 92 * day + i * VISIT, false);
        }
        assert_eq!(add("n9", "immich", 92 * day, false).0, MOST);
        // Who is refused a lot hides nobody.
        for i in 0..1100 {
            add("n3", "immich", 92 * day + i * VISIT, true);
        }
        let entered = all.0.iter().filter(|v| !v.refused).count();
        assert_eq!((all.0.len(), entered), (2 * MOST, MOST));
    }

    #[tokio::test]
    async fn who_came_is_written_down() {
        let dir = tempfile::tempdir().unwrap();
        let d = door(&dir);
        for (address, app) in [
            ("100.64.0.2", "immich"),
            ("100.64.0.2", "immich"),
            ("100.64.0.3", PANEL),
        ] {
            ask(&d, address, app).await;
        }
        d.save_visits();
        let said = door(&dir).visits();
        assert_eq!(said, d.visits());
        let said: Vec<Visit> = serde_json::from_value(said).unwrap();
        assert_eq!(said.len(), 2);
        let of = |id: &str| said.iter().find(|v| v.device == id).unwrap();
        assert_eq!((of("n2").refused, of("n3").refused), (false, true));
        assert_eq!(of("n3").person, "leo@example.com");
        // Damaged: they are lost, but who may enter enters.
        fs::write(d.book_file(), "{").unwrap();
        let d = door(&dir);
        assert_eq!(d.visits(), json!([]));
        assert_eq!(ask(&d, "100.64.0.2", "immich").await.0, 200);
    }

    #[tokio::test]
    async fn only_caddy_speaks_to_it() {
        use std::os::unix::fs::MetadataExt;
        let dir = tempfile::tempdir().unwrap();
        let me = || Some(fs::metadata("/proc/self").unwrap().uid());
        for (caddy, status) in [
            (me as fn() -> Option<u32>, "200"),
            (|| None, "403"),
            (|| Some(4242), "403"),
        ] {
            let path = dir.path().join(format!("{status}-{:?}.sock", caddy()));
            let listener = tokio::net::UnixListener::bind(&path).unwrap();
            let app = guarded(door(&dir), caddy).into_make_service_with_connect_info::<Caller>();
            tokio::spawn(async move { axum::serve(listener, app).await });
            let said = tokio::task::spawn_blocking(move || {
                use std::io::{Read, Write};
                let mut s = std::os::unix::net::UnixStream::connect(path).unwrap();
                let ask =
                    format!("GET / HTTP/1.0\r\n{DEVICE}: 100.64.0.2\r\n{APP}: immich\r\n\r\n");
                s.write_all(ask.as_bytes()).unwrap();
                let mut said = String::new();
                s.read_to_string(&mut said).unwrap();
                said
            });
            let said = said.await.unwrap();
            assert_eq!(said.split(' ').nth(1), Some(status), "{said}");
        }
    }

    #[tokio::test]
    async fn the_list_is_for_a_person() {
        let dir = tempfile::tempdir().unwrap();
        let d = door(&dir);
        assert_eq!(d.list(), Value::Null);
        d.learn(&status());
        d.choose("22", apps(&["immich"])).unwrap();
        d.block("n3", true).unwrap();
        let said = d.list();
        assert_eq!(said["damaged"], false);
        let people = said["people"].as_array().unwrap();
        let logins: Vec<_> = people.iter().map(|p| &p["login"]).collect();
        assert_eq!(
            logins,
            ["ana@example.com", "", "leo@example.com"]
                .map(|l| match l {
                    "" => Value::Null,
                    l => json!(l),
                })
                .iter()
                .collect::<Vec<_>>()
        );
        assert_eq!(people[0]["mine"], true);
        assert_eq!(people[2]["apps"], json!(["immich"]));
        assert_eq!(people[2]["devices"][0]["blocked"], true);
        assert_eq!(people[2]["devices"][0]["seen"], Value::Null);
    }

    #[tokio::test]
    async fn the_devices_that_got_into_the_panel_are_known() {
        let dir = tempfile::tempdir().unwrap();
        let d = door(&dir);
        let times = |d: &Door| {
            let list = d.list();
            let people = list["people"].as_array().unwrap().iter();
            let devices = people.flat_map(|p| p["devices"].as_array().unwrap().clone());
            devices
                .map(|d| (d["id"].as_str().unwrap().to_owned(), d["entered"].is_u64()))
                .collect::<BTreeMap<_, _>>()
        };
        d.enters("100.64.0.2".parse().unwrap());
        d.learn(&status());
        assert!(
            times(&d).values().all(|e| !e),
            "before it knew who is there"
        );
        // Another person, one with a tag, and nobody.
        for address in ["100.64.0.3", "100.64.0.4", "100.64.0.9"] {
            d.enters(address.parse().unwrap());
        }
        assert!(times(&d).values().all(|e| !e));
        // To see its page is not to get in.
        ask(&d, "100.64.0.2", PANEL).await;
        assert!(!times(&d)["n2"]);
        d.enters("fd7a:115c:a1e0::2".parse().unwrap());
        assert_eq!(times(&d).values().filter(|e| **e).count(), 1);
        // Also after starting again, and not if it is damaged.
        for (text, kept) in [(None, true), (Some("{"), false)] {
            if let Some(text) = text {
                fs::write(d.entered_file(), text).unwrap();
            }
            let again = door(&dir);
            again.learn(&status());
            assert_eq!(times(&again)["n2"], kept);
        }
        // Whose page was only seen is said apart, and only of this tunnel.
        let of = |d: &Door, what: &str| d.list()["people"][0]["devices"][0][what].is_u64();
        assert!(of(&d, "reached") && of(&d, "last"));
        // With another tunnel it is proved again.
        d.enters("100.64.0.2".parse().unwrap());
        assert!(times(&d)["n2"]);
        assert!(d.skip(4, true).unwrap() && d.skip(6, true).unwrap());
        assert!(d.skip(4, false).unwrap());
        assert!(!d.skip(3, true).unwrap() && !d.skip(7, true).unwrap());
        assert_eq!(door(&dir).skipped(), [6].into());
        forget_entered(dir.path());
        assert!(!times(&d)["n2"]);
        assert!(d.skipped().is_empty());
        assert!(!of(&d, "reached") && of(&d, "last"));
    }

    #[tokio::test]
    async fn somebody_without_a_name_yet_is_seen() {
        let dir = tempfile::tempdir().unwrap();
        let d = door(&dir);
        for unnamed in [Value::Null, json!({ "LoginName": "" })] {
            let mut said = status();
            said["User"]["22"] = unnamed;
            // A second device of theirs, with the others in between.
            let peers = said["Peer"].as_object_mut().unwrap();
            let mut second = peers.values().find(|p| p["UserID"] == 22).unwrap().clone();
            second["ID"] = json!("n9");
            peers.insert("zz".into(), second);
            d.learn(&said);
            let list = d.list();
            let people = list["people"].as_array().unwrap();
            let theirs: Vec<_> = people.iter().filter(|p| p["id"] == "22").collect();
            assert_eq!(theirs.len(), 1);
            let leo = theirs[0];
            assert_eq!(leo["devices"].as_array().unwrap().len(), 2);
            // A device can be called like somebody: the page can say that it is only that.
            assert_eq!(leo["named"], false);
            assert_eq!(people[0]["named"], true);
            assert_eq!(leo["login"], leo["devices"][0]["name"]);
            assert!(leo["login"].is_string());
            // One with a tag is still of nobody.
            let nobody = people.iter().find(|p| p["id"] == TAGGED).unwrap();
            assert_eq!(nobody["login"], Value::Null);
        }
    }

    #[tokio::test]
    async fn what_was_chosen_is_of_one_network() {
        let dir = tempfile::tempdir().unwrap();
        let d = door(&dir);
        d.learn(&status());
        d.choose("22", apps(&["immich"])).unwrap();
        d.block("n2", true).unwrap();
        assert!(!d.gives("22", &apps(&["immich"])));
        let mut other = status();
        other["CurrentTailnet"]["MagicDNSSuffix"] = json!("tail2.ts.net");
        d.learn(&other);
        assert_eq!(ask(&d, "100.64.0.3", "immich").await.0, 403);
        assert!(d.gives("22", &apps(&["immich"])), "it is given again");
        // A phone that was lost is still lost, also after a change, and after it was away.
        assert_eq!(ask(&d, "100.64.0.2", "immich").await.0, 403);
        let peers = other["Peer"].as_object_mut().unwrap();
        let lost = peers.remove("k2").unwrap();
        d.learn(&other);
        d.choose("22", apps(&["jellyfin"])).unwrap();
        other["Peer"]["k2"] = lost;
        d.learn(&other);
        assert_eq!(ask(&d, "100.64.0.2", "immich").await.0, 403);
        // Signed out: there is nobody.
        d.learn(&json!({"BackendState": "NeedsLogin", "Self": {"UserID": 0}}));
        assert_eq!(d.list(), Value::Null);
    }

    #[tokio::test]
    async fn a_device_can_be_blocked_with_what_was_known() {
        let dir = tempfile::tempdir().unwrap();
        let d = Arc::new(Door::new(dir.path().join("x"), Box::new(|| None)));
        assert!(d.block("n2", true).is_err(), "nothing was ever known");
        d.learn(&status());
        // As if the page had been open for a while.
        d.known().net.as_mut().unwrap().0 -= FORGET;
        assert!(d.choose("22", apps(&["immich"])).is_err());
        assert!(d.block("n2", false).is_err());
        assert!(d.block("n2", true).unwrap());
        // And if the tunnel answers, everything. Taking away gives nothing, also after a while.
        let d = door(&dir);
        assert!(d.choose("22", apps(&["immich", "seerr"])).unwrap());
        d.known().net.as_mut().unwrap().0 -= FORGET;
        assert!(!d.gives("22", &apps(&["immich"])));
    }

    #[tokio::test]
    async fn damaged_rules_let_nobody_in() {
        let dir = tempfile::tempdir().unwrap();
        let d = door(&dir);
        fs::write(&d.file, "{").unwrap();
        assert_eq!(ask(&d, "100.64.0.2", "immich").await.0, 403);
        assert_eq!(d.list()["damaged"], true);
        assert!(d.block("n3", true).is_err());
        d.start_over().unwrap();
        assert_eq!(ask(&d, "100.64.0.2", "immich").await.0, 200);
    }

    #[tokio::test]
    async fn a_tunnel_that_does_not_answer_lets_nobody_in_and_is_not_insisted_on() {
        let dir = tempfile::tempdir().unwrap();
        let times = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&times);
        let ask_it = move || {
            count.fetch_add(1, Ordering::Relaxed);
            None
        };
        let d = Arc::new(Door::new(dir.path().join("x"), Box::new(ask_it)));
        for _ in 0..5 {
            assert_eq!(ask(&d, "100.64.0.2", "immich").await.0, 403);
        }
        assert_eq!(times.load(Ordering::Relaxed), 1);
    }
}
