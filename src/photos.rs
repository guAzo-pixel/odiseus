//! The photos inside the panel (spec: docs/specs/photos-inside.md). The app that keeps them is asked
//! through Caddy, in this same server. The browser never knows of it: it only talks to the panel.

use std::io::Read;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use webauthn_rs::prelude::Uuid;

use crate::media::IMMICH_USER;

/// What the panel may do with the photos: only what it already offers (R12).
const PERMISSIONS: [&str; 6] = [
    "asset.read",
    "asset.view",
    "asset.upload",
    "asset.download",
    "asset.delete",
    "asset.update",
];
const KEY_NAME: &str = "Odiseus panel";
/// For anything but a video, which can be long.
pub(crate) const ALL: Duration = Duration::from_secs(20);
/// How many photos go in one order.
const MOST: usize = 1000;
/// How many months are looked at together.
const AT_ONCE: usize = 6;
/// A page asks for many pictures at once: if there is no way in, the app is not asked for each.
pub(crate) const NOT_AGAIN: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// It is off, starting or being updated.
    Away,
    /// It is still keeping that file, which has just arrived.
    Soon,
    /// There is no such photo, or not that part of it.
    None,
    Part,
    /// It does not take the password of Odiseus: somebody changed it there.
    Key,
    /// What was sent is not a photo nor a video that the app knows.
    Kind,
    /// The trash was turned off there: what is deleted would not come back.
    NoBin,
    /// That cannot be the name of a file.
    Name,
    /// Too many have that name already.
    Taken,
    /// A folder does not go inside itself.
    Inside,
    /// The browser stopped sending.
    Cut,
    Broken(String),
}

pub(crate) fn trouble(e: ureq::Error) -> Trouble {
    match e {
        // What Caddy says when nobody is behind.
        ureq::Error::Transport(_) | ureq::Error::Status(502..=504, _) => Trouble::Away,
        // It says 400 to a photo that is not there, or is of somebody else.
        ureq::Error::Status(400 | 404, _) => Trouble::None,
        ureq::Error::Status(416, _) => Trouble::Part,
        ureq::Error::Status(425, _) => Trouble::Soon,
        e => Trouble::Broken(crate::http_error(e)),
    }
}

#[derive(Default)]
struct Way {
    key: Option<String>,
    failed: Option<(Instant, Trouble)>,
}

pub struct Photos {
    agent: ureq::Agent,
    /// Only in memory: another one is made when the service starts.
    way: Mutex<Way>,
}

impl Default for Photos {
    fn default() -> Self {
        Photos {
            agent: agent(),
            way: Mutex::default(),
        }
    }
}

/// Without a limit for the whole answer: a video can be long.
pub(crate) fn agent() -> ureq::Agent {
    waits(Duration::from_secs(30))
}

/// For what the app has to keep before it answers.
pub(crate) fn patient() -> ureq::Agent {
    waits(Duration::from_secs(5 * 60))
}

fn waits(answer: Duration) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(3))
        .timeout_read(answer)
        .timeout_write(Duration::from_secs(30))
        .max_idle_connections_per_host(8)
        .redirects(0)
        .build()
}

/// Where the app is, and how to know the password that Odiseus gave it.
pub struct App<'a> {
    pub port: u16,
    pub password: &'a dyn Fn() -> Result<String, String>,
}

impl App<'_> {
    fn at(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}/api{path}", self.port)
    }
}

/// Only what one of its months is called, as the page says it.
pub fn is_month(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() == 7
        && b[4] == b'-'
        && [0, 1, 2, 3, 5, 6].iter().all(|i| b[*i].is_ascii_digit())
        && (b"01"..=b"12").contains(&&[b[5], b[6]])
}

/// `bytes=0-99`, one piece only.
pub fn is_range(text: &str) -> bool {
    let digits = |s: &str| s.len() < 20 && s.bytes().all(|b| b.is_ascii_digit());
    text.strip_prefix("bytes=")
        .and_then(|r| r.split_once('-'))
        .is_some_and(|(a, z)| digits(a) && digits(z) && !(a.is_empty() && z.is_empty()))
}

impl Photos {
    /// The key that is known, unless it is the one that was just refused.
    fn key(&self, app: &App, refused: Option<&str>) -> Result<String, Trouble> {
        // Held while one is made: who comes meanwhile takes the same.
        let mut way = self.way.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(key) = way.key.as_deref().filter(|k| Some(*k) != refused) {
            return Ok(key.to_owned());
        }
        if let Some((when, why)) = &way.failed
            && when.elapsed() < NOT_AGAIN
        {
            return Err(why.clone());
        }
        way.key = None;
        match self.new_key(app) {
            Ok(key) => {
                *way = Way {
                    key: Some(key.clone()),
                    failed: None,
                };
                Ok(key)
            }
            Err(why) => {
                way.failed = Some((Instant::now(), why.clone()));
                Err(why)
            }
        }
    }

    fn new_key(&self, app: &App) -> Result<String, Trouble> {
        let password = (app.password)().map_err(Trouble::Broken)?;
        let login = self
            .agent
            .post(&app.at("/auth/login"))
            .timeout(ALL)
            .send_json(json!({"email": IMMICH_USER, "password": password}));
        let login = match login {
            Err(ureq::Error::Status(401, _)) => return Err(Trouble::Key),
            r => json_of(r)?,
        };
        let Some(token) = login["accessToken"].as_str() else {
            return Err(Trouble::Broken("the photos app gave no session".into()));
        };
        let token = format!("Bearer {token}");
        let ask = |method: &str, path: &str| {
            let r = self.agent.request(method, &app.at(path));
            r.set("Authorization", &token).timeout(ALL)
        };
        let made = (|| {
            // The ones of before, which nobody knows any more.
            let old = json_of(ask("GET", "/api-keys").call())?;
            for one in old.as_array().into_iter().flatten() {
                if one["name"] == KEY_NAME
                    && let Some(id) = one["id"].as_str().filter(|i| is_id(i))
                {
                    ask("DELETE", &format!("/api-keys/{id}"))
                        .call()
                        .map_err(trouble)?;
                }
            }
            let new = json!({"name": KEY_NAME, "permissions": PERMISSIONS});
            let made = json_of(ask("POST", "/api-keys").send_json(new))?;
            let secret = made["secret"].as_str().filter(|s| !s.is_empty());
            secret
                .map(str::to_owned)
                .ok_or_else(|| Trouble::Broken("the photos app gave no key".into()))
        })();
        // Or each start would leave one more open session.
        let _ = ask("POST", "/auth/logout").call();
        made
    }

    fn get(&self, app: &App, path: &str, range: Option<&str>) -> Result<ureq::Response, Trouble> {
        self.with_key(app, |key| {
            let r = self.agent.get(&app.at(path)).set("x-api-key", key);
            // An app that hangs does not keep the others waiting for long.
            let r = match path.ends_with("/video/playback") || path.ends_with("/original") {
                true => r,
                false => r.timeout(ALL),
            };
            let r = match range {
                Some(range) => r.set("Range", range),
                None => r,
            };
            unless_refused(r.call())
        })
    }

    fn with_key(
        &self,
        app: &App,
        ask: impl Fn(&str) -> Result<Option<ureq::Response>, Trouble>,
    ) -> Result<ureq::Response, Trouble> {
        let key = self.key(app, None)?;
        if let Some(r) = ask(&key)? {
            return Ok(r);
        }
        // Its data is another one now, as after bringing back a backup.
        ask(&self.key(app, Some(&key))?)?.ok_or_else(|| {
            Trouble::Broken("the photos app refuses the key that it has just given".into())
        })
    }

    /// Every month that has some of these, the newest first, and how many.
    pub fn months(&self, app: &App, only: Only) -> Result<Value, Trouble> {
        let path = format!("/timeline/buckets?{}", only.asked());
        let all = json_of(Ok(self.get(app, &path, None)?))?;
        let month = |m: &Value| {
            let name = m["timeBucket"].as_str()?.get(..7)?.to_owned();
            is_month(&name).then_some((name, m["count"].as_u64()?))
        };
        let all = all.as_array().ok_or_else(odd)?;
        let mut all: Vec<_> = all.iter().filter_map(month).collect();
        if only == Only::Videos {
            self.count_videos(app, &mut all)?;
        }
        Ok(all.iter().map(|(name, n)| json!([name, n])).collect())
    }

    /// The app does not count them apart, so each month is looked at, some at the same time.
    fn count_videos(&self, app: &App, all: &mut Vec<(String, u64)>) -> Result<(), Trouble> {
        let password = (app.password)();
        let (port, each) = (app.port, all.len().div_ceil(AT_ONCE).max(1));
        std::thread::scope(|s| {
            let parts: Vec<_> = (all.chunks_mut(each))
                .map(|part| {
                    let password = &password;
                    s.spawn(move || {
                        let password = || password.clone();
                        let password = &password;
                        part.iter_mut().try_for_each(|(name, n)| {
                            let of = self.month(&App { port, password }, name, Only::Videos)?;
                            *n = of.as_array().map_or(0, Vec::len) as u64;
                            Ok(())
                        })
                    })
                })
                .collect();
            let ends = parts.into_iter().map(|p| p.join());
            ends.map(|e| e.unwrap_or_else(|_| Err(odd())))
                .collect::<Result<Vec<()>, _>>()
        })?;
        all.retain(|(_, n)| *n > 0);
        Ok(())
    }

    /// The photos of a month: id, when, hours from UTC, if it is a video, how long it lasts, and
    /// if it is a favorite.
    pub fn month(&self, app: &App, month: &str, only: Only) -> Result<Value, Trouble> {
        if !is_month(month) {
            return Err(Trouble::None);
        }
        let path = format!("/timeline/bucket?{}&timeBucket={month}-01", only.asked());
        let all = json_of(Ok(self.get(app, &path, None)?))?;
        let ids = all["id"].as_array().ok_or_else(odd)?;
        let one = |(i, id): (usize, &Value)| {
            let id = id.as_str().filter(|i| is_id(i))?;
            let of = |what: &str| all[what].get(i).cloned().unwrap_or(Value::Null);
            let video = of("isImage") == json!(false);
            (video || only != Only::Videos).then(|| {
                json!([
                    id,
                    of("fileCreatedAt"),
                    of("localOffsetHours"),
                    video,
                    of("duration"),
                    of("isFavorite") == json!(true)
                ])
            })
        };
        Ok(ids.iter().enumerate().filter_map(one).collect())
    }

    /// Which of these files, told by their SHA-1, are already there: "no", "yes" or "bin".
    pub fn have(&self, app: &App, sums: &[String]) -> Result<Value, Trouble> {
        if sums.len() > 500 || !sums.iter().all(|s| is_sum(s)) {
            return Err(Trouble::None);
        }
        let list: Vec<_> = (sums.iter().enumerate())
            .map(|(i, s)| json!({"id": i.to_string(), "checksum": s}))
            .collect();
        let list = json!({ "assets": list });
        let all = json_of(Ok(self.with_key(app, |key| {
            let ask = self.agent.post(&app.at("/assets/bulk-upload-check"));
            let ask = ask.set("x-api-key", key).timeout(ALL);
            unless_refused(ask.send_json(&list))
        })?))?;
        let all = all["results"].as_array().ok_or_else(odd)?;
        let of = |i: usize| {
            let one = all.iter().find(|r| r["id"] == i.to_string().as_str());
            match one.map(|r| (&r["reason"], &r["isTrashed"])) {
                Some((why, bin)) if why == "duplicate" => {
                    if bin == true {
                        "bin"
                    } else {
                        "yes"
                    }
                }
                _ => "no",
            }
        };
        Ok((0..sums.len()).map(of).collect())
    }

    /// Takes a file to the app while it comes. True: it was not there.
    /// Its id is told too, when the app says it: that is how one finds it afterwards.
    pub fn add(
        &self,
        app: &App,
        new: &New,
        from: impl Read,
    ) -> Result<(bool, Option<String>), Trouble> {
        // What comes can be read only once, so the key has to be good before.
        self.have(app, &["0".repeat(40)])?;
        let key = self.key(app, None)?;
        // It cannot be in a photo: nobody knows it before.
        let mark = Uuid::new_v4().simple().to_string();
        let part =
            |name: &str| format!("--{mark}\r\nContent-Disposition: form-data; name=\"{name}\"");
        let mut head = String::new();
        for name in ["fileCreatedAt", "fileModifiedAt"] {
            head += &format!("{}\r\n\r\n{}\r\n", part(name), new.taken);
        }
        head += &format!(
            "{}; filename=\"{}\"\r\nContent-Type: application/octet-stream\r\n\r\n",
            part("assetData"),
            in_quotes(&new.name)
        );
        let tail = format!("\r\n--{mark}--\r\n");
        let long = head.len() as u64 + new.size + tail.len() as u64;
        let mut whole = Whole::new(from, new.size);
        let sent = self
            .agent
            .post(&app.at("/assets"))
            .set("x-api-key", &key)
            .set(
                "Content-Type",
                &format!("multipart/form-data; boundary={mark}"),
            )
            .set("Content-Length", &long.to_string())
            .send(head.as_bytes().chain(&mut whole).chain(tail.as_bytes()));
        match sent {
            _ if whole.cut => Err(Trouble::Cut),
            Err(ureq::Error::Status(400 | 415, _)) => Err(Trouble::Kind),
            r => {
                let kept = json_of(r)?;
                let id = kept["id"].as_str().filter(|i| is_id(i)).map(str::to_owned);
                match kept["status"].as_str() {
                    Some("created") => Ok((true, id)),
                    Some("duplicate") => Ok((false, id)),
                    _ => Err(odd()),
                }
            }
        }
    }

    /// How many days the trash keeps what is deleted. Without a trash there is no deleting here.
    pub fn bin_days(&self, app: &App) -> Result<u64, Trouble> {
        let ask = |path: &str| json_of(self.agent.get(&app.at(path)).timeout(ALL).call());
        let days = ask("/server/config")?["trashDays"].as_u64();
        match ask("/server/features")?["trash"].as_bool() {
            Some(true) => days.filter(|d| *d > 0).ok_or(Trouble::NoBin),
            Some(false) => Err(Trouble::NoBin),
            None => Err(odd()),
        }
    }

    /// To the trash. Nothing here deletes for ever.
    pub fn delete(&self, app: &App, ids: &[String]) -> Result<(), Trouble> {
        self.bin_days(app)?;
        let what = json!({ "ids": ids, "force": false });
        self.many(app, ids, "DELETE", "/assets", &what).map(|_| ())
    }

    /// Out of the trash.
    pub fn restore(&self, app: &App, ids: &[String]) -> Result<(), Trouble> {
        let what = json!({ "ids": ids });
        self.many(app, ids, "POST", "/trash/restore/assets", &what)
            .map(|_| ())
    }

    /// Marks them as favorites, or takes the mark away.
    pub fn favorite(&self, app: &App, ids: &[String], on: bool) -> Result<(), Trouble> {
        let what = json!({ "ids": ids, "isFavorite": on });
        self.many(app, ids, "PATCH", "/assets", &what).map(|_| ())
    }

    /// Does it answer, and would it take these?
    pub fn takes(&self, app: &App, ids: &[String]) -> Result<(), Trouble> {
        if ids.is_empty() || ids.len() > MOST || !ids.iter().all(|i| is_id(i)) {
            return Err(Trouble::None);
        }
        self.have(app, &["0".repeat(40)]).map(|_| ())
    }

    /// The originals of several, together in one file.
    pub fn zip(&self, app: &App, ids: &[String]) -> Result<ureq::Response, Trouble> {
        let what = json!({ "assetIds": ids });
        self.many(app, ids, "POST", "/download/archive", &what)
    }

    fn many(
        &self,
        app: &App,
        ids: &[String],
        method: &str,
        path: &str,
        what: &Value,
    ) -> Result<ureq::Response, Trouble> {
        if ids.is_empty() || ids.len() > MOST || !ids.iter().all(|i| is_id(i)) {
            return Err(Trouble::None);
        }
        self.with_key(app, |key| {
            let ask = self.agent.request(method, &app.at(path));
            unless_refused(ask.set("x-api-key", key).send_json(what))
        })
    }

    /// The month where it is in the list. A new one may move, once the app reads its date.
    pub fn month_of(&self, app: &App, id: &str) -> Result<Value, Trouble> {
        if !is_id(id) {
            return Err(Trouble::None);
        }
        let about = json_of(Ok(self.get(app, &format!("/assets/{id}"), None)?))?;
        let month = about["localDateTime"].as_str().and_then(|d| d.get(..7));
        let month = month.filter(|m| is_month(m)).ok_or_else(odd)?;
        Ok(json!({ "month": month }))
    }

    /// The very file that was uploaded, and its name.
    pub fn original(&self, app: &App, id: &str) -> Result<(ureq::Response, String), Trouble> {
        if !is_id(id) {
            return Err(Trouble::None);
        }
        let about = json_of(Ok(self.get(app, &format!("/assets/{id}"), None)?))?;
        let name = about["originalFileName"].as_str().unwrap_or("photo");
        let file = self.get(app, &format!("/assets/{id}/original"), None)?;
        Ok((file, name.to_owned()))
    }

    /// A photo to be seen, small for the list or large, or a video, whole or a piece of it.
    pub fn see(
        &self,
        app: &App,
        id: &str,
        how: How,
        range: Option<&str>,
    ) -> Result<ureq::Response, Trouble> {
        if !is_id(id) {
            return Err(Trouble::None);
        }
        let path = match how {
            How::Small => format!("/assets/{id}/thumbnail?size=thumbnail"),
            How::Large => format!("/assets/{id}/thumbnail?size=preview"),
            How::Video => format!("/assets/{id}/video/playback"),
        };
        let range = range.filter(|r| how == How::Video && is_range(r));
        let r = self.get(app, &path, range)?;
        // Nothing that a browser could run, whatever the app says.
        let kinds: &[&str] = match how {
            How::Video => &["video/mp4", "video/webm", "video/quicktime", "video/x-m4v"],
            _ => &["image/webp", "image/jpeg", "image/png", "image/avif"],
        };
        match kinds.contains(&r.content_type()) {
            true => Ok(r),
            false => Err(Trouble::Broken("the photo is of an unknown kind".into())),
        }
    }
}

/// Which photos: all that stay, some of them, or those in the trash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Only {
    All,
    Videos,
    Favorites,
    Bin,
}

impl Only {
    fn asked(self) -> String {
        let bin = self == Only::Bin;
        let more = match self {
            Only::Favorites => "&isFavorite=true",
            _ => "",
        };
        format!("visibility=timeline&isTrashed={bin}{more}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    Small,
    Large,
    Video,
}

/// A file that somebody sends.
pub struct New {
    pub name: String,
    /// As the app wants it: 2026-12-25T02:46:23.000Z
    pub taken: String,
    pub size: u64,
}

/// Fails if it ends before what was said, so that half a photo is never kept as a whole one.
pub(crate) struct Whole<R> {
    from: R,
    left: u64,
    pub(crate) cut: bool,
}

impl<R> Whole<R> {
    pub(crate) fn new(from: R, left: u64) -> Self {
        let cut = false;
        Whole { from, left, cut }
    }
}

impl<R: Read> Read for Whole<R> {
    fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
        let most = usize::try_from(self.left).map_or(to.len(), |n| n.min(to.len()));
        if most == 0 {
            return Ok(0);
        }
        match self.from.read(&mut to[..most]) {
            Ok(n) if n > 0 => {
                self.left -= n as u64;
                Ok(n)
            }
            _ => {
                self.cut = true;
                Err(std::io::ErrorKind::UnexpectedEof.into())
            }
        }
    }
}

/// As browsers write the name of a file in a form.
fn in_quotes(name: &str) -> String {
    let clean = name.replace('"', "%22");
    clean.replace(|c: char| c.is_control(), " ")
}

/// `2026-12-25T02:46:23.000Z`, as browsers write a moment.
pub fn is_moment(text: &str) -> bool {
    let like = b"0000-00-00T00:00:00.000Z";
    text.len() == like.len()
        && (text.bytes().zip(like)).all(|(b, l)| {
            if *l == b'0' {
                b.is_ascii_digit()
            } else {
                b == *l
            }
        })
}

pub(crate) fn is_sum(text: &str) -> bool {
    text.len() == 40 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(crate) fn is_id(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

pub(crate) fn odd() -> Trouble {
    Trouble::Broken("the app answered something unknown".into())
}

/// None: the key is not good.
pub(crate) fn unless_refused(
    r: Result<ureq::Response, ureq::Error>,
) -> Result<Option<ureq::Response>, Trouble> {
    match r {
        Err(ureq::Error::Status(401, _)) => Ok(None),
        r => r.map(Some).map_err(trouble),
    }
}

pub(crate) fn json_of(r: Result<ureq::Response, ureq::Error>) -> Result<Value, Trouble> {
    r.map_err(trouble)?.into_json().map_err(|_| odd())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::Arc;

    const ID: &str = "36d35ed4-4ac7-4bbf-8470-9eb6de579d3c";

    /// An app that answers to what it is asked: status, kind and body. It says what it was asked.
    pub(crate) type Asked = Arc<Mutex<Vec<String>>>;
    static SENT: Mutex<Vec<String>> = Mutex::new(Vec::new());
    pub(crate) fn server(
        mut answer: impl FnMut(&str, &str) -> (u16, &'static str, String) + Send + 'static,
    ) -> (u16, Asked) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let asked = Asked::default();
        let list = Arc::clone(&asked);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut from = BufReader::new(&stream);
                let mut lines = from.by_ref().lines().map(Result::unwrap);
                let first = lines.next().unwrap_or_default();
                let heads: Vec<_> = lines.take_while(|l| !l.is_empty()).collect();
                let of = |name: &str| {
                    let find = |l: &String| {
                        let (n, v) = l.split_once(": ")?;
                        n.eq_ignore_ascii_case(name).then(|| v.to_owned())
                    };
                    heads.iter().find_map(find).unwrap_or_default()
                };
                // All of it: closing with something unread cuts the answer.
                let mut body = vec![0; of("content-length").parse().unwrap_or(0)];
                if from.read_exact(&mut body).is_err() {
                    continue;
                }
                let body = String::from_utf8_lossy(&body).into_owned();
                if body.contains("form-data") {
                    SENT.lock().unwrap().push(body);
                }
                let mut ask = first.trim_end_matches(" HTTP/1.1").to_owned();
                if ask.starts_with("MOVE ") {
                    ask = format!("{ask} -> {} {}", of("destination"), of("overwrite"));
                }
                let who = format!("{}{}", of("x-api-key"), of("authorization"));
                let sum = match of("oc-checksum") {
                    sum if sum.is_empty() => sum,
                    sum => format!("{sum} {}", of("x-oc-mtime")),
                };
                list.lock()
                    .unwrap()
                    .push(format!("{ask} {who} {}{sum}", of("range")));
                let (status, kind, body) = answer(&ask, &who);
                let n = body.len();
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} x\r\nContent-Type: {kind}\r\nContent-Length: {n}\r\nConnection: close\r\n\r\n{body}"
                );
            }
        });
        (port, asked)
    }

    const JSON: &str = "application/json";

    fn login(ask: &str, key: &str) -> Option<(u16, &'static str, String)> {
        let body = match ask {
            "POST /api/auth/login" => json!({"accessToken": "tok"}),
            "GET /api/api-keys" => {
                json!([{"name": KEY_NAME, "id": ID}, {"name": "of a person", "id": "x"}])
            }
            "POST /api/api-keys" => json!({ "secret": key }),
            _ if ask.starts_with("DELETE") || ask.ends_with("/logout") => json!({}),
            _ => return None,
        };
        Some((200, JSON, body.to_string()))
    }

    fn app(port: u16) -> App<'static> {
        App {
            port,
            password: &|| Ok("secret".into()),
        }
    }

    #[test]
    fn deleting_is_only_to_a_trash_that_keeps() {
        for (trash, days, good) in [(true, 30, true), (false, 30, false), (true, 0, false)] {
            let (port, asked) = server(move |ask, _| {
                login(ask, "k")
                    .filter(|_| ask != "DELETE /api/assets")
                    .unwrap_or_else(|| match ask {
                        "GET /api/server/config" => {
                            (200, JSON, json!({ "trashDays": days }).to_string())
                        }
                        "GET /api/server/features" => {
                            (200, JSON, json!({ "trash": trash }).to_string())
                        }
                        _ => (204, JSON, String::new()),
                    })
            });
            let (p, app) = (Photos::default(), app(port));
            for bad in [vec![], vec![ID.to_owned(), "../x".into()]] {
                assert!(p.delete(&app, &bad).is_err());
                assert_eq!(p.restore(&app, &bad), Err(Trouble::None));
            }
            let got = p.delete(&app, &[ID.to_owned()]);
            assert_eq!(got, if good { Ok(()) } else { Err(Trouble::NoBin) });
            assert_eq!(p.restore(&app, &[ID.to_owned()]), Ok(()));
            let asked = asked.lock().unwrap();
            let deleted = asked.iter().filter(|a| a.starts_with("DELETE /api/assets"));
            assert_eq!(deleted.count(), usize::from(good));
        }
    }

    #[test]
    fn it_makes_one_small_key_and_removes_the_old_one() {
        let (port, asked) = server(|ask, _| {
            login(ask, "k1").unwrap_or_else(|| {
                let all = json!([
                    {"timeBucket": "2026-12-01", "count": 5},
                    {"timeBucket": "odd", "count": 1}
                ]);
                (200, JSON, all.to_string())
            })
        });
        let p = Photos::default();
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    assert_eq!(p.months(&app(port), Only::All), Ok(json!([["2026-12", 5]])))
                });
            }
        });
        let asked = asked.lock().unwrap();
        let of = |start: &str| asked.iter().filter(|a| a.starts_with(start)).count();
        assert_eq!(of("POST /api/auth/login"), 1);
        assert_eq!(of("POST /api/api-keys Bearer tok"), 1);
        assert_eq!(of("POST /api/auth/logout Bearer tok"), 1);
        assert_eq!(of("DELETE"), 1, "only its own");
        assert_eq!(of(&format!("DELETE /api/api-keys/{ID} Bearer tok")), 1);
        assert_eq!(
            of("GET /api/timeline/buckets?visibility=timeline&isTrashed=false k1"),
            4,
            "{asked:?}"
        );
    }

    #[test]
    fn a_key_that_is_refused_is_made_again_only_once() {
        // The second one is good.
        let made = Mutex::new(0);
        let (port, asked) = server(move |ask, who| {
            if ask == "POST /api/api-keys" {
                *made.lock().unwrap() += 1;
            }
            let key = format!("k{}", made.lock().unwrap());
            login(ask, &key).unwrap_or(match who {
                "k2" => (200, JSON, "[]".into()),
                _ => (401, JSON, "{}".into()),
            })
        });
        let p = Photos::default();
        assert_eq!(p.months(&app(port), Only::All), Ok(json!([])));
        assert_eq!(p.months(&app(port), Only::All), Ok(json!([])));
        let logins = |a: &Asked| {
            let a = a.lock().unwrap();
            a.iter().filter(|a| a.contains("/auth/login")).count()
        };
        assert_eq!(logins(&asked), 2);

        // The password was changed: the app is not asked again for each photo.
        let (port, asked) = server(|_, _| (401, JSON, "{}".into()));
        let p = Photos::default();
        for _ in 0..5 {
            assert_eq!(p.months(&app(port), Only::All), Err(Trouble::Key));
        }
        assert_eq!(asked.lock().unwrap().len(), 1);
    }

    #[test]
    fn only_photos_go_through() {
        let (port, asked) = server(|ask, _| {
            login(ask, "k").unwrap_or_else(|| match ask {
                a if a.contains("size=thumbnail") => (200, "image/webp", "small".into()),
                a if a.contains("size=preview") => (200, "text/html", "<script>".into()),
                a if a.contains("/video/") => (206, "video/mp4", "film".into()),
                _ => (400, JSON, "{}".into()),
            })
        });
        let (p, app) = (Photos::default(), app(port));
        for bad in [
            "",
            "../users",
            "36d35ed4-4ac7-4bbf-8470-9eb6de579d3c/original",
            "36d35ed4-4ac7-4bbf-8470-9eb6de579d3?",
        ] {
            let got = p.see(&app, bad, How::Small, None).map(|_| ());
            assert_eq!(got, Err(Trouble::None), "{bad}");
        }
        for bad in ["2026-13", "2026-1", "2026-01-01", "2026-01&", "é026-1"] {
            assert_eq!(p.month(&app, bad, Only::All), Err(Trouble::None), "{bad}");
        }
        assert!(asked.lock().unwrap().is_empty());
        let small = p.see(&app, ID, How::Small, Some("bytes=0-1")).unwrap();
        assert_eq!(small.into_string().unwrap(), "small");
        let page = p.see(&app, ID, How::Large, None);
        assert!(matches!(page, Err(Trouble::Broken(_))));
        p.see(&app, ID, How::Video, Some("bytes=5-")).unwrap();
        p.see(&app, ID, How::Video, Some("lines=5-")).unwrap();
        assert_eq!(p.month(&app, "2026-12", Only::All), Err(Trouble::None));
        let asked = asked.lock().unwrap();
        let ranges: Vec<_> = asked.iter().filter(|a| a.contains("bytes")).collect();
        assert_eq!(ranges.len(), 1, "{asked:?}");
        assert!(ranges[0].contains("/video/playback k bytes=5-"));
    }

    #[test]
    fn it_tells_an_app_that_is_off_from_one_with_no_photos() {
        // Caddy is there, and nobody behind.
        let (port, _) = server(|_, _| (502, JSON, String::new()));
        assert_eq!(
            Photos::default().months(&app(port), Only::All),
            Err(Trouble::Away)
        );
        // Not even Caddy.
        let free = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        assert_eq!(
            Photos::default().months(&app(port), Only::All),
            Err(Trouble::Away)
        );
    }

    #[test]
    fn only_the_videos_or_the_favorites() {
        let (port, asked) = server(|ask, _| {
            login(ask, "k").unwrap_or_else(|| {
                if ask.starts_with("PATCH") {
                    return (204, JSON, String::new());
                }
                let all = match ask {
                    a if a.contains("/buckets?") => json!([
                        {"timeBucket": "2026-12-01", "count": 3},
                        {"timeBucket": "2026-11-01", "count": 2}
                    ]),
                    a if a.contains("2026-12") => json!({
                        "id": [ID, ID, ID], "isImage": [true, false, false],
                        "isFavorite": [false, true, false]
                    }),
                    _ => json!({"id": [ID, ID], "isImage": [true, true]}),
                };
                (200, JSON, all.to_string())
            })
        });
        let (p, app) = (Photos::default(), app(port));
        assert_eq!(p.months(&app, Only::Videos), Ok(json!([["2026-12", 2]])));
        let videos = p.month(&app, "2026-12", Only::Videos).unwrap();
        assert_eq!(videos[0], json!([ID, null, null, true, null, true]));
        assert_eq!(videos.as_array().unwrap().len(), 2);
        p.months(&app, Only::Favorites).unwrap();
        p.month(&app, "2026-12", Only::Favorites).unwrap();
        for bad in [vec![], vec!["../x".into()], vec![ID.to_owned(); MOST + 1]] {
            assert_eq!(p.favorite(&app, &bad, true), Err(Trouble::None));
        }
        assert_eq!(p.favorite(&app, &[ID.to_owned()], true), Ok(()));
        let asked = asked.lock().unwrap();
        let of = |what: &str| asked.iter().filter(|a| a.contains(what)).count();
        assert_eq!(of("isTrashed=false&isFavorite=true"), 2, "{asked:?}");
        assert_eq!(of("PATCH /api/assets k"), 1);
    }

    #[test]
    fn a_month_is_told_photo_by_photo() {
        let (port, _) = server(|ask, _| {
            login(ask, "k").unwrap_or_else(|| {
                let all = json!({
                    "id": [ID, "<b>", ID], "isImage": [true, true, false],
                    "fileCreatedAt": ["2026-12-23T21:19:25", "x", "2026-12-02T08:00:00"],
                    "localOffsetHours": [1, 0, 0], "duration": [null, null, 5000],
                    "ownerId": ["o", "o", "o"], "city": ["Itaca", null, null]
                });
                (200, JSON, all.to_string())
            })
        });
        assert_eq!(
            Photos::default().month(&app(port), "2026-12", Only::All),
            Ok(json!([
                [ID, "2026-12-23T21:19:25", 1, false, null, false],
                [ID, "2026-12-02T08:00:00", 0, true, 5000, false]
            ]))
        );
    }

    #[test]
    fn a_file_goes_whole_or_not_at_all() {
        let (port, asked) = server(|ask, _| {
            login(ask, "k").unwrap_or_else(|| match ask {
                "POST /api/assets" => {
                    let kept = json!({"status": "created", "id": Uuid::nil()});
                    (201, JSON, kept.to_string())
                }
                // The night of the last day of a year, in the place where it was taken.
                a if a.starts_with("GET /api/assets/") => {
                    let about = json!({
                        "localDateTime": "2025-12-31T23:30:00.000Z",
                        "fileCreatedAt": "2026-01-01T04:30:00.000Z",
                    });
                    (200, JSON, about.to_string())
                }
                _ => {
                    let bin = json!({"id": "1", "reason": "duplicate", "isTrashed": true});
                    let yes = json!({"id": "2", "reason": "duplicate", "isTrashed": false});
                    let no = json!({"id": "0", "action": "accept"});
                    (200, JSON, json!({"results": [bin, yes, no]}).to_string())
                }
            })
        });
        let (p, app) = (Photos::default(), app(port));
        let sums = ["a", "b", "c"].map(|c| c.repeat(40));
        assert_eq!(p.have(&app, &sums), Ok(json!(["no", "bin", "yes"])));
        assert_eq!(p.have(&app, &["x".into()]), Err(Trouble::None));

        let new = |size| New {
            name: "a\"\r\nb.jpg".into(),
            taken: "2026-12-25T02:46:23.000Z".into(),
            size,
        };
        // More than what was said is not taken.
        let id = Uuid::nil().to_string();
        assert_eq!(
            p.add(&app, &new(5), "photo and more".as_bytes()),
            Ok((true, Some(id.clone())))
        );
        assert_eq!(p.month_of(&app, &id), Ok(json!({"month": "2025-12"})));
        assert_eq!(p.month_of(&app, "../users/me"), Err(Trouble::None));
        {
            let sent = SENT.lock().unwrap();
            assert_eq!(sent.len(), 1);
            assert!(sent[0].contains("filename=\"a%22  b.jpg\"\r\n"), "{sent:?}");
            assert!(sent[0].contains("\r\n\r\nphoto\r\n--"), "{sent:?}");
        }
        assert_eq!(p.add(&app, &new(50), "photo".as_bytes()), Err(Trouble::Cut));
        assert_eq!(SENT.lock().unwrap().len(), 1, "half a photo was taken");
        assert!(asked.lock().unwrap().iter().any(|a| a.contains("bulk")));
    }

    #[test]
    fn a_moment_is_as_browsers_write_it() {
        assert!(is_moment("2026-12-25T02:46:23.000Z"));
        for bad in [
            "",
            "2026-12-25",
            "2026-12-25T02:46:23.000Z\r\n",
            "2026-12-25T02:46:23+00:00Z",
        ] {
            assert!(!is_moment(bad), "{bad}");
        }
    }

    #[test]
    fn a_range_is_one_piece() {
        for good in ["bytes=0-", "bytes=0-1", "bytes=-5"] {
            assert!(is_range(good), "{good}");
        }
        for bad in [
            "bytes=-",
            "bytes=0-1,3-4",
            "bytes=a-",
            "0-1",
            "bytes=0-1\r\nx: y",
        ] {
            assert!(!is_range(bad), "{bad}");
        }
    }
}
