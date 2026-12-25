//! The photos inside the panel (spec: docs/specs/photos-inside.md). The app that keeps them is asked
//! through Caddy, in this same server. The browser never knows of it: it only talks to the panel.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::media::IMMICH_USER;

/// What the panel may do with the photos: only what it already offers (R12).
const PERMISSIONS: [&str; 2] = ["asset.read", "asset.view"];
const KEY_NAME: &str = "Odiseus panel";
/// For anything but a video, which can be long.
const ALL: Duration = Duration::from_secs(20);
/// A page asks for many pictures at once: if there is no way in, the app is not asked for each.
const NOT_AGAIN: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// It is off, starting or being updated.
    Away,
    /// There is no such photo, or not that part of it.
    None,
    Part,
    /// It does not take the password of Odiseus: somebody changed it there.
    Key,
    Broken(String),
}

fn trouble(e: ureq::Error) -> Trouble {
    match e {
        // What Caddy says when nobody is behind.
        ureq::Error::Transport(_) | ureq::Error::Status(502..=504, _) => Trouble::Away,
        // It says 400 to a photo that is not there, or is of somebody else.
        ureq::Error::Status(400 | 404, _) => Trouble::None,
        ureq::Error::Status(416, _) => Trouble::Part,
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
            // Without a limit for the whole answer: a video can be long.
            agent: ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(3))
                .timeout_read(Duration::from_secs(30))
                .timeout_write(Duration::from_secs(30))
                .max_idle_connections_per_host(8)
                .redirects(0)
                .build(),
            way: Mutex::default(),
        }
    }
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
        // None: that key is not good.
        let ask = |key: &str| {
            let r = self.agent.get(&app.at(path)).set("x-api-key", key);
            // An app that hangs does not keep the others waiting for long.
            let r = match path.ends_with("/video/playback") {
                true => r,
                false => r.timeout(ALL),
            };
            let r = match range {
                Some(range) => r.set("Range", range),
                None => r,
            };
            match r.call() {
                Err(ureq::Error::Status(401, _)) => Ok(None),
                r => r.map(Some).map_err(trouble),
            }
        };
        let key = self.key(app, None)?;
        if let Some(r) = ask(&key)? {
            return Ok(r);
        }
        // Its data is another one now, as after bringing back a backup.
        ask(&self.key(app, Some(&key))?)?.ok_or_else(|| {
            Trouble::Broken("the photos app refuses the key that it has just given".into())
        })
    }

    /// Every month that has photos, the newest first, and how many.
    pub fn months(&self, app: &App) -> Result<Value, Trouble> {
        let path = "/timeline/buckets?visibility=timeline";
        let all = json_of(Ok(self.get(app, path, None)?))?;
        let month = |m: &Value| {
            let name = m["timeBucket"].as_str()?.get(..7)?;
            let count = m["count"].as_u64()?;
            is_month(name).then(|| json!([name, count]))
        };
        let all = all.as_array().ok_or_else(odd)?;
        Ok(all.iter().filter_map(month).collect())
    }

    /// The photos of a month: id, when, hours from UTC, if it is a video, and how long it lasts.
    pub fn month(&self, app: &App, month: &str) -> Result<Value, Trouble> {
        if !is_month(month) {
            return Err(Trouble::None);
        }
        let path = format!("/timeline/bucket?visibility=timeline&timeBucket={month}-01");
        let all = json_of(Ok(self.get(app, &path, None)?))?;
        let ids = all["id"].as_array().ok_or_else(odd)?;
        let one = |(i, id): (usize, &Value)| {
            let id = id.as_str().filter(|i| is_id(i))?;
            let of = |what: &str| all[what].get(i).cloned().unwrap_or(Value::Null);
            let video = of("isImage") == json!(false);
            Some(json!([
                id,
                of("fileCreatedAt"),
                of("localOffsetHours"),
                video,
                of("duration")
            ]))
        };
        Ok(ids.iter().enumerate().filter_map(one).collect())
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    Small,
    Large,
    Video,
}

fn is_id(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

fn odd() -> Trouble {
    Trouble::Broken("the photos app answered something unknown".into())
}

fn json_of(r: Result<ureq::Response, ureq::Error>) -> Result<Value, Trouble> {
    r.map_err(trouble)?.into_json().map_err(|_| odd())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;

    const ID: &str = "36d35ed4-4ac7-4bbf-8470-9eb6de579d3c";

    /// An app that answers to what it is asked: status, kind and body. It says what it was asked.
    type Asked = Arc<Mutex<Vec<String>>>;
    fn server(
        answer: impl Fn(&str, &str) -> (u16, &'static str, String) + Send + 'static,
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
                from.read_exact(&mut body).unwrap();
                let ask = first.trim_end_matches(" HTTP/1.1").to_owned();
                let who = format!("{}{}", of("x-api-key"), of("authorization"));
                list.lock()
                    .unwrap()
                    .push(format!("{ask} {who} {}", of("range")));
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
                s.spawn(|| assert_eq!(p.months(&app(port)), Ok(json!([["2026-12", 5]]))));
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
            of("GET /api/timeline/buckets?visibility=timeline k1"),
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
        assert_eq!(p.months(&app(port)), Ok(json!([])));
        assert_eq!(p.months(&app(port)), Ok(json!([])));
        let logins = |a: &Asked| {
            let a = a.lock().unwrap();
            a.iter().filter(|a| a.contains("/auth/login")).count()
        };
        assert_eq!(logins(&asked), 2);

        // The password was changed: the app is not asked again for each photo.
        let (port, asked) = server(|_, _| (401, JSON, "{}".into()));
        let p = Photos::default();
        for _ in 0..5 {
            assert_eq!(p.months(&app(port)), Err(Trouble::Key));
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
            assert_eq!(p.month(&app, bad), Err(Trouble::None), "{bad}");
        }
        assert!(asked.lock().unwrap().is_empty());
        let small = p.see(&app, ID, How::Small, Some("bytes=0-1")).unwrap();
        assert_eq!(small.into_string().unwrap(), "small");
        let page = p.see(&app, ID, How::Large, None);
        assert!(matches!(page, Err(Trouble::Broken(_))));
        p.see(&app, ID, How::Video, Some("bytes=5-")).unwrap();
        p.see(&app, ID, How::Video, Some("lines=5-")).unwrap();
        assert_eq!(p.month(&app, "2026-12"), Err(Trouble::None));
        let asked = asked.lock().unwrap();
        let ranges: Vec<_> = asked.iter().filter(|a| a.contains("bytes")).collect();
        assert_eq!(ranges.len(), 1, "{asked:?}");
        assert!(ranges[0].contains("/video/playback k bytes=5-"));
    }

    #[test]
    fn it_tells_an_app_that_is_off_from_one_with_no_photos() {
        // Caddy is there, and nobody behind.
        let (port, _) = server(|_, _| (502, JSON, String::new()));
        assert_eq!(Photos::default().months(&app(port)), Err(Trouble::Away));
        // Not even Caddy.
        let free = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        assert_eq!(Photos::default().months(&app(port)), Err(Trouble::Away));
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
            Photos::default().month(&app(port), "2026-12"),
            Ok(json!([
                [ID, "2026-12-23T21:19:25", 1, false, null],
                [ID, "2026-12-02T08:00:00", 0, true, 5000]
            ]))
        );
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
