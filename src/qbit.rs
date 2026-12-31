//! qBittorrent's config file: written before its first start, so its temporary
//! password never reaches a log (spec: installer, R8).

use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::Value;
use sha2::Sha512;

use crate::http_error as err;
use crate::listening::{Downloads, Torrent};

const ROUNDS: u32 = 100_000;

/// The speed of a download while its audio is not read yet, in bytes a second. Enough to
/// get the ends of the files in seconds, and too little to finish before they are read.
const HELD: u64 = 2 * 1024 * 1024;

const VIDEO: [&str; 8] = ["mkv", "mp4", "m4v", "avi", "ts", "m2ts", "mov", "wmv"];

/// qBittorrent through its API, logged in as Odiseus.
pub struct Client {
    base: String,
    cookie: String,
    agent: ureq::Agent,
}

impl Client {
    pub fn login(base: &str, password: &str) -> Result<Self, String> {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(3))
            .timeout(Duration::from_secs(20))
            .redirects(0)
            .build();
        let r = agent
            .post(&format!("{base}/api/v2/auth/login"))
            .send_form(&[("username", "admin"), ("password", password)])
            .map_err(err)?;
        // A refused password answers without a session.
        let cookie = r
            .header("set-cookie")
            .and_then(|c| c.split(';').next())
            .ok_or("qBittorrent refused the login of Odiseus")?
            .to_owned();
        Ok(Client {
            base: base.to_owned(),
            cookie,
            agent,
        })
    }

    fn get(&self, path: &str, hash: (&str, &str)) -> Result<Value, String> {
        self.agent
            .get(&format!("{}/api/v2/{path}", self.base))
            .set("Cookie", &self.cookie)
            .query(hash.0, hash.1)
            .call()
            .map_err(err)?
            .into_json()
            .map_err(|e| e.to_string())
    }

    fn post(&self, path: &str, form: &[(&str, &str)]) -> Result<(), String> {
        self.agent
            .post(&format!("{}/api/v2/{path}", self.base))
            .set("Cookie", &self.cookie)
            .send_form(form)
            .map_err(err)?;
        Ok(())
    }

    /// The port on which others reach the downloads, and whether it asks the router to open it.
    pub fn listening(&self) -> Result<(u16, bool), String> {
        let now = self.get("app/preferences", ("", ""))?;
        let port = now["listen_port"]
            .as_u64()
            .and_then(|p| u16::try_from(p).ok());
        match (port, now["upnp"].as_bool()) {
            (Some(port), Some(upnp)) => Ok((port, upnp)),
            _ => Err("qBittorrent did not say its port".into()),
        }
    }

    pub fn listen_on(&self, port: u16, ask_router: bool) -> Result<(), String> {
        let wanted =
            serde_json::json!({"listen_port": port, "random_port": false, "upnp": ask_router});
        self.post("app/setPreferences", &[("json", &wanted.to_string())])
    }

    fn info(&self, hash: &str) -> Result<Option<Value>, String> {
        let list = self.get("torrents/info", ("hashes", hash))?;
        Ok(list.as_array().and_then(|l| l.first().cloned()))
    }
}

/// The videos among the files of a torrent, without its samples.
fn videos(folder: &str, files: &Value) -> Vec<String> {
    let mut found: Vec<(&str, u64)> = files
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| Some((f["name"].as_str()?, f["size"].as_u64()?)))
        .filter(|(name, _)| {
            let end = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
            end.is_some_and(|e| VIDEO.contains(&e.as_str()))
        })
        .collect();
    found.sort_by_key(|f| std::cmp::Reverse(f.1));
    let biggest = found.first().map_or(0, |f| f.1);
    found
        .into_iter()
        // Samples and extras are small beside what they come with.
        .filter(|(_, size)| *size >= biggest / 4)
        .map(|(name, _)| format!("{}/{name}", folder.trim_end_matches('/')))
        .collect()
}

impl Downloads for Client {
    fn torrent(&self, hash: &str) -> Result<Option<Torrent>, String> {
        let Some(info) = self.info(hash)? else {
            return Ok(None);
        };
        let progress = info["progress"].as_f64().unwrap_or_default();
        // Unfinished ones may be in a folder of their own.
        let folder = info["download_path"]
            .as_str()
            .filter(|p| progress < 1.0 && !p.is_empty())
            .or_else(|| info["save_path"].as_str())
            .ok_or("a download without a folder")?;
        let files = self.get("torrents/files", ("hash", hash))?;
        Ok(Some(Torrent {
            progress,
            listed: files.as_array().is_some_and(|f| !f.is_empty()),
            videos: videos(folder, &files),
        }))
    }

    fn hold(&self, hash: &str) -> Result<bool, String> {
        let Some(info) = self.info(hash)? else {
            return Ok(false);
        };
        // It is a switch: asked twice, it would turn off again.
        if info["f_l_piece_prio"] != true {
            self.post("torrents/toggleFirstLastPiecePrio", &[("hashes", hash)])?;
        }
        if info["dl_limit"].as_i64().is_some_and(|l| l > 0) {
            return Ok(false);
        }
        let limit = HELD.to_string();
        self.post(
            "torrents/setDownloadLimit",
            &[("hashes", hash), ("limit", &limit)],
        )?;
        Ok(true)
    }

    fn release(&self, hash: &str) -> Result<(), String> {
        self.post(
            "torrents/setDownloadLimit",
            &[("hashes", hash), ("limit", "0")],
        )
    }

    fn stop(&self, hash: &str) -> Result<(), String> {
        self.post("torrents/stop", &[("hashes", hash)])
    }
}

/// The keys Odiseus owns, with the value it wants (the password hash is checked apart).
pub fn wanted_paths() -> [(&'static str, &'static str, &'static str); 4] {
    [
        ("BitTorrent", "Session\\DefaultSavePath", "/data/torrents/"),
        (
            "BitTorrent",
            "Session\\TempPath",
            "/data/torrents/incomplete/",
        ),
        ("Preferences", "Downloads\\SavePath", "/data/torrents/"),
        (
            "Preferences",
            "Downloads\\TempPath",
            "/data/torrents/incomplete/",
        ),
    ]
}

/// qBittorrent's password hash: `@ByteArray(salt:key)`, PBKDF2-HMAC-SHA512.
pub fn hash_password(password: &str, salt: &[u8; 16]) -> String {
    let mut key = [0u8; 64];
    pbkdf2::pbkdf2_hmac::<Sha512>(password.as_bytes(), salt, ROUNDS, &mut key);
    format!(
        "@ByteArray({}:{})",
        STANDARD.encode(salt),
        STANDARD.encode(key)
    )
}

/// Does `hash` (as stored in qBittorrent.conf, with or without quotes) match `password`?
pub fn verify_password(hash: &str, password: &str) -> bool {
    let inner = hash
        .trim()
        .trim_matches('"')
        .strip_prefix("@ByteArray(")
        .and_then(|s| s.strip_suffix(')'));
    let Some((salt, key)) = inner.and_then(|s| s.split_once(':')) else {
        return false;
    };
    let (Ok(salt), Ok(key)) = (STANDARD.decode(salt), STANDARD.decode(key)) else {
        return false;
    };
    let mut got = vec![0u8; key.len()];
    pbkdf2::pbkdf2_hmac::<Sha512>(password.as_bytes(), &salt, ROUNDS, &mut got);
    // Constant-time compare.
    got.len() == key.len() && got.iter().zip(&key).fold(0u8, |a, (x, y)| a | (x ^ y)) == 0
}

/// The first config file.
pub fn initial_config(password_hash: &str) -> String {
    let mut s = String::from("[LegalNotice]\nAccepted=true\n\n[BitTorrent]\n");
    for (sec, k, v) in wanted_paths() {
        if sec == "BitTorrent" {
            s.push_str(&format!("{k}={v}\n"));
        }
    }
    s.push_str("\n[Preferences]\n");
    for (sec, k, v) in wanted_paths() {
        if sec == "Preferences" {
            s.push_str(&format!("{k}={v}\n"));
        }
    }
    s.push_str("WebUI\\Username=admin\n");
    s.push_str(&format!("WebUI\\Password_PBKDF2=\"{password_hash}\"\n"));
    s
}

/// Reads `key` in `[section]` of an INI-style file.
pub fn get<'a>(conf: &'a str, section: &str, key: &str) -> Option<&'a str> {
    let header = format!("[{section}]");
    let mut inside = false;
    for line in conf.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            inside = t == header;
            continue;
        }
        if inside && let Some(v) = t.strip_prefix(key).and_then(|r| r.strip_prefix('=')) {
            return Some(v);
        }
    }
    None
}

/// Compares the owned keys with what Odiseus wants. Returns the first key that
/// differs, or `None` if all match. The password is reported without its value.
pub fn first_difference(conf: &str, password: &str) -> Option<(String, String, String)> {
    for (sec, k, v) in wanted_paths() {
        let cur = get(conf, sec, k).unwrap_or("(missing)");
        if cur != v {
            return Some((k.to_owned(), cur.to_owned(), v.to_owned()));
        }
    }
    if get(conf, "Preferences", "WebUI\\Username") != Some("admin") {
        let cur = get(conf, "Preferences", "WebUI\\Username").unwrap_or("(missing)");
        return Some(("WebUI\\Username".into(), cur.into(), "admin".into()));
    }
    match get(conf, "Preferences", "WebUI\\Password_PBKDF2") {
        Some(h) if verify_password(h, password) => None,
        _ => Some((
            "WebUI\\Password_PBKDF2".into(),
            "<secret>".into(),
            "<secret>".into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_verifies_and_rejects() {
        let h = hash_password("open sesame", &[7; 16]);
        assert!(h.starts_with("@ByteArray("));
        assert!(verify_password(&h, "open sesame"));
        assert!(verify_password(&format!("\"{h}\""), "open sesame"));
        assert!(!verify_password(&h, "wrong"));
        assert!(!verify_password("nonsense", "open sesame"));
    }

    #[test]
    fn initial_config_has_everything_odiseus_owns() {
        let conf = initial_config(&hash_password("pw", &[1; 16]));
        assert_eq!(first_difference(&conf, "pw"), None);
        assert_eq!(get(&conf, "LegalNotice", "Accepted"), Some("true"));
    }

    #[test]
    fn changes_are_found() {
        let conf = initial_config(&hash_password("pw", &[1; 16]));
        let moved = conf.replace(
            "Downloads\\SavePath=/data/torrents/",
            "Downloads\\SavePath=/tmp/",
        );
        assert_eq!(
            first_difference(&moved, "pw").unwrap().0,
            "Downloads\\SavePath"
        );
        let (k, cur, _) = first_difference(&conf, "other").unwrap();
        assert_eq!(k, "WebUI\\Password_PBKDF2");
        assert_eq!(cur, "<secret>");
    }

    #[test]
    fn only_the_videos_of_a_torrent_are_listened_to() {
        let files = serde_json::json!([
            { "name": "A/a.mkv", "size": 1000 },
            { "name": "A/a-sample.mkv", "size": 20 },
            { "name": "A/a.nfo", "size": 1 },
            { "name": "A/The.Sample.S01E02.MP4", "size": 900 },
        ]);
        assert_eq!(
            videos("/data/torrents/", &files),
            [
                "/data/torrents/A/a.mkv",
                "/data/torrents/A/The.Sample.S01E02.MP4"
            ]
        );
    }

    #[test]
    fn keys_are_read_per_section() {
        let conf = "[A]\nk=1\n[B]\nk=2\n";
        assert_eq!(get(conf, "B", "k"), Some("2"));
        assert_eq!(get(conf, "C", "k"), None);
    }
}
