//! The files inside the panel (spec: docs/specs/files-inside.md). The app that keeps them is asked
//! through Caddy, in this same server. The browser never knows of it: it only talks to the panel.
//!
//! What the app gives us can do all that its administrator can, and it cannot be made to do less.
//! So the panel is the limit: the browser only sends the last part of an id, never a path, and here it
//! is always looked for inside the space of whoever manages the server.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::prelude::{BASE64_STANDARD, BASE64_URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use url::form_urlencoded;
use webauthn_rs::prelude::Uuid;

use crate::photos::{ALL, NOT_AGAIN, Trouble, agent, is_id, json_of, odd, trouble, unless_refused};

const LABEL: &str = "Odiseus panel";
/// It lasts one hour, and is changed a little before.
const RENEW: Duration = Duration::from_secs(50 * 60);
/// As it is called in the page: the folder that has all the others.
pub const TOP: &str = "top";
/// They go in the address with which the app is asked, and Caddy takes 16 KB of it.
pub const TOGETHER: usize = 100;
/// Deeper than any folder that somebody makes.
const DEEP: usize = 100;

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

#[derive(Default)]
struct Way {
    pass: Option<Pass>,
    failed: Option<(Instant, Trouble)>,
}

pub struct Files {
    agent: ureq::Agent,
    /// Only in memory: another one is made when the service starts.
    way: Mutex<Way>,
}

impl Default for Files {
    fn default() -> Self {
        Files {
            agent: agent(),
            way: Mutex::default(),
        }
    }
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
        let ask = |p: &Pass| {
            let r = self.agent.get(&format!("{}{}", p.base, path(p)?));
            let r = r.set("Host", &p.name).set("Authorization", &p.head);
            unless_refused(change(r).call())
        };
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
    fn inside(&self, app: &App, id: &str) -> Result<Vec<Value>, Trouble> {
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
        Ok(json!({ "path": path, "all": self.inside(app, id)? }))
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::photos::tests::{Asked, server};
    use std::io::Read;

    const SPACE: &str = "7fc0475b-4bb1-42ea-a4db-d3bf4604e51d$065079b4-c7f3-40d0-961e-1f1e4c7b127a";
    const HOUSE: &str = "dd367ea3-92fd-4c47-afbf-11e72ad70014";
    const LETTER: &str = "efd78ee4-fd66-4ecb-8715-93f050151a1c";
    const PAGE: &str = "128f75fd-ebed-4fe5-9443-762b56d2ca6a";

    fn one(id: &str, name: &str, folder: bool, above: &str) -> Value {
        let mut one = json!({
            "id": format!("{SPACE}!{id}"), "name": name, "size": 7,
            "lastModifiedDateTime": "2026-12-25T10:38:51.7Z",
            "parentReference": {"id": format!("{SPACE}!{above}")}
        });
        one[if folder { "folder" } else { "file" }] = json!({});
        one
    }

    fn own() -> &'static str {
        SPACE.split_once('$').unwrap().1
    }

    /// The app, with a folder that has a letter and a page. `good` says which way in it takes.
    fn app(good: impl Fn(&str) -> bool + Send + 'static) -> (u16, Asked) {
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

    fn at(port: u16) -> App<'static> {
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
}
