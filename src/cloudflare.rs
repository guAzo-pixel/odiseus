//! One's own domain at Cloudflare (spec: docs/specs/names-and-https.md). Odiseus only touches
//! the records that it made, which it knows by their comment. Each server deletes only its own:
//! after moving to another one, the old one must not take the name from it.

use std::net::Ipv4Addr;
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const URL: &str = "https://api.cloudflare.com/client/v4";
const REFUSED: &str = "Cloudflare refused: the token is not right, or it cannot change this domain. It needs the permissions Zone > Zone > Read and Zone > DNS > Edit";
const COMMENT: &str = "Made by Odiseus";

/// Why it could not be done. If `untouched`, everything is as it was.
#[derive(Debug, PartialEq, Eq)]
pub struct Failed {
    pub why: String,
    pub untouched: bool,
}

impl Failed {
    /// DuckDNS answered that the name and the key do not go together. If not, it could not be asked.
    pub fn is_refused(&self) -> bool {
        self.why == crate::names::REFUSED
    }

    fn untouched(why: String) -> Self {
        Failed {
            why,
            untouched: true,
        }
    }

    fn halfway(why: String) -> Self {
        Failed {
            why,
            untouched: false,
        }
    }
}

/// The comment of this server's records, or nothing if it cannot be told from another one.
pub fn mark() -> String {
    let id = std::fs::read_to_string("/etc/machine-id").unwrap_or_default();
    if id.trim().len() != 32 {
        return String::new();
    }
    // Not the number itself: it is private to the machine.
    let id = Sha256::new()
        .chain_update("odiseus")
        .chain_update(id)
        .finalize();
    let id: String = id[..4].iter().map(|b| format!("{b:02x}")).collect();
    format!("{COMMENT} {id}")
}

pub struct Cloudflare<'a> {
    pub url: &'a str,
    pub mark: String,
    pub token: &'a str,
}

/// It goes in a header.
pub fn is_token(text: &str) -> bool {
    (20..=200).contains(&text.len())
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn text<'v>(record: &'v Value, key: &str) -> &'v str {
    record[key].as_str().unwrap_or_default()
}

/// Made by Odiseus, on this server or on another one.
fn ours(record: &Value) -> bool {
    let id = text(record, "comment").strip_prefix(COMMENT);
    let id = id.and_then(|t| t.strip_prefix(' '));
    id.is_some_and(|i| i.len() == 8 && i.chars().all(|c| c.is_ascii_hexdigit()))
}

fn proof(domain: &str) -> String {
    format!("_acme-challenge.{domain}")
}

/// The name itself, and everything under it.
fn both(domain: &str) -> [String; 2] {
    [domain.to_owned(), format!("*.{domain}")]
}

impl Cloudflare<'_> {
    fn call(
        &self,
        method: &str,
        path: &str,
        query: &[(&str, &str)],
        body: Option<Value>,
    ) -> Result<Value, String> {
        let mut request = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(30))
            // The token is only for this address.
            .redirects(0)
            .build()
            .request(method, &format!("{}/{path}", self.url))
            .set("Authorization", &format!("Bearer {}", self.token));
        for (key, value) in query {
            request = request.query(key, value);
        }
        let answer = match body {
            Some(body) => request
                .set("Content-Type", "application/json")
                .send_string(&body.to_string()),
            None => request.call(),
        };
        let answer = answer.map_err(|e| match e {
            ureq::Error::Status(401 | 403, _) => REFUSED.to_owned(),
            ureq::Error::Status(400, answer) => {
                let answer = answer.into_string().ok();
                let answer: Option<Value> = answer.and_then(|t| serde_json::from_str(&t).ok());
                match answer.and_then(|a| a["errors"][0]["code"].as_i64()) {
                    // What it says to something that is not a token.
                    Some(6003 | 6111) => REFUSED.to_owned(),
                    code => format!(
                        "Cloudflare did not accept the change (error {})",
                        code.unwrap_or(400)
                    ),
                }
            }
            ureq::Error::Status(code, _) => format!("Cloudflare answers HTTP {code}"),
            ureq::Error::Transport(_) => "cannot reach Cloudflare".to_owned(),
        })?;
        let answer = answer.into_string().ok();
        let answer: Option<Value> = answer.and_then(|t| serde_json::from_str(&t).ok());
        match answer {
            Some(mut v) if v["success"] == true => Ok(v["result"].take()),
            _ => Err("Cloudflare gave an answer that is not understood".into()),
        }
    }

    /// The zone that `domain` is in: `example.com` for `home.example.com`.
    fn zone(&self, domain: &str) -> Result<String, String> {
        let mut rest = domain;
        while rest.contains('.') {
            let found = self.call("GET", "zones", &[("name", rest)], None)?;
            let zone = found.as_array().into_iter().flatten();
            if let Some(id) = zone
                .filter(|z| text(z, "name") == rest)
                .find_map(|z| z["id"].as_str())
                .filter(|id| id.chars().all(|c| c.is_ascii_alphanumeric()))
            {
                return Ok(id.to_owned());
            }
            rest = rest.split_once('.').map_or("", |(_, rest)| rest);
        }
        Err(format!(
            "this token sees no domain at Cloudflare for {domain}"
        ))
    }

    fn records(&self, zone: &str, name: &str) -> Result<Vec<Value>, String> {
        let query = [("name.exact", name), ("per_page", "100")];
        let found = self.call("GET", &format!("zones/{zone}/dns_records"), &query, None)?;
        let Value::Array(found) = found else {
            return Err("Cloudflare gave an answer that is not understood".into());
        };
        // Whatever it understood by the filter.
        let same = |r: &Value| text(r, "name").eq_ignore_ascii_case(name);
        Ok(found.into_iter().filter(same).collect())
    }

    fn create(&self, zone: &str, kind: &str, name: &str, content: &str) -> Result<(), String> {
        let record = json!({
            "type": kind, "name": name, "content": content, "ttl": 60, "proxied": false,
            "comment": self.mark
        });
        let path = format!("zones/{zone}/dns_records");
        self.call("POST", &path, &[], Some(record)).map(|_| ())
    }

    fn delete(&self, zone: &str, record: &Value) -> Result<(), String> {
        let id = text(record, "id");
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err("Cloudflare gave an answer that is not understood".into());
        }
        let path = format!("zones/{zone}/dns_records/{id}");
        self.call("DELETE", &path, &[], None).map(|_| ())
    }

    fn mine(&self, record: &Value) -> bool {
        ours(record) && text(record, "comment") == self.mark
    }

    /// Points `domain`, and everything under it, to `address`. Never over what somebody else
    /// put there. Only with `take`, which is the user asking, over what another server of
    /// theirs put.
    pub fn point(&self, domain: &str, address: Ipv4Addr, take: bool) -> Result<(), Failed> {
        if self.mark.is_empty() {
            let why = "this server has no /etc/machine-id, which every Ubuntu has";
            return Err(Failed::untouched(why.to_owned()));
        }
        let address = address.to_string();
        let zone = self.zone(domain).map_err(Failed::untouched)?;
        let mut there = Vec::new();
        for name in both(domain) {
            let mut leads = self.records(&zone, &name).map_err(Failed::untouched)?;
            leads.retain(|r| matches!(text(r, "type"), "A" | "AAAA" | "CNAME" | "HTTPS" | "NS"));
            if let Some(other) = leads.iter().find(|r| !ours(r)) {
                return Err(Failed::untouched(format!(
                    "{name} already has a record of type {} at Cloudflare, and Odiseus does not change what it did not make. Use another name under your domain, or delete that record first",
                    text(other, "type")
                )));
            }
            if !take && leads.iter().any(|r| !self.mine(r)) {
                return Err(Failed::untouched(format!(
                    "another server of yours has the name {name} now. If it should be this one: sudo odiseus name set {domain}"
                )));
            }
            there.push((name, leads));
        }
        for (name, leads) in there {
            let right = |r: &Value| {
                text(r, "type") == "A"
                    && text(r, "content") == address
                    && r["proxied"] != true
                    && self.mine(r)
            };
            if leads.len() == 1 && right(&leads[0]) {
                continue;
            }
            for old in &leads {
                self.delete(&zone, old).map_err(Failed::halfway)?;
            }
            self.create(&zone, "A", &name, &address)
                .map_err(Failed::halfway)?;
        }
        Ok(())
    }

    /// Takes away what Odiseus made for `domain`.
    pub fn unpoint(&self, domain: &str) -> Result<(), String> {
        let zone = self.zone(domain)?;
        let clean = |name: String| -> Result<(), String> {
            for record in self.records(&zone, &name)?.iter().filter(|r| self.mine(r)) {
                self.delete(&zone, record)?;
            }
            Ok(())
        };
        // All of them, though one fails.
        let each: Vec<_> = both(domain)
            .into_iter()
            .chain([proof(domain)])
            .map(clean)
            .collect();
        each.into_iter().collect()
    }

    /// The text that shows to Let's Encrypt whose domain it is, or none.
    pub fn prove(&self, domain: &str, value: Option<&str>) -> Result<(), String> {
        let zone = self.zone(domain)?;
        let name = proof(domain);
        for old in self.records(&zone, &name)?.iter().filter(|r| self.mine(r)) {
            self.delete(&zone, old)?;
        }
        match value {
            // With the quotes that a TXT record has.
            Some(value) => self.create(&zone, "TXT", &name, &format!("\"{value}\"")),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::sync::{Arc, Mutex};

    const TOKEN: &str = "lab_token-000000000000000000";

    /// A Cloudflare with one zone, `example.com`, and these records.
    fn fake(records: Vec<Value>) -> (String, Arc<Mutex<Vec<Value>>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let records = Arc::new(Mutex::new(records));
        let inside = Arc::clone(&records);
        std::thread::spawn(move || {
            for (n, s) in l.incoming().enumerate() {
                let mut s = s.unwrap();
                let mut r = BufReader::new(s.try_clone().unwrap());
                let (mut first, mut line) = (String::new(), String::new());
                r.read_line(&mut first).unwrap();
                let (mut length, mut allowed) = (0, false);
                while r.read_line(&mut line).unwrap() > 2 {
                    let low = line.to_lowercase();
                    if let Some(l) = low.strip_prefix("content-length:") {
                        length = l.trim().parse().unwrap();
                    }
                    allowed |= line.trim() == format!("Authorization: Bearer {TOKEN}");
                    line.clear();
                }
                let mut body = vec![0; length];
                r.read_exact(&mut body).unwrap();
                let mut all = inside.lock().unwrap();
                let mut words = first.split(' ');
                let (method, path) = (words.next().unwrap(), words.next().unwrap());
                let result = match method {
                    _ if !allowed => Value::Null,
                    "GET" if path.starts_with("/zones?") => {
                        if path.ends_with("name=example.com") {
                            json!([{ "id": "z1", "name": "example.com" }])
                        } else {
                            json!([])
                        }
                    }
                    "GET" => {
                        let query = path.split_once("name.exact=").unwrap().1;
                        let name = query.split('&').next().unwrap().replace("%2A", "*");
                        let same: Vec<_> = all.iter().filter(|r| r["name"] == *name).collect();
                        json!(same)
                    }
                    "POST" if body.windows(4).any(|w| w == b"full") => json!("full"),
                    "POST" => {
                        let mut new: Value = serde_json::from_slice(&body).unwrap();
                        new["id"] = json!(format!("n{n}"));
                        all.push(new.clone());
                        new
                    }
                    _ => {
                        let id = path.rsplit('/').next().unwrap();
                        all.retain(|r| r["id"] != id);
                        json!({ "id": id })
                    }
                };
                let status = match allowed {
                    false => "403 No",
                    true if result == "full" => "400 Bad",
                    true => "200 OK",
                };
                let text = json!({
                    "success": allowed, "result": result, "errors": [{ "code": 81045 }]
                })
                .to_string();
                write!(
                    s,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                    text.len()
                )
                .unwrap();
            }
        });
        (url, records)
    }

    fn seen(records: &Mutex<Vec<Value>>) -> Vec<String> {
        let all = records.lock().unwrap();
        let mut all: Vec<_> = all
            .iter()
            .map(|r| {
                format!(
                    "{} {} {}",
                    text(r, "type"),
                    text(r, "name"),
                    text(r, "content")
                )
            })
            .collect();
        all.sort();
        all
    }

    fn record(kind: &str, name: &str, content: &str) -> Value {
        json!({ "id": "mine", "type": kind, "name": name, "content": content })
    }

    #[test]
    fn it_points_proves_and_leaves_without_touching_the_rest() {
        let web = record("A", "example.com", "203.0.113.7");
        let theirs = record("TXT", "_acme-challenge.home.example.com", "\"theirs\"");
        let (url, all) = fake(vec![web, theirs]);
        let cf = Cloudflare {
            url: &url,
            mark: mark(),
            token: TOKEN,
        };
        let before = seen(&all);
        let home = "home.example.com";
        cf.point(home, Ipv4Addr::new(192, 168, 1, 20), true)
            .unwrap();
        cf.point(home, Ipv4Addr::new(192, 168, 1, 21), true)
            .unwrap();
        cf.prove(home, Some("one")).unwrap();
        cf.prove(home, Some("two")).unwrap();
        assert_eq!(
            seen(&all),
            [
                "A *.home.example.com 192.168.1.21",
                "A example.com 203.0.113.7",
                "A home.example.com 192.168.1.21",
                "TXT _acme-challenge.home.example.com \"theirs\"",
                "TXT _acme-challenge.home.example.com \"two\"",
            ]
        );
        assert!(all.lock().unwrap().iter().all(|r| r["proxied"] != true));
        // The user moved to another server, which takes the name. The old one leaves it alone.
        let new = Cloudflare {
            url: &url,
            token: TOKEN,
            mark: format!("{COMMENT} 0123abcd"),
        };
        cf.prove(home, None).unwrap();
        new.point(home, Ipv4Addr::new(192, 168, 1, 21), true)
            .unwrap();
        let moved = seen(&all);
        // Its timer does not take it back.
        let e = cf
            .point(home, Ipv4Addr::new(192, 168, 1, 9), false)
            .unwrap_err();
        assert!(e.untouched && e.why.contains("another server"), "{e:?}");
        cf.unpoint(home).unwrap();
        assert_eq!(seen(&all), moved);
        cf.point(home, Ipv4Addr::new(192, 168, 1, 21), true)
            .unwrap();
        cf.unpoint(home).unwrap();
        assert_eq!(seen(&all), before);
    }

    #[test]
    fn a_name_in_use_is_refused_before_anything_changes() {
        for (kind, name) in [
            ("A", "example.com"),
            ("CNAME", "*.example.com"),
            ("AAAA", "example.com"),
        ] {
            let (url, all) = fake(vec![record(kind, name, "x")]);
            let cf = Cloudflare {
                url: &url,
                mark: mark(),
                token: TOKEN,
            };
            let got = cf.point("example.com", Ipv4Addr::new(192, 168, 1, 20), true);
            let e = got.unwrap_err();
            assert!(e.untouched && e.why.contains("does not change"), "{e:?}");
            assert_eq!(seen(&all).len(), 1);
        }
    }

    #[test]
    fn errors_say_what_to_do_and_never_show_the_token() {
        let (url, _) = fake(vec![]);
        let ask = |url: &str, token: &str, domain: &str| {
            Cloudflare {
                url,
                token,
                mark: mark(),
            }
            .point(domain, Ipv4Addr::new(192, 168, 1, 20), true)
            .unwrap_err()
        };
        let wrong = "sekret_0000000000000000000";
        assert!(
            ask(&url, wrong, "home.example.com")
                .why
                .contains("Zone > DNS > Edit")
        );
        assert!(
            ask(&url, TOKEN, "home.example.org")
                .why
                .contains("sees no domain")
        );
        let not_done = ask(&url, TOKEN, "full.example.com");
        assert!(
            !not_done.untouched && not_done.why.contains("81045"),
            "{not_done:?}"
        );
        let away = ask("http://127.0.0.1:1", wrong, "home.example.com");
        assert!(away.untouched && !away.why.contains("sekret"), "{away:?}");
        for bad in ["", "short", "aaaaaaaaaaaaaaaaaaaaaaaa\nX: y"] {
            assert!(!is_token(bad));
        }
        assert!(is_token(TOKEN));
    }
}
