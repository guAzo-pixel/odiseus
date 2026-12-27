//! A name with HTTPS for the home server (spec: docs/specs/names-and-https.md): the name at
//! DuckDNS or a domain at Cloudflare, the certificates from Let's Encrypt, and keeping both right.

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

use crate::cloudflare::{self, Cloudflare, Failed};
use crate::compose::{CADDY, Layout, container};
use crate::secrets::{SecretError, SecretStore};
use crate::system;

const DUCKDNS: &str = ".duckdns.org";
const ACCOUNT: &str = "acme.account";
/// What keeps the name of a server alive.
pub const SECRETS: [&str; 3] = ["duckdns.token", "cloudflare.token", ACCOUNT];
/// How long to leave Let's Encrypt alone after a failure.
const RETRY_AFTER: u64 = 6 * 3600;
/// For all the certificates of one visit.
const PATIENCE: Duration = Duration::from_secs(600);
pub(crate) const REFUSED: &str = "DuckDNS refused: the name or the token is not right";
const NO_ACCOUNT: &str = "accountDoesNotExist";

/// Where the name is between not being there and being there. Each command repeated
/// carries on from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    /// Pointed here, perhaps, but the apps do not open by it yet.
    Getting,
    Open,
    /// `name off` began.
    Leaving,
}

/// What Odiseus remembers about the name. It exists only when there is one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Name {
    pub domain: String,
    pub stage: Stage,
    /// The address the name was last given.
    pub address: Option<Ipv4Addr>,
    /// Why the last visit to DuckDNS or Let's Encrypt failed.
    pub problem: Option<String>,
    /// Unix seconds. Before then, the certificate is not asked for again.
    pub not_before: u64,
    /// The files may be newer than what Caddy uses.
    pub reload: bool,
}

impl Name {
    pub fn new(domain: &str) -> Self {
        Name {
            domain: domain.to_owned(),
            stage: Stage::Getting,
            address: None,
            problem: None,
            not_before: 0,
            reload: false,
        }
    }
}

/// The name the apps open by, if any.
pub fn open_domain(state: &Path) -> Result<Option<String>, String> {
    let name = read(state)?.filter(|n| n.stage == Stage::Open);
    Ok(name.map(|n| n.domain))
}

/// The outside services. The lab replaces them with local ones.
struct Outside {
    duckdns: String,
    cloudflare: String,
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
            cloudflare: var("ODISEUS_CLOUDFLARE").unwrap_or(cloudflare::URL.to_owned()),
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
pub fn put(path: &Path, text: impl AsRef<[u8]>, owner: Option<(u32, u32)>) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("cannot write {}: {e}", path.display());
    let dir = path.parent().expect("a file in a folder");
    // Private from the start (mode 600).
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(failed)?;
    tmp.write_all(text.as_ref()).map_err(failed)?;
    if let Some((uid, gid)) = owner {
        std::os::unix::fs::fchown(tmp.as_file(), Some(uid), Some(gid)).map_err(failed)?;
    }
    tmp.as_file().sync_all().map_err(failed)?;
    tmp.persist(path).map_err(|e| failed(e.error))?;
    fs::File::open(dir)
        .and_then(|d| d.sync_all())
        .map_err(failed)
}

/// `NAME.duckdns.org`, or a domain of one's own, from what a person writes.
pub fn domain(text: &str) -> Result<String, String> {
    let text = text.trim().trim_end_matches('.').to_ascii_lowercase();
    let good = |label: &str| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    };
    let label = text.strip_suffix(DUCKDNS).unwrap_or(&text);
    if !label.contains('.') {
        return if good(label) {
            Ok(format!("{label}{DUCKDNS}"))
        } else {
            Err("write the name as in duckdns.org, such as myhouse.duckdns.org".into())
        };
    }
    let end = text.rsplit('.').next().unwrap_or_default();
    // Room for `_acme-challenge.` and the names of the apps.
    if text.len() > 200
        || text.ends_with(DUCKDNS)
        || text == "duckdns.org"
        || !text.split('.').all(good)
        || end.len() < 2
        || end.chars().all(|c| c.is_ascii_digit())
    {
        return Err("write a name of duckdns.org, such as myhouse.duckdns.org, or one under your own domain at Cloudflare, such as home.example.com".into());
    }
    Ok(text)
}

/// Who answers for a name on the internet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    DuckDns,
    Cloudflare,
}

impl Provider {
    pub fn of(domain: &str) -> Self {
        match domain.ends_with(DUCKDNS) {
            true => Provider::DuckDns,
            false => Provider::Cloudflare,
        }
    }

    /// The secret with its token.
    pub fn secret(self) -> &'static str {
        match self {
            Provider::DuckDns => "duckdns.token",
            Provider::Cloudflare => "cloudflare.token",
        }
    }

    pub fn site(self) -> &'static str {
        match self {
            Provider::DuckDns => "duckdns.org",
            Provider::Cloudflare => "cloudflare.com",
        }
    }

    /// The one of DuckDNS goes in an address, so it must be only what they give.
    pub fn is_token(self, text: &str) -> bool {
        match self {
            Provider::DuckDns => {
                text.len() >= 8 && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            }
            Provider::Cloudflare => cloudflare::is_token(text),
        }
    }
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
    let (ip, device) = private_source(&out.stdout)?;
    // 1: a network card, by cable or Wi-Fi. A VPN's address is private too, but nobody at
    // home reaches it.
    let card = Path::new("/sys/class/net").join(&device);
    let kind = fs::read_to_string(card.join("type")).unwrap_or_default();
    if kind.trim() != "1" || card.join("tun_flags").exists() {
        return Err(format!(
            "this server goes out through {device}, which looks like a VPN, so its address at home is not known. Turn the VPN off and try again"
        ));
    }
    Ok(ip)
}

/// The same address, and the mask of its network: whoever shares it is at home.
pub fn home_network() -> Result<(Ipv4Addr, u32), String> {
    let ip = home_address()?;
    let args = ["-4", "-oneline", "address", "show"];
    let out = system::run("ip", &args, None, Duration::from_secs(5)).map_err(|e| e.to_string())?;
    let mask = mask_of(&out.stdout, ip).ok_or("the network of this server is not known")?;
    Ok((ip, mask))
}

fn mask_of(addresses: &str, ip: Ipv4Addr) -> Option<u32> {
    let start = format!("{ip}/");
    let bits = addresses
        .split_whitespace()
        .find_map(|w| w.strip_prefix(&start))?;
    let bits: u32 = bits.parse().ok().filter(|b| (1..=32).contains(b))?;
    Some(u32::MAX << (32 - bits))
}

fn private_source(route: &str) -> Result<(Ipv4Addr, String), String> {
    let after = |key: &str| route.split_whitespace().skip_while(|w| *w != key).nth(1);
    let none = "this server has no address on a network";
    let ip: Ipv4Addr = after("src").and_then(|w| w.parse().ok()).ok_or(none)?;
    let device = after("dev").ok_or(none)?;
    if ip.is_private() {
        Ok((ip, device.to_owned()))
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
            Err(REFUSED.into())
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

/// Is it what was asked for? What is in place is not replaced by anything else.
fn is_for(pem: &str, identifier: &str, now: i64) -> bool {
    let names = |pem: &[u8]| -> Option<bool> {
        let (_, block) = x509_parser::pem::parse_x509_pem(pem).ok()?;
        let cert = block.parse_x509().ok()?;
        let san = cert.subject_alternative_name().ok()??;
        let wanted = x509_parser::extensions::GeneralName::DNSName(identifier);
        Some(san.value.general_names.contains(&wanted))
    };
    names(pem.as_bytes()) == Some(true)
        && validity(pem.as_bytes()).is_some_and(|(from, until)| from <= now && now < until)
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

#[derive(Debug, PartialEq, Eq)]
pub enum Certificates {
    Good,
    Missing,
    /// Not renewed in time. The days that the first one has left.
    Late(i64),
}

/// With less than a sixth of its life left, renewing it has been failing for long.
fn late((from, until): (i64, i64), now: i64) -> Option<i64> {
    (now >= until - (until - from) / 6).then_some((until - now) / 86400)
}

pub fn certificates(layout: &Layout, domain: &str) -> Certificates {
    let now = now() as i64;
    let each = identifiers(domain).map(|i| {
        let pem = fs::read(certs_dir(layout).join(cert_file(&i))).unwrap_or_default();
        validity(&pem)
    });
    if each.contains(&None) {
        return Certificates::Missing;
    }
    let days = each.into_iter().flatten().filter_map(|v| late(v, now));
    days.min().map_or(Certificates::Good, Certificates::Late)
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// A name, and who answers for it.
struct Dns<'a> {
    out: &'a Outside,
    domain: &'a str,
    token: &'a str,
}

impl Dns<'_> {
    fn duck(&self) -> DuckDns<'_> {
        DuckDns {
            url: &self.out.duckdns,
            label: self.domain.trim_end_matches(DUCKDNS),
            token: self.token,
        }
    }

    fn cloudflare(&self) -> Cloudflare<'_> {
        Cloudflare {
            url: &self.out.cloudflare,
            mark: cloudflare::mark(),
            token: self.token,
        }
    }

    fn point(&self, address: Ipv4Addr, take: bool) -> Result<(), Failed> {
        match Provider::of(self.domain) {
            Provider::DuckDns => {
                let done = self.duck().update(&format!("ip={address}"));
                // Without an answer, it may have been done.
                done.map_err(|why| Failed {
                    untouched: why == REFUSED,
                    why,
                })
            }
            Provider::Cloudflare => self.cloudflare().point(self.domain, address, take),
        }
    }

    fn unpoint(&self) -> Result<(), String> {
        match Provider::of(self.domain) {
            Provider::DuckDns => self.duck().update("clear=true"),
            Provider::Cloudflare => self.cloudflare().unpoint(self.domain),
        }
    }

    /// The text that shows to Let's Encrypt whose name it is, or none.
    fn prove(&self, value: Option<&str>) -> Result<(), String> {
        match (Provider::of(self.domain), value) {
            // Base64 for addresses: nothing to escape.
            (Provider::DuckDns, Some(value)) => self.duck().update(&format!("txt={value}")),
            (Provider::DuckDns, None) => self.duck().update("txt=&clear=true"),
            (Provider::Cloudflare, _) => self.cloudflare().prove(self.domain, value),
        }
    }
}

/// Points the name to `address`. It also says if the name and the token are right.
/// `take`: also from another server of the user.
pub fn point(token: &str, domain: &str, address: Ipv4Addr, take: bool) -> Result<(), Failed> {
    let out = &Outside::from_env();
    Dns { out, domain, token }.point(address, take)
}

fn token(secrets: &SecretStore, domain: &str) -> Result<String, String> {
    let secret = Provider::of(domain).secret();
    secrets.get(secret).map_err(|e| e.to_string())
}

/// The name stops pointing here.
pub fn unpoint(secrets: &SecretStore, domain: &str) -> Result<(), String> {
    let (out, token) = (&Outside::from_env(), &token(secrets, domain)?);
    Dns { out, domain, token }.unpoint()
}

/// Gets the certificates that are missing or near their end, if any. Each step is written
/// down before it is taken, so a cut neither forgets to tell Caddy nor asks again too soon.
/// `layout` has the ids of the user that runs Caddy.
pub fn renew(layout: &Layout, secrets: &SecretStore, name: &mut Name) -> Result<(), String> {
    let wanted = wanted(layout, &name.domain, now() as i64);
    if wanted.is_empty() {
        return Ok(());
    }
    name.reload = true;
    name.not_before = now() + RETRY_AFTER;
    save(&layout.state(), name)?;
    certify(layout, secrets, &name.domain, &wanted).map_err(|e| secrets.redact(&e))?;
    name.not_before = 0;
    save(&layout.state(), name)
}

/// Tells Caddy about new certificates, if it was not told yet.
pub fn tell_caddy(layout: &Layout, name: &mut Name) -> Result<(), String> {
    if !name.reload {
        return Ok(());
    }
    reload_caddy()?;
    name.reload = false;
    save(&layout.state(), name)
}

fn certify(
    layout: &Layout,
    secrets: &SecretStore,
    domain: &str,
    wanted: &[String],
) -> Result<(), String> {
    let out = Outside::from_env();
    let dns = Dns {
        out: &out,
        domain,
        token: &token(secrets, domain)?,
    };
    let dir = certs_dir(layout);
    let ids = (layout.uid, layout.gid);
    // Every time: an earlier run may have been cut in the middle of this.
    fs::create_dir_all(&dir)
        .and_then(|()| fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)))
        .and_then(|()| std::os::unix::fs::chown(&dir, Some(ids.0), Some(ids.1)))
        .map_err(|e| format!("{}: {e}", dir.display()))?;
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
            // At DuckDNS nobody asked before the first one. At Cloudflare, an attempt that failed
            // a moment ago may be remembered.
            let long = i > 0 || Provider::of(domain) == Provider::Cloudflare;
            let wait = Duration::from_secs(out.dns_wait[usize::from(long)]);
            let mut pem = certificate(&account, &dns, identifier, wait).await;
            if !fresh && pem.as_ref().is_err_and(|e| e.contains(NO_ACCOUNT)) {
                // Let's Encrypt forgot it, or it is of another authority. Nothing hangs on it.
                account = self::account(&out, secrets, false).await?;
                fresh = true;
                pem = certificate(&account, &dns, identifier, wait).await;
            }
            let pem = pem?;
            if !is_for(&pem, identifier, now() as i64) {
                return Err(format!(
                    "Let's Encrypt gave a certificate that is not for {identifier}"
                ));
            }
            put(&dir.join(cert_file(identifier)), &pem, Some(ids))?;
        }
        Ok(())
    };
    // The library waits forever for an authority that does not answer.
    let result = runtime.block_on(async {
        tokio::time::timeout(PATIENCE, work)
            .await
            .unwrap_or_else(|_| Err("Let's Encrypt takes too long to answer".into()))
    });
    // The proof is not needed any more; if this fails it does no harm.
    let _ = dns.prove(None);
    result
}

fn acme(e: instant_acme::Error) -> String {
    format!("Let's Encrypt: {e}")
}

/// The account of this server, or a new one if there is none or `saved` is false.
async fn account(out: &Outside, secrets: &SecretStore, saved: bool) -> Result<Account, String> {
    let builder = Account::builder().map_err(acme)?;
    // An account is only good at the authority that gave it.
    let here = |text: &str| {
        serde_json::from_str::<serde_json::Value>(text)
            .is_ok_and(|v| v["directory"].as_str().is_none_or(|d| d == out.acme))
    };
    match secrets.get(ACCOUNT) {
        Ok(text) if saved && here(&text) => {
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
    dns: &Dns<'_>,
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
        let value = challenge.key_authorization().dns_value();
        dns.prove(Some(&value))?;
        tokio::time::sleep(wait).await;
        challenge.set_ready().await.map_err(acme)?;
    }
    let status = order.poll_ready(&patience).await.map_err(acme)?;
    if status != OrderStatus::Ready {
        return Err(format!(
            "Let's Encrypt could not see the proof for {identifier}"
        ));
    }
    let key = order.finalize().await.map_err(acme)?;
    let chain = order.poll_certificate(&patience).await.map_err(acme)?;
    Ok(format!("{}\n{key}", chain.trim_end()))
}

/// Makes a running Caddy read the certificates again. It gets back the config that it is
/// using, so nobody's changes to it are lost.
fn reload_caddy() -> Result<(), String> {
    let caddy = container(CADDY);
    let failed = || "Caddy did not read the new certificate".to_owned();
    let run = |args: &[&str], input: Option<&str>| {
        system::run("docker", args, input, Duration::from_secs(60))
            .ok()
            .filter(|o| o.ok())
            .ok_or_else(failed)
    };
    let url = "http://127.0.0.1:2019/config/";
    let live = run(&["exec", &caddy, "wget", "-qO-", url], None)?.stdout;
    if !serde_json::from_str::<serde_json::Value>(&live).is_ok_and(|v| v.is_object()) {
        return Err(failed());
    }
    let args = [
        "exec",
        "-i",
        &caddy,
        "caddy",
        "reload",
        "--force",
        "--config",
        "-",
        "--address",
        "127.0.0.1:2019",
    ];
    run(&args, Some(&live)).map(|_| ())
}

/// Does this server find its own name (R8)?
pub fn resolves(domain: &str, address: Ipv4Addr) -> Result<(), String> {
    // Any name under it, not only the ones there are.
    let found: Vec<_> = (format!("odiseus.{domain}"), 443)
        .to_socket_addrs()
        .map(|a| a.map(|a| a.ip()).collect())
        .unwrap_or_default();
    if !found.is_empty() && found.iter().all(|ip| *ip == address) {
        return Ok(());
    }
    Err(format!(
        "this server does not find {domain}. If it stays so after some minutes, your router blocks names that point to the home network (\"DNS rebinding protection\"): allow {domain} in it, or use another DNS server on your devices"
    ))
}

/// Opens an app by its name, as a browser would, with its certificate.
pub fn opens(service: &str, domain: &str) -> Result<(), String> {
    opens_at(&format!("{service}.{domain}"))
}

/// The same, for the panel.
pub fn panel_opens(domain: &str) -> bool {
    opens_at(domain).is_ok()
}

fn opens_at(host: &str) -> Result<(), String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .redirects(0)
        // Straight to Caddy: finding the name is another question.
        .resolver(|_: &str| Ok(vec![([127, 0, 0, 1], 443).into()]))
        .build();
    match agent.get(&format!("https://{host}/")).call() {
        Ok(_) => Ok(()),
        // qBittorrent asks for the login so.
        Err(ureq::Error::Status(401, _)) => Ok(()),
        Err(ureq::Error::Status(code, _)) => Err(format!("HTTP {code}")),
        Err(ureq::Error::Transport(t)) => Err(t.kind().to_string()),
    }
}

/// Is there something to do? Looks only at this server.
pub fn needs_care(layout: &Layout, name: &Name, address: Option<Ipv4Addr>, now: u64) -> bool {
    if name.stage != Stage::Open {
        return false; // Whoever began repeats the command; doctor says so.
    }
    let moved = address.is_some() && address != name.address;
    moved
        || name.reload
        || (now >= name.not_before && !wanted(layout, &name.domain, now as i64).is_empty())
}

/// What the timer does when `needs_care`. All of it is tried, and what failed is kept in
/// `problem`.
pub fn care(
    layout: &Layout,
    secrets: &SecretStore,
    name: &mut Name,
    address: Option<Ipv4Addr>,
) -> Result<(), String> {
    let before = name.problem.take();
    let mut problem = None;
    if let Some(ip) = address.filter(|ip| Some(*ip) != name.address) {
        let pointed = token(secrets, &name.domain)
            .and_then(|token| point(&token, &name.domain, ip, false).map_err(|e| e.why));
        match pointed {
            Ok(()) => name.address = Some(ip),
            Err(e) => problem = Some(e),
        }
    }
    if now() >= name.not_before {
        problem = renew(layout, secrets, name).err().or(problem);
    } else {
        // It was left for later: it still is a problem.
        problem = problem.or(before);
    }
    name.problem = tell_caddy(layout, name).err().or(problem);
    save(&layout.state(), name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};

    #[test]
    fn the_network_of_an_address() {
        let said = "2: eth0    inet 192.168.1.5/24 brd 192.168.1.255 scope global eth0\n\
                    3: docker0    inet 172.17.0.1/16 brd 172.17.255.255 scope global docker0";
        let mask = |ip: &str| mask_of(said, ip.parse().unwrap());
        assert_eq!(mask("192.168.1.5"), Some(0xffff_ff00));
        assert_eq!(mask("172.17.0.1"), Some(0xffff_0000));
        assert_eq!(mask("192.168.1.50"), None);
    }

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
            "duckdns.org",
            "a.b.duckdns.org",
            "home.example.com/x",
            "192.168.1.20",
            "home..example.com",
            "a&token=x",
            "-a",
            "a-",
        ] {
            assert!(domain(bad).is_err(), "{bad}");
        }
        assert_eq!(domain("Home.Example.com.").unwrap(), "home.example.com");
        assert_eq!(Provider::of("home.example.com"), Provider::Cloudflare);
        assert_eq!(Provider::of("home.duckdns.org"), Provider::DuckDns);
        let is_token = |t: &str| Provider::DuckDns.is_token(t);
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
            (Ipv4Addr::new(192, 168, 1, 20), "eth0".to_owned())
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
        // Some certificates last days, not months.
        assert_eq!(late((0, 90 * day), 74 * day), None);
        assert_eq!(late((0, 90 * day), 75 * day), Some(15));
        assert_eq!(late((0, 6 * day), 4 * day), None);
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
            stage: Stage::Open,
            address: ip,
            ..Name::new("h.duckdns.org")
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
        // A certificate that Caddy was not told about does not wait.
        name.reload = true;
        assert!(needs_care(&l, &name, ip, 100));
        name.stage = Stage::Getting;
        assert!(!needs_care(&l, &name, ip, 100));
    }

    #[test]
    fn the_name_is_remembered_until_forgotten() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(read(d.path()), Ok(None));
        let mut name = Name::new("h.duckdns.org");
        save(d.path(), &name).unwrap();
        assert_eq!(open_domain(d.path()), Ok(None));
        name.stage = Stage::Open;
        save(d.path(), &name).unwrap();
        assert_eq!(open_domain(d.path()), Ok(Some("h.duckdns.org".into())));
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
