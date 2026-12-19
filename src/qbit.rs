//! qBittorrent's config file: written before its first start, so its temporary
//! password never reaches a log (spec: installer, R8).

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use sha2::Sha512;

const ROUNDS: u32 = 100_000;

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
    fn keys_are_read_per_section() {
        let conf = "[A]\nk=1\n[B]\nk=2\n";
        assert_eq!(get(conf, "B", "k"), Some("2"));
        assert_eq!(get(conf, "C", "k"), None);
    }
}
