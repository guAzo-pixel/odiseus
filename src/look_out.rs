//! Look for a signed Odiseus release and remember what was seen.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use semver::Version;
use serde::{Deserialize, Serialize};

use crate::own::{self, Offer, Refused};

const BASE_URL: &str = "https://github.com/guAzo-pixel/odiseus/releases/latest/download/";
// The release public keys are added with step 1.
const PUBLIC_KEYS: &[[u8; 32]] = &[];
const DIR: &str = "/var/lib/odiseus/self";
const SEEN: &str = "seen.json";
const FILE: &str = "odiseus-release.json";
const SIGNATURE: &str = "odiseus-release.json.sig";
const DAY: u64 = 24 * 60 * 60;

#[derive(Default, Deserialize, Serialize)]
struct Seen {
    last_look: u64,
    first_seen: BTreeMap<String, u64>,
    offer: Option<SignedFile>,
}

#[derive(Deserialize, Serialize)]
struct SignedFile {
    file: String,
    // Base64 of the raw signature bytes.
    signature: String,
}

fn read_seen(dir: &Path) -> Result<Option<Seen>, String> {
    let path = dir.join(SEEN);
    match fs::read(&path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).ok()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

fn due(dir: &Path, now: u64) -> Result<bool, String> {
    Ok(read_seen(dir)?.is_none_or(|seen| {
        now.checked_sub(seen.last_look)
            .is_none_or(|elapsed| elapsed >= DAY)
    }))
}

/// Check immediately, or when due if called by the care timer.
pub fn configured(daily: bool) -> Result<(), String> {
    let lab_keys;
    let keys = match option_env!("ODISEUS_SELF_KEYS") {
        Some(value) => {
            lab_keys = value
                .split(',')
                .map(own::hex_32)
                .collect::<Option<Vec<_>>>()
                .filter(|keys| (1..=2).contains(&keys.len()))
                .ok_or("ODISEUS_SELF_KEYS needs one or two comma-separated 64-digit hex keys")?;
            lab_keys.as_slice()
        }
        None => PUBLIC_KEYS,
    };
    if keys.is_empty() {
        return Ok(());
    }
    let now = crate::names::now();
    let dir = Path::new(DIR);
    if daily && !due(dir, now)? {
        return Ok(());
    }
    let installed = Version::parse(env!("CARGO_PKG_VERSION")).map_err(|e| e.to_string())?;
    let base_url = option_env!("ODISEUS_SELF_URL").unwrap_or(BASE_URL);
    look(
        base_url,
        keys,
        &installed,
        dir,
        now,
        Duration::from_secs(10),
    )
}

/// Download and record a verified release. Transport failures are retried by the next look.
pub fn look(
    base_url: &str,
    keys: &[[u8; 32]],
    installed: &Version,
    dir: &Path,
    now: u64,
    timeout: Duration,
) -> Result<(), String> {
    if keys.is_empty() {
        return Ok(());
    }
    let mut base = url::Url::parse(base_url).map_err(|_| "invalid release base URL")?;
    base.path_segments_mut()
        .map_err(|_| "invalid release base URL")?
        .pop_if_empty()
        .push("");
    let agent = ureq::AgentBuilder::new()
        .user_agent("odiseus")
        .https_only(base.scheme() == "https")
        .timeout_connect(timeout.min(Duration::from_secs(3)))
        .timeout(timeout)
        .build();
    let Some(file) = fetch(&agent, &base, FILE, own::FILE_LIMIT, Refused::FileTooLarge)? else {
        return Ok(());
    };
    let Some(signature) = fetch(&agent, &base, SIGNATURE, 64, Refused::Signature)? else {
        return Ok(());
    };
    let found = own::read_offer(&file, &signature, keys, installed).map_err(|e| e.to_string())?;
    let (version, offer) = match found {
        Offer::Newer(release) => {
            let file = String::from_utf8(file).map_err(|_| Refused::Json.to_string())?;
            let signature = STANDARD.encode(signature);
            (release.version, Some(SignedFile { file, signature }))
        }
        Offer::NotNewer(version) => (version, None),
    };

    // Merge first-seen times under the lock when manual and timer checks overlap.
    fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let _lock = crate::lock::acquire(&dir.join("lock")).map_err(|e| e.to_string())?;
    let mut seen = read_seen(dir)?.unwrap_or_default();
    seen.last_look = now;
    seen.first_seen.entry(version.to_string()).or_insert(now);
    seen.offer = offer;
    let bytes = serde_json::to_vec(&seen).map_err(|e| e.to_string())?;
    crate::names::put(&dir.join(SEEN), bytes, None)
}

fn fetch(
    agent: &ureq::Agent,
    base: &url::Url,
    name: &str,
    limit: usize,
    oversized: Refused,
) -> Result<Option<Vec<u8>>, String> {
    let url = base
        .join(name)
        .map_err(|_| "invalid release download URL")?;
    let response = match agent.get(url.as_str()).call() {
        Ok(response) => response,
        Err(ureq::Error::Transport(_)) => return Ok(None),
        Err(e) => return Err(crate::http_error(e)),
    };
    if response.status() != 200 {
        return Err(format!(
            "release download returned HTTP {}",
            response.status()
        ));
    }
    let mut bytes = Vec::new();
    if response
        .into_reader()
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return Ok(None);
    }
    if bytes.len() > limit {
        return Err(oversized.to_string());
    }
    Ok(Some(bytes))
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::thread::{self, JoinHandle};
    use std::time::Instant;

    use ring::rand::SystemRandom;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    use super::*;

    const INSTALLED: Version = Version::new(0, 8, 0);
    const TIMEOUT: Duration = Duration::from_secs(2);
    type Reply = (&'static str, Vec<u8>);

    fn key() -> Ed25519KeyPair {
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
        Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap()
    }

    fn manifest(version: &str) -> String {
        format!(
            r#"{{"product":"odiseus","version":"{version}","from":"0.8.0",
                "sha256":"{}","size":1,"news":{{"es":["Hola"],"en":["Hello"]}}}}"#,
            "0".repeat(64)
        )
    }

    fn response(body: &[u8], length: usize) -> Vec<u8> {
        let header = format!("HTTP/1.0 200 OK\r\nContent-Length: {length}\r\n\r\n");
        let mut bytes = header.into_bytes();
        bytes.extend_from_slice(body);
        bytes
    }

    fn signed(file: &str, signature: &[u8]) -> Vec<Reply> {
        vec![
            (FILE, response(file.as_bytes(), file.len())),
            (SIGNATURE, response(signature, signature.len())),
        ]
    }

    fn serve(replies: Vec<Reply>, slow: bool) -> (String, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        listener.set_nonblocking(true).unwrap();
        let task = thread::spawn(move || {
            for (path, response) in replies {
                let until = Instant::now() + TIMEOUT;
                let mut stream = loop {
                    match listener.accept() {
                        Ok((stream, _)) => break stream,
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            assert!(Instant::now() < until, "waiting for {path}: {e}");
                            thread::sleep(Duration::from_millis(1));
                        }
                        Err(e) => panic!("waiting for {path}: {e}"),
                    }
                };
                stream.set_read_timeout(Some(TIMEOUT)).unwrap();
                stream.set_write_timeout(Some(TIMEOUT)).unwrap();
                let mut request = BufReader::new(&stream);
                let mut line = String::new();
                request.read_line(&mut line).unwrap();
                assert_eq!(line, format!("GET /{path} HTTP/1.1\r\n"));
                let mut agents = 0;
                loop {
                    line.clear();
                    assert_ne!(request.read_line(&mut line).unwrap(), 0);
                    if line == "\r\n" {
                        break;
                    }
                    let (name, value) = line.split_once(':').unwrap();
                    if name.eq_ignore_ascii_case("user-agent") {
                        assert_eq!(value.trim(), "odiseus");
                        agents += 1;
                    }
                }
                assert_eq!(agents, 1);
                if slow {
                    // Send the headers and all but the last byte, then wait for the timeout.
                    stream.write_all(&response[..response.len() - 1]).unwrap();
                    assert_eq!(stream.read(&mut [0]).unwrap(), 0);
                } else {
                    stream.write_all(&response).unwrap();
                }
            }
        });
        (url, task)
    }

    fn check(
        dir: &Path,
        key: &Ed25519KeyPair,
        replies: Vec<Reply>,
        now: u64,
        timeout: Duration,
        slow: bool,
    ) -> Result<(), String> {
        let keys = [key.public_key().as_ref().try_into().unwrap()];
        let (url, server) = serve(replies, slow);
        let result = look(&url, &keys, &INSTALLED, dir, now, timeout);
        server.join().unwrap();
        result
    }

    #[test]
    fn records_exact_offer_and_keeps_first_seen_across_looks() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        fs::write(dir.join(SEEN), b"{damaged").unwrap();
        let key = key();
        let file = manifest("0.9.0");
        let signature = key.sign(file.as_bytes());
        for now in [100, 200] {
            check(
                dir,
                &key,
                signed(&file, signature.as_ref()),
                now,
                TIMEOUT,
                false,
            )
            .unwrap();
            let seen = read_seen(dir).unwrap().unwrap();
            assert_eq!(seen.last_look, now);
            assert_eq!(seen.first_seen, BTreeMap::from([("0.9.0".into(), 100)]));
            let offer = seen.offer.unwrap();
            assert_eq!(offer.file.as_bytes(), file.as_bytes());
            assert_eq!(
                STANDARD.decode(offer.signature).unwrap(),
                signature.as_ref()
            );
        }

        let file = manifest("0.8.0");
        let signature = key.sign(file.as_bytes());
        check(
            dir,
            &key,
            signed(&file, signature.as_ref()),
            300,
            TIMEOUT,
            false,
        )
        .unwrap();
        let seen = read_seen(dir).unwrap().unwrap();
        assert_eq!(seen.last_look, 300);
        assert_eq!(seen.first_seen["0.8.0"], 300);
        assert_eq!(seen.first_seen["0.9.0"], 100);
        assert!(seen.offer.is_none());
    }

    #[test]
    fn follows_download_redirects() {
        let dir = tempfile::tempdir().unwrap();
        let key = key();
        let file = manifest("0.9.0");
        let signature = key.sign(file.as_bytes());
        let mut replies = signed(&file, signature.as_ref());
        replies[0].0 = "asset";
        replies.insert(
            0,
            (
                FILE,
                b"HTTP/1.1 302 Found\r\nLocation: /asset\r\n\
                  Connection: close\r\nContent-Length: 0\r\n\r\n"
                    .to_vec(),
            ),
        );
        check(dir.path(), &key, replies, 100, TIMEOUT, false).unwrap();
        assert!(read_seen(dir.path()).unwrap().unwrap().offer.is_some());
    }

    #[test]
    fn rejects_bad_signatures_and_oversized_downloads() {
        let dir = tempfile::tempdir().unwrap();
        let key = key();
        let file = manifest("0.9.0");
        let path = dir.path().join(SEEN);
        fs::write(&path, b"previous state").unwrap();
        let too_large = vec![b' '; own::FILE_LIMIT + 1];
        for (replies, reason) in [
            (signed(&file, &[0; 64]), Refused::Signature),
            (signed(&file, &[0; 65]), Refused::Signature),
            (
                vec![(FILE, response(&too_large, too_large.len()))],
                Refused::FileTooLarge,
            ),
        ] {
            let result = check(dir.path(), &key, replies, 100, TIMEOUT, false);
            assert_eq!(result, Err(reason.to_string()));
            assert_eq!(fs::read(&path).unwrap(), b"previous state");
        }
    }

    #[test]
    fn cut_slow_and_offline_looks_are_quiet() {
        let dir = tempfile::tempdir().unwrap();
        let key = key();
        let file = manifest("0.9.0");
        let cut = response(file.as_bytes(), file.len() + 1);
        let complete = response(file.as_bytes(), file.len());
        let short = Duration::from_millis(100);
        check(dir.path(), &key, vec![(FILE, cut)], 100, TIMEOUT, false).unwrap();
        check(dir.path(), &key, vec![(FILE, complete)], 100, short, true).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        drop(listener);
        let keys = [key.public_key().as_ref().try_into().unwrap()];
        look(&url, &keys, &INSTALLED, dir.path(), 100, TIMEOUT).unwrap();
        look("invalid URL", &[], &INSTALLED, dir.path(), 100, TIMEOUT).unwrap();
        assert!(fs::read_dir(dir.path()).unwrap().next().is_none());
    }

    #[test]
    fn daily_check_is_due_on_first_look_after_a_day_or_if_clock_moved_back() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        assert!(due(dir, 100).unwrap());
        let seen = Seen {
            last_look: 100,
            ..Seen::default()
        };
        fs::write(dir.join(SEEN), serde_json::to_vec(&seen).unwrap()).unwrap();
        assert!(due(dir, 99).unwrap());
        assert!(!due(dir, 100).unwrap());
        assert!(!due(dir, 100 + DAY - 1).unwrap());
        assert!(due(dir, 100 + DAY).unwrap());
        fs::write(dir.join(SEEN), b"{damaged").unwrap();
        assert!(due(dir, 100).unwrap());
    }
}
