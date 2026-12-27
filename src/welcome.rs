//! How a new server gets its name from a phone (spec: docs/specs/usb-install.md, R21 to R27). The drawing on its
//! screen opens a page of the project, which encrypts the name and the key with the secret of the drawing. Here
//! there is only a page without a padlock, that takes the encrypted text, once, and says how it goes.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, DefaultBodyLimit, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use serde::{Deserialize, Serialize};

use crate::names::{self, Provider};
use crate::stick::Lang;
use crate::{service, system};

const PORT: u16 = 8470;
/// Of the project, with a padlock. What goes after the `#` never reaches who serves it.
const PAGE: &str = "https://guazo-pixel.github.io/odiseus/name/";
const LIFE: Duration = Duration::from_secs(30 * 60);
/// So that a text made for something else is never taken for this.
const FOR: &[u8] = b"odiseus-name-1";
const STATE: &str = "/srv/odiseus/state";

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

struct Now {
    step: Step,
    code: Option<([u8; 32], Instant)>,
}

/// What is happening with the name.
#[derive(Clone)]
pub struct Naming {
    now: Arc<Mutex<Now>>,
    work: Arc<Work>,
}

impl Naming {
    pub fn new(work: Arc<Work>) -> Self {
        let (step, code) = (Step::Waiting, None);
        Self {
            now: Arc::new(Mutex::new(Now { step, code })),
            work,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn step(&self) -> Step {
        self.lock().step
    }

    /// Whether the last drawing still works.
    pub fn has_code(&self) -> bool {
        self.lock().alive().is_some()
    }

    /// A new secret. The one before no longer works.
    fn renew(&self) -> Result<String, String> {
        use ring::rand::SecureRandom;
        let mut secret = [0; 32];
        ring::rand::SystemRandom::new()
            .fill(&mut secret)
            .map_err(|_| "no random numbers")?;
        self.lock().code = Some((secret, Instant::now() + LIFE));
        Ok(B64.encode(secret))
    }

    /// The text that comes from the phone.
    fn bring(&self, text: &str) -> Step {
        let mut now = self.lock();
        // The drawing is spent only by who had it: any other text changes nothing.
        let asked = now.alive().and_then(|secret| open(&secret, text));
        let (Some(asked), false) = (asked, now.step.is_busy()) else {
            return Step::Old;
        };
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
        now.code = None;
        now.step = if asked.is_some() {
            Step::Trying
        } else {
            Step::Working
        };
        let me = self.clone();
        std::thread::spawn(move || {
            let work = || (me.work)(asked, &|step| me.lock().step = step);
            let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
            me.lock().step = end.unwrap_or(Step::Failed);
        });
    }
}

impl Now {
    fn alive(&self) -> Option<[u8; 32]> {
        let (secret, end) = self.code?;
        (Instant::now() < end).then_some(secret)
    }
}

/// The number that is used once goes first, as the page writes it.
fn open(secret: &[u8; 32], text: &str) -> Option<Asked> {
    let mut all = B64.decode(text.trim()).ok()?;
    let (once, sealed) = all.split_at_mut_checked(NONCE_LEN)?;
    let once = Nonce::try_assume_unique_for_key(once).ok()?;
    let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, secret).ok()?);
    let clear = key.open_in_place(once, Aad::from(FOR), sealed).ok()?;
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
        let app = router(naming.clone(), l, address, mask);
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        std::thread::spawn(move || {
            let _ = runtime.block_on(async {
                let listener = tokio::net::TcpListener::from_std(listener)?;
                let app = app.into_make_service_with_connect_info::<SocketAddr>();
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

    /// A new drawing: where it takes the phone.
    pub fn code(&self, naming: &Naming, l: Lang) -> Result<String, String> {
        let secret = naming.renew()?;
        Ok(format!("{PAGE}#{}/{}/{secret}", l.code(), self.address))
    }
}

#[derive(Clone)]
struct Home {
    naming: Naming,
    page: Arc<String>,
    address: Ipv4Addr,
    mask: u32,
}

fn router(naming: Naming, l: Lang, address: Ipv4Addr, mask: u32) -> Router {
    let page = include_str!("welcome/index.html").replace("LANG", l.code());
    let home = Home {
        naming,
        page: Arc::new(page),
        address,
        mask,
    };
    let file = |kind: &'static str, text: &'static str| {
        get(move || async move { ([(header::CONTENT_TYPE, kind)], text) })
    };
    Router::new()
        .route("/", get(show))
        .route("/how", get(how))
        .route("/name", post(name))
        .route(
            "/page.js",
            file("text/javascript", include_str!("welcome/page.js")),
        )
        .route(
            "/style.css",
            file("text/css", include_str!("welcome/style.css")),
        )
        .layer(DefaultBodyLimit::max(2048))
        .layer(middleware::from_fn_with_state(home.clone(), only_home))
        .with_state(home)
}

/// R24: nobody from another network, nor a page of the internet with a name that points here.
async fn only_home(
    State(home): State<Home>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    request: Request,
    next: Next,
) -> Response {
    let near = match from.ip().to_canonical() {
        std::net::IpAddr::V4(ip) => ip.to_bits() & home.mask == home.address.to_bits() & home.mask,
        std::net::IpAddr::V6(_) => false,
    };
    let host = request.headers().get(header::HOST);
    let ours = host.is_some_and(|h| *h == format!("{}:{PORT}", home.address));
    if !near || !ours {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut answer = next.run(request).await;
    let rules = "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; \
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
    let (domain, key) = match asked {
        Some(asked) => match try_it(&asked) {
            Ok(domain) => (domain, asked.key.trim().to_owned()),
            Err(step) => return step,
        },
        // Its key was saved, and Enter keeps it.
        None => match names::read(STATE.as_ref()) {
            Ok(Some(name)) => (name.domain, String::new()),
            _ => return Step::Failed,
        },
    };
    say(Step::Working);
    for again in 0..3 {
        if again > 0 {
            std::thread::sleep(Duration::from_secs(60));
        }
        let args = ["name", "set", &domain];
        let time = Duration::from_secs(3600);
        match system::run(service::PROGRAM, &args, Some(&format!("{key}\n")), time) {
            Ok(said) if !said.ok() => eprintln!("the name: {}", said.stderr.trim()),
            Ok(_) => {}
            Err(e) => eprintln!("the name: {e}"),
        }
        // From here on it is saved, and `None` goes on with it.
        match names::read(STATE.as_ref()) {
            Ok(Some(name)) if name.stage == names::Stage::Open => return Step::Waiting,
            Ok(Some(_)) => return Step::Failed,
            _ => {}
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

    #[test]
    fn a_drawing_ends() {
        let (naming, _) = naming(Step::Waiting);
        let secret = naming.renew().unwrap();
        naming.lock().code.as_mut().unwrap().1 = Instant::now();
        assert_eq!(naming.bring(&seal(&secret, CLEAR, FOR)), Step::Old);
    }

    #[test]
    fn what_the_browser_encrypts_is_understood() {
        // Made with the WebCrypto of a browser engine and the code of `pages/name/name.js`.
        let made = include_str!("welcome/made-in-a-browser.txt");
        let (secret, text) = made.trim().split_once(' ').unwrap();
        let secret: [u8; 32] = B64.decode(secret).unwrap().try_into().unwrap();
        let asked = open(&secret, text).unwrap();
        assert_eq!(asked.name, "marea");
        assert_eq!(asked.key, "00000000-0000-4000-8000-000000000000");
    }

    #[tokio::test]
    async fn only_from_home_and_only_by_its_address() {
        let (naming, _) = naming(Step::Waiting);
        let app = router(naming, Lang::Es, HOME, 0xffff_ff00);
        let ask = async |from: &str, host: &str, path: &str| {
            let mut request = Request::get(path)
                .header("Host", host)
                .body(Body::empty())
                .unwrap();
            let from: SocketAddr = from.parse().unwrap();
            request.extensions_mut().insert(ConnectInfo(from));
            app.clone().oneshot(request).await.unwrap().status()
        };
        let host = "192.168.1.50:8470";
        assert_eq!(ask("192.168.1.7:9", host, "/how").await, 200);
        assert_eq!(ask("192.168.1.7:9", host, "/").await, 200);
        assert_eq!(ask("[::ffff:192.168.1.7]:9", host, "/").await, 200);
        assert_eq!(ask("192.168.1.7:9", host, "/other").await, 404);
        for from in ["192.168.2.7:9", "8.8.8.8:9", "[2001:db8::1]:9"] {
            assert_eq!(ask(from, host, "/how").await, 403, "{from}");
        }
        assert_eq!(ask("192.168.1.7:9", "bad.example:8470", "/how").await, 403);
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
