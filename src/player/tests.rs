use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use super::*;

/// A Jellyfin that keeps its branding settings and knows one password.
#[derive(Clone)]
struct Fake {
    branding: Arc<Mutex<Value>>,
    /// It says it took the text, and keeps another one.
    loses: Arc<Mutex<bool>>,
    port: u16,
}

impl Fake {
    fn new(css: &str) -> Fake {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let fake = Fake {
            branding: Arc::new(Mutex::new(
                json!({"LoginDisclaimer": "hello", "CustomCss": css, "SplashscreenEnabled": true}),
            )),
            loses: Arc::default(),
            port: listener.local_addr().unwrap().port(),
        };
        let one = fake.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream);
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                let mut length = 0;
                let mut token = false;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    let line = line.to_ascii_lowercase();
                    if let Some(n) = line.strip_prefix("content-length:") {
                        length = n.trim().parse().unwrap();
                    }
                    token |= line.starts_with("authorization:") && line.contains("token=\"t\"");
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let (status, said) = one.answer(first.trim(), &body, token);
                let said = said.to_string();
                write!(
                    reader.get_mut(),
                    "HTTP/1.1 {status} x\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{said}",
                    said.len()
                )
                .unwrap();
            }
        });
        fake
    }

    fn answer(&self, first: &str, body: &[u8], token: bool) -> (u16, Value) {
        let mut parts = first.split(' ');
        let (method, path) = (parts.next().unwrap(), parts.next().unwrap());
        match (method, path) {
            ("POST", "/Users/AuthenticateByName") => {
                let asked: Value = serde_json::from_slice(body).unwrap();
                match asked["Pw"] == "good" {
                    true => (200, json!({"AccessToken": "t"})),
                    false => (401, json!({})),
                }
            }
            ("GET", "/web/config.json") => (200, json!({"multiserver": false, "menuLinks": []})),
            _ if !token => (401, json!({})),
            ("GET", "/System/Configuration/branding") => {
                (200, self.branding.lock().unwrap().clone())
            }
            ("POST", "/System/Configuration/Branding") => {
                let new: Value = serde_json::from_slice(body).unwrap();
                if !*self.loses.lock().unwrap() {
                    *self.branding.lock().unwrap() = new;
                }
                (204, json!({}))
            }
            ("POST", "/Sessions/Logout") => (204, json!({})),
            _ => (404, json!({})),
        }
    }

    fn css(&self) -> String {
        Player::css_of(&self.branding.lock().unwrap())
    }

    fn set(&self, css: &str) {
        self.branding.lock().unwrap()["CustomCss"] = css.into();
    }

    fn player(&self) -> Player {
        Player::new(self.port)
    }
}

fn blue() -> Choices {
    Choices {
        ground: crate::theme::Ground::Blue,
        ..Choices::default()
    }
}

#[test]
fn save_and_take_out_leave_it_as_it_was() {
    let d = tempfile::tempdir().unwrap();
    let f = Fake::new("");
    let p = f.player();
    assert_eq!(p.look(d.path(), "good").unwrap().there, There::Free);
    p.save(d.path(), "good", &blue(), Language::Es, None)
        .unwrap();
    assert_eq!(f.css(), theme::css(&blue(), Language::Es).unwrap());
    // The rest of that page of settings stays.
    assert_eq!(f.branding.lock().unwrap()["LoginDisclaimer"], "hello");
    let seen = p.look(d.path(), "good").unwrap();
    assert_eq!((seen.there, seen.choices), (There::Ours, blue()));
    // Over its own it does not ask.
    p.save(d.path(), "good", &Choices::default(), Language::Es, None)
        .unwrap();
    p.remove(d.path(), "good", None).unwrap();
    assert_eq!(f.css(), "");
    assert_eq!(
        p.look(d.path(), "good").unwrap().choices,
        Choices::default()
    );
}

#[test]
fn what_was_there_is_asked_about_and_given_back() {
    let d = tempfile::tempdir().unwrap();
    let f = Fake::new("body { color: red }");
    let p = f.player();
    let asked = p.save(d.path(), "good", &blue(), Language::Es, None);
    assert_eq!(asked, Err(Trouble::Other("body { color: red }".into())));
    assert_eq!(f.css(), "body { color: red }");
    // Saying yes to another text is not saying yes to this one.
    let wrong = hash_of("body {}");
    assert!(
        p.save(d.path(), "good", &blue(), Language::Es, Some(&wrong))
            .is_err()
    );
    let yes = hash_of("body { color: red }");
    p.save(d.path(), "good", &blue(), Language::Es, Some(&yes))
        .unwrap();
    p.save(d.path(), "good", &Choices::default(), Language::Es, None)
        .unwrap();
    p.remove(d.path(), "good", None).unwrap();
    assert_eq!(f.css(), "body { color: red }");
}

#[test]
fn a_change_made_in_the_player_is_not_written_over_without_asking() {
    let d = tempfile::tempdir().unwrap();
    let f = Fake::new("");
    let p = f.player();
    p.save(d.path(), "good", &blue(), Language::Es, None)
        .unwrap();
    let edited = format!("{}\nh1 {{}}", f.css());
    f.set(&edited);
    let asked = p.save(d.path(), "good", &blue(), Language::Es, None);
    assert_eq!(asked, Err(Trouble::Other(edited.clone())));
    assert_eq!(
        p.remove(d.path(), "good", None),
        Err(Trouble::Other(edited.clone()))
    );
    assert_eq!(f.css(), edited);
    // Changed with a yes: what is given back is what was there.
    let yes = hash_of(&edited);
    p.save(d.path(), "good", &blue(), Language::Es, Some(&yes))
        .unwrap();
    p.remove(d.path(), "good", None).unwrap();
    assert_eq!(f.css(), edited);
}

#[test]
fn a_cut_between_remembering_and_writing_loses_nothing() {
    let d = tempfile::tempdir().unwrap();
    let f = Fake::new("p {}");
    let p = f.player();
    *f.loses.lock().unwrap() = true;
    let yes = hash_of("p {}");
    let said = p.save(d.path(), "good", &blue(), Language::Es, Some(&yes));
    assert!(matches!(said, Err(Trouble::Failed(_))), "{said:?}");
    *f.loses.lock().unwrap() = false;
    assert_eq!(p.look(d.path(), "good").unwrap().there, There::Free);
    p.save(d.path(), "good", &blue(), Language::Es, None)
        .unwrap();
    p.remove(d.path(), "good", None).unwrap();
    assert_eq!(f.css(), "p {}");
}

#[test]
fn another_password_changes_nothing() {
    let d = tempfile::tempdir().unwrap();
    let f = Fake::new("p {}");
    let p = f.player();
    let said = p.save(d.path(), "bad", &blue(), Language::Es, None);
    assert_eq!(said, Err(Trouble::Password));
    assert_eq!(f.css(), "p {}");
    assert!(!d.path().join("player.json").exists());
}

#[test]
fn the_button_is_added_to_what_the_player_brings() {
    let f = Fake::new("");
    let got = f
        .player()
        .settings("https://home.duckdns.org/look", "Customize")
        .unwrap();
    let got: Value = serde_json::from_slice(&got).unwrap();
    assert_eq!(got["multiserver"], false);
    assert_eq!(
        got["menuLinks"],
        json!([{"name": "Customize", "url": "https://home.duckdns.org/look", "icon": "palette"}])
    );
    // What was there stays.
    let mine = json!({"menuLinks": [{"name": "Mine"}]});
    assert_eq!(with_button(mine, "a", "b")["menuLinks"][0]["name"], "Mine");
}
