//! The files inside the panel (spec: docs/specs/files-inside.md). The app that keeps them is asked
//! through Caddy, in this same server. The browser never knows of it: it only talks to the panel.
//!
//! What the app gives us can do all that its administrator can, and it cannot be made to do less.
//! So the panel is the limit: the browser only sends the last part of an id, never a path, and here it
//! is always looked for inside the space of whoever manages the server.

mod back;

use std::collections::HashSet;
use std::io::Read;
use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::prelude::{BASE64_STANDARD, BASE64_URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use url::form_urlencoded;
use webauthn_rs::prelude::Uuid;

use crate::photos::{
    ALL, NOT_AGAIN, Trouble, Whole, agent, is_id, is_sum, json_of, odd, patient, trouble,
    unless_refused,
};

const LABEL: &str = "Odiseus panel";
/// It lasts one hour, and is changed a little before.
const RENEW: Duration = Duration::from_secs(50 * 60);
/// As it is called in the page: the folder that has all the others.
pub const TOP: &str = "top";
/// They go in the address with which the app is asked, and Caddy takes 16 KB of it.
pub const TOGETHER: usize = 100;
/// Deeper than any folder that somebody makes.
const DEEP: usize = 100;
/// The longest name that the app and most disks take.
const LONG: usize = 255;
/// How many can have the same name in a folder, each with its number.
const SAME: usize = 999;
/// How long the app may go on keeping a file: one that somebody wants to change, and one that has
/// just arrived, which would have to be sent again.
const KEEPING: Duration = Duration::from_secs(15);
const KEEPING_NEW: Duration = Duration::from_secs(10 * 60);

pub struct App<'a> {
    pub port: u16,
    /// The one of the app under the name of the server: it opens by no other.
    pub name: String,
    pub password: &'a dyn Fn() -> Result<String, String>,
}

/// Our way in, and where it leads.
#[derive(Clone)]
struct Pass {
    base: String,
    name: String,
    /// What the app calls it, to remove it.
    token: String,
    head: String,
    /// The space of whoever manages the server.
    space: String,
    made: Instant,
}

impl Pass {
    /// Always in this space, whatever the browser asked for.
    fn whole(&self, id: &str) -> Result<String, Trouble> {
        match id {
            TOP => Ok(self.top()),
            id if is_id(id) => Ok(format!("{}!{id}", self.space)),
            _ => Err(Trouble::None),
        }
    }

    fn top(&self) -> String {
        let own = self.space.split_once('$').map_or("", |(_, own)| own);
        format!("{}!{own}", self.space)
    }

    /// What the page is told of an id.
    fn short<'a>(&self, whole: &'a str) -> Option<&'a str> {
        if whole == self.top() {
            return Some(TOP);
        }
        let id = whole.strip_prefix(self.space.as_str())?.strip_prefix('!')?;
        is_id(id).then_some(id)
    }
}

/// A file that somebody sends.
pub struct New {
    pub folder: String,
    pub name: String,
    pub size: u64,
    /// Its SHA-1, if the browser knows it: the app refuses what does not arrive as it was.
    pub sum: Option<String>,
    /// When it changed in the computer, in seconds.
    pub changed: Option<u64>,
}

/// What has a name in a folder.
struct Seen {
    id: String,
    folder: bool,
    sum: Option<String>,
}

#[derive(Default)]
struct Way {
    pass: Option<Pass>,
    failed: Option<(Instant, Trouble)>,
}

pub struct Files {
    agent: ureq::Agent,
    /// Only in memory: another one is made when the service starts.
    way: Mutex<Way>,
    /// For what is sent: the app takes its time to keep a large one.
    sender: ureq::Agent,
    /// One name is given at a time: with two at once the app says yes to both and loses one.
    turn: Mutex<()>,
    /// The names of what is coming now.
    coming: Mutex<HashSet<String>>,
}

impl Default for Files {
    fn default() -> Self {
        Files {
            agent: agent(),
            way: Mutex::default(),
            sender: patient(),
            turn: Mutex::default(),
            coming: Mutex::default(),
        }
    }
}

/// Of the uploads that the app says that expired, the ones to take away: those that were cut. One that came whole may be the only one there is, so it stays.
pub fn cut(list: &str) -> Vec<String> {
    let all = list.lines().find(|l| l.starts_with('['));
    let all: Vec<Value> = all
        .and_then(|l| serde_json::from_str(l).ok())
        .unwrap_or_default();
    let cut = |one: &&Value| {
        let sent = one["offset"].as_u64().zip(one["size"].as_u64());
        one["processing"] == false && sent.is_some_and(|(sent, size)| sent < size)
    };
    let ids = all.iter().filter(cut).filter_map(|one| one["id"].as_str());
    ids.filter(|id| is_id(id)).map(str::to_owned).collect()
}

/// How the page can open it. Only what cannot run as a page: neither HTML nor SVG (R15).
pub fn opens(name: &str) -> Option<(&'static str, &'static str)> {
    let (_, end) = name.rsplit_once('.')?;
    Some(match end.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" | "jfif" => ("picture", "image/jpeg"),
        "png" => ("picture", "image/png"),
        "gif" => ("picture", "image/gif"),
        "webp" => ("picture", "image/webp"),
        "avif" => ("picture", "image/avif"),
        "bmp" => ("picture", "image/bmp"),
        "mp4" | "m4v" => ("video", "video/mp4"),
        "mov" => ("video", "video/quicktime"),
        "webm" => ("video", "video/webm"),
        "mp3" => ("sound", "audio/mpeg"),
        "m4a" => ("sound", "audio/mp4"),
        "ogg" | "oga" | "opus" => ("sound", "audio/ogg"),
        "wav" => ("sound", "audio/wav"),
        "flac" => ("sound", "audio/flac"),
        "pdf" => ("pdf", "application/pdf"),
        _ => return None,
    })
}

fn query(pairs: &[(&str, &str)]) -> String {
    let mut all = form_urlencoded::Serializer::new(String::new());
    all.extend_pairs(pairs).finish()
}

/// For an address, whatever letters it has.
fn in_address(name: &str) -> String {
    let mut safe = String::new();
    for b in name.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'-' | b'_' => safe.push(b.into()),
            _ => safe.push_str(&format!("%{b:02X}")),
        }
    }
    safe
}

/// What a file is called until all of it is here.
fn is_part(name: &str) -> bool {
    let middle = name.strip_prefix(".odiseus-");
    let middle = middle.and_then(|n| n.strip_suffix(".part"));
    middle.is_some_and(|n| n.len() == 32 && n.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// One that nobody can use to go elsewhere, nor to look like another (R14).
fn good(name: &str) -> Result<(), Trouble> {
    let hidden = |c: char| {
        c.is_control()
            || matches!(
                c,
                '\u{61c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2060}' | '\u{feff}'
            )
            || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    let bad = name.trim().is_empty()
        || name.len() > LONG
        || matches!(name, "." | "..")
        || name.contains(['/', '\\'])
        || name.contains(hidden)
        || is_part(name);
    if bad { Err(Trouble::Name) } else { Ok(()) }
}

/// "Letter (2).pdf": the one that comes when there is one already (R6).
fn numbered(name: &str, n: usize, folder: bool) -> String {
    if n < 2 {
        return name.to_owned();
    }
    let (stem, end) = match name.rfind('.') {
        // "Sr. García" has no end.
        Some(at) if at > 0 && !folder && !name[at..].contains(' ') => name.split_at(at),
        _ => (name, ""),
    };
    let number = format!(" ({n})");
    // An end that takes the whole name is not one.
    let (stem, end) = match end.len() + number.len() < LONG {
        true => (stem, end),
        false => (name, ""),
    };
    let mut most = stem.len().min(LONG - end.len() - number.len());
    while !stem.is_char_boundary(most) {
        most -= 1;
    }
    format!("{}{number}{end}", &stem[..most])
}

/// What it says of a name that is taken, or of a folder that would go inside itself.
fn unless_taken(r: Result<ureq::Response, ureq::Error>) -> Result<Option<ureq::Response>, Trouble> {
    match r {
        Err(ureq::Error::Status(405 | 412, _)) => Err(Trouble::Taken),
        // Where it had to go is not there, unless it is a folder that goes inside itself.
        Err(ureq::Error::Status(409, _)) => Err(Trouble::Inside),
        r => unless_refused(r),
    }
}

/// The app takes a file and goes on keeping it for a moment, or for longer if it is large. Until
/// then it lets nobody touch it. `act` takes its turn each time, so that others can work meanwhile.
fn once_kept<T>(most: Duration, act: impl Fn() -> Result<T, Trouble>) -> Result<T, Trouble> {
    let (since, mut wait) = (Instant::now(), Duration::from_millis(100));
    loop {
        match act() {
            Err(Trouble::Soon) if since.elapsed() + wait < most => std::thread::sleep(wait),
            said => return said,
        }
        wait = (wait * 2).min(Duration::from_secs(2));
    }
}

/// Of the list of a folder.
fn part_of(one: &Value) -> bool {
    one[2] == false && one[1].as_str().is_some_and(is_part)
}

fn name_of(item: &Value) -> Result<&str, Trouble> {
    item["name"].as_str().ok_or_else(odd)
}

impl Files {
    /// The pass that is known, unless it is the one that was just refused.
    fn pass(&self, app: &App, refused: Option<&str>) -> Result<Pass, Trouble> {
        // Held while one is made: who comes meanwhile takes the same.
        let mut way = self.way.lock().unwrap_or_else(PoisonError::into_inner);
        let good = |p: &&Pass| Some(p.token.as_str()) != refused && p.made.elapsed() < RENEW;
        if let Some(pass) = way.pass.as_ref().filter(good) {
            return Ok(pass.clone());
        }
        if let Some((when, why)) = &way.failed
            && when.elapsed() < NOT_AGAIN
        {
            return Err(why.clone());
        }
        way.pass = None;
        // Nothing was looked for yet: that something is not there is not about a file.
        let made = self.new_pass(app).map_err(|why| match why {
            Trouble::None => Trouble::Broken("the files app does not let us in as before".into()),
            why => why,
        });
        match made {
            Ok(pass) => {
                *way = Way {
                    pass: Some(pass.clone()),
                    failed: None,
                };
                Ok(pass)
            }
            Err(why) => {
                way.failed = Some((Instant::now(), why.clone()));
                Err(why)
            }
        }
    }

    /// Enters as its own page does, and asks for something that ends by itself.
    fn new_pass(&self, app: &App) -> Result<Pass, Trouble> {
        let password = (app.password)().map_err(Trouble::Broken)?;
        let base = format!("http://127.0.0.1:{}", app.port);
        let origin = format!("https://{}", app.name);
        let back = format!("{origin}/oidc-callback.html");
        // For all of it: the others wait meanwhile, and so does the end of the service.
        let end = Instant::now() + ALL;
        let ask = |method: &str, path: &str| {
            let r = self.agent.request(method, &format!("{base}{path}"));
            let left = end.saturating_duration_since(Instant::now());
            r.set("Host", &app.name)
                .timeout(left.max(Duration::from_millis(100)))
        };
        let login = ask("POST", "/signin/v1/identifier/_/logon")
            .set("Origin", &origin)
            .set("Referer", &format!("{origin}/signin/v1/identifier"))
            .set("Kopano-Konnect-XSRF", "1")
            .send_json(json!({
                "params": ["admin", password, "1"],
                "hello": {
                    "scope": "openid profile email", "client_id": "web", "flow": "oidc",
                    "redirect_uri": back
                },
                "state": "odiseus"
            }))
            .map_err(trouble)?;
        // Refused, without a word.
        if login.status() == 204 {
            return Err(Trouble::Key);
        }
        let cookies: Vec<_> = login
            .all("set-cookie")
            .iter()
            .filter_map(|c| c.split(';').next())
            .map(str::to_owned)
            .collect();
        if json_of(Ok(login))?["success"] != json!(true) {
            return Err(Trouble::Key);
        }
        let secret = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let proof = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(secret.as_bytes()));
        let wanted = query(&[
            ("client_id", "web"),
            ("redirect_uri", &back),
            ("response_type", "code"),
            ("scope", "openid profile email"),
            ("code_challenge", &proof),
            ("code_challenge_method", "S256"),
            ("state", "odiseus"),
            ("prompt", "none"),
        ]);
        let there = ask(
            "GET",
            &format!("/signin/v1/identifier/_/authorize?{wanted}"),
        )
        .set("Cookie", &cookies.join("; "))
        .call()
        .map_err(trouble)?;
        let code = there
            .header("location")
            .and_then(|l| url::Url::parse(l).ok())
            .and_then(|l| {
                let mut all = l.query_pairs();
                all.find(|(k, _)| k == "code").map(|(_, v)| v.into_owned())
            })
            .ok_or_else(|| Trouble::Broken("the files app gave no code to enter".into()))?;
        let given = json_of(
            ask("POST", "/konnect/v1/token")
                .set("Origin", &origin)
                .send_form(&[
                    ("grant_type", "authorization_code"),
                    ("code", &code),
                    ("redirect_uri", &back),
                    ("client_id", "web"),
                    ("code_verifier", &secret),
                ]),
        )?;
        let given = format!("Bearer {}", given["access_token"].as_str().ok_or_else(odd)?);
        // The ones of before, which nobody knows any more.
        let old = json_of(
            ask("GET", "/auth-app/tokens")
                .set("Authorization", &given)
                .call(),
        )?;
        for one in old.as_array().into_iter().flatten() {
            if one["label"] == LABEL
                && let Some(token) = one["token"].as_str()
            {
                ask(
                    "DELETE",
                    &format!("/auth-app/tokens?{}", query(&[("token", token)])),
                )
                .set("Authorization", &given)
                .call()
                .map(|_| ())
                // It may have ended by itself just now.
                .or_else(|e| match e {
                    ureq::Error::Status(404, _) => Ok(()),
                    e => Err(trouble(e)),
                })?;
            }
        }
        let wanted = query(&[("expiry", "1h"), ("label", LABEL)]);
        let made = json_of(
            ask("POST", &format!("/auth-app/tokens?{wanted}"))
                .set("Authorization", &given)
                .call(),
        )?;
        let token = made["token"].as_str().filter(|t| !t.is_empty());
        let token = token.ok_or_else(odd)?.to_owned();
        let head = format!("Basic {}", BASE64_STANDARD.encode(format!("admin:{token}")));
        let spaces = json_of(
            ask("GET", "/graph/v1.0/me/drives")
                .set("Authorization", &head)
                .call(),
        )?;
        let mut spaces = spaces["value"].as_array().into_iter().flatten();
        let space = spaces
            .find(|s| s["driveType"] == "personal")
            .and_then(|s| s["id"].as_str())
            .filter(|s| {
                let two = s.split_once('$');
                two.is_some_and(|(storage, own)| is_id(storage) && is_id(own))
            })
            .ok_or_else(odd)?
            .to_owned();
        Ok(Pass {
            base,
            name: app.name.clone(),
            token,
            head,
            space,
            made: Instant::now(),
        })
    }

    /// Our way in stops working when the service stops, and not an hour later (R13).
    pub fn close(&self) {
        let mut way = self.way.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(p) = way.pass.take() else {
            return;
        };
        let which = query(&[("token", &p.token)]);
        let gone = self
            .agent
            .delete(&format!("{}/auth-app/tokens?{which}", p.base))
            .set("Host", &p.name)
            .set("Authorization", &p.head)
            .timeout(Duration::from_secs(3))
            .call();
        if let Err(e) = gone {
            // Without the address, which has it.
            let why = match e {
                ureq::Error::Status(n, _) => format!("it said {n}"),
                ureq::Error::Transport(t) => t.kind().to_string(),
            };
            eprintln!("panel: the way in to the files ends by itself in an hour: {why}");
        }
    }

    fn with_pass(
        &self,
        app: &App,
        path: impl Fn(&Pass) -> Result<String, Trouble>,
        change: impl Fn(ureq::Request) -> ureq::Request,
    ) -> Result<(ureq::Response, Pass), Trouble> {
        self.asked(app, |p| {
            let r = self.request("GET", p, &path(p)?);
            unless_refused(change(r).call())
        })
    }

    fn request(&self, method: &str, p: &Pass, path: &str) -> ureq::Request {
        let r = self.agent.request(method, &format!("{}{path}", p.base));
        r.set("Host", &p.name).set("Authorization", &p.head)
    }

    /// With a way in that is good. `ask` says nothing if it is refused, and then it is asked again.
    fn asked(
        &self,
        app: &App,
        ask: impl Fn(&Pass) -> Result<Option<ureq::Response>, Trouble>,
    ) -> Result<(ureq::Response, Pass), Trouble> {
        let pass = self.pass(app, None)?;
        if let Some(r) = ask(&pass)? {
            return Ok((r, pass));
        }
        // Its data is another one now, as after bringing back a backup.
        let pass = self.pass(app, Some(&pass.token))?;
        let r = ask(&pass)?.ok_or_else(|| {
            Trouble::Broken("the files app refuses the way in that it has just given".into())
        })?;
        Ok((r, pass))
    }

    /// One file or folder.
    fn item(&self, app: &App, id: &str) -> Result<(Value, Pass), Trouble> {
        let path = |p: &Pass| {
            let whole = p.whole(id)?;
            Ok(format!("/graph/v1.0/drives/{}/items/{whole}", p.space))
        };
        let (r, pass) = self.with_pass(app, path, |r| r.timeout(ALL))?;
        Ok((json_of(Ok(r))?, pass))
    }

    fn file(&self, app: &App, id: &str) -> Result<String, Trouble> {
        let (item, _) = self.item(app, id)?;
        match item["file"].is_object() {
            true => Ok(name_of(&item)?.to_owned()),
            false => Err(Trouble::None),
        }
    }

    /// What is in a folder: id, name, if it is a folder, bytes, when it changed, and how it opens.
    /// What is not whole yet is not there.
    fn inside(&self, app: &App, id: &str) -> Result<Vec<Value>, Trouble> {
        let mut all = self.all_inside(app, id)?;
        all.retain(|one| !part_of(one));
        Ok(all)
    }

    fn all_inside(&self, app: &App, id: &str) -> Result<Vec<Value>, Trouble> {
        let path = |p: &Pass| {
            let whole = p.whole(id)?;
            Ok(format!(
                "/graph/v1.0/drives/{}/items/{whole}/children",
                p.space
            ))
        };
        let (r, pass) = self.with_pass(app, path, |r| r.timeout(ALL))?;
        let mut all = json_of(Ok(r))?;
        let Value::Array(all) = all["value"].take() else {
            return Err(odd());
        };
        // One that is not understood is not left out in silence: it would look as if it was lost.
        all.iter()
            .map(|one| {
                let id = one["id"].as_str().and_then(|i| pass.short(i));
                let name = name_of(one)?;
                let folder = one["folder"].is_object();
                let opens = opens(name).filter(|_| !folder).map(|(how, _)| how);
                Ok(json!([
                    id.ok_or_else(odd)?,
                    name,
                    folder,
                    one["size"].as_u64().unwrap_or(0),
                    one["lastModifiedDateTime"],
                    opens
                ]))
            })
            .collect()
    }

    /// A folder: the way to it, from the first one down, and what is in it.
    pub fn folder(&self, app: &App, id: &str) -> Result<Value, Trouble> {
        let mut path = Vec::new();
        let mut at = id.to_owned();
        while at != TOP && path.len() < DEEP {
            let (item, pass) = self.item(app, &at)?;
            // Asked for the inside of a file, the app breaks.
            if !item["folder"].is_object() {
                return Err(Trouble::None);
            }
            path.push(json!([at, name_of(&item)?]));
            let above = item["parentReference"]["id"].as_str();
            let above = above.and_then(|a| pass.short(a)).ok_or_else(odd)?;
            at = above.to_owned();
        }
        path.reverse();
        let mut all = self.all_inside(app, id)?;
        if all.iter().any(|one| part_of(one) && !self.comes(one)) {
            self.tidy(app, id);
        }
        all.retain(|one| !part_of(one));
        Ok(json!({ "path": path, "all": all }))
    }

    fn bytes(&self, app: &App, id: &str, range: Option<&str>) -> Result<ureq::Response, Trouble> {
        let path = |p: &Pass| Ok(format!("/dav/spaces/{}", p.whole(id)?));
        let part = |r: ureq::Request| match range {
            Some(range) => r.set("Range", range),
            None => r,
        };
        Ok(self.with_pass(app, path, part)?.0)
    }

    /// One that the page can open, and what it is: we say it, and not whoever uploaded it.
    pub fn see(
        &self,
        app: &App,
        id: &str,
        range: Option<&str>,
    ) -> Result<(ureq::Response, &'static str), Trouble> {
        let name = self.file(app, id)?;
        let (_, kind) = opens(&name).ok_or(Trouble::None)?;
        Ok((self.bytes(app, id, range)?, kind))
    }

    /// One to keep, with its name.
    pub fn get(&self, app: &App, id: &str) -> Result<(ureq::Response, String), Trouble> {
        let name = self.file(app, id)?;
        Ok((self.bytes(app, id, None)?, name))
    }

    /// What has to be asked for to get those of a folder in one zip, and how the zip is called.
    /// Without any it is the whole folder.
    pub fn takes(
        &self,
        app: &App,
        folder: &str,
        ids: &[String],
    ) -> Result<(Vec<String>, String), Trouble> {
        if ids.len() > TOGETHER {
            return Err(Trouble::None);
        }
        let all = self.inside(app, folder)?;
        let find = |id: &String| all.iter().find(|one| one[0] == json!(id));
        if !ids.iter().all(|id| find(id).is_some()) {
            return Err(Trouble::None);
        }
        let above;
        let name = match ids {
            [one] => find(one).and_then(|one| one[1].as_str()).ok_or_else(odd)?,
            _ if folder == TOP => "odiseus",
            _ => {
                above = self.item(app, folder)?.0;
                name_of(&above)?
            }
        };
        let name = format!("{name}.zip");
        Ok(match ids {
            [] => (vec![folder.to_owned()], name),
            ids => (ids.to_vec(), name),
        })
    }

    pub fn zip(&self, app: &App, ids: &[String]) -> Result<ureq::Response, Trouble> {
        let path = |p: &Pass| {
            let mut path = "/archiver?output-format=zip".to_owned();
            for id in ids {
                path.push_str("&id=");
                path.push_str(&p.whole(id)?);
            }
            Ok(path)
        };
        Ok(self.with_pass(app, path, |r| r)?.0)
    }

    fn comes(&self, one: &Value) -> bool {
        let all = self.coming.lock().unwrap_or_else(PoisonError::into_inner);
        one[1].as_str().is_some_and(|name| all.contains(name))
    }

    fn my_turn(&self) -> MutexGuard<'_, ()> {
        self.turn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes away what was left half sent when the service or the server stopped.
    fn tidy(&self, app: &App, folder: &str) {
        // Whoever opens a folder does not wait for this: another day will do.
        let _turn = match self.turn.try_lock() {
            Ok(turn) => turn,
            Err(TryLockError::Poisoned(turn)) => turn.into_inner(),
            Err(TryLockError::WouldBlock) => return,
        };
        for one in self.all_inside(app, folder).unwrap_or_default() {
            if part_of(&one)
                && !self.comes(&one)
                && let Some(name) = one[1].as_str()
                && !self.away(app, folder, name)
            {
                return;
            }
        }
    }

    /// Something half sent, to the trash. By the name that we gave it and never by its id: that is
    /// still the same when it has its own name and is a file of somebody.
    fn away(&self, app: &App, folder: &str, part: &str) -> bool {
        let gone = self.asked(app, |p| {
            let path = format!("/dav/spaces/{}/{part}", p.whole(folder)?);
            unless_refused(self.request("DELETE", p, &path).timeout(ALL).call())
        });
        match gone {
            Ok(_) | Err(Trouble::None) => true,
            Err(why) => {
                eprintln!("panel: something half sent stays in the files: {why:?}");
                false
            }
        }
    }

    fn is_folder(&self, app: &App, id: &str) -> Result<(), Trouble> {
        if id == TOP {
            // It always is, but the way in has to be good.
            let path = |p: &Pass| Ok(format!("/graph/v1.0/drives/{}", p.space));
            return self.with_pass(app, path, |r| r.timeout(ALL)).map(|_| ());
        }
        match self.item(app, id)?.0["folder"].is_object() {
            true => Ok(()),
            false => Err(Trouble::None),
        }
    }

    /// What has this name in a folder, if anything.
    fn look(&self, app: &App, folder: &str, name: &str) -> Result<Option<Seen>, Trouble> {
        const WHAT: &str = "<?xml version=\"1.0\"?><d:propfind xmlns:d=\"DAV:\" \
            xmlns:oc=\"http://owncloud.org/ns\"><d:prop><oc:fileid/><oc:checksums/>\
            <d:resourcetype/></d:prop></d:propfind>";
        let said = self.asked(app, |p| {
            let path = format!("/dav/spaces/{}/{}", p.whole(folder)?, in_address(name));
            let r = self.request("PROPFIND", p, &path).set("Depth", "0");
            unless_refused(r.timeout(ALL).send_string(WHAT))
        });
        let (said, pass) = match said {
            Err(Trouble::None) => return Ok(None),
            said => said?,
        };
        let said = said.into_string().map_err(|_| odd())?;
        // Neither an id nor a sum has anything that is written in another way.
        let of = |from: &str, to: &str| {
            let (_, rest) = said.split_once(from)?;
            rest.split_once(to).map(|(found, _)| found.to_owned())
        };
        let id = of("<oc:fileid>", "</oc:fileid>").ok_or_else(odd)?;
        Ok(Some(Seen {
            id: pass.short(&id).ok_or_else(odd)?.to_owned(),
            folder: said.contains("<d:collection"),
            sum: of("SHA1:", " ").map(|s| s.to_ascii_lowercase()),
        }))
    }

    /// The name with which this very file is already in the folder, if it is (R6).
    pub fn have(
        &self,
        app: &App,
        (folder, name): (&str, &str),
        (size, sum): (u64, &str),
    ) -> Result<Option<String>, Trouble> {
        good(name)?;
        if !is_sum(sum) {
            return Err(Trouble::None);
        }
        self.is_folder(app, folder)?;
        let sum = Some(sum.to_ascii_lowercase());
        match self.look(app, folder, name)? {
            None => return Ok(None),
            Some(there) if there.sum == sum => return Ok(Some(name.to_owned())),
            Some(_) => {}
        }
        // Those that got a number. Only one of the same size can be the same.
        let all = self.all_inside(app, folder)?;
        let same = all.iter().filter(|one| one[2] == false && one[3] == size);
        let names: HashSet<_> = same.filter_map(|one| one[1].as_str()).collect();
        for n in 2..=SAME {
            let called = numbered(name, n, false);
            if names.contains(called.as_str())
                && let Some(there) = self.look(app, folder, &called)?
                && there.sum == sum
            {
                return Ok(Some(called));
            }
        }
        Ok(None)
    }

    /// The names of a folder, to know at once which number is free.
    fn names(&self, app: &App, folder: &str) -> Result<HashSet<String>, Trouble> {
        let all = self.all_inside(app, folder)?;
        Ok((all.iter().filter_map(|one| one[1].as_str()))
            .map(str::to_owned)
            .collect())
    }

    /// Gives it a name in a folder, and says which: with a number if that one is taken. `now` is
    /// its name, if it is in that folder already. With `bin`, it is in the trash,
    /// and that is the way to the folder: from there the app takes no id of one.
    fn place(
        &self,
        app: &App,
        (id, bin): (&str, Option<&[String]>),
        (to, name): (&str, &str),
        (folder, now): (bool, Option<&str>),
        _turn: &MutexGuard<()>,
    ) -> Result<String, Trouble> {
        let mut taken = HashSet::new();
        for n in 1..=SAME {
            let called = numbered(name, n, folder);
            if now == Some(called.as_str()) {
                return Ok(called);
            }
            if taken.contains(&called) {
                continue;
            }
            let moved = self.asked(app, |p| {
                let (from, there) = match bin {
                    Some(way) if is_id(id) => {
                        let way = way.iter().map(|n| format!("/{}", in_address(n)));
                        let there = format!("{}{}", p.space, way.collect::<String>());
                        (format!("trash-bin/{}/{id}", p.space), there)
                    }
                    Some(_) => return Err(Trouble::None),
                    None => (p.whole(id)?, p.whole(to)?),
                };
                let from = format!("/dav/spaces/{from}");
                let there = format!("{}/dav/spaces/{there}/{}", p.base, in_address(&called));
                let r = self.request("MOVE", p, &from);
                let r = r.set("Destination", &there).set("Overwrite", "F");
                unless_taken(r.timeout(ALL).call())
            });
            match moved {
                Ok(_) => return Ok(called),
                Err(Trouble::Taken) if n == 1 => taken = self.names(app, to)?,
                Err(Trouble::Taken) => {}
                Err(Trouble::Inside) if !folder => return Err(Trouble::None),
                Err(why @ (Trouble::Away | Trouble::Broken(_))) => {
                    return match self.got_there(app, id, (to, &called)) {
                        true => Ok(called),
                        false => Err(why),
                    };
                }
                Err(why) => return Err(why),
            }
        }
        Err(Trouble::Taken)
    }

    /// The answer was lost or came late: it may be done, or about to be. Nobody else gives a name
    /// meanwhile.
    fn got_there(&self, app: &App, id: &str, (to, name): (&str, &str)) -> bool {
        let since = Instant::now();
        (0..3).any(|n| {
            // An app that hangs must not keep everybody waiting.
            if since.elapsed() > Duration::from_secs(10) {
                return false;
            }
            std::thread::sleep(Duration::from_secs(n));
            self.item(app, id).is_ok_and(|(item, pass)| {
                let above = item["parentReference"]["id"].as_str();
                item["name"] == name && above.and_then(|a| pass.short(a)) == Some(to)
            })
        })
    }

    /// Another folder, another name, or both. Says how it is called in the end.
    pub fn put(
        &self,
        app: &App,
        id: &str,
        to: Option<&str>,
        name: Option<&str>,
    ) -> Result<String, Trouble> {
        once_kept(KEEPING, || self.put_now(app, id, to, name))
    }

    fn put_now(
        &self,
        app: &App,
        id: &str,
        to: Option<&str>,
        name: Option<&str>,
    ) -> Result<String, Trouble> {
        if let Some(name) = name {
            good(name)?;
        }
        if id == TOP {
            return Err(Trouble::None);
        }
        // Before it is looked at, or two at once would both begin from the same name.
        let turn = self.my_turn();
        let (item, pass) = self.item(app, id)?;
        let now = name_of(&item)?;
        let above = item["parentReference"]["id"].as_str();
        let above = above.and_then(|a| pass.short(a)).ok_or_else(odd)?;
        let (to, name) = (to.unwrap_or(above), name.unwrap_or(now));
        if (to, name) == (above, now) {
            return Ok(now.to_owned());
        }
        if to != above {
            self.is_folder(app, to)?;
        }
        let folder = item["folder"].is_object();
        let now = (to == above).then_some(now);
        self.place(app, (id, None), (to, name), (folder, now), &turn)
    }

    /// A folder inside another: its id, its name, and if it is new. With `join`, one that is there
    /// with that name is taken as it is: the folder that somebody sends again after a cut.
    pub fn make(
        &self,
        app: &App,
        (above, name): (&str, &str),
        join: bool,
    ) -> Result<(String, String, bool), Trouble> {
        good(name)?;
        self.is_folder(app, above)?;
        self.make_in(app, (above, name), join, &self.my_turn())
    }

    fn make_in(
        &self,
        app: &App,
        (above, name): (&str, &str),
        join: bool,
        _turn: &MutexGuard<()>,
    ) -> Result<(String, String, bool), Trouble> {
        let mut taken = HashSet::new();
        for n in 1..=SAME {
            let called = numbered(name, n, true);
            if taken.contains(&called) {
                continue;
            }
            let made = self.asked(app, |p| {
                let path = format!("/dav/spaces/{}/{}", p.whole(above)?, in_address(&called));
                unless_taken(self.request("MKCOL", p, &path).timeout(ALL).call())
            });
            match made {
                Err(Trouble::Taken) => {
                    if join
                        && let Some(there) = self.look(app, above, &called)?.filter(|t| t.folder)
                    {
                        return Ok((there.id, called, false));
                    }
                    // To join one, all have to be looked at.
                    if n == 1 && !join {
                        taken = self.names(app, above)?;
                    }
                }
                Err(Trouble::Inside) => return Err(Trouble::None),
                Err(why) => return Err(why),
                Ok(_) => {
                    let there = self.look(app, above, &called)?.ok_or_else(odd)?;
                    return Ok((there.id, called, true));
                }
            }
        }
        Err(Trouble::Taken)
    }

    /// Takes a file to the app while it comes, with a name of ours. Only when all of it is there it
    /// gets its own: one that is cut is never seen, and none is replaced. Says its id and its name.
    pub fn add(&self, app: &App, new: &New, from: impl Read) -> Result<(String, String), Trouble> {
        good(&new.name)?;
        if new.sum.as_deref().is_some_and(|s| !is_sum(s)) {
            return Err(Trouble::None);
        }
        // What comes can be read only once, so the way in has to be good before.
        self.is_folder(app, &new.folder)?;
        let part = format!(".odiseus-{}.part", Uuid::new_v4().simple());
        let coming = || self.coming.lock().unwrap_or_else(PoisonError::into_inner);
        coming().insert(part.clone());
        let done = self.send(app, new, &part, from).and_then(|id| {
            let to = (new.folder.as_str(), new.name.as_str());
            let name = once_kept(KEEPING_NEW, || {
                // Until it is away: a late answer must not find the name given to another.
                let turn = self.my_turn();
                let name = self.place(app, (&id, None), to, (false, None), &turn);
                if name.as_ref().is_err_and(|why| *why != Trouble::Soon) {
                    self.away(app, &new.folder, &part);
                }
                name
            });
            // It could not be taken away yet. It goes with the ones that were cut.
            Ok((id, name?))
        });
        coming().remove(&part);
        done
    }

    fn send(&self, app: &App, new: &New, part: &str, from: impl Read) -> Result<String, Trouble> {
        let pass = self.pass(app, None)?;
        let there = pass.whole(&new.folder)?;
        let mut ask = (self.sender)
            .put(&format!("{}/dav/spaces/{there}/{part}", pass.base))
            .set("Host", &pass.name)
            .set("Authorization", &pass.head)
            .set("Content-Type", "application/octet-stream")
            .set("Content-Length", &new.size.to_string());
        if let Some(sum) = &new.sum {
            ask = ask.set("OC-Checksum", &format!("SHA1:{}", sum.to_ascii_lowercase()));
        }
        if let Some(changed) = new.changed {
            ask = ask.set("X-OC-Mtime", &changed.to_string());
        }
        let mut whole = Whole::new(from, new.size);
        let sent = ask.send(&mut whole);
        match sent {
            _ if whole.cut => Err(Trouble::Cut),
            // It is not what the browser said it was going to be.
            Err(ureq::Error::Status(400, _)) => Err(Trouble::Cut),
            // It ended since we looked. The next try gets another.
            Err(ureq::Error::Status(401, _)) => {
                let mut way = self.way.lock().unwrap_or_else(PoisonError::into_inner);
                if way.pass.as_ref().is_some_and(|p| p.token == pass.token) {
                    way.pass = None;
                }
                Err(Trouble::Away)
            }
            sent => {
                let sent = sent.map_err(trouble)?;
                let id = sent.header("oc-fileid").and_then(|id| pass.short(id));
                Ok(id.ok_or_else(odd)?.to_owned())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::photos::tests::{Asked, server};
    use std::io::Read;

    pub(super) const SPACE: &str =
        "7fc0475b-4bb1-42ea-a4db-d3bf4604e51d$065079b4-c7f3-40d0-961e-1f1e4c7b127a";
    pub(super) const HOUSE: &str = "dd367ea3-92fd-4c47-afbf-11e72ad70014";
    pub(super) const LETTER: &str = "efd78ee4-fd66-4ecb-8715-93f050151a1c";
    pub(super) const PAGE: &str = "128f75fd-ebed-4fe5-9443-762b56d2ca6a";

    fn one(id: &str, name: &str, folder: bool, above: &str) -> Value {
        let mut one = json!({
            "id": format!("{SPACE}!{id}"), "name": name, "size": 7,
            "lastModifiedDateTime": "2026-12-25T10:38:51.7Z",
            "parentReference": {"id": format!("{SPACE}!{above}")}
        });
        one[if folder { "folder" } else { "file" }] = json!({});
        one
    }

    pub(super) fn own() -> &'static str {
        SPACE.split_once('$').unwrap().1
    }

    /// The app, with a folder that has a letter and a page. `good` says which way in it takes.
    pub(super) fn app(good: impl Fn(&str) -> bool + Send + 'static) -> (u16, Asked) {
        let count = std::sync::atomic::AtomicUsize::new(0);
        server(move |ask, who| {
            let json = |v: Value| (200, "application/json", v.to_string());
            let (method, path) = ask.split_once(' ').unwrap();
            let items = format!("/graph/v1.0/drives/{SPACE}/items/{SPACE}!");
            if path.ends_with("/_/logon") {
                return (
                    200,
                    "application/json\r\nSet-Cookie: a=1; Path=/\r\nSet-Cookie: b=2; Secure",
                    json!({"success": true}).to_string(),
                );
            }
            if path.contains("/_/authorize?") {
                assert!(path.contains("code_challenge_method=S256"), "{path}");
                let there = "text/html\r\nLocation: https://files.h.test/oidc-callback.html?code=c%2F1&state=odiseus";
                return (302, there, String::new());
            }
            if path == "/konnect/v1/token" {
                return json(json!({"access_token": "short"}));
            }
            if path.starts_with("/auth-app/tokens") && who == "Bearer short" {
                return match method {
                    "GET" => json(json!([
                        {"token": "old", "label": LABEL}, {"token": "of a person", "label": "x"}
                    ])),
                    "POST" => {
                        let n = count.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                        json(json!({"token": format!("t{n}")}))
                    }
                    _ => json(json!({})),
                };
            }
            if !good(who) {
                return (401, "text/plain", String::new());
            }
            match path.strip_prefix(&items) {
                _ if path == "/graph/v1.0/me/drives" => json(json!({"value": [
                    {"driveType": "virtual", "id": "a$b"}, {"driveType": "personal", "id": SPACE}
                ]})),
                _ if path == format!("/graph/v1.0/drives/{SPACE}") => json(json!({})),
                _ if path == "/graph/v1.0/me" => json(json!({ "id": PAGE })),
                Some(x) if x == HOUSE => json(one(HOUSE, "Casa", true, own())),
                Some(x) if x == LETTER => json(one(LETTER, "Carta.PDF", false, HOUSE)),
                Some(x) if x == PAGE => json(one(PAGE, "a.svg", false, HOUSE)),
                Some(x) if x == format!("{HOUSE}/children") => json(json!({"value": [
                    one(LETTER, "Carta.PDF", false, HOUSE), one(PAGE, "a.svg", false, HOUSE)
                ]})),
                Some(x) if x == format!("{}/children", own()) => {
                    json(json!({"value": [one(HOUSE, "Casa", true, own())]}))
                }
                _ if path == format!("/dav/spaces/{SPACE}!{LETTER}") => {
                    (200, "text/html", "<script>".into())
                }
                _ if path.starts_with("/archiver?") => (200, "application/zip", "PK".into()),
                _ => (404, "application/json", "{}".into()),
            }
        })
    }

    pub(super) fn at(port: u16) -> App<'static> {
        App {
            port,
            name: "files.h.test".into(),
            password: &|| Ok("secret".into()),
        }
    }

    fn head(token: &str) -> String {
        format!("Basic {}", BASE64_STANDARD.encode(format!("admin:{token}")))
    }

    #[test]
    fn a_folder_is_told_with_the_way_to_it_and_without_ids_of_the_app() {
        let (port, asked) = app(|_| true);
        let (files, app) = (Files::default(), at(port));
        let top = files.folder(&app, TOP).unwrap();
        assert_eq!(top["path"], json!([]));
        assert_eq!(top["all"][0][0], HOUSE);
        assert_eq!(top["all"][0][2], true);
        let house = files.folder(&app, HOUSE).unwrap();
        assert_eq!(house["path"], json!([[HOUSE, "Casa"]]));
        let letter = json!([
            LETTER,
            "Carta.PDF",
            false,
            7,
            "2026-12-25T10:38:51.7Z",
            "pdf"
        ]);
        assert_eq!(house["all"][0], letter);
        assert_eq!(
            house["all"][1][5],
            Value::Null,
            "a drawing is only downloaded"
        );
        assert!(!house.to_string().contains('$'), "{house}");
        // Entered once, and what was left from before is gone. What is of others stays.
        let asked = asked.lock().unwrap().join("\n");
        assert_eq!(asked.matches("/_/logon").count(), 1);
        assert!(asked.contains("DELETE /auth-app/tokens?token=old "));
        assert_eq!(asked.matches("DELETE").count(), 1, "{asked}");
        assert!(!asked.contains("secret"));
    }

    #[test]
    fn nothing_but_an_id_is_asked_for() {
        let (port, asked) = app(|_| true);
        let (files, app) = (Files::default(), at(port));
        files.folder(&app, TOP).unwrap();
        let before = asked.lock().unwrap().len();
        let long = format!("{HOUSE}/../users");
        let whole = format!("{SPACE}!{HOUSE}");
        for bad in ["", "..", "../users", "/graph/v1.0/users", &long, &whole] {
            assert_eq!(files.folder(&app, bad), Err(Trouble::None), "{bad}");
            assert!(files.see(&app, bad, None).is_err() && files.get(&app, bad).is_err());
            assert!(files.zip(&app, &[bad.to_owned()]).is_err());
        }
        assert_eq!(asked.lock().unwrap().len(), before);
    }

    #[test]
    fn what_opens_is_said_by_us_and_a_page_never_opens() {
        let (port, _) = app(|_| true);
        let (files, app) = (Files::default(), at(port));
        let (from, kind) = files.see(&app, LETTER, None).unwrap();
        assert_eq!(
            (from.content_type(), kind),
            ("text/html", "application/pdf")
        );
        assert!(matches!(files.see(&app, PAGE, None), Err(Trouble::None)));
        assert!(matches!(files.see(&app, HOUSE, None), Err(Trouble::None)));
        assert!(matches!(files.get(&app, HOUSE), Err(Trouble::None)));
        let (from, name) = files.get(&app, LETTER).unwrap();
        let mut all = String::new();
        from.into_reader().read_to_string(&mut all).unwrap();
        assert_eq!((all.as_str(), name.as_str()), ("<script>", "Carta.PDF"));
        for bad in [
            "a.html",
            "a.svg",
            "a.xhtml",
            "a.xml",
            "a.js",
            "pdf",
            "a.pdf.htm",
            "a.",
        ] {
            assert_eq!(opens(bad), None, "{bad}");
        }
    }

    #[test]
    fn several_go_together_only_from_the_folder_they_are_in() {
        let (port, asked) = app(|_| true);
        let (files, app) = (Files::default(), at(port));
        let ids = |all: &[&str]| all.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let two = ids(&[LETTER, PAGE]);
        let takes = files.takes(&app, HOUSE, &two).unwrap();
        assert_eq!(takes, (two.clone(), "Casa.zip".into()));
        let takes = files.takes(&app, TOP, &ids(&[HOUSE])).unwrap();
        assert_eq!(takes, (ids(&[HOUSE]), "Casa.zip".into()));
        let takes = files.takes(&app, HOUSE, &[]).unwrap();
        assert_eq!(takes, (ids(&[HOUSE]), "Casa.zip".into()));
        let takes = files.takes(&app, TOP, &[]).unwrap();
        assert_eq!(takes, (ids(&[TOP]), "odiseus.zip".into()));
        assert_eq!(files.takes(&app, TOP, &two), Err(Trouble::None));
        let many = vec![LETTER.to_owned(); TOGETHER + 1];
        assert_eq!(files.takes(&app, HOUSE, &many), Err(Trouble::None));
        files.zip(&app, &two).unwrap();
        let last = asked.lock().unwrap().last().unwrap().clone();
        let wanted = format!("&id={SPACE}!{LETTER}&id={SPACE}!{PAGE} ");
        assert!(last.contains(&wanted), "{last}");
    }

    #[test]
    fn a_way_in_that_is_refused_is_made_again_once() {
        // The first one stops being good, as after bringing back a backup.
        let ended = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let now = std::sync::Arc::clone(&ended);
        let (port, asked) =
            app(move |who| who != head("t1") || !now.load(std::sync::atomic::Ordering::Relaxed));
        let (files, app) = (Files::default(), at(port));
        files.folder(&app, TOP).unwrap();
        ended.store(true, std::sync::atomic::Ordering::Relaxed);
        files.folder(&app, TOP).unwrap();
        let logons = |asked: &Asked| {
            let asked = asked.lock().unwrap().join("\n");
            asked.matches("/_/logon").count()
        };
        assert_eq!(logons(&asked), 2);
        // And with none that is good it does not go on for ever.
        let (port, asked) = super::tests::app(|who| who == "never");
        let (files, app) = (Files::default(), at(port));
        assert!(files.folder(&app, TOP).is_err());
        assert!(files.folder(&app, TOP).is_err());
        assert_eq!(logons(&asked), 1, "not again at once");
    }

    #[test]
    fn the_way_in_is_removed_at_the_end() {
        let (port, asked) = app(|_| true);
        let (files, app) = (Files::default(), at(port));
        files.close();
        assert!(asked.lock().unwrap().is_empty());
        files.folder(&app, TOP).unwrap();
        files.close();
        let last = asked.lock().unwrap().last().unwrap().clone();
        assert!(last.starts_with(&format!("DELETE /auth-app/tokens?token=t1 {}", head("t1"))));
        assert!(files.way.lock().unwrap().pass.is_none());
    }

    #[test]
    fn something_missing_while_entering_is_not_a_lost_file() {
        let (port, _) = server(|_, _| (404, "text/plain", String::new()));
        let said = Files::default().folder(&at(port), TOP);
        assert!(matches!(said, Err(Trouble::Broken(_))), "{said:?}");
    }

    #[test]
    fn another_password_and_an_app_that_is_off_are_told_apart() {
        let (port, _) = server(|_, _| (204, "text/plain", String::new()));
        let files = Files::default();
        assert_eq!(files.folder(&at(port), TOP), Err(Trouble::Key));
        let (port, _) = server(|_, _| (502, "text/plain", String::new()));
        let files = Files::default();
        assert_eq!(files.folder(&at(port), TOP), Err(Trouble::Away));
    }

    #[test]
    fn a_name_is_only_a_name() {
        let long = "a".repeat(LONG);
        for fine in [
            "Carta.pdf",
            ".env",
            "Raro \"#1\" 100% <b>x 🎉 año.txt",
            "a: b?",
            "...",
            " x",
            &long,
        ] {
            assert_eq!(good(fine), Ok(()), "{fine}");
        }
        let part = format!(".odiseus-{}.part", Uuid::new_v4().simple());
        let longer = format!("{long}a");
        for bad in [
            "",
            " ",
            ".",
            "..",
            "a/b",
            "../x",
            "a\\b",
            "a\nb",
            "a\0",
            "fdp.\u{202e}exe",
            &part,
            &longer,
        ] {
            assert_eq!(good(bad), Err(Trouble::Name), "{bad:?}");
        }
    }

    #[test]
    fn only_an_upload_that_was_cut_is_taken_away() {
        let one = |id: &str, sent: u64, busy: bool| json!({"id": id, "offset": sent, "size": 9, "processing": busy});
        let all = json!([
            one(LETTER, 5, false), one(PAGE, 9, false), one(HOUSE, 5, true),
            one("--clean", 5, false), {"id": PAGE, "processing": false}
        ]);
        assert_eq!(cut(&format!("a warning\n{all}\n")), [LETTER]);
        assert!(cut("[]").is_empty() && cut("what").is_empty());
    }

    #[test]
    fn the_second_one_gets_a_number() {
        for (name, n, folder, called) in [
            ("Carta.pdf", 1, false, "Carta.pdf"),
            ("Carta.pdf", 2, false, "Carta (2).pdf"),
            ("Carta", 12, false, "Carta (12)"),
            (".env", 2, false, ".env (2)"),
            ("v1.2", 2, true, "v1.2 (2)"),
            ("Sr. García", 2, false, "Sr. García (2)"),
        ] {
            assert_eq!(numbered(name, n, folder), called);
        }
        // It never gets too long, nor is a letter cut in two.
        let long = numbered(&format!("{}.pdf", "ñ".repeat(125)), 2, false);
        assert!(long.len() <= LONG && long.ends_with("ñ (2).pdf"), "{long}");
        let long = numbered(&format!("a.{}", "b".repeat(253)), 2, false);
        assert!(long.len() == LONG && long.ends_with("b (2)"), "{long}");
        assert_eq!(numbered(&"c".repeat(LONG), 2, true).len(), LONG);
    }

    /// An app that keeps names: a letter and what comes. `taken` are those of the first folder.
    fn keeps(taken: &[&str]) -> (u16, Asked) {
        let mut taken: Vec<_> = taken.iter().map(|n| in_address(n)).collect();
        // The entrance is the one of the other.
        let (door, _) = app(|_| true);
        let mut late = None;
        let mut early = 0;
        server(move |ask, who| {
            let (method, path) = ask.split_once(' ').unwrap();
            let top = format!("/dav/spaces/{SPACE}!{}/", own());
            let said = |status| (status, "text/plain", String::new());
            match method {
                "PUT" if path.starts_with(&top) => {
                    let id = "text/plain\r\nOC-FileId: ";
                    let id: &'static str = format!("{id}{SPACE}!{PAGE}").leak();
                    (201, id, String::new())
                }
                "MOVE" => {
                    let (_, to) = path.split_once(" -> ").unwrap();
                    // Without this the app takes away what is there.
                    let to = to.strip_suffix(" F").expect("it is forced");
                    let name = to.rsplit_once('/').unwrap().1.to_owned();
                    if to.contains(HOUSE)
                        && path.starts_with(&format!("/dav/spaces/{SPACE}!{HOUSE} "))
                    {
                        return said(409);
                    }
                    if taken.contains(&name) {
                        return said(412);
                    }
                    // Still keeping it.
                    if name == "pronto.txt" && early < 2 {
                        early += 1;
                        return said(425);
                    }
                    // It is done, but nobody hears it.
                    if name == "tarde.txt" {
                        late = Some(name);
                        return said(504);
                    }
                    if name == "roto.txt" {
                        return said(500);
                    }
                    taken.push(name);
                    said(201)
                }
                "GET" if path.ends_with(&format!("!{PAGE}")) && late.is_some() => {
                    let one = one(PAGE, late.as_deref().unwrap(), false, own());
                    (200, "application/json", one.to_string())
                }
                "GET" if path.ends_with("/children") => {
                    let all: Vec<_> = (taken.iter())
                        .map(|n| {
                            n.replace("%20", " ")
                                .replace("%28", "(")
                                .replace("%29", ")")
                        })
                        .map(|n| one(LETTER, &n, false, own()))
                        .collect();
                    (200, "application/json", json!({ "value": all }).to_string())
                }
                "MKCOL" => {
                    let name = path.strip_prefix(&top).unwrap().to_owned();
                    if taken.contains(&name) {
                        return said(405);
                    }
                    taken.push(name);
                    said(201)
                }
                "PROPFIND" => {
                    let name = path.strip_prefix(&top).unwrap();
                    if !taken.iter().any(|n| n == name) {
                        return said(404);
                    }
                    let what = if name.contains('.') {
                        ""
                    } else {
                        "<d:collection/>"
                    };
                    let sum = if name.contains("2") { "b" } else { "a" }.repeat(40);
                    let sum = format!("<oc:checksum>SHA1:{sum} MD5:0</oc:checksum>");
                    let all = format!("<oc:fileid>{SPACE}!{HOUSE}</oc:fileid>{what}{sum}");
                    (207, "application/xml", all)
                }
                "DELETE" if path.starts_with("/dav/") => said(204),
                _ => pass_on(door, method, path, who),
            }
        })
    }

    pub(super) fn pass_on(
        port: u16,
        method: &str,
        path: &str,
        who: &str,
    ) -> (u16, &'static str, String) {
        let ask = ureq::AgentBuilder::new().redirects(0).build();
        let ask = ask.request(method, &format!("http://127.0.0.1:{port}{path}"));
        let said = match ask.set("Authorization", who).call() {
            Ok(said) | Err(ureq::Error::Status(_, said)) => said,
            Err(e) => panic!("{e}"),
        };
        let mut kind = said.content_type().to_owned();
        for name in ["location", "set-cookie"] {
            if let Some(value) = said.header(name) {
                kind += &format!("\r\n{name}: {value}");
            }
        }
        (said.status(), kind.leak(), said.into_string().unwrap())
    }

    fn sent(name: &str, size: u64) -> New {
        New {
            folder: TOP.into(),
            name: name.into(),
            size,
            sum: None,
            changed: None,
        }
    }

    #[test]
    fn what_comes_never_takes_the_place_of_another() {
        let (port, asked) = keeps(&["Carta.pdf", "Carta (2).pdf"]);
        let (files, app) = (Files::default(), at(port));
        let (id, name) = files.add(&app, &sent("Carta.pdf", 3), &b"uno"[..]).unwrap();
        assert_eq!((id.as_str(), name.as_str()), (PAGE, "Carta (3).pdf"));
        let (_, name) = files.add(&app, &sent("Año #1.txt", 0), &b""[..]).unwrap();
        assert_eq!(name, "Año #1.txt");
        let asked = asked.lock().unwrap().join("\n");
        // It is sent with a name of ours, and its own is only asked for, never forced.
        let puts: Vec<_> = asked.lines().filter(|l| l.starts_with("PUT ")).collect();
        assert!(puts.iter().all(|l| l.contains("/.odiseus-")), "{puts:?}");
        assert_eq!(asked.matches(".part ").count(), 2, "{asked}");
        assert!(asked.contains("/A%C3%B1o%20%231.txt "), "{asked}");
        assert!(files.coming.lock().unwrap().is_empty());
    }

    #[test]
    fn what_is_cut_gets_no_name() {
        let (port, asked) = keeps(&[]);
        let (files, app) = (Files::default(), at(port));
        let cut = files.add(&app, &sent("a.txt", 9), &b"half"[..]);
        assert_eq!(cut, Err(Trouble::Cut));
        for bad in ["../a", "", "a/b"] {
            let said = files.add(&app, &sent(bad, 1), &b"x"[..]);
            assert_eq!(said, Err(Trouble::Name));
        }
        let mut nowhere = sent("a.txt", 1);
        nowhere.folder = LETTER.into();
        let said = files.add(&app, &nowhere, &b"x"[..]);
        assert_eq!(said, Err(Trouble::None), "a file is not a folder");
        assert!(!asked.lock().unwrap().join("\n").contains("MOVE"));
        assert!(files.coming.lock().unwrap().is_empty());
    }

    #[test]
    fn the_same_file_is_known_by_what_it_has_inside() {
        let (port, _) = keeps(&["Carta.pdf", "Carta (2).pdf"]);
        let (files, app) = (Files::default(), at(port));
        let have = |sum: &str| files.have(&app, (TOP, "Carta.pdf"), (7, &sum.repeat(40)));
        assert_eq!(have("A").unwrap().as_deref(), Some("Carta.pdf"));
        assert_eq!(have("b").unwrap().as_deref(), Some("Carta (2).pdf"));
        assert_eq!(have("c"), Ok(None));
        let other = files.have(&app, (TOP, "Carta.pdf"), (8, &"b".repeat(40)));
        assert_eq!(other, Ok(None), "one of another size is not looked at");
        assert_eq!(have("x"), Err(Trouble::None));
    }

    #[test]
    fn folders_are_made_and_things_change_place_and_name() {
        let (port, asked) = keeps(&["Casa", "Nota.txt"]);
        let (files, app) = (Files::default(), at(port));
        let made = files.make(&app, (TOP, "Casa"), false).unwrap();
        assert_eq!(made, (HOUSE.into(), "Casa (2)".into(), true));
        let made = files.make(&app, (TOP, "Casa"), true).unwrap();
        assert_eq!(made, (HOUSE.into(), "Casa".into(), false));
        // A file has that name: it is not taken for the folder.
        let made = files.make(&app, (TOP, "Nota.txt"), true).unwrap();
        assert_eq!(made.1, "Nota.txt (2)");
        assert_eq!(files.make(&app, (TOP, ".."), false), Err(Trouble::Name));

        let put = |id, to, name| files.put(&app, id, to, name);
        assert_eq!(put(LETTER, Some(TOP), None).unwrap(), "Carta.PDF");
        assert_eq!(put(LETTER, None, Some("Nota.txt")).unwrap(), "Nota (2).txt");
        let before = asked.lock().unwrap().len();
        assert_eq!(
            put(LETTER, Some(HOUSE), Some("Carta.PDF")).unwrap(),
            "Carta.PDF"
        );
        assert_eq!(
            asked.lock().unwrap().len(),
            before + 1,
            "it was there already"
        );
        assert_eq!(put(HOUSE, Some(HOUSE), None), Err(Trouble::Inside));
        assert_eq!(put(TOP, None, Some("x")), Err(Trouble::None));
        assert_eq!(put(LETTER, Some(PAGE), None), Err(Trouble::None));
        assert_eq!(put(LETTER, None, Some("a/b")), Err(Trouble::Name));
        assert_eq!(put("../x", None, Some("x")), Err(Trouble::None));
    }

    #[test]
    fn what_was_left_half_sent_is_not_seen_and_goes_away() {
        let part = |n: char| format!(".odiseus-{}.part", n.to_string().repeat(32));
        let (old, now) = (part('a'), part('b'));
        let listed = [
            one(LETTER, &old, false, own()),
            one(PAGE, &now, false, own()),
        ];
        let (door, _) = app(|_| true);
        let (port, asked) = server(move |ask, who| {
            let (method, path) = ask.split_once(' ').unwrap();
            match method {
                "GET" if path.ends_with("/children") => (
                    200,
                    "application/json",
                    json!({ "value": listed }).to_string(),
                ),
                "DELETE" if path.starts_with("/dav/") => (204, "text/plain", String::new()),
                _ => pass_on(door, method, path, who),
            }
        });
        let (files, app) = (Files::default(), at(port));
        files.coming.lock().unwrap().insert(now);
        assert_eq!(files.folder(&app, TOP).unwrap()["all"], json!([]));
        let gone: Vec<_> = (asked.lock().unwrap().iter())
            .filter(|a| a.starts_with("DELETE /dav/"))
            .cloned()
            .collect();
        assert_eq!(gone.len(), 1, "{gone:?}");
        // Not by its id, which it would keep if it had got its name just now.
        assert!(gone[0].contains(&old), "what is coming now stays: {gone:?}");
    }

    #[test]
    fn its_own_number_is_not_taken_by_another() {
        let (port, _) = keeps(&["Carta.pdf", "Carta (2).pdf"]);
        let (files, app) = (Files::default(), at(port));
        let to = |now| {
            let to = (TOP, "Carta.pdf");
            files.place(&app, (LETTER, None), to, (false, now), &files.my_turn())
        };
        assert_eq!(to(Some("Carta (2).pdf")).unwrap(), "Carta (2).pdf");
        assert_eq!(to(None).unwrap(), "Carta (3).pdf");
    }

    #[test]
    fn what_is_done_without_an_answer_is_not_undone() {
        let (port, asked) = keeps(&[]);
        let (files, app) = (Files::default(), at(port));
        let (_, name) = files.add(&app, &sent("tarde.txt", 1), &b"x"[..]).unwrap();
        assert_eq!(name, "tarde.txt");
        let gone = |a: &String| a.starts_with("DELETE /dav/");
        assert!(!asked.lock().unwrap().iter().any(gone));
        // And one that did not get there goes away, by the name that we gave it.
        let (port, asked) = keeps(&[]);
        let app = at(port);
        let files = Files::default();
        assert!(files.add(&app, &sent("roto.txt", 1), &b"x"[..]).is_err());
        let asked = asked.lock().unwrap();
        let gone = asked.iter().find(|a| gone(a)).unwrap();
        assert!(
            gone.contains("/.odiseus-") && !gone.contains(PAGE),
            "{gone}"
        );
    }

    #[test]
    fn what_the_app_still_keeps_is_waited_for() {
        let (port, asked) = keeps(&[]);
        let (files, app) = (Files::default(), at(port));
        let (id, name) = files.add(&app, &sent("pronto.txt", 1), &b"x"[..]).unwrap();
        assert_eq!((id.as_str(), name.as_str()), (PAGE, "pronto.txt"));
        let asked = asked.lock().unwrap();
        let begin = |what: &str| asked.iter().filter(|a| a.starts_with(what)).count();
        // It is not sent again, nor thrown away.
        let all = (begin("PUT "), begin("MOVE "), begin("DELETE /dav/"));
        assert_eq!(all, (1, 3, 0));
        // It does not wait for ever, and others have their turn meanwhile.
        let never = once_kept(Duration::from_millis(250), || {
            assert!(files.turn.try_lock().is_ok());
            Err::<(), _>(Trouble::Soon)
        });
        assert_eq!(never, Err(Trouble::Soon));
    }

    #[test]
    fn names_are_given_one_at_a_time() {
        let (port, asked) = keeps(&[]);
        let (files, app) = (Files::default(), at(port));
        let has = |what: &str| asked.lock().unwrap().iter().any(|a| a.starts_with(what));
        std::thread::scope(|s| {
            let turn = files.my_turn();
            let one = s.spawn(|| files.add(&at(port), &sent("a.txt", 1), &b"x"[..]));
            while !has("PUT ") {
                std::thread::sleep(Duration::from_millis(5));
            }
            std::thread::sleep(Duration::from_millis(150));
            assert!(!has("MOVE "), "it did not wait");
            // Nor does whoever opens a folder wait for it.
            files.tidy(&app, TOP);
            drop(turn);
            assert_eq!(one.join().unwrap().unwrap().1, "a.txt");
        });
        assert!(has("MOVE "));
    }

    #[test]
    fn the_app_is_told_what_has_to_arrive() {
        let (port, asked) = keeps(&[]);
        let (files, app) = (Files::default(), at(port));
        let mut new = sent("a.txt", 1);
        new.sum = Some("AB".repeat(20));
        new.changed = Some(1_600_000_000);
        files.add(&app, &new, &b"x"[..]).unwrap();
        let asked = asked.lock().unwrap();
        let put = asked.iter().find(|a| a.starts_with("PUT ")).unwrap();
        let sum = format!(" SHA1:{} 1600000000", "ab".repeat(20));
        assert!(put.ends_with(&sum), "{put}");
    }

    #[test]
    fn a_way_in_that_ends_in_the_middle_is_forgotten() {
        for (status, why) in [(401, Trouble::Away), (400, Trouble::Cut)] {
            let (door, _) = app(|_| true);
            let (port, _) = server(move |ask, who| {
                let (method, path) = ask.split_once(' ').unwrap();
                match method {
                    "PUT" => (status, "text/plain", String::new()),
                    _ => pass_on(door, method, path, who),
                }
            });
            let files = Files::default();
            let said = files.add(&at(port), &sent("a.txt", 1), &b"x"[..]);
            assert_eq!(said, Err(why));
            assert_eq!(files.way.lock().unwrap().pass.is_none(), status == 401);
        }
    }
}
