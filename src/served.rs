//! The drawn pages (`src/drawn/`), served inside this computer to one browser, which asks what to show and says
//! what was pressed. It decides nothing. This file is compiled in Odiseus and in the program for Windows (`usb/`).

use std::process::Child;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::extract::{DefaultBodyLimit, RawQuery, State};
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use crate::page::{Key, Page};

/// A slow computer reads the browser from a slow stick.
const START: Duration = Duration::from_secs(120);
/// How long the browser waits for news before it asks again, and how long it may be away.
const NEWS: Duration = Duration::from_secs(10);
const AWAY: Duration = Duration::from_secs(30);
pub const LOOK: Duration = Duration::from_millis(500);

/// In the address, so that no other page or program can ask or press.
pub fn secret() -> Result<String, String> {
    use ring::rand::{SecureRandom, SystemRandom};
    let mut bytes = [0; 16];
    let done = SystemRandom::new().fill(&mut bytes);
    done.map_err(|_| "there are no random numbers")?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

#[derive(Debug, Clone, Default, Serialize)]
struct Shown {
    n: u64,
    /// The first number with this same question: what is pressed while its answer is on the way also counts.
    #[serde(skip)]
    since: u64,
    lang: &'static str,
    page: Page,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pressed {
    n: u64,
    key: String,
}

/// When the browser was last here, and how many times it is waiting now.
#[derive(Debug)]
struct Here {
    waiting: usize,
    last: Instant,
    came: bool,
}

#[derive(Clone)]
struct Link {
    shown: watch::Receiver<Shown>,
    keys: Sender<(u64, Key)>,
    here: Arc<Mutex<Here>>,
}

/// It counts while the browser waits, also if it goes away without a word.
struct Waits(Arc<Mutex<Here>>);

impl Waits {
    fn new(here: &Arc<Mutex<Here>>) -> Self {
        let mut h = here.lock().unwrap_or_else(PoisonError::into_inner);
        h.waiting += 1;
        h.came = true;
        Self(here.clone())
    }
}

impl Drop for Waits {
    fn drop(&mut self) {
        let mut h = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        h.waiting -= 1;
        h.last = Instant::now();
    }
}

fn router(link: Link, secret: &str) -> Router {
    let files: [(&str, &str, &[u8]); 11] = [
        (
            "",
            "text/html; charset=utf-8",
            include_bytes!("drawn/index.html"),
        ),
        (
            "drawn.js",
            "text/javascript",
            include_bytes!("drawn/drawn.js"),
        ),
        (
            "things.js",
            "text/javascript",
            include_bytes!("drawn/things.js"),
        ),
        (
            "water.js",
            "text/javascript",
            include_bytes!("drawn/water.js"),
        ),
        (
            "written.js",
            "text/javascript",
            include_bytes!("../pages/name/written.js"),
        ),
        (
            "ship.js",
            "text/javascript",
            include_bytes!("panel/ship.js"),
        ),
        ("style.css", "text/css", include_bytes!("drawn/style.css")),
        (
            "odiseus.svg",
            "image/svg+xml",
            include_bytes!("../pages/name/odiseus.svg"),
        ),
        (
            "odiseus.woff2",
            "font/woff2",
            include_bytes!("drawn/odiseus.woff2"),
        ),
        (
            "host-grotesk.woff2",
            "font/woff2",
            include_bytes!("panel/host-grotesk.woff2"),
        ),
        (
            "jetbrains-mono.woff2",
            "font/woff2",
            include_bytes!("panel/jetbrains-mono.woff2"),
        ),
    ];
    // Nothing from outside, and nothing goes out.
    let rules = "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; \
                 img-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'";
    let mut all = Router::new()
        .route(&format!("/{secret}/next"), get(next))
        .route(&format!("/{secret}/key"), post(pressed))
        .layer(DefaultBodyLimit::max(256));
    for (name, kind, bytes) in files {
        let answer = move || async move {
            let heads = [
                (header::CONTENT_TYPE, kind),
                (header::CONTENT_SECURITY_POLICY, rules),
            ];
            (heads, bytes)
        };
        all = all.route(&format!("/{secret}/{name}"), get(answer));
    }
    all.with_state(link)
}

/// Waits for another page than the one it has, and not for ever, so that it is known to be there.
async fn next(State(mut link): State<Link>, RawQuery(query): RawQuery) -> impl IntoResponse {
    let _waits = Waits::new(&link.here);
    let has = query.as_deref().and_then(|q| q.strip_prefix("seen="));
    let has = has.and_then(|n| n.parse().ok());
    // Zero is before the first page.
    let new = link.shown.wait_for(|s| s.n != 0 && Some(s.n) != has);
    let _ = tokio::time::timeout(NEWS, new).await;
    let shown = link.shown.borrow().clone();
    match shown.n {
        0 => StatusCode::SERVICE_UNAVAILABLE.into_response(),
        _ => Json(shown).into_response(),
    }
}

async fn pressed(State(link): State<Link>, Json(p): Json<Pressed>) -> StatusCode {
    let mut signs = p.key.chars();
    let key = match (p.key.as_str(), signs.next(), signs.next()) {
        ("Enter", ..) => Key::Enter,
        ("Esc", ..) => Key::Esc,
        ("Back", ..) => Key::Back,
        (_, Some(c), None) if c.is_ascii_graphic() => Key::Sign(c.to_ascii_uppercase()),
        _ => Key::Other,
    };
    let _ = link.keys.send((p.n, key));
    StatusCode::NO_CONTENT
}

/// The browser is not there any more.
#[derive(Debug, PartialEq, Eq)]
pub struct Away;

pub struct Window {
    shown: watch::Sender<Shown>,
    keys: Receiver<(u64, Key)>,
    here: Arc<Mutex<Here>>,
    /// The browser, when it was this program that opened it.
    pub frame: Option<Child>,
    pub lang: &'static str,
}

impl Window {
    /// The part without a browser, and the address it has to open.
    pub fn listen() -> Result<(Self, String), String> {
        let secret = secret()?;
        let (shown, seen) = watch::channel(Shown::default());
        let (send, keys) = channel();
        let here = Arc::new(Mutex::new(Here {
            waiting: 0,
            last: Instant::now(),
            came: false,
        }));
        let link = Link {
            shown: seen,
            keys: send,
            here: here.clone(),
        };
        let bad = |e: std::io::Error| format!("the drawn screens cannot listen: {e}");
        let tcp = std::net::TcpListener::bind(("127.0.0.1", 0)).map_err(bad)?;
        tcp.set_nonblocking(true).map_err(bad)?;
        let address = format!("http://{}/{secret}/", tcp.local_addr().map_err(bad)?);
        let router = router(link, &secret);
        let run = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(bad)?;
        std::thread::spawn(move || {
            run.block_on(async {
                let tcp = tokio::net::TcpListener::from_std(tcp)?;
                axum::serve(tcp, router).await
            })
        });
        let window = Self {
            shown,
            keys,
            here,
            frame: None,
            lang: "es",
        };
        Ok((window, address))
    }

    pub fn came(&self) -> bool {
        let here = self.here.lock().unwrap_or_else(PoisonError::into_inner);
        here.came
    }

    pub fn is_here(&mut self) -> bool {
        if let Some(frame) = &mut self.frame
            && !matches!(frame.try_wait(), Ok(None))
        {
            return false;
        }
        let h = self.here.lock().unwrap_or_else(PoisonError::into_inner);
        h.waiting > 0 || h.last.elapsed() < if h.came { AWAY } else { START }
    }

    pub fn show(&mut self, page: &Page) {
        let lang = self.lang;
        self.shown.send_modify(|s| {
            let same = s.n != 0 && s.page.title == page.title && s.page.words == page.words;
            s.n += 1;
            if !same {
                s.since = s.n;
            }
            s.lang = lang;
            s.page = page.clone();
        });
    }

    /// `None` when the time ends.
    pub fn ask(&mut self, page: &Page, until: Option<Instant>) -> Result<Option<Key>, Away> {
        self.show(page);
        let since = self.shown.borrow().since;
        loop {
            let left = until.map(|u| u.saturating_duration_since(Instant::now()));
            match self.keys.recv_timeout(left.unwrap_or(LOOK).min(LOOK)) {
                // The ones pressed before this question was seen do not count.
                Ok((n, key)) if n >= since => return Ok(Some(key)),
                Ok(_) => continue,
                Err(RecvTimeoutError::Disconnected) => return Err(Away),
                Err(RecvTimeoutError::Timeout) => {}
            }
            if !self.is_here() {
                return Err(Away);
            }
            if until.is_some_and(|u| u <= Instant::now()) {
                return Ok(None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question(title: &str, typed: &str) -> Page {
        Page {
            title: title.into(),
            write: Some((typed.into(), "ERASE")),
            ..Page::default()
        }
    }

    fn said(address: &str) -> serde_json::Value {
        ureq::get(address).call().unwrap().into_json().unwrap()
    }

    #[test]
    fn a_key_counts_only_for_the_question_it_was_pressed_on() {
        let (mut w, address) = Window::listen().unwrap();
        let press = |n: u64, key: &str| {
            let body = serde_json::json!({ "n": n, "key": key });
            let answer = ureq::post(&format!("{address}key")).send_json(body);
            assert_eq!(answer.unwrap().status(), 204);
        };
        w.show(&question("One", ""));
        let first = said(&format!("{address}next?seen=-1"));
        assert_eq!((&first["n"], &first["lang"]), (&1.into(), &"es".into()));
        assert_eq!(first["page"]["title"], "One");

        // Enter pressed many times on one question does not answer the next one.
        for _ in 0..5 {
            press(1, "Enter");
        }
        let soon = || Some(Instant::now() + Duration::from_millis(600));
        assert_eq!(w.ask(&question("Two", ""), soon()), Ok(None));
        // Its letters do count, also when the page has not heard yet of the last one.
        let now = said(&format!("{address}next?seen=1"))["n"]
            .as_u64()
            .unwrap();
        press(now, "e");
        press(now, "Back");
        press(now, "é");
        assert_eq!(
            w.ask(&question("Two", ""), soon()),
            Ok(Some(Key::Sign('E')))
        );
        assert_eq!(w.ask(&question("Two", "E"), soon()), Ok(Some(Key::Back)));
        assert_eq!(w.ask(&question("Two", ""), soon()), Ok(Some(Key::Other)));
    }

    #[test]
    fn nobody_enters_without_its_secret() {
        let (mut w, address) = Window::listen().unwrap();
        w.show(&question("One", ""));
        let without = address.rsplitn(3, '/').last().unwrap();
        for bad in [
            format!("{without}/next"),
            format!("{without}/drawn.js"),
            format!("{without}/"),
        ] {
            assert!(ureq::get(&bad).call().is_err(), "{bad}");
        }
        for file in [
            "",
            "drawn.js",
            "things.js",
            "water.js",
            "written.js",
            "ship.js",
            "style.css",
            "odiseus.svg",
        ] {
            assert_eq!(
                ureq::get(&format!("{address}{file}"))
                    .call()
                    .unwrap()
                    .status(),
                200
            );
        }
    }

    #[test]
    fn without_a_browser_it_is_known() {
        let (mut w, address) = Window::listen().unwrap();
        w.show(&question("One", ""));
        assert!(w.is_here());
        said(&format!("{address}next?seen=0"));
        // Its answer is on the way out, and then nothing is waiting.
        std::thread::sleep(Duration::from_millis(100));
        {
            let mut h = w.here.lock().unwrap();
            assert_eq!((h.waiting, h.came), (0, true));
            h.last = Instant::now().checked_sub(AWAY).unwrap();
        }
        assert!(!w.is_here());
        assert_eq!(w.ask(&question("Two", ""), None), Err(Away));
    }
}
