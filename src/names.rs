//! A name with HTTPS for the home server (spec: docs/specs/names-and-https.md): the name at
//! DuckDNS, the certificates from Let's Encrypt, and keeping both right.

use std::fs;
use std::io::Write;
use std::net::{Ipv4Addr, ToSocketAddrs};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use instant_acme::{
    Account, AccountCredentials, AuthorizationStatus, ChallengeType, Identifier, LetsEncrypt,
    NewAccount, NewOrder, OrderStatus, RetryPolicy,
};
use serde::{Deserialize, Serialize};

use crate::compose::{CADDY, Layout, container};
use crate::secrets::{SecretError, SecretStore};
use crate::system;

pub const TOKEN: &str = "duckdns.token";
const ACCOUNT: &str = "acme.account";
/// How long to leave Let's Encrypt alone after a failure.
const RETRY_AFTER: u64 = 6 * 3600;
/// For all the certificates of one visit.
const PATIENCE: Duration = Duration::from_secs(600);
const NO_ACCOUNT: &str = "accountDoesNotExist";

/// What Odiseus remembers about the name. It exists only when there is one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Name {
    pub domain: String,
    /// The address the name was last given.
    pub address: Option<Ipv4Addr>,
    /// Why the last visit to DuckDNS or Let's Encrypt failed.
    pub problem: Option<String>,
    /// Unix seconds. Before then, the certificate is not asked for again.
    pub not_before: u64,
}

/// The outside services. The lab replaces them with local ones.
struct Outside {
    duckdns: String,
    acme: String,
    /// Seconds for a new TXT value to be seen, and for the old one to be forgotten.
    dns_wait: [u64; 2],
}

impl Outside {
    fn from_env() -> Self {
        let var = |n: &str| std::env::var(n).ok();
        let wait = var("ODISEUS_DNS_WAIT").and_then(|s| s.parse().ok());
        Outside {
            duckdns: var("ODISEUS_DUCKDNS").unwrap_or("https://www.duckdns.org".into()),
            acme: var("ODISEUS_ACME").unwrap_or(LetsEncrypt::Production.url().to_owned()),
            dns_wait: wait.map_or([30, 75], |w| [w, w]),
        }
    }
}

fn file(state: &Path) -> PathBuf {
    state.join("name.json")
}

/// The name of this server, if it has one.
pub fn read(state: &Path) -> Result<Option<Name>, String> {
    let path = file(state);
    match fs::read(&path) {
        Ok(text) => serde_json::from_slice(&text)
            .map(Some)
            .map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

pub fn save(state: &Path, name: &Name) -> Result<(), String> {
    let text = serde_json::to_string(name).map_err(|e| e.to_string())?;
    put(&file(state), &text, None)
}

pub fn forget(state: &Path) -> Result<(), String> {
    fs::remove_file(file(state)).map_err(|e| e.to_string())
}

/// Writes a private file whole or not at all.
fn put(path: &Path, text: &str, owner: Option<(u32, u32)>) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("cannot write {}: {e}", path.display());
    let dir = path.parent().expect("a file in a folder");
    // Private from the start (mode 600).
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(failed)?;
    tmp.write_all(text.as_bytes()).map_err(failed)?;
    if let Some((uid, gid)) = owner {
        std::os::unix::fs::fchown(tmp.as_file(), Some(uid), Some(gid)).map_err(failed)?;
    }
    tmp.as_file().sync_all().map_err(failed)?;
    tmp.persist(path).map_err(|e| failed(e.error))?;
    fs::File::open(dir)
        .and_then(|d| d.sync_all())
        .map_err(failed)
}

/// `NAME.duckdns.org` from what a person writes.
pub fn domain(text: &str) -> Result<String, String> {
    let text = text.trim().to_ascii_lowercase();
    let label = text.strip_suffix(".duckdns.org").unwrap_or(&text);
    let good = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if label.is_empty()
        || label.len() > 63
        || label.starts_with('-')
        || label.ends_with('-')
        || !label.chars().all(good)
    {
        return Err("write the name as in duckdns.org, such as myhouse.duckdns.org".into());
    }
    Ok(format!("{label}.duckdns.org"))
}

/// A token goes in an address, so it must be only what DuckDNS gives.
pub fn is_token(text: &str) -> bool {
    text.len() >= 8 && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// This server's address on the home network. Never a public one (R2).
pub fn home_address() -> Result<Ipv4Addr, String> {
    let out = system::run(
        "ip",
        &["-4", "route", "get", "1.1.1.1"],
        None,
        Duration::from_secs(5),
    )
    .map_err(|e| e.to_string())?;
    private_source(&out.stdout)
}

fn private_source(route: &str) -> Result<Ipv4Addr, String> {
    let mut words = route.split_whitespace().skip_while(|w| *w != "src");
    let ip: Ipv4Addr = words
        .nth(1)
        .and_then(|w| w.parse().ok())
        .ok_or("this server has no address on a network")?;
    if ip.is_private() {
        Ok(ip)
    } else {
        Err(format!(
            "{ip} is not an address of a home network, so the name will not point to it"
        ))
    }
}

struct DuckDns<'a> {
    url: &'a str,
    /// Without `.duckdns.org`.
    label: &'a str,
    token: &'a str,
}

impl DuckDns<'_> {
    fn update(&self, what: &str) -> Result<(), String> {
        let url = format!(
            "{}/update?domains={}&token={}&{what}",
            self.url, self.label, self.token
        );
        let answer = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(30))
            .build()
            .get(&url)
            .call()
            // The error text would hold the address, and the address holds the token.
            .map_err(|e| match e {
                ureq::Error::Status(code, _) => format!("DuckDNS answers HTTP {code}"),
                ureq::Error::Transport(_) => "cannot reach DuckDNS".to_owned(),
            })?
            .into_string()
            .map_err(|_| "cannot read the answer of DuckDNS")?;
        if answer.trim_start().starts_with("OK") {
            Ok(())
        } else {
            Err("DuckDNS refused: the name or the token is not right".into())
        }
    }
}

fn certs_dir(layout: &Layout) -> PathBuf {
    layout.caddy_dir().join("data/odiseus")
}

/// The two names of the certificates: the name itself, and everything under it.
fn identifiers(domain: &str) -> [String; 2] {
    [domain.to_owned(), format!("*.{domain}")]
}

fn cert_file(identifier: &str) -> String {
    format!("{}.pem", identifier.replace('*', "all"))
}

/// The certificate files as Caddy sees them. Each holds its key too, so that the two are
/// always replaced together.
pub fn caddy_files(domain: &str) -> Vec<String> {
    identifiers(domain)
        .iter()
        .map(|i| format!("/data/odiseus/{}", cert_file(i)))
        .collect()
}

/// Unix seconds: from when and until when a certificate is good.
fn validity(pem: &[u8]) -> Option<(i64, i64)> {
    let (_, block) = x509_parser::pem::parse_x509_pem(pem).ok()?;
    let v = block.parse_x509().ok()?.validity().clone();
    Some((v.not_before.timestamp(), v.not_after.timestamp()))
}

/// With a third of its life left, or none.
fn due((from, until): (i64, i64), now: i64) -> bool {
    now >= until - (until - from) / 3
}

/// The identifiers whose certificate is missing or near its end.
fn wanted(layout: &Layout, domain: &str, now: i64) -> Vec<String> {
    identifiers(domain)
        .into_iter()
        .filter(|i| {
            let pem = fs::read(certs_dir(layout).join(cert_file(i))).unwrap_or_default();
            validity(&pem).is_none_or(|v| due(v, now))
        })
        .collect()
}

/// Days until the first certificate ends; none if one is missing.
pub fn days_left(layout: &Layout, domain: &str) -> Option<i64> {
    let now = now() as i64;
    let ends = identifiers(domain).map(|i| {
        let pem = fs::read(certs_dir(layout).join(cert_file(&i))).ok()?;
        Some((validity(&pem)?.1 - now) / 86400)
    });
    ends.into_iter()
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .min()
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Points the name to `address`. It also says if the name and the token are right.
pub fn point(token: &str, domain: &str, address: Ipv4Addr) -> Result<(), String> {
    duck(&Outside::from_env(), domain, token).update(&format!("ip={address}"))
}

/// The name stops pointing here.
pub fn unpoint(secrets: &SecretStore, domain: &str) -> Result<(), String> {
    let out = Outside::from_env();
    let token = secrets.get(TOKEN).map_err(|e| e.to_string())?;
    duck(&out, domain, &token).update("clear=true")
}

fn duck<'a>(out: &'a Outside, domain: &'a str, token: &'a str) -> DuckDns<'a> {
    DuckDns {
        url: &out.duckdns,
        label: domain.trim_end_matches(".duckdns.org"),
        token,
    }
}

/// Gets the certificates that are missing or near their end. Says if there was any.
/// `layout` has the ids of the user that runs Caddy.
pub fn certify(layout: &Layout, secrets: &SecretStore, domain: &str) -> Result<bool, String> {
    let wanted = wanted(layout, domain, now() as i64);
    if wanted.is_empty() {
        return Ok(false);
    }
    let out = Outside::from_env();
    let token = secrets.get(TOKEN).map_err(|e| e.to_string())?;
    let duck = duck(&out, domain, &token);
    let dir = certs_dir(layout);
    let ids = (layout.uid, layout.gid);
    if !dir.exists() {
        fs::create_dir(&dir)
            .and_then(|()| fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)))
            .and_then(|()| std::os::unix::fs::chown(&dir, Some(ids.0), Some(ids.1)))
            .map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let work = async {
        let mut account = account(&out, secrets, true).await?;
        let mut fresh = false;
        for (i, identifier) in wanted.iter().enumerate() {
            println!(
                "Asking Let's Encrypt for the certificate of {identifier}. It takes a minute or two."
            );
            let wait = Duration::from_secs(out.dns_wait[i.min(1)]);
            let mut pem = certificate(&account, &duck, identifier, wait).await;
            if !fresh && pem.as_ref().is_err_and(|e| e.contains(NO_ACCOUNT)) {
                // Let's Encrypt forgot it, or it is of another authority. Nothing hangs on it.
                account = self::account(&out, secrets, false).await?;
                fresh = true;
                pem = certificate(&account, &duck, identifier, wait).await;
            }
            put(&dir.join(cert_file(identifier)), &pem?, Some(ids))?;
        }
        Ok(true)
    };
    // The library waits forever for an authority that does not answer.
    let result = runtime.block_on(async {
        tokio::time::timeout(PATIENCE, work)
            .await
            .unwrap_or_else(|_| Err("Let's Encrypt takes too long to answer".into()))
    });
    // The proof is not needed any more; if this fails it does no harm.
    let _ = duck.update("txt=&clear=true");
    result
}

fn acme(e: instant_acme::Error) -> String {
    format!("Let's Encrypt: {e}")
}

/// The account of this server, or a new one if there is none or `saved` is false.
async fn account(out: &Outside, secrets: &SecretStore, saved: bool) -> Result<Account, String> {
    let builder = Account::builder().map_err(acme)?;
    match secrets.get(ACCOUNT) {
        Ok(text) if saved => {
            let saved: AccountCredentials = serde_json::from_str(&text)
                .map_err(|_| format!("the secret {ACCOUNT} cannot be read"))?;
            builder.from_credentials(saved).await.map_err(acme)
        }
        Ok(_) | Err(SecretError::Missing(_)) => {
            let new = NewAccount {
                contact: &[],
                terms_of_service_agreed: true,
                only_return_existing: false,
            };
            let (account, saved) = builder
                .create(&new, out.acme.clone(), None)
                .await
                .map_err(acme)?;
            let text = serde_json::to_string(&saved).map_err(|e| e.to_string())?;
            secrets.replace(ACCOUNT, &text).map_err(|e| e.to_string())?;
            Ok(account)
        }
        Err(e) => Err(e.to_string()),
    }
}

/// One certificate and its key, in one text. DuckDNS holds a single TXT value, so each
/// identifier has an order of its own, one after another.
async fn certificate(
    account: &Account,
    duck: &DuckDns<'_>,
    identifier: &str,
    wait: Duration,
) -> Result<String, String> {
    let patience = RetryPolicy::default().timeout(Duration::from_secs(120));
    let ids = [Identifier::Dns(identifier.to_owned())];
    let mut order = account
        .new_order(&NewOrder::new(&ids))
        .await
        .map_err(acme)?;
    let mut authorizations = order.authorizations();
    while let Some(authorization) = authorizations.next().await {
        let mut authorization = authorization.map_err(acme)?;
        if authorization.status == AuthorizationStatus::Valid {
            continue;
        }
        let mut challenge = authorization
            .challenge(ChallengeType::Dns01)
            .ok_or("Let's Encrypt does not offer to validate through DNS")?;
        // Base64 for addresses: nothing to escape.
        let value = challenge.key_authorization().dns_value();
        duck.update(&format!("txt={value}"))?;
        tokio::time::sleep(wait).await;
        challenge.set_ready().await.map_err(acme)?;
    }
    let status = order.poll_ready(&patience).await.map_err(acme)?;
    if status != OrderStatus::Ready {
        return Err(format!(
            "Let's Encrypt could not see the proof at DuckDNS for {identifier}"
        ));
    }
    let key = order.finalize().await.map_err(acme)?;
    let chain = order.poll_certificate(&patience).await.map_err(acme)?;
    Ok(format!("{}\n{key}", chain.trim_end()))
}

/// Makes a running Caddy read the certificates again; its config does not change.
pub fn reload_caddy() -> Result<(), String> {
    let caddy = container(CADDY);
    let args = [
        "exec",
        &caddy,
        "caddy",
        "reload",
        "--force",
        "--config",
        "/etc/caddy/caddy.json",
        "--address",
        "127.0.0.1:2019",
    ];
    match system::run("docker", &args, None, Duration::from_secs(60)) {
        Ok(o) if o.ok() => Ok(()),
        _ => Err("Caddy did not read the new certificate".into()),
    }
}

/// Does this server find its own name (R8)?
pub fn resolves(domain: &str, address: Ipv4Addr) -> Result<(), String> {
    // Any name under it, not only the ones there are.
    let found: Vec<_> = (format!("odiseus.{domain}"), 443)
        .to_socket_addrs()
        .map(|a| a.map(|a| a.ip()).collect())
        .unwrap_or_default();
    if found.iter().any(|ip| *ip == address) {
        return Ok(());
    }
    Err(format!(
        "this server does not find {domain}. If it stays so after some minutes, your router blocks names that point to the home network (\"DNS rebinding protection\"): allow {domain} in it, or use another DNS server on your devices"
    ))
}

/// Opens an app by its name, as a browser would, with its certificate.
pub fn opens(service: &str, domain: &str) -> Result<(), String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .redirects(0)
        // Straight to Caddy: finding the name is another question.
        .resolver(|_: &str| Ok(vec![([127, 0, 0, 1], 443).into()]))
        .build();
    match agent.get(&format!("https://{service}.{domain}/")).call() {
        Ok(_) => Ok(()),
        Err(ureq::Error::Status(code, _)) if code < 500 && code != 404 => Ok(()),
        Err(ureq::Error::Status(code, _)) => Err(format!("HTTP {code}")),
        Err(ureq::Error::Transport(t)) => Err(t.kind().to_string()),
    }
}

/// Is there something to do? Looks only at this server.
pub fn needs_care(layout: &Layout, name: &Name, address: Option<Ipv4Addr>, now: u64) -> bool {
    let moved = address.is_some() && address != name.address;
    moved || (now >= name.not_before && !wanted(layout, &name.domain, now as i64).is_empty())
}

/// What the timer does when `needs_care`: the address first, then the certificates.
/// Returns what to remember.
pub fn care(
    layout: &Layout,
    secrets: &SecretStore,
    name: &Name,
    address: Option<Ipv4Addr>,
) -> Name {
    let mut after = Name {
        problem: None,
        ..name.clone()
    };
    if let Some(ip) = address.filter(|ip| Some(*ip) != name.address) {
        let pointed = secrets
            .get(TOKEN)
            .map_err(|e| e.to_string())
            .and_then(|token| point(&token, &name.domain, ip));
        match pointed {
            Ok(()) => after.address = Some(ip),
            Err(e) => after.problem = Some(e),
        }
    }
    if now() >= name.not_before {
        let result = certify(layout, secrets, &name.domain)
            .and_then(|new| if new { reload_caddy() } else { Ok(()) });
        if let Err(e) = result {
            after.problem = Some(secrets.redact(&e));
            after.not_before = now() + RETRY_AFTER;
        }
    } else {
        // It was left for later: it still is a problem.
        after.problem = after.problem.or(name.problem.clone());
    }
    after
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};

    #[test]
    fn names_and_tokens_are_only_what_duckdns_gives() {
        assert_eq!(
            domain(" MyHouse.duckdns.org ").unwrap(),
            "myhouse.duckdns.org"
        );
        assert_eq!(domain("my-house").unwrap(), "my-house.duckdns.org");
        for bad in [
            "",
            ".duckdns.org",
            "a.b",
            "a&token=x",
            "-a",
            "a-",
            "casa.example.org",
        ] {
            assert!(domain(bad).is_err(), "{bad}");
        }
        assert!(is_token("0a1b2c3d-0000-0000-0000-000000000000"));
        for bad in ["", "short", "12345678&ip=1.1.1.1", "12345678\n"] {
            assert!(!is_token(bad), "{bad}");
        }
    }

    #[test]
    fn the_name_never_points_outside() {
        let from =
            |ip: &str| private_source(&format!("1.1.1.1 via 10.0.2.2 dev eth0 src {ip} uid 0"));
        assert_eq!(
            from("192.168.1.20").unwrap(),
            Ipv4Addr::new(192, 168, 1, 20)
        );
        for bad in ["8.8.8.8", "100.64.0.3", "127.0.0.1", "x"] {
            assert!(from(bad).is_err(), "{bad}");
        }
        assert!(private_source("").is_err());
    }

    #[test]
    fn a_certificate_is_renewed_in_its_last_third() {
        let day = 86400;
        assert!(!due((0, 90 * day), 59 * day));
        assert!(due((0, 90 * day), 60 * day));
        assert!(due((0, 6 * day), 4 * day));
        assert!(due((0, 90 * day), 100 * day));
    }

    fn layout(d: &Path) -> Layout {
        let mut l = Layout::standard(1000, 1000, "UTC");
        l.root = d.to_owned();
        l
    }

    #[test]
    fn looks_outside_only_when_something_changed() {
        let d = tempfile::tempdir().unwrap();
        let l = layout(d.path());
        let ip = Some(Ipv4Addr::new(192, 168, 1, 20));
        let mut name = Name {
            domain: "h.duckdns.org".into(),
            address: ip,
            problem: None,
            not_before: 0,
        };
        // No certificate yet, unless it failed a moment ago.
        assert!(needs_care(&l, &name, ip, 100));
        name.not_before = 200;
        assert!(!needs_care(&l, &name, ip, 100));
        assert!(needs_care(
            &l,
            &name,
            Some(Ipv4Addr::new(192, 168, 1, 21)),
            100
        ));
        // Without network there is nothing to say to DuckDNS.
        assert!(!needs_care(&l, &name, None, 100));
    }

    #[test]
    fn the_name_is_remembered_until_forgotten() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(read(d.path()), Ok(None));
        let name = Name {
            domain: "h.duckdns.org".into(),
            address: None,
            problem: Some("x".into()),
            not_before: 3,
        };
        save(d.path(), &name).unwrap();
        assert_eq!(read(d.path()), Ok(Some(name)));
        fs::write(file(d.path()), "{").unwrap();
        assert!(read(d.path()).is_err());
        forget(d.path()).unwrap();
        assert_eq!(read(d.path()), Ok(None));
    }

    /// Answers one request with `body` and returns its first line.
    fn once(status: &str, body: &str) -> (String, std::thread::JoinHandle<String>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let answer = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let t = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut first = String::new();
            r.read_line(&mut first).unwrap();
            let mut line = String::new();
            while r.read_line(&mut line).unwrap() > 2 {
                line.clear();
            }
            s.write_all(answer.as_bytes()).unwrap();
            first
        });
        (url, t)
    }

    #[test]
    fn duckdns_errors_never_show_the_token() {
        let ask = |url: &str| {
            DuckDns {
                url,
                label: "h",
                token: "sekret-token",
            }
            .update("ip=192.168.1.20")
        };
        let (url, seen) = once("200 OK", "OK");
        assert_eq!(ask(&url), Ok(()));
        let line = seen.join().unwrap();
        assert!(
            line.starts_with("GET /update?domains=h&token=sekret-token&ip=192.168.1.20 "),
            "{line}"
        );
        for (status, body) in [("200 OK", "KO"), ("500 Oh", "")] {
            let (url, _seen) = once(status, body);
            let e = ask(&url).unwrap_err();
            assert!(!e.contains("sekret"), "{e}");
        }
        let e = ask("http://127.0.0.1:1").unwrap_err();
        assert!(!e.contains("sekret"), "{e}");
    }
}
