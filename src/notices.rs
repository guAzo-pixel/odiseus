//! Notices on the phone when the data is not safe (spec: docs/specs/notices.md). They are the
//! ones of the browsers: Web Push, encrypted for each device.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD as B64;
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};
use ring::{aead, agreement, hkdf};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

use crate::service::{now, write_json};
use crate::system;

/// Where both files are. No backup has them: the notices are of this server.
pub const DIR: &str = "/var/lib/odiseus";
/// In memory: where it is remembered what was told while the disk is full or fails, which is just
/// when these matter most.
const SPARE: &str = "/run/odiseus-notices";
const UNIT: &str = "odiseus-notice-test";
/// Of a problem that goes on, and of one that comes and goes.
const REMIND: u64 = 7 * 86400;
const CALM: u64 = 86400;
/// So long the service of the browser keeps it for a phone that is off.
const LIFE: u64 = 3 * 86400;
const MOST_DEVICES: usize = 20;
/// The rest of what the timer does waits for this.
const PATIENCE: Duration = Duration::from_secs(120);
/// The service of a browser can take some seconds to know a new device, and until then it says
/// that it does not exist.
const NEW: u64 = 600;

/// The device as the browser gives it.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Subscription {
    endpoint: String,
    keys: Keys,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
struct Keys {
    p256dh: String,
    auth: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
struct Device {
    /// From its address: the page knows with it if it is the device that is looking.
    id: String,
    name: String,
    lang: String,
    added: u64,
    to: Subscription,
}

/// What the panel writes. The key is a secret: with it anybody could send notices to them.
#[derive(Default, Deserialize, Serialize)]
struct Saved {
    key: String,
    devices: Vec<Device>,
}

/// What the timer writes, apart, so that neither steps on the other.
#[derive(Debug, Default, Clone, Deserialize, Serialize, PartialEq)]
struct Told {
    /// Which problems, to each device.
    devices: BTreeMap<String, BTreeMap<String, When>>,
    /// Devices that do not exist any more, says their service.
    gone: BTreeSet<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
struct When {
    at: u64,
    solved: bool,
}

/// What the server sees now.
#[derive(Debug, Default)]
pub struct Signs {
    pub there: BTreeSet<&'static str>,
    /// It cannot be known now: neither there nor solved.
    pub unsure: BTreeSet<&'static str>,
}

impl Device {
    fn is_new(&self, now: u64) -> bool {
        (self.added..self.added + NEW).contains(&now)
    }

    /// If it is added again after it was gone, it is another one.
    fn mark(&self) -> String {
        format!("{} {}", self.id, self.added)
    }
}

fn saved_file(dir: &Path) -> PathBuf {
    dir.join("notices.json")
}

fn told_file(dir: &Path) -> PathBuf {
    dir.join("notices-told.json")
}

fn read<T: Default + serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    match fs::read(path) {
        Ok(text) => serde_json::from_slice(&text).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// The devices that get them, for the page.
pub fn list(dir: &Path) -> Result<Vec<Value>, String> {
    let gone = read::<Told>(&told_file(dir)).unwrap_or_default().gone;
    let all = read::<Saved>(&saved_file(dir))?.devices;
    let all = all.iter().filter(|d| !gone.contains(&d.mark()));
    Ok(all
        .map(|d| json!({ "id": d.id, "name": d.name, "added": d.added }))
        .collect())
}

/// The public half of the key of this server, which the browser needs. It is made once.
pub fn key(dir: &Path) -> Result<String, String> {
    let file = saved_file(dir);
    let damaged = |text: Vec<u8>| serde_json::from_slice::<Saved>(&text).is_err();
    if fs::read(&file).is_ok_and(damaged) {
        // The devices are lost, and turning them on again has to work.
        eprintln!("notices: {} is damaged, beginning again", file.display());
        fs::rename(&file, file.with_extension("json.damaged")).map_err(|e| e.to_string())?;
    }
    let mut saved: Saved = read(&file)?;
    if saved.key.is_empty() {
        let new =
            EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new());
        saved.key = B64.encode(new.map_err(|_| "cannot make a key")?.as_ref());
        write_json(&saved_file(dir), &saved)?;
    }
    Ok(B64.encode(pair(&saved.key)?.public_key().as_ref()))
}

fn pair(key: &str) -> Result<EcdsaKeyPair, String> {
    let bytes = B64
        .decode(key)
        .map_err(|_| "the key of the notices is damaged")?;
    EcdsaKeyPair::from_pkcs8(
        &ECDSA_P256_SHA256_FIXED_SIGNING,
        &bytes,
        &SystemRandom::new(),
    )
    .map_err(|_| "the key of the notices is damaged".into())
}

/// Only the services of the browsers: the server does not call wherever a page says.
fn is_known(endpoint: &str) -> bool {
    let Ok(url) = Url::parse(endpoint) else {
        return false;
    };
    let host = url.host_str().unwrap_or_default();
    let family = [
        ".push.apple.com",
        ".push.services.mozilla.com",
        ".notify.windows.com",
    ];
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && (["fcm.googleapis.com", "jmt17.google.com"].contains(&host)
            || family.iter().any(|f| host.ends_with(f)))
}

/// Why a device cannot be added.
#[derive(Debug, PartialEq)]
pub enum Wrong {
    /// It is not of a known browser, or not a device at all.
    Device,
    /// There are enough. None is taken away in silence: it may be the one of the administrator.
    Many,
    Failed(String),
}

impl From<String> for Wrong {
    fn from(e: String) -> Self {
        Wrong::Failed(e)
    }
}

/// It gives the identifier of the device.
pub fn add(dir: &Path, name: &str, lang: &str, to: Subscription) -> Result<String, Wrong> {
    let size = |text: &str| B64.decode(text.trim_end_matches('=')).map(|b| b.len());
    let right = is_known(&to.endpoint)
        && to.endpoint.len() < 2000
        && size(&to.keys.p256dh) == Ok(65)
        && size(&to.keys.auth) == Ok(16);
    if !right {
        return Err(Wrong::Device);
    }
    let mut saved: Saved = read(&saved_file(dir))?;
    let gone = read::<Told>(&told_file(dir)).unwrap_or_default().gone;
    let id = id(&to.endpoint);
    saved
        .devices
        .retain(|d| d.id != id && !gone.contains(&d.mark()));
    if saved.devices.len() >= MOST_DEVICES {
        return Err(Wrong::Many);
    }
    saved.devices.push(Device {
        id: id.clone(),
        name: name.to_owned(),
        lang: if lang == "es" { "es" } else { "en" }.into(),
        added: now(),
        to,
    });
    write_json(&saved_file(dir), &saved)?;
    Ok(id)
}

pub fn remove(dir: &Path, id: &str) -> Result<(), String> {
    let mut saved: Saved = read(&saved_file(dir))?;
    saved.devices.retain(|d| d.id != id);
    write_json(&saved_file(dir), &saved)
}

fn id(endpoint: &str) -> String {
    use sha2::{Digest, Sha256};
    let all = Sha256::digest(endpoint.as_bytes());
    all[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// Sends one to try a new device, from a program of its own: the panel has no way out.
pub fn start_test(program: &str, id: &str) -> Result<(), String> {
    let unit = format!("--unit={UNIT}-{id}");
    let args = [
        "--quiet",
        "--collect",
        &unit,
        program,
        "notices",
        "test",
        id,
    ];
    let o = system::run("systemd-run", &args, None, Duration::from_secs(20));
    let o = o.map_err(|e| e.to_string())?;
    match o.ok() {
        true => Ok(()),
        false => Err(o.stderr.trim().to_owned()),
    }
}

/// `odiseus notices test <id>`.
pub fn test(dir: &Path, id: &str) -> Result<(), String> {
    let saved: Saved = read(&saved_file(dir))?;
    let device = saved.devices.iter().find(|d| d.id == id);
    let device = device.ok_or("that device does not get notices")?;
    let pair = pair(&saved.key)?;
    let mut waits = [3, 5, 10, 20, 20].into_iter();
    loop {
        match send(&pair, device, "test", &post)? {
            Sent::Yes => return Ok(()),
            Sent::Gone => match waits.next().filter(|_| device.is_new(now())) {
                Some(s) => std::thread::sleep(Duration::from_secs(s)),
                None => return Err("the browser of that device does not take them any more".into()),
            },
        }
    }
}

/// Somebody asked at the server to add a device: who has not been told yet. It is written before the link is seen, so
/// that neither a cut nor being without internet hides it.
#[derive(Debug, Default, Deserialize, Serialize, PartialEq)]
struct Asked {
    at: u64,
    left: BTreeSet<String>,
}

fn asked_file(dir: &Path) -> PathBuf {
    dir.join("notices-asked.json")
}

/// The timer tells them, and goes on until it can.
pub fn ask(dir: &Path) -> Result<(), String> {
    let saved: Saved = read(&saved_file(dir))?;
    let asked = Asked {
        at: now(),
        left: saved.devices.iter().map(Device::mark).collect(),
    };
    write_json(&asked_file(dir), &asked).or_else(|_| {
        // As with the others: a full disk is no reason to be silent.
        fs::create_dir_all(SPARE).map_err(|e| e.to_string())?;
        write_json(&asked_file(Path::new(SPARE)), &asked)
    })
}

/// What `ask` left.
pub fn tell_asked(dir: &Path) -> Result<(), String> {
    let both = [dir, Path::new(SPARE)].map(|d| tell_asked_with(dir, &asked_file(d), now(), &post));
    both.into_iter().collect()
}

fn tell_asked_with(
    dir: &Path,
    file: &Path,
    now: u64,
    post: &impl Fn(&str, &str, &[u8]) -> Result<u16, String>,
) -> Result<(), String> {
    if !file.exists() {
        return Ok(());
    }
    // If it is damaged, everybody is told.
    let asked = read::<Asked>(file);
    let saved: Saved = read(&saved_file(dir))?;
    let left = match &asked {
        Ok(a) => a.left.clone(),
        Err(_) => saved.devices.iter().map(Device::mark).collect(),
    };
    let to: Vec<&Device> = (saved.devices.iter())
        .filter(|d| left.contains(&d.mark()))
        .collect();
    let mut failed = None;
    let mut later = BTreeSet::new();
    if !to.is_empty() {
        let pair = pair(&saved.key)?;
        for device in to {
            if let Err(e) = send(&pair, device, "device", post) {
                failed = Some(e);
                later.insert(device.mark());
            }
        }
    }
    // It was tried once more, because an old computer can have had another clock when it was asked.
    if asked
        .as_ref()
        .is_ok_and(|a| now.saturating_sub(a.at) > LIFE)
    {
        later.clear();
    }
    // Asked again while this was sending: that one is for the next time.
    let at = asked.map(|a| a.at).unwrap_or(now);
    if read::<Asked>(file).is_ok_and(|a| a.at != at) {
        return Ok(());
    }
    if later.is_empty() {
        fs::remove_file(file).map_err(|e| e.to_string())?;
    } else {
        write_json(file, &Asked { at, left: later })?;
    }
    failed.map_or(Ok(()), Err)
}

/// What each notice says: in one sentence, and without names, because it is on a locked screen.
fn words(problem: &str, spanish: bool) -> &'static str {
    match (problem, spanish) {
        ("test", false) => "Notices work on this device.",
        ("test", true) => "Los avisos funcionan en este dispositivo.",
        ("device", false) => {
            "Somebody asked at the server to add a device. If it was not you, look at your devices."
        }
        ("device", true) => {
            "Alguien ha pedido desde el servidor añadir un dispositivo. Si no has sido tú, mira tus dispositivos."
        }
        ("copies", false) => "The last backup failed, or it is too old.",
        ("copies", true) => "La última copia de seguridad ha fallado o es demasiado antigua.",
        ("photos", false) => "The copy of your photos and files is not right.",
        ("photos", true) => "La copia de tus fotos y archivos no está bien.",
        ("stopped", false) => "A backup was cut and the apps are still stopped.",
        ("stopped", true) => "Una copia se cortó y las aplicaciones siguen paradas.",
        ("downloads", false) => "The downloads are stopped: the protection is not connected.",
        ("downloads", true) => "Las descargas están paradas: la protección no está conectada.",
        ("disk", false) => "The disk with your data is not connected.",
        ("disk", true) => "El disco de tus datos no está conectado.",
        ("space", false) => "There is little space left on the disk.",
        ("space", true) => "Queda poco espacio en el disco.",
        (_, false) => "Something needs you. Open the panel to see it.",
        (_, true) => "Algo te necesita. Abre el panel para verlo.",
    }
}

/// Which problems a device has to be told now. The others stay as they were told, or are forgotten.
fn due(told: &mut BTreeMap<String, When>, signs: &Signs, now: u64) -> Vec<String> {
    told.retain(|name, when| {
        let name = name.as_str();
        when.solved |= !signs.there.contains(name) && !signs.unsure.contains(name);
        !when.solved || now.saturating_sub(when.at) <= CALM
    });
    let is_due = |name: &&&str| match told.get(**name) {
        None => true,
        // The first one: the clock was wrong, now or then.
        Some(when) => when.at > now || now - when.at > if when.solved { CALM } else { REMIND },
    };
    let all = signs.there.iter().filter(is_due);
    all.map(|p| (*p).into()).collect()
}

/// What the timer does.
pub fn care(dir: &Path, signs: &Signs) -> Result<(), String> {
    care_with(dir, Path::new(SPARE), signs, now(), &post)
}

fn remember(dir: &Path, spare: &Path, told: &Told) -> Result<(), String> {
    match write_json(&told_file(dir), told) {
        Ok(()) => {
            let _ = fs::remove_file(told_file(spare));
            Ok(())
        }
        Err(e) => {
            fs::create_dir_all(spare).map_err(|e| e.to_string())?;
            write_json(&told_file(spare), told)?;
            Err(e)
        }
    }
}

fn care_with(
    dir: &Path,
    spare: &Path,
    signs: &Signs,
    now: u64,
    post: &impl Fn(&str, &str, &[u8]) -> Result<u16, String>,
) -> Result<(), String> {
    let saved: Saved = read(&saved_file(dir))?;
    if saved.devices.is_empty() {
        return Ok(());
    }
    let began = Instant::now();
    // If it is damaged, somebody gets one twice.
    let from = [spare, dir].map(told_file).into_iter().find(|f| f.exists());
    let mut written: Told = from.and_then(|f| read(&f).ok()).unwrap_or_default();
    let marks: BTreeSet<String> = saved.devices.iter().map(Device::mark).collect();
    let mut told = written.clone();
    told.devices.retain(|mark, _| marks.contains(mark));
    told.gone.retain(|mark| marks.contains(mark));
    let pair = pair(&saved.key)?;
    let mut failed = None;
    for device in &saved.devices {
        let mark = device.mark();
        if told.gone.contains(&mark) {
            continue;
        }
        if began.elapsed() > PATIENCE {
            failed = Some("the notices take too long: the rest, the next time".into());
            break;
        }
        let mut heard = told.devices.remove(&mark).unwrap_or_default();
        let mut gone = false;
        for problem in due(&mut heard, signs, now) {
            match send(&pair, device, &problem, post) {
                Ok(Sent::Yes) => {
                    let when = When {
                        at: now,
                        solved: false,
                    };
                    heard.insert(problem, when);
                    continue;
                }
                Ok(Sent::Gone) if device.is_new(now) => {
                    failed = Some(format!("the browser of `{}` is not ready yet", device.name));
                }
                Ok(Sent::Gone) => gone = true,
                Err(e) => failed = Some(e),
            }
            // The next time again.
            break;
        }
        match gone {
            true => _ = told.gone.insert(mark),
            false => _ = told.devices.insert(mark, heard),
        }
        // Each time: if this is cut, nobody gets the same one twice.
        if told != written {
            if let Err(e) = remember(dir, spare, &told) {
                failed = Some(e);
            }
            written = told.clone();
        }
    }
    failed.map_or(Ok(()), Err)
}

enum Sent {
    Yes,
    Gone,
}

fn send(
    pair: &EcdsaKeyPair,
    to: &Device,
    problem: &str,
    post: &impl Fn(&str, &str, &[u8]) -> Result<u16, String>,
) -> Result<Sent, String> {
    // Again here: the file could be older than this rule.
    if !is_known(&to.to.endpoint) {
        return Ok(Sent::Gone);
    }
    let spanish = to.lang == "es";
    let text = json!({
        "title": if spanish { "Tu servidor" } else { "Your server" },
        "body": words(problem, spanish), "tag": problem
    });
    let body = seal(&to.to.keys, text.to_string().as_bytes())?;
    let pass = pass(pair, &to.to.endpoint, now())?;
    match post(&to.to.endpoint, &pass, &body)? {
        200..=299 => Ok(Sent::Yes),
        404 | 410 => Ok(Sent::Gone),
        code => Err(format!(
            "the service of the notices of `{}` answers {code}",
            to.name
        )),
    }
}

fn post(endpoint: &str, pass: &str, body: &[u8]) -> Result<u16, String> {
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(Duration::from_secs(20))
        .build();
    let sent = agent
        .post(endpoint)
        .set("Authorization", pass)
        .set("Content-Encoding", "aes128gcm")
        .set("Content-Type", "application/octet-stream")
        .set("TTL", &LIFE.to_string())
        .set("Urgency", "high")
        .send_bytes(body);
    match sent {
        Ok(r) => Ok(r.status()),
        Err(ureq::Error::Status(code, _)) => Ok(code),
        // Without its address, which is enough to bother that phone.
        Err(ureq::Error::Transport(e)) => Err(format!(
            "the service of the notices does not answer: {}",
            e.kind()
        )),
    }
}

/// Who sends it, signed (RFC 8292).
fn pass(pair: &EcdsaKeyPair, endpoint: &str, now: u64) -> Result<String, String> {
    let origin = Url::parse(endpoint).map_err(|e| e.to_string())?.origin();
    let part = |v: Value| B64.encode(v.to_string());
    let says = json!({
        "aud": origin.ascii_serialization(), "exp": now + 12 * 3600,
        // Whom to write to if it bothers. Not the name of the server, which is of the user.
        "sub": "https://github.com/guAzo-pixel/odiseus"
    });
    let text = format!(
        "{}.{}",
        part(json!({"typ": "JWT", "alg": "ES256"})),
        part(says)
    );
    let sign = pair.sign(&SystemRandom::new(), text.as_bytes());
    let sign = B64.encode(sign.map_err(|_| "cannot sign")?.as_ref());
    let key = B64.encode(pair.public_key().as_ref());
    Ok(format!("vapid t={text}.{sign}, k={key}"))
}

struct Length(usize);

impl hkdf::KeyType for Length {
    fn len(&self) -> usize {
        self.0
    }
}

fn derive(
    salt: &[u8],
    secret: &[u8],
    info: &[&[u8]],
    out: &mut [u8],
) -> Result<(), ring::error::Unspecified> {
    let key = hkdf::Salt::new(hkdf::HKDF_SHA256, salt).extract(secret);
    key.expand(info, Length(out.len()))?.fill(out)
}

/// Encrypts it so that only that device reads it (RFC 8291 and 8188).
fn seal(keys: &Keys, text: &[u8]) -> Result<Vec<u8>, String> {
    let decode = |t: &str| B64.decode(t.trim_end_matches('='));
    let (Ok(theirs), Ok(auth)) = (decode(&keys.p256dh), decode(&keys.auth)) else {
        return Err("the keys of a device are damaged".into());
    };
    let sealed = || -> Result<Vec<u8>, ring::error::Unspecified> {
        let random = SystemRandom::new();
        let mine = agreement::EphemeralPrivateKey::generate(&agreement::ECDH_P256, &random)?;
        let public = mine.compute_public_key()?;
        let mut salt = [0; 16];
        random.fill(&mut salt)?;
        let peer = agreement::UnparsedPublicKey::new(&agreement::ECDH_P256, &theirs);
        let secret = agreement::agree_ephemeral(mine, &peer, <[u8]>::to_vec)?;
        let (key, nonce) = keys_of(&secret, &auth, &theirs, public.as_ref(), &salt)?;
        let key = aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_128_GCM, &key)?);
        // 2: this is the last piece.
        let mut body = [text, &[2]].concat();
        let nonce = aead::Nonce::assume_unique_for_key(nonce);
        key.seal_in_place_append_tag(nonce, aead::Aad::empty(), &mut body)?;
        let size = 4096_u32.to_be_bytes();
        let length = [public.as_ref().len() as u8];
        Ok([&salt[..], &size, &length, public.as_ref(), &body].concat())
    };
    sealed().map_err(|_| "a notice cannot be encrypted for a device".into())
}

fn keys_of(
    secret: &[u8],
    auth: &[u8],
    device: &[u8],
    server: &[u8],
    salt: &[u8],
) -> Result<([u8; 16], [u8; 12]), ring::error::Unspecified> {
    let (mut shared, mut key, mut nonce) = ([0; 32], [0; 16], [0; 12]);
    derive(
        auth,
        secret,
        &[b"WebPush: info\0", device, server],
        &mut shared,
    )?;
    derive(salt, &shared, &[b"Content-Encoding: aes128gcm\0"], &mut key)?;
    derive(salt, &shared, &[b"Content-Encoding: nonce\0"], &mut nonce)?;
    Ok((key, nonce))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn device(n: u8) -> Subscription {
        let random = SystemRandom::new();
        let key = agreement::EphemeralPrivateKey::generate(&agreement::ECDH_P256, &random);
        Subscription {
            endpoint: format!("https://web.push.apple.com/{n}"),
            keys: Keys {
                p256dh: B64.encode(key.unwrap().compute_public_key().unwrap().as_ref()),
                auth: B64.encode([n; 16]),
            },
        }
    }

    #[test]
    fn who_was_not_told_that_a_device_was_asked_for_is_told_later() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path();
        let file = asked_file(dir);
        key(dir).unwrap();
        for n in [1, 2] {
            add(dir, "phone", "es", device(n)).unwrap();
        }
        ask(dir).unwrap();
        let sent = RefCell::new(vec![]);
        let tell = |works: &[&str], now: u64| {
            let post = |to: &str, _: &str, _: &[u8]| {
                sent.borrow_mut().push(to.chars().last().unwrap());
                if works.iter().any(|w| to.ends_with(w)) {
                    Ok(201)
                } else {
                    Err("no internet".to_owned())
                }
            };
            tell_asked_with(dir, &file, now, &post)
        };
        assert!(tell(&[], now()).is_err());
        assert!(tell(&["1"], now()).is_err());
        assert!(tell(&["1", "2"], now()).is_ok());
        assert_eq!(sent.take(), ['1', '2', '1', '2', '2']);
        // Once.
        assert!(tell(&["1", "2"], now()).is_ok());
        assert!(!file.exists() && sent.take().is_empty());
        // Too late to be of use.
        ask(dir).unwrap();
        assert!(tell(&[], now() + LIFE + 60).is_err());
        assert!(!file.exists());
        assert_eq!(sent.take(), ['1', '2']);
    }

    #[test]
    fn the_keys_are_the_ones_of_the_standard() {
        // The example of RFC 8291, section 5 and appendix A.
        let d = |t: &str| B64.decode(t).unwrap();
        let (key, nonce) = keys_of(
            &d("kyrL1jIIOHEzg3sM2ZWRHDRB62YACZhhSlknJ672kSs"),
            &d("BTBZMqHH6r4Tts7J_aSIgg"),
            &d("BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4"),
            &d("BP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8"),
            &d("DGv6ra1nlYgDCS1FRnbzlw"),
        )
        .unwrap();
        assert_eq!(B64.encode(key), "oIhVW04MRdy2XN9CiKLxTg");
        assert_eq!(B64.encode(nonce), "4h_95klXJ5E_qnoN");
    }

    #[test]
    fn only_the_device_reads_it() {
        let random = SystemRandom::new();
        let mine =
            agreement::EphemeralPrivateKey::generate(&agreement::ECDH_P256, &random).unwrap();
        let public = mine.compute_public_key().unwrap();
        let keys = Keys {
            p256dh: B64.encode(public.as_ref()),
            auth: B64.encode([7; 16]),
        };
        let sealed = seal(&keys, b"hello").unwrap();
        let (salt, rest) = sealed.split_at(16);
        assert_eq!(rest[..5], [0, 0, 16, 0, 65]);
        let (server, body) = rest[5..].split_at(65);
        let peer = agreement::UnparsedPublicKey::new(&agreement::ECDH_P256, server);
        let secret = agreement::agree_ephemeral(mine, &peer, <[u8]>::to_vec).unwrap();
        let (key, nonce) = keys_of(&secret, &[7; 16], public.as_ref(), server, salt).unwrap();
        let key = aead::UnboundKey::new(&aead::AES_128_GCM, &key).unwrap();
        let nonce = aead::Nonce::assume_unique_for_key(nonce);
        let mut body = body.to_vec();
        let text = aead::LessSafeKey::new(key).open_in_place(nonce, aead::Aad::empty(), &mut body);
        assert_eq!(text.unwrap(), b"hello\x02");
    }

    #[test]
    fn it_calls_only_the_browsers() {
        for good in [
            "https://web.push.apple.com/QN1",
            "https://fcm.googleapis.com/fcm/send/a:b",
            "https://updates.push.services.mozilla.com/wpush/v2/x",
            "https://db5p.notify.windows.com/w/?token=x",
        ] {
            assert!(is_known(good), "{good}");
        }
        for bad in [
            "http://web.push.apple.com/x",
            "https://192.168.1.1/x",
            "https://localhost/x",
            "https://push.apple.com.example.com/x",
            "https://evilpush.apple.com.example/x",
            "https://fcm.googleapis.com:8443/x",
            "https://fcm.googleapis.com@example.com/x",
            "https://a:b@fcm.googleapis.com/x",
            "file:///etc/passwd",
            "",
        ] {
            assert!(!is_known(bad), "{bad}");
        }
        let dir = tempfile::tempdir().unwrap();
        let mut wrong = device(1);
        wrong.endpoint = "https://example.com/x".into();
        assert_eq!(add(dir.path(), "x", "es", wrong), Err(Wrong::Device));
        let mut wrong = device(1);
        wrong.keys.auth = "AAAA".into();
        assert_eq!(add(dir.path(), "x", "es", wrong), Err(Wrong::Device));
    }

    #[test]
    fn the_signature_is_of_this_server() {
        let dir = tempfile::tempdir().unwrap();
        let public = key(dir.path()).unwrap();
        assert_eq!(key(dir.path()).unwrap(), public, "it is made once");
        let saved: Saved = read(&saved_file(dir.path())).unwrap();
        let pass = pass(
            &pair(&saved.key).unwrap(),
            "https://web.push.apple.com/abc?x=1",
            1000,
        );
        let pass = pass.unwrap();
        let (token, k) = pass
            .strip_prefix("vapid t=")
            .unwrap()
            .split_once(", k=")
            .unwrap();
        assert_eq!(k, public);
        let (text, sign) = token.rsplit_once('.').unwrap();
        let says = B64.decode(text.split_once('.').unwrap().1).unwrap();
        let says: Value = serde_json::from_slice(&says).unwrap();
        assert_eq!(says["aud"], "https://web.push.apple.com");
        assert_eq!(says["exp"], 1000 + 12 * 3600);
        let public = B64.decode(public).unwrap();
        let algorithm = &ring::signature::ECDSA_P256_SHA256_FIXED;
        ring::signature::UnparsedPublicKey::new(algorithm, public)
            .verify(text.as_bytes(), &B64.decode(sign).unwrap())
            .unwrap();
    }

    fn signs(there: &[&'static str], unsure: &[&'static str]) -> Signs {
        Signs {
            there: there.iter().copied().collect(),
            unsure: unsure.iter().copied().collect(),
        }
    }

    #[test]
    fn what_cannot_be_known_is_neither_there_nor_solved() {
        let mut told = BTreeMap::new();
        let day = 86400;
        let at = 100 * day;
        assert!(due(&mut told, &signs(&[], &["copies"]), at).is_empty());
        assert_eq!(due(&mut told, &signs(&["copies"], &[]), at), ["copies"]);
        let when = When { at, solved: false };
        told.insert("copies".into(), when.clone());
        assert!(due(&mut told, &signs(&[], &["copies"]), at + 2 * day).is_empty());
        assert!(due(&mut told, &signs(&["copies"], &[]), at + 2 * day).is_empty());
        // A server that starts in another year tries, and forgets nothing.
        assert_eq!(due(&mut told, &signs(&["copies"], &[]), day), ["copies"]);
        assert_eq!(told["copies"], when);
        assert!(due(&mut told, &signs(&["copies"], &[]), at + 600).is_empty());
    }

    #[test]
    fn one_that_fails_does_not_stop_the_others_nor_repeats_them() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        key(dir).unwrap();
        for n in 1..=3 {
            add(dir, "x", "es", device(n)).unwrap();
        }
        let sent = RefCell::new(String::new());
        let post = |to: &str, _: &str, _: &[u8]| {
            let n = to.rsplit('/').next().unwrap();
            sent.borrow_mut().push_str(n);
            if n == "2" { Err("no".into()) } else { Ok(201) }
        };
        let signs = signs(&["copies", "disk"], &[]);
        assert!(care_with(dir, &dir.join("spare"), &signs, now(), &post).is_err());
        assert_eq!(sent.take(), "11233");
        assert!(care_with(dir, &dir.join("spare"), &signs, now(), &post).is_err());
        assert_eq!(sent.take(), "2");
        // The disk is full: what was told is remembered in memory, and everybody is told.
        let day = 86400;
        let full = told_file(dir);
        fs::remove_file(&full).unwrap();
        fs::create_dir_all(full.join("x")).unwrap();
        let spare = dir.join("spare");
        assert!(care_with(dir, &spare, &signs, now(), &post).is_err());
        assert_eq!(sent.take(), "11233");
        assert!(care_with(dir, &spare, &signs, now(), &post).is_err());
        assert_eq!(sent.take(), "2");
        fs::remove_dir_all(&full).unwrap();
        assert!(care_with(dir, &spare, &signs, now() + 8 * day, &post).is_err());
        assert_eq!(sent.take(), "11233");
        assert!(full.exists() && !told_file(&spare).exists());
        for n in 4..=20 {
            add(dir, "x", "es", device(n)).unwrap();
        }
        assert_eq!(add(dir, "x", "es", device(21)), Err(Wrong::Many));
        add(dir, "x", "es", device(20)).unwrap();
        // Damaged: they can be turned on again.
        fs::write(saved_file(dir), "{").unwrap();
        key(dir).unwrap();
        add(dir, "x", "es", device(1)).unwrap();
    }

    #[test]
    fn each_problem_is_told_once_and_again_after_a_week() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        key(dir).unwrap();
        let sent = RefCell::new(Vec::new());
        let answer = RefCell::new(Ok(201));
        let post = |to: &str, _: &str, _: &[u8]| {
            sent.borrow_mut()
                .push(to.rsplit('/').next().unwrap().to_owned());
            answer.borrow().clone()
        };
        let day = 86400;
        let mut at = 100 * day;
        let mut look = |after: u64, problems: &[&'static str]| {
            at += after;
            let done = care_with(dir, &dir.join("spare"), &signs(problems, &[]), at, &post);
            let mut said = sent.take();
            said.sort();
            (done.is_ok(), said.concat())
        };
        // Nobody to tell.
        assert_eq!(look(0, &["disk"]), (true, "".into()));
        let first = add(dir, "one", "es", device(1)).unwrap();
        add(dir, "two", "en", device(2)).unwrap();
        assert_eq!(list(dir).unwrap().len(), 2);
        assert_eq!(look(0, &[]), (true, "".into()));
        assert_eq!(look(600, &["disk"]), (true, "12".into()));
        assert_eq!(look(600, &["disk"]), (true, "".into()));
        assert_eq!(look(600, &["disk", "copies"]), (true, "12".into()));
        assert_eq!(look(8 * day, &["disk"]), (true, "12".into()));
        // It comes and goes: not more than once a day.
        assert_eq!(look(600, &[]), (true, "".into()));
        assert_eq!(look(600, &["disk"]), (true, "".into()));
        assert_eq!(look(2 * day, &["disk"]), (true, "12".into()));
        assert_eq!(look(600, &[]), (true, "".into()));
        assert_eq!(look(2 * day, &[]), (true, "".into()));
        // Without internet, the next time again.
        *answer.borrow_mut() = Err("no".into());
        assert_eq!(look(600, &["disk"]), (false, "12".into()));
        *answer.borrow_mut() = Ok(500);
        assert_eq!(look(600, &["disk"]), (false, "12".into()));
        *answer.borrow_mut() = Ok(201);
        assert_eq!(look(600, &["disk"]), (true, "12".into()));
        // They do not exist any more.
        *answer.borrow_mut() = Ok(410);
        assert_eq!(look(600, &["space"]), (true, "12".into()));
        assert_eq!(look(600, &["space"]), (true, "".into()));
        assert_eq!(list(dir).unwrap().len(), 0);
        // One of them again, and not in the same second as here. Its service does not know it yet.
        remove(dir, &id(&device(2).endpoint)).unwrap();
        fs::remove_file(told_file(dir)).unwrap();
        assert_eq!(add(dir, "one", "es", device(1)).unwrap(), first);
        let gone = |_: &str, _: &str, _: &[u8]| Ok(410);
        assert!(
            care_with(
                dir,
                &dir.join("spare"),
                &signs(&["disk"], &[]),
                now(),
                &gone
            )
            .is_err()
        );
        assert_eq!(list(dir).unwrap().len(), 1);
        assert!(
            care_with(
                dir,
                &dir.join("spare"),
                &signs(&["disk"], &[]),
                now() + NEW,
                &gone
            )
            .is_ok()
        );
        assert_eq!(list(dir).unwrap().len(), 0);
        add(dir, "one", "es", device(1)).unwrap();
        remove(dir, &first).unwrap();
        assert_eq!(list(dir).unwrap().len(), 0);
    }

    #[test]
    fn every_problem_has_its_words() {
        for problem in [
            "test",
            "copies",
            "photos",
            "stopped",
            "downloads",
            "disk",
            "space",
        ] {
            for spanish in [false, true] {
                assert_ne!(
                    words(problem, spanish),
                    words("other", spanish),
                    "{problem}"
                );
            }
        }
    }
}
