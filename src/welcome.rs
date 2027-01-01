//! How a new server gets its name (specs: docs/specs/usb-install.md, R21 to R27, and start-on-a-computer.md, R1
//! to R6). Its screen shows a code of 20 signs for a computer, or a drawing for a phone. A page of the project
//! encrypts the name and the key with one of the two. Here there is only a page without a padlock, that takes the
//! encrypted text and says how it goes.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};

use crate::names::{self, Provider};
use crate::stick::Lang;
use crate::{code, lock, service, system};

const PORT: u16 = 8470;
/// Of the project, with a padlock. What goes after the `#` never reaches who serves it.
const PAGE: &str = "https://guazo-pixel.github.io/odiseus/name/";
const LIFE: Duration = Duration::from_secs(30 * 60);
/// So that a text made for something else is never taken for this.
const FOR: &[u8] = b"odiseus-name-1";
const STATE: &str = "/srv/odiseus/state";
/// This page takes no more visits at once, in all and from one device, and none is longer: nobody at home can keep
/// the phone out, nor leave the server without room to work.
const VISITS: usize = 32;
/// A browser opens up to 6, and a phone may have two of them.
const VISITS_OF_ONE: usize = 12;
const VISIT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Step {
    Waiting,
    /// It asks DuckDNS if they are right: some seconds.
    Trying,
    /// The programs and the certificate: some minutes.
    Working,
    NoName,
    NoKey,
    NoInternet,
    Failed,
    /// Only for the page: what it brings is not of the drawing that is on the screen.
    Old,
}

impl Step {
    pub fn is_busy(self) -> bool {
        matches!(self, Step::Trying | Step::Working)
    }
}

/// Never in a log.
#[derive(Deserialize)]
pub struct Asked {
    pub name: String,
    pub key: String,
}

/// Does what was asked, and says how it ended. It says `Working` as soon as the name and the key are good.
type Work = dyn Fn(Option<Asked>, &dyn Fn(Step)) -> Step + Send + Sync;

/// What lets a name be given. Only one is alive at a time.
#[derive(Clone)]
enum Way {
    /// The secret of the drawing on the screen, that works once.
    Drawing([u8; 32]),
    /// The key of the code for a computer. It is spent when the name and the key are right
    /// (start-on-a-computer, R5), and the numbers used once that came with it are not taken again.
    Code { key: [u8; 32], seen: Vec<Vec<u8>> },
}

struct Now {
    step: Step,
    way: Option<(Way, Instant)>,
}

/// What is happening with the name.
#[derive(Clone)]
pub struct Naming {
    now: Arc<Mutex<Now>>,
    work: Arc<Work>,
}

impl Naming {
    pub fn new(work: Arc<Work>) -> Self {
        let (step, way) = (Step::Waiting, None);
        Self {
            now: Arc::new(Mutex::new(Now { step, way })),
            work,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn step(&self) -> Step {
        self.lock().step
    }

    /// Whether the last drawing or code still works.
    pub fn has_code(&self) -> bool {
        self.lock().alive().is_some()
    }

    /// A new secret. Whatever was before no longer works.
    fn renew(&self) -> Result<String, String> {
        let secret = random()?;
        cancelled(&self.lock());
        self.lock().way = Some((Way::Drawing(secret), Instant::now() + LIFE));
        Ok(B64.encode(secret))
    }

    /// A new code for a computer. Whatever was before no longer works.
    fn renew_code(&self, address: Ipv4Addr) -> Result<String, String> {
        let bytes: [u8; 32] = random()?;
        let mut half = [0; 16];
        half.copy_from_slice(&bytes[..16]);
        let random = u128::from_be_bytes(half);
        let text = code::write(address, random).ok_or("the server has no address of a home")?;
        // It takes a moment, so not with the lock.
        let way = Way::Code {
            key: code::key(address, random),
            seen: vec![],
        };
        let mut now = self.lock();
        cancelled(&now);
        now.way = Some((way, Instant::now() + LIFE));
        eprintln!("welcome: a code for a computer was made");
        Ok(text)
    }

    /// The text that comes from the phone or the computer.
    fn bring(&self, text: &str) -> Step {
        let mut now = self.lock();
        if now.step.is_busy() {
            return Step::Old;
        }
        // Only who had the drawing or the code can spend it: any other text changes nothing.
        let asked = match now.alive() {
            Some(Way::Drawing(secret)) => {
                let asked = open(&secret, FOR, text);
                if asked.is_some() {
                    now.way = None;
                }
                asked
            }
            Some(Way::Code { key, .. }) => open_once(&mut now, &key, text),
            None => None,
        };
        let Some(asked) = asked else {
            return Step::Old;
        };
        eprintln!("welcome: a name and a key arrived, and are tried");
        self.begin(&mut now, Some(asked));
        Step::Trying
    }

    /// Written with the keyboard, or `None` to go on with what was left halfway.
    pub fn start(&self, asked: Option<Asked>) {
        let mut now = self.lock();
        if !now.step.is_busy() {
            self.begin(&mut now, asked);
        }
    }

    fn begin(&self, now: &mut Now, asked: Option<Asked>) {
        // The code stays until the name and the key are right: they can be written again.
        if !matches!(now.way, Some((Way::Code { .. }, _))) {
            now.way = None;
        }
        now.step = if asked.is_some() {
            Step::Trying
        } else {
            Step::Working
        };
        let me = self.clone();
        std::thread::spawn(move || {
            let say = |step| {
                let mut now = me.lock();
                now.step = step;
                if step == Step::Working && now.way.take().is_some() {
                    eprintln!("welcome: the code is used");
                }
            };
            let work = || (me.work)(asked, &say);
            let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
            me.lock().step = end.unwrap_or(Step::Failed);
        });
    }
}

impl Now {
    fn alive(&self) -> Option<Way> {
        let (way, end) = self.way.as_ref()?;
        (Instant::now() < *end).then(|| way.clone())
    }
}

/// R13 of start-on-a-computer: what happens to a code is logged, never the code.
fn cancelled(now: &Now) {
    if matches!(now.way, Some((Way::Code { .. }, _))) && now.alive().is_some() {
        eprintln!("welcome: the code before no longer works");
    }
}

/// A text of the code, if it was not brought before: the same one would only try the same again.
fn open_once(now: &mut Now, key: &[u8; 32], text: &str) -> Option<Asked> {
    let all = B64.decode(text.trim()).ok()?;
    let once = all.get(..NONCE_LEN)?.to_vec();
    let Some((Way::Code { seen, .. }, _)) = &mut now.way else {
        return None;
    };
    if seen.contains(&once) {
        return None;
    }
    let asked = open(key, code::FOR, text)?;
    seen.push(once);
    Some(asked)
}

fn random() -> Result<[u8; 32], String> {
    use ring::rand::SecureRandom;
    let mut bytes = [0; 32];
    ring::rand::SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| "no random numbers")?;
    Ok(bytes)
}

/// The number that is used once goes first, as the page writes it.
fn open(secret: &[u8; 32], what: &[u8], text: &str) -> Option<Asked> {
    let mut all = B64.decode(text.trim()).ok()?;
    let (once, sealed) = all.split_at_mut_checked(NONCE_LEN)?;
    let once = Nonce::try_assume_unique_for_key(once).ok()?;
    let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, secret).ok()?);
    let clear = key.open_in_place(once, Aad::from(what), sealed).ok()?;
    serde_json::from_slice(clear).ok()
}

/// The page at home. It is there until this is dropped.
pub struct Door {
    address: Ipv4Addr,
    _stop: tokio::sync::oneshot::Sender<()>,
}

impl Door {
    pub fn open(naming: &Naming, l: Lang) -> Result<Self, String> {
        let (address, mask) = names::home_network()?;
        let failed = |e: std::io::Error| format!("the page for the phone: {e}");
        let listener = std::net::TcpListener::bind((address, PORT)).map_err(failed)?;
        listener.set_nonblocking(true).map_err(failed)?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(failed)?;
        let app = router(naming.clone(), l, address);
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        std::thread::spawn(move || {
            let _ = runtime.block_on(async {
                let listener = Few {
                    tcp: TcpListener::from_std(listener)?,
                    home: (address, mask),
                    visits: Arc::default(),
                };
                // Not in good manners: a phone that keeps its connection open would keep the page there.
                tokio::select! {
                    end = axum::serve(listener, app) => end,
                    _ = stopped => Ok(()),
                }
            });
        });
        Ok(Self {
            address,
            _stop: stop,
        })
    }

    /// Whether the router gave the server another address.
    pub fn is_old(&self) -> bool {
        names::home_network().is_ok_and(|(address, _)| address != self.address)
    }

    /// A new code for a computer.
    pub fn computer_code(&self, naming: &Naming) -> Result<String, String> {
        naming.renew_code(self.address)
    }

    /// A new drawing: where it takes the phone.
    pub fn code(&self, naming: &Naming, l: Lang) -> Result<String, String> {
        let secret = naming.renew()?;
        Ok(format!("{PAGE}#{}/{}/{secret}", l.code(), self.address))
    }
}

type Visits = Arc<Mutex<HashMap<IpAddr, usize>>>;

/// R24: it does not even listen to who comes from another network.
struct Few {
    tcp: TcpListener,
    home: (Ipv4Addr, u32),
    visits: Visits,
}

impl axum::serve::Listener for Few {
    type Io = Visit;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Visit, SocketAddr) {
        loop {
            let Ok((stream, from)) = self.tcp.accept().await else {
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            };
            if is_near(from.ip(), self.home)
                && let Some(_place) = Place::take(&self.visits, from.ip())
            {
                let end = Box::pin(tokio::time::sleep(VISIT));
                return (
                    Visit {
                        stream,
                        end,
                        _place,
                    },
                    from,
                );
            }
        }
    }

    fn local_addr(&self) -> std::io::Result<SocketAddr> {
        self.tcp.local_addr()
    }
}

fn is_near(from: IpAddr, (address, mask): (Ipv4Addr, u32)) -> bool {
    match from.to_canonical() {
        IpAddr::V4(ip) => ip.to_bits() & mask == address.to_bits() & mask,
        IpAddr::V6(_) => false,
    }
}

/// It is given back when the visit ends, however it ends.
struct Place(Visits, IpAddr);

impl Place {
    fn take(visits: &Visits, from: IpAddr) -> Option<Self> {
        let mut now = visits.lock().unwrap_or_else(PoisonError::into_inner);
        let of_one = now.get(&from).copied().unwrap_or(0);
        if of_one >= VISITS_OF_ONE || now.values().sum::<usize>() >= VISITS {
            return None;
        }
        now.insert(from, of_one + 1);
        Some(Self(Arc::clone(visits), from))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut now = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match now.get_mut(&self.1) {
            Some(n) if *n > 1 => *n -= 1,
            _ => {
                now.remove(&self.1);
            }
        }
    }
}

/// A connection with an end.
struct Visit {
    stream: TcpStream,
    end: Pin<Box<tokio::time::Sleep>>,
    _place: Place,
}

impl Visit {
    fn in_time(&mut self, cx: &mut Context<'_>) -> std::io::Result<()> {
        match self.end.as_mut().poll(cx) {
            Poll::Ready(()) => Err(std::io::ErrorKind::TimedOut.into()),
            Poll::Pending => Ok(()),
        }
    }
}

impl AsyncRead for Visit {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        to: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        self.in_time(cx)?;
        Pin::new(&mut self.stream).poll_read(cx, to)
    }
}

impl AsyncWrite for Visit {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        from: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        self.in_time(cx)?;
        Pin::new(&mut self.stream).poll_write(cx, from)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        self.in_time(cx)?;
        Pin::new(&mut self.stream).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}

#[derive(Clone)]
struct Home {
    naming: Naming,
    page: Arc<String>,
    address: Ipv4Addr,
}

const JS: &str = "text/javascript";

fn router(naming: Naming, l: Lang, address: Ipv4Addr) -> Router {
    let page = include_str!("welcome/index.html").replace("LANG", l.code());
    let home = Home {
        naming,
        page: Arc::new(page),
        address,
    };
    let mut all = Router::new()
        .route("/", get(show))
        .route("/how", get(how))
        .route("/name", post(name));
    // Its look is the one of the page of the project, which the phone has just seen.
    let files: [(&str, &str, &[u8]); 8] = [
        ("/page.js", JS, include_bytes!("welcome/page.js")),
        ("/scene.js", JS, include_bytes!("../pages/name/scene.js")),
        (
            "/written.js",
            JS,
            include_bytes!("../pages/name/written.js"),
        ),
        ("/ship.js", JS, include_bytes!("panel/ship.js")),
        (
            "/style.css",
            "text/css",
            include_bytes!("../pages/name/style.css"),
        ),
        (
            "/odiseus.svg",
            "image/svg+xml",
            include_bytes!("../pages/name/odiseus.svg"),
        ),
        (
            "/host-grotesk.woff2",
            "font/woff2",
            include_bytes!("panel/host-grotesk.woff2"),
        ),
        (
            "/jetbrains-mono.woff2",
            "font/woff2",
            include_bytes!("panel/jetbrains-mono.woff2"),
        ),
    ];
    for (path, kind, bytes) in files {
        let answer = move || async move { ([(header::CONTENT_TYPE, kind)], bytes) };
        all = all.route(path, get(answer));
    }
    all.layer(DefaultBodyLimit::max(2048))
        .layer(middleware::from_fn_with_state(home.clone(), only_ours))
        .with_state(home)
}

/// Nor a page of the internet with a name that points here.
async fn only_ours(State(home): State<Home>, request: Request, next: Next) -> Response {
    let host = request.headers().get(header::HOST);
    if host.is_none_or(|h| *h != format!("{}:{PORT}", home.address)) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut answer = next.run(request).await;
    let rules = "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; \
                 img-src 'self'; connect-src 'self'; \
                 base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
    for (name, value) in [
        (header::CONTENT_SECURITY_POLICY, rules),
        (header::CACHE_CONTROL, "no-store"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ] {
        let value = header::HeaderValue::from_static(value);
        answer.headers_mut().insert(name, value);
    }
    answer
}

async fn show(State(home): State<Home>) -> Response {
    let kind = [(header::CONTENT_TYPE, "text/html; charset=utf-8")];
    (kind, home.page.to_string()).into_response()
}

async fn how(State(home): State<Home>) -> Json<serde_json::Value> {
    Json(serde_json::json!({ "step": home.naming.step() }))
}

async fn name(State(home): State<Home>, text: String) -> Json<serde_json::Value> {
    Json(serde_json::json!({ "step": home.naming.bring(&text) }))
}

/// The real work: the same order an expert would write.
pub fn work(asked: Option<Asked>, say: &dyn Fn(Step)) -> Step {
    let saved = || names::read(STATE.as_ref()).ok().flatten();
    // `None` if it ended well, or what it said.
    let order = |args: &[&str], typed: &str| {
        let time = Duration::from_secs(3600);
        let mut said = String::new();
        // The one that looks if all is well, or the one of each some minutes: they end soon.
        for _ in 0..120 {
            said = match system::run(service::PROGRAM, args, Some(typed), time) {
                Ok(said) if said.ok() => return None,
                Ok(o) => format!("{}\n{}", o.stdout.trim(), o.stderr.trim()),
                Err(e) => e.to_string(),
            };
            if !said.contains(lock::BUSY) {
                break;
            }
            std::thread::sleep(Duration::from_secs(5));
        }
        eprintln!("the name: {said}");
        Some(said)
    };
    // The second time it forgets the name, although its key no longer works.
    let forget = || {
        for _ in 0..2 {
            if saved().is_some() {
                order(&["name", "off"], "");
            }
        }
    };
    let (domain, key) = match asked {
        Some(asked) => match try_it(&asked) {
            Ok(domain) => (domain, asked.key.trim().to_owned()),
            Err(step) => return step,
        },
        // Its key was saved, and Enter keeps it.
        None => match saved() {
            // What was left halfway is forgetting it.
            Some(name) if name.stage == names::Stage::Leaving => {
                say(Step::Working);
                forget();
                return if saved().is_none() {
                    Step::Waiting
                } else {
                    Step::Failed
                };
            }
            Some(name) => (name.domain, String::new()),
            None => return Step::Failed,
        },
    };
    say(Step::Working);
    if saved().is_some_and(|name| name.domain != domain) {
        forget();
    }
    for again in 0..3 {
        if again > 0 {
            std::thread::sleep(Duration::from_secs(60));
        }
        let failed = order(&["name", "set", &domain], &format!("{key}\n"));
        let name = saved();
        // It can also say that it failed because one of the apps does not open.
        if name.as_ref().is_some_and(|n| n.stage == names::Stage::Open)
            && (failed.is_none() || names::panel_opens(&domain))
        {
            return Step::Waiting;
        }
        if failed.is_some_and(|said| said.contains(names::REFUSED)) {
            return Step::NoKey;
        }
        // It is saved, so `None` goes on with it.
        if name.is_some() {
            return Step::Failed;
        }
    }
    Step::Failed
}

/// The name, if DuckDNS says that it goes with that key.
fn try_it(asked: &Asked) -> Result<String, Step> {
    let domain = names::domain(&asked.name).map_err(|_| Step::NoName)?;
    // Only what the page explains. With another one, `odiseus name set`.
    if Provider::of(&domain) != Provider::DuckDns {
        return Err(Step::NoName);
    }
    let key = asked.key.trim();
    if !Provider::DuckDns.is_token(key) {
        return Err(Step::NoKey);
    }
    let address = names::home_address().map_err(|e| {
        eprintln!("the name: {e}");
        Step::NoInternet
    })?;
    names::point(key, &domain, address, true).map_err(|e| {
        eprintln!("the name: {}", e.why);
        if !e.is_refused() {
            return Step::NoInternet;
        }
        // DuckDNS does not say which of the two is wrong, but a name that nobody has is on no list.
        let _ = system::run(
            "resolvectl",
            &["flush-caches"],
            None,
            Duration::from_secs(5),
        );
        if std::net::ToSocketAddrs::to_socket_addrs(&(domain.as_str(), 443)).is_ok() {
            Step::NoKey
        } else {
            Step::NoName
        }
    })?;
    Ok(domain)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use tower::ServiceExt;

    const HOME: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 50);

    /// As the page of the project does it (`pages/name/name.js`).
    fn seal(secret: &str, clear: &str, what: &[u8]) -> String {
        let secret = B64.decode(secret).unwrap();
        let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &secret).unwrap());
        let mut text = clear.as_bytes().to_vec();
        let once = Nonce::assume_unique_for_key([7; 12]);
        key.seal_in_place_append_tag(once, Aad::from(what), &mut text)
            .unwrap();
        B64.encode([vec![7; 12], text].concat())
    }

    fn naming(end: Step) -> (Naming, Arc<Mutex<Vec<String>>>) {
        let seen = Arc::new(Mutex::new(vec![]));
        let write = Arc::clone(&seen);
        let work = move |asked: Option<Asked>, _: &dyn Fn(Step)| {
            let asked = asked.map(|a| format!("{} {}", a.name, a.key));
            write.lock().unwrap().push(asked.unwrap_or_default());
            end
        };
        (Naming::new(Arc::new(work)), seen)
    }

    fn wait(naming: &Naming) -> Step {
        while naming.step().is_busy() {
            std::thread::sleep(Duration::from_millis(5));
        }
        naming.step()
    }

    const CLEAR: &str = r#"{"name":"marea","key":"0000-1111"}"#;

    #[test]
    fn a_drawing_works_once_and_only_for_who_saw_it() {
        let (naming, seen) = naming(Step::NoKey);
        assert_eq!(naming.bring("x"), Step::Old);
        let old = naming.renew().unwrap();
        let secret = naming.renew().unwrap();
        // Of the drawing before, for something else, changed on the way, or anything.
        let good = seal(&secret, CLEAR, FOR);
        let mut changed = B64.decode(&good).unwrap();
        changed[20] ^= 1;
        for bad in [
            seal(&old, CLEAR, FOR),
            seal(&secret, CLEAR, b"other"),
            B64.encode(changed),
            String::new(),
            "AAAA".into(),
        ] {
            assert_eq!(naming.bring(&bad), Step::Old, "{bad}");
        }
        assert!(naming.has_code() && seen.lock().unwrap().is_empty());
        assert_eq!(naming.bring(&good), Step::Trying);
        assert_eq!(wait(&naming), Step::NoKey);
        assert_eq!(naming.bring(&good), Step::Old);
        assert!(!naming.has_code());
        assert_eq!(*seen.lock().unwrap(), ["marea 0000-1111"]);
    }

    const HOUSE: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 50);

    /// The key of the code on the screen, as the page of the project makes it.
    fn key_of(naming: &Naming) -> [u8; 32] {
        match naming.lock().alive() {
            Some(Way::Code { key, .. }) => key,
            _ => panic!("no code"),
        }
    }

    /// With another number used once each time.
    fn seal_code(key: [u8; 32], clear: &str, once: u8) -> String {
        let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &key).unwrap());
        let mut text = clear.as_bytes().to_vec();
        let nonce = Nonce::assume_unique_for_key([once; 12]);
        key.seal_in_place_append_tag(nonce, Aad::from(code::FOR), &mut text)
            .unwrap();
        B64.encode([vec![once; 12], text].concat())
    }

    #[test]
    fn a_code_is_spent_only_when_the_name_and_the_key_are_right() {
        let (naming, seen) = naming(Step::NoKey);
        naming.renew_code(HOUSE).unwrap();
        let key = key_of(&naming);
        assert_eq!(naming.bring(&seal_code(key, CLEAR, 1)), Step::Trying);
        assert_eq!(wait(&naming), Step::NoKey);
        assert!(naming.has_code());
        // The same text again is not tried again; a new one is.
        assert_eq!(naming.bring(&seal_code(key, CLEAR, 1)), Step::Old);
        assert_eq!(naming.bring(&seal_code(key, CLEAR, 2)), Step::Trying);
        wait(&naming);
        assert_eq!(seen.lock().unwrap().len(), 2);

        // Right: the work says that it is working, and the code is gone.
        let work = |_: Option<Asked>, say: &dyn Fn(Step)| {
            say(Step::Working);
            Step::Waiting
        };
        let naming = Naming::new(Arc::new(work));
        naming.renew_code(HOUSE).unwrap();
        let key = key_of(&naming);
        assert_eq!(naming.bring(&seal_code(key, CLEAR, 1)), Step::Trying);
        wait(&naming);
        assert!(!naming.has_code());
        assert_eq!(naming.bring(&seal_code(key, CLEAR, 2)), Step::Old);
    }

    #[test]
    fn a_code_and_a_drawing_cancel_each_other_and_are_not_mixed() {
        let (naming, seen) = naming(Step::Waiting);
        let secret = naming.renew().unwrap();
        naming.renew_code(HOUSE).unwrap();
        // The drawing before.
        assert_eq!(naming.bring(&seal(&secret, CLEAR, FOR)), Step::Old);
        let key = key_of(&naming);
        // A text of the drawing with the key of the code.
        let text = seal(&B64.encode(key), CLEAR, FOR);
        assert_eq!(naming.bring(&text), Step::Old);
        let old = seal_code(key, CLEAR, 1);
        naming.renew_code(HOUSE).unwrap();
        assert_eq!(naming.bring(&old), Step::Old);
        let secret = naming.renew().unwrap();
        assert_eq!(naming.bring(&seal(&secret, CLEAR, code::FOR)), Step::Old);
        assert!(seen.lock().unwrap().is_empty());
        // An old code.
        naming.renew_code(HOUSE).unwrap();
        let key = key_of(&naming);
        naming.lock().way.as_mut().unwrap().1 = Instant::now();
        assert_eq!(naming.bring(&seal_code(key, CLEAR, 1)), Step::Old);
    }

    #[test]
    fn a_drawing_ends() {
        let (naming, _) = naming(Step::Waiting);
        let secret = naming.renew().unwrap();
        naming.lock().way.as_mut().unwrap().1 = Instant::now();
        assert_eq!(naming.bring(&seal(&secret, CLEAR, FOR)), Step::Old);
    }

    #[test]
    fn what_the_browser_encrypts_is_understood() {
        // Made with the WebCrypto of a browser engine and the code of `pages/name/name.js`.
        let made = include_str!("welcome/made-in-a-browser.txt");
        let (secret, text) = made.trim().split_once(' ').unwrap();
        let secret: [u8; 32] = B64.decode(secret).unwrap().try_into().unwrap();
        let asked = open(&secret, FOR, text).unwrap();
        assert_eq!(asked.name, "marea");
        assert_eq!(asked.key, "00000000-0000-4000-8000-000000000000");
    }

    #[test]
    fn what_the_browser_encrypts_from_a_code_is_understood() {
        // Made with a browser engine and `pages/name/name.js`, from the code 0004 S4HM ASW9 NF6Y Y093.
        let text = include_str!("welcome/made-in-a-browser-code.txt").trim();
        let key = code::key(HOUSE, 0x123_4567_89ab_cdef_0123);
        let asked = open(&key, code::FOR, text).unwrap();
        assert_eq!(asked.name, "marea");
        assert_eq!(asked.key, "00000000-0000-4000-8000-000000000000");
    }

    #[tokio::test]
    async fn only_by_its_address() {
        let (naming, _) = naming(Step::Waiting);
        let app = router(naming, Lang::Es, HOME);
        let ask = async |host: &str, path: &str| {
            let request = Request::get(path).header("Host", host);
            let request = request.body(Body::empty()).unwrap();
            app.clone().oneshot(request).await.unwrap().status()
        };
        assert_eq!(ask("192.168.1.50:8470", "/how").await, 200);
        assert_eq!(ask("192.168.1.50:8470", "/").await, 200);
        assert_eq!(ask("192.168.1.50:8470", "/other").await, 404);
        assert_eq!(ask("bad.example:8470", "/how").await, 403);
    }

    #[test]
    fn only_from_home() {
        let near = |ip: &str| is_near(ip.parse().unwrap(), (HOME, 0xffff_ff00));
        assert!(near("192.168.1.7") && near("::ffff:192.168.1.7"));
        assert!(!near("192.168.2.7") && !near("8.8.8.8") && !near("2001:db8::1"));
    }

    #[test]
    fn one_device_does_not_keep_the_others_out() {
        let visits = Visits::default();
        let ip = |n: u8| IpAddr::from([192, 168, 1, n]);
        let mut held: Vec<_> = (0..50)
            .filter_map(|_| Place::take(&visits, ip(1)))
            .collect();
        assert_eq!(held.len(), VISITS_OF_ONE);
        held.push(Place::take(&visits, ip(2)).unwrap());
        held.extend((0..99).filter_map(|i| Place::take(&visits, ip(3 + i % 40))));
        assert_eq!(held.len(), VISITS);
        assert!(Place::take(&visits, ip(200)).is_none());
        drop(held);
        assert!(visits.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn who_says_nothing_leaves() {
        let tcp = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = tcp.local_addr().unwrap();
        let _silent = TcpStream::connect(address).await.unwrap();
        let home = (Ipv4Addr::LOCALHOST, 0xff00_0000);
        let visits = Visits::default();
        let mut few = Few { tcp, home, visits };
        let (mut visit, _) = axum::serve::Listener::accept(&mut few).await;
        visit.end = Box::pin(tokio::time::sleep(Duration::from_millis(20)));
        let (mut room, mut visit) = ([0; 8], Pin::new(&mut visit));
        let mut to = ReadBuf::new(&mut room);
        let end = std::future::poll_fn(|cx| visit.as_mut().poll_read(cx, &mut to)).await;
        let end = end.unwrap_err();
        assert_eq!(end.kind(), std::io::ErrorKind::TimedOut);
    }

    #[test]
    fn what_cannot_be_a_name_or_a_key_is_said_without_asking_anybody() {
        let ask = |name: &str, key: &str| {
            let (name, key) = (name.into(), key.into());
            try_it(&Asked { name, key }).unwrap_err()
        };
        assert_eq!(ask("my house", "0000-1111"), Step::NoName);
        assert_eq!(ask("home.example.com", "0000-1111"), Step::NoName);
        assert_eq!(ask("marea", "0000&x=1111"), Step::NoKey);
        assert_eq!(ask("marea", ""), Step::NoKey);
    }
}
