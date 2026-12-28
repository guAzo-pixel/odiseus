//! The drawn screens of the stick (docs/specs/usb-install.md, R20 and R20b): the pages of `letters` in a browser
//! that fills the screen of this computer. The browser asks this program, on its own address inside the computer,
//! what to show, and says what was pressed. It decides nothing.
//!
//! If it cannot start, or it stops answering, the same question goes on in letters.

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::extract::{DefaultBodyLimit, RawQuery, State};
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use rustix::process::{Pid, Signal, kill_process};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use crate::letters::{self, Console, Gone, Key, Page, Screen};
use crate::secrets::random_hex;

/// It opens the browser on the whole screen, and only that.
const FRAME: &str = "/usr/bin/cage";
const BROWSER: &str = "/usr/bin/cog";
const FOLDER: &str = "/run/odiseus-drawn";
/// For the trials: what is on the screen, in letters.
const NOW: &str = "/run/odiseus-now";
/// A slow computer reads the browser from a slow stick.
const START: Duration = Duration::from_secs(120);
/// How long the browser waits for news before it asks again, and how long it may be away.
const NEWS: Duration = Duration::from_secs(10);
const AWAY: Duration = Duration::from_secs(30);
const LOOK: Duration = Duration::from_millis(500);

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
    let files: [(&str, &str, &[u8]); 10] = [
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
struct Away;

struct Window {
    shown: watch::Sender<Shown>,
    keys: Receiver<(u64, Key)>,
    here: Arc<Mutex<Here>>,
    frame: Option<Child>,
    lang: &'static str,
}

impl Window {
    /// The part without a browser, and the address it has to open.
    fn listen() -> Result<(Self, String), String> {
        let secret = random_hex(16).map_err(|e| e.to_string())?;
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

    fn open() -> Result<Self, String> {
        for program in [FRAME, BROWSER] {
            if !Path::new(program).exists() {
                return Err(format!("{program} is not here"));
            }
        }
        let line = std::fs::read_to_string("/proc/cmdline").unwrap_or_default();
        if line.split_whitespace().any(|w| w == "odiseus.letters") {
            return Err("somebody chose the letters".into());
        }
        let cards = std::fs::read_dir("/dev/dri")
            .into_iter()
            .flatten()
            .flatten();
        if !cards
            .into_iter()
            .any(|c| c.file_name().to_string_lossy().starts_with("card"))
        {
            return Err("there is no screen to draw on".into());
        }
        let (mut window, address) = Self::listen()?;
        std::fs::create_dir_all(FOLDER).map_err(|e| e.to_string())?;
        let only_us = std::os::unix::fs::PermissionsExt::from_mode(0o700);
        std::fs::set_permissions(FOLDER, only_us).map_err(|e| e.to_string())?;
        let frame = Command::new(FRAME)
            // With two screens, one of them, and not half on each.
            .args(["-m", "last", "--", BROWSER, &format!("{address}#opening")])
            .env("XDG_RUNTIME_DIR", FOLDER)
            .env("HOME", FOLDER)
            .env("LIBSEAT_BACKEND", "builtin")
            // Without the graphics card: the same on every computer. With it, or with its imitation, a picture
            // could be seen before it was finished, with black holes.
            .env("WLR_RENDERER", "pixman")
            .stdin(Stdio::null())
            .stdout(std::io::stderr())
            .spawn()
            .map_err(|e| format!("{FRAME}: {e}"))?;
        window.frame = Some(frame);
        Ok(window)
    }

    fn came(&self) -> bool {
        let here = self.here.lock().unwrap_or_else(PoisonError::into_inner);
        here.came
    }

    fn is_here(&mut self) -> bool {
        if let Some(frame) = &mut self.frame
            && !matches!(frame.try_wait(), Ok(None))
        {
            return false;
        }
        let h = self.here.lock().unwrap_or_else(PoisonError::into_inner);
        h.waiting > 0 || h.last.elapsed() < if h.came { AWAY } else { START }
    }

    fn show(&mut self, page: &Page) {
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
    fn ask(&mut self, page: &Page, until: Option<Instant>) -> Result<Option<Key>, Away> {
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

impl Drop for Window {
    fn drop(&mut self) {
        let Some(frame) = &mut self.frame else {
            return;
        };
        // Asked to, it gives the console back as it was.
        if let Some(pid) = i32::try_from(frame.id()).ok().and_then(Pid::from_raw) {
            let _ = kill_process(pid, Signal::TERM);
        }
        for _ in 0..50 {
            if !matches!(frame.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = frame.kill();
        let _ = frame.wait();
    }
}

/// Everything the browser is using stays in memory: the stick is about to be taken out.
pub fn stay_in_memory() {
    let Ok(all) = std::fs::read_dir("/proc") else {
        return;
    };
    let mut files = std::collections::BTreeSet::new();
    for one in all.flatten() {
        let name = std::fs::read_to_string(one.path().join("comm")).unwrap_or_default();
        if !["cage", "cog", "WPE"].iter().any(|n| name.starts_with(n)) {
            continue;
        }
        let maps = std::fs::read_to_string(one.path().join("maps")).unwrap_or_default();
        // Address, rights, place, device, number and, when it is of a file, its path.
        let paths = maps.lines().filter_map(|l| l.split_whitespace().nth(5));
        files.extend(paths.filter(|p| p.starts_with("/usr/")).map(str::to_owned));
    }
    if files.is_empty() {
        return;
    }
    let list = Path::new(FOLDER).join("files");
    let files: Vec<String> = files.into_iter().collect();
    let all_of_it = ["-q", "-d", "-l", "-w", "-m", "1G", "-b"];
    let done = std::fs::write(&list, files.join("\n"))
        .map_err(|e| e.to_string())
        .and_then(|()| {
            let done = Command::new("vmtouch").args(all_of_it).arg(&list).status();
            done.map_err(|e| e.to_string())
        });
    if !matches!(&done, Ok(s) if s.success()) {
        eprintln!("the drawn screens may not stay when the stick is taken out: {done:?}");
    }
}

/// Drawn while it can be, and in letters from then on.
pub struct Any {
    window: Option<Window>,
    letters: Console,
    trial: bool,
}

impl Any {
    /// It says `waking` in letters until the browser is there, and asks nothing meanwhile.
    pub fn open(waking: &Page) -> Result<Self, String> {
        let mut letters = Console::open()?;
        letters.show(waking).map_err(|_| "there is no screen")?;
        let ready = Window::open().and_then(|mut w| {
            while !w.came() {
                if !w.is_here() {
                    return Err("the browser did not start".into());
                }
                std::thread::sleep(LOOK);
            }
            Ok(w)
        });
        let window = match ready {
            Ok(window) => Some(window),
            Err(why) => {
                eprintln!("in letters: {why}");
                None
            }
        };
        Ok(Self {
            window,
            letters,
            trial: std::env::var_os("ODISEUS_TRIAL").is_some(),
        })
    }

    fn told(&self, page: &Page) {
        if self.trial {
            let _ = match self.window {
                Some(_) => std::fs::write(NOW, letters::plain(page)),
                None => std::fs::remove_file(NOW),
            };
        }
    }

    fn give_up(&mut self) {
        eprintln!("the drawn screens do not answer: it goes on in letters");
        self.window = None;
        self.letters.forget_typed();
    }
}

impl Screen for Any {
    fn speak(&mut self, lang: &'static str) {
        if let Some(window) = &mut self.window {
            window.lang = lang;
        }
    }

    fn show(&mut self, page: &Page) -> Result<(), Gone> {
        if self.window.as_mut().is_some_and(|w| !w.is_here()) {
            self.give_up();
        }
        self.told(page);
        if let Some(window) = &mut self.window {
            window.show(page);
        }
        // Under the drawn one, for when it goes away.
        self.letters.show(page)
    }

    fn ask(&mut self, page: &Page) -> Result<Key, Gone> {
        self.show(page)?;
        if let Some(window) = &mut self.window {
            if let Ok(Some(key)) = window.ask(page, None) {
                return Ok(key);
            }
            self.give_up();
            self.told(page);
        }
        self.letters.ask(page)
    }

    fn rest(&mut self, page: &Page, time: Duration) -> Result<Option<Key>, Gone> {
        self.show(page)?;
        if let Some(window) = &mut self.window {
            if let Ok(key) = window.ask(page, Some(Instant::now() + time)) {
                return Ok(key);
            }
            self.give_up();
            self.told(page);
        }
        self.letters.rest(page, time)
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
