//! yt-dlp itself: the only piece that updates itself (spec: video-download, R14 to R17).
//!
//! It comes from the nightly releases of its authors and is used only if their signature is
//! right, with the key that is inside Odiseus, and if it starts.

use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ring::signature::{self, RsaPublicKeyComponents};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// <https://github.com/yt-dlp/yt-dlp/blob/master/public.key>
const KEY: &str = include_str!("yt-dlp.key");
const RELEASES: &str = "https://github.com/yt-dlp/yt-dlp-nightly-builds/releases";
/// The program that runs with the Python of the base image.
const NAME: &str = "yt-dlp";
/// Now it has 3 MB.
const MOST: u64 = 50 * 1024 * 1024;
const DAY: u64 = 24 * 3600;
/// The one of when this was written: never an older one, also the first time.
const OLDEST: &str = "2026.12.22";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Engine {
    pub version: String,
    /// Since when it is the one in use.
    pub since: u64,
    /// When a newer one was last looked for.
    pub checked: u64,
    /// Why the last one was not taken: `signature`, `start` or `download`.
    pub problem: Option<String>,
}

pub fn program(folder: &Path) -> PathBuf {
    folder.join(NAME)
}

pub fn read(folder: &Path) -> Engine {
    fs::read(folder.join("engine.json"))
        .ok()
        .and_then(|t| serde_json::from_slice(&t).ok())
        .unwrap_or_default()
}

fn save(folder: &Path, engine: &Engine) -> Result<(), String> {
    let text = serde_json::to_string(engine).map_err(|e| e.to_string())?;
    crate::names::put(&folder.join("engine.json"), text, None)
}

/// Where the releases are. Somebody can give another address, to test.
pub trait Source {
    /// The tag of the newest release.
    fn newest(&self) -> Result<String, String>;
    fn file(&self, tag: &str, name: &str, most: u64) -> Result<Vec<u8>, String>;
}

pub struct Github;

impl Github {
    fn agent() -> ureq::AgentBuilder {
        ureq::AgentBuilder::new()
            .try_proxy_from_env(true)
            .timeout_connect(Duration::from_secs(15))
            .timeout(Duration::from_secs(120))
    }
}

impl Source for Github {
    fn newest(&self) -> Result<String, String> {
        let answer = Self::agent()
            .redirects(0)
            .build()
            .get(&format!("{RELEASES}/latest/download/SHA2-256SUMS"))
            .call()
            .map_err(crate::http_error)?;
        // It answers with the address of the file of its release: `.../download/<tag>/...`.
        let tag = answer.header("location").and_then(|l| l.rsplit('/').nth(1));
        tag.filter(|t| !numbers(t).is_empty())
            .map(str::to_owned)
            .ok_or_else(|| "there is no release".into())
    }

    fn file(&self, tag: &str, name: &str, most: u64) -> Result<Vec<u8>, String> {
        let answer = Self::agent()
            .build()
            .get(&format!("{RELEASES}/download/{tag}/{name}"))
            .call()
            .map_err(crate::http_error)?;
        let mut all = Vec::new();
        answer
            .into_reader()
            .take(most + 1)
            .read_to_end(&mut all)
            .map_err(|e| e.to_string())?;
        match all.len() as u64 > most {
            true => Err(format!("{name} is too large")),
            false => Ok(all),
        }
    }
}

/// `2026.12.22.232848` as numbers. Empty if it is not a version.
fn numbers(version: &str) -> Vec<u32> {
    let all: Option<Vec<u32>> = version.split('.').map(|n| n.parse().ok()).collect();
    all.unwrap_or_default()
}

/// Looks for a newer one, once a day at most unless `now_again`. What is there stays if the
/// new one is not signed or does not start. `starts` says the version that a program prints.
pub fn update(
    folder: &Path,
    source: &dyn Source,
    now: u64,
    now_again: bool,
    starts: &dyn Fn(&Path) -> Result<String, String>,
) -> Result<Engine, String> {
    let mut engine = read(folder);
    let there = program(folder).is_file() && !engine.version.is_empty();
    if there && !now_again && now.saturating_sub(engine.checked) < DAY {
        return Ok(engine);
    }
    let got = newer(folder, source, KEY, &engine.version, there, starts);
    engine.checked = now;
    match got {
        Ok(Some(version)) => {
            engine.version = version;
            engine.since = now;
            engine.problem = None;
        }
        Ok(None) => engine.problem = None,
        Err((problem, why)) => {
            eprintln!("The new version of the piece was not taken: {why}");
            engine.problem = Some(problem.into());
            if !there {
                save(folder, &engine)?;
                return Err(why);
            }
        }
    }
    save(folder, &engine)?;
    Ok(engine)
}

type Failed = (&'static str, String);

/// Takes the newest release if it is newer than `current`, and says its version.
fn newer(
    folder: &Path,
    source: &dyn Source,
    key: &str,
    current: &str,
    there: bool,
    starts: &dyn Fn(&Path) -> Result<String, String>,
) -> Result<Option<String>, Failed> {
    let download = |e: String| ("download", e);
    let tag = source.newest().map_err(download)?;
    // Never an older one, even signed.
    if there && numbers(&tag) <= numbers(current) {
        return Ok(None);
    }
    if numbers(&tag) < numbers(OLDEST) {
        return Err(("download", format!("{tag} is too old")));
    }
    let sums = source
        .file(&tag, "SHA2-256SUMS", 100_000)
        .map_err(download)?;
    let signed = source
        .file(&tag, "SHA2-256SUMS.sig", 10_000)
        .map_err(download)?;
    verify(key, &sums, &signed).map_err(|e| ("signature", e))?;
    let sum = String::from_utf8_lossy(&sums)
        .lines()
        .find_map(|l| {
            let (sum, name) = l.split_once("  ")?;
            (name == NAME).then(|| sum.to_owned())
        })
        .ok_or_else(|| ("signature", format!("{NAME} is not in the signed list")))?;
    let all = source.file(&tag, NAME, MOST).map_err(download)?;
    let got: String = Sha256::digest(&all)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if got != sum {
        return Err(("download", "what arrived is not what was signed".into()));
    }
    let io = |e: std::io::Error| ("download", e.to_string());
    let new = folder.join("yt-dlp.new");
    fs::write(&new, &all).map_err(io)?;
    fs::set_permissions(&new, fs::Permissions::from_mode(0o644)).map_err(io)?;
    let version = starts(&new).map_err(|e| ("start", e));
    // The signature does not say which release it is: the program does.
    let version = version.and_then(|v| {
        match numbers(&v) >= numbers(&tag) && (!there || numbers(&v) > numbers(current)) {
            true => Ok(v),
            false => Err(("start", format!("it says it is version {v}, not {tag}"))),
        }
    });
    if version.is_err() {
        let _ = fs::remove_file(&new);
    }
    let version = version?;
    fs::rename(&new, program(folder)).map_err(io)?;
    Ok(Some(version))
}

/// One packet of OpenPGP: its kind and its body.
fn packet(all: &[u8]) -> Option<(u8, &[u8])> {
    let (&head, rest) = all.split_first()?;
    if head & 0x80 == 0 {
        return None;
    }
    let big = |b: &[u8]| b.iter().fold(0usize, |n, &b| n << 8 | b as usize);
    let (kind, length, rest) = if head & 0x40 == 0 {
        let many = match head & 3 {
            0 => 1,
            1 => 2,
            2 => 4,
            _ => return None,
        };
        (head >> 2 & 0x0f, big(rest.get(..many)?), rest.get(many..)?)
    } else {
        let (&first, rest) = rest.split_first()?;
        let (length, rest) = match first {
            0..=191 => (first as usize, rest),
            192..=223 => {
                let (&second, rest) = rest.split_first()?;
                (((first as usize - 192) << 8) + second as usize + 192, rest)
            }
            255 => (big(rest.get(..4)?), rest.get(4..)?),
            _ => return None,
        };
        (head & 0x3f, length, rest)
    };
    Some((kind, rest.get(..length)?))
}

/// A number of OpenPGP: its length in bits and its bytes. Gives what follows too.
fn mpi(all: &[u8]) -> Option<(&[u8], &[u8])> {
    let bits = u16::from_be_bytes(all.get(..2)?.try_into().ok()?) as usize;
    let end = 2 + bits.div_ceil(8);
    Some((all.get(2..end)?, &all[end..]))
}

/// The RSA key of an armored public key: its first packet.
fn public_key(armored: &str) -> Option<(Vec<u8>, Vec<u8>)> {
    let body: String = armored
        .lines()
        .map(str::trim)
        .skip_while(|l| !l.is_empty())
        .take_while(|l| !l.starts_with('=') && !l.starts_with('-'))
        .collect();
    let all = STANDARD.decode(body).ok()?;
    let (kind, key) = packet(&all)?;
    // A public key, version 4, RSA.
    if kind != 6 || *key.first()? != 4 || *key.get(5)? != 1 {
        return None;
    }
    let (n, rest) = mpi(key.get(6..)?)?;
    let (e, _) = mpi(rest)?;
    Some((n.to_vec(), e.to_vec()))
}

/// `signed` is a detached binary signature of `data` made with the key: RSA, of a file.
fn verify(key: &str, data: &[u8], signed: &[u8]) -> Result<(), String> {
    let bad = || "its signature is not right".to_string();
    let (n, e) = public_key(key).ok_or("the key inside Odiseus cannot be read")?;
    let (kind, body) = packet(signed).ok_or_else(bad)?;
    // A signature, version 4, of a binary document, with RSA.
    if kind != 2 || body.get(..3) != Some(&[4, 0, 1]) {
        return Err(bad());
    }
    let how: &signature::RsaParameters = match body.get(3) {
        Some(8) => &signature::RSA_PKCS1_2048_8192_SHA256,
        Some(10) => &signature::RSA_PKCS1_2048_8192_SHA512,
        _ => return Err(bad()),
    };
    let length = |at: usize| {
        let two = body.get(at..at + 2).ok_or_else(bad)?;
        Ok::<usize, String>(u16::from_be_bytes([two[0], two[1]]) as usize)
    };
    let hashed = 6 + length(4)?;
    let unhashed = length(hashed)?;
    let number = body.get(hashed + 2 + unhashed + 2..).ok_or_else(bad)?;
    let (number, _) = mpi(number).ok_or_else(bad)?;
    // Without its leading zeros, and RSA wants all the bytes.
    let mut whole = vec![0; n.len().checked_sub(number.len()).ok_or_else(bad)?];
    whole.extend_from_slice(number);
    let mut message = data.to_vec();
    message.extend_from_slice(&body[..hashed]);
    message.extend_from_slice(&[4, 0xff]);
    message.extend_from_slice(&(hashed as u32).to_be_bytes());
    RsaPublicKeyComponents { n, e }
        .verify(how, &message, &whole)
        .map_err(|_| bad())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// Made with gpg for these tests only: `testdata` says how.
    const TEST_KEY: &str = include_str!("testdata/test.key");
    const SUMS: &[u8] = include_bytes!("testdata/SHA2-256SUMS");
    const SIG: &[u8] = include_bytes!("testdata/SHA2-256SUMS.sig");
    const PROGRAM: &[u8] = include_bytes!("testdata/yt-dlp");

    struct Fake {
        tag: &'static str,
        sums: Vec<u8>,
        program: Vec<u8>,
    }

    impl Default for Fake {
        fn default() -> Self {
            Fake {
                tag: "2030.01.02.000000",
                sums: SUMS.to_vec(),
                program: PROGRAM.to_vec(),
            }
        }
    }

    impl Source for Fake {
        fn newest(&self) -> Result<String, String> {
            Ok(self.tag.into())
        }
        fn file(&self, _: &str, name: &str, _: u64) -> Result<Vec<u8>, String> {
            Ok(match name {
                "SHA2-256SUMS" => self.sums.clone(),
                "SHA2-256SUMS.sig" => SIG.to_vec(),
                _ => self.program.clone(),
            })
        }
    }

    fn take(folder: &Path, source: &Fake, current: &str) -> Result<Option<String>, Failed> {
        let there = !current.is_empty();
        newer(folder, source, TEST_KEY, current, there, &|_| {
            Ok("2030.01.02.000000".into())
        })
    }

    #[test]
    fn a_signed_version_is_taken() {
        let d = tempfile::tempdir().unwrap();
        let got = take(d.path(), &Fake::default(), "").unwrap();
        assert_eq!(got.unwrap(), "2030.01.02.000000");
        assert_eq!(fs::read(program(d.path())).unwrap(), PROGRAM);
    }

    #[test]
    fn a_wrong_signature_or_a_file_cut_in_half_leave_the_one_that_was_there() {
        let d = tempfile::tempdir().unwrap();
        fs::write(program(d.path()), "old").unwrap();
        let mut sums = SUMS.to_vec();
        sums[0] ^= 1;
        let wrong = Fake {
            sums,
            ..Fake::default()
        };
        let half = Fake {
            program: PROGRAM[..PROGRAM.len() / 2].to_vec(),
            ..Fake::default()
        };
        for (source, why) in [(wrong, "signature"), (half, "download")] {
            let got = take(d.path(), &source, "2029.01.01").unwrap_err();
            assert_eq!(got.0, why);
            assert_eq!(fs::read(program(d.path())).unwrap(), b"old");
        }
        // The key of its authors does not accept what another one signed.
        assert!(verify(KEY, SUMS, SIG).is_err());
        assert!(public_key(KEY).is_some_and(|(n, _)| n.len() == 512));
    }

    #[test]
    fn a_version_that_does_not_start_or_is_not_newer_is_not_used() {
        let d = tempfile::tempdir().unwrap();
        fs::write(program(d.path()), "old").unwrap();
        let fail = |_: &Path| Err("no".to_string());
        let source = Fake::default();
        let got = newer(d.path(), &source, TEST_KEY, "2029.01.01", true, &fail);
        assert_eq!(got.unwrap_err().0, "start");
        assert!(!d.path().join("yt-dlp.new").exists());
        // Signed, but an older program than what its tag says.
        let older = |_: &Path| Ok("2028.01.01".to_string());
        let got = newer(d.path(), &source, TEST_KEY, "2027.01.01", true, &older);
        assert_eq!(got.unwrap_err().0, "start");
        assert_eq!(take(d.path(), &source, "2031.01.01"), Ok(None));
        assert_eq!(fs::read(program(d.path())).unwrap(), b"old");
    }

    #[test]
    fn it_looks_once_a_day_and_keeps_what_it_has() {
        let d = tempfile::tempdir().unwrap();
        fs::write(program(d.path()), "old").unwrap();
        let mine = Engine {
            version: "2029.01.01".into(),
            checked: 1000,
            ..Engine::default()
        };
        save(d.path(), &mine).unwrap();
        let asked = Cell::new(false);
        struct Down<'a>(&'a Cell<bool>);
        impl Source for Down<'_> {
            fn newest(&self) -> Result<String, String> {
                self.0.set(true);
                Err("no network".into())
            }
            fn file(&self, _: &str, _: &str, _: u64) -> Result<Vec<u8>, String> {
                unreachable!()
            }
        }
        let starts = |_: &Path| Ok(String::new());
        update(d.path(), &Down(&asked), 2000, false, &starts).unwrap();
        assert!(!asked.get());
        let got = update(d.path(), &Down(&asked), 1000 + DAY, false, &starts).unwrap();
        assert!(asked.get());
        assert_eq!(got.problem.as_deref(), Some("download"));
        assert_eq!(got.version, "2029.01.01");
    }
}
