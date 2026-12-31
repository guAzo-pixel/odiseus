//! The look of the player: what Odiseus writes in Jellyfin, and the button that opens the page
//! where it is chosen (spec: player-look).
//!
//! Jellyfin's "Custom CSS code" is the user's until Odiseus writes in it for the first time
//! (decision 0012): what was there is kept, and nothing that Odiseus did not write is changed
//! without asking.

use std::fs;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::theme::{self, Choices, Language};

/// Why nothing was changed.
#[derive(Debug, PartialEq, Eq)]
pub enum Trouble {
    /// There is something in Jellyfin that Odiseus did not write, and nobody said to change it.
    Other(String),
    /// Jellyfin does not take the password that Odiseus keeps (R12).
    Password,
    Failed(String),
}

impl From<String> for Trouble {
    fn from(why: String) -> Self {
        Trouble::Failed(why)
    }
}

/// Where the record is: in the folder of the panel, which its service can write. The folder of
/// state is read-only for it.
pub const OWN: &str = "/var/lib/odiseus/player.json";
/// Its name in a backup, beside the folders of the apps.
pub const BACKED: &str = "odiseus-player.json";
/// Who logs in from here. Not the one of the jobs: a second login of the same would end theirs.
const DEVICE: &str =
    "MediaBrowser Client=\"Odiseus\", Device=\"panel\", DeviceId=\"odiseus-look\", Version=\"0.1\"";
/// For each thing asked of Jellyfin.
const PATIENCE: Duration = Duration::from_secs(15);

/// What Odiseus remembers of what it wrote.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// The text there was before Odiseus first wrote, to give it back. It is never written
    /// over while a theme of Odiseus is there.
    before: String,
    /// The hash of what Odiseus wrote and read back.
    ours: Option<String>,
    /// The hash of what it was about to write: a cut may have left it written or not.
    writing: Option<String>,
    /// The choices of it, to show them again.
    choices: Option<Choices>,
    /// Texts of others that were changed with a yes, so that none is lost.
    replaced: Vec<String>,
}

impl Kept {
    fn wrote(&self, hash: &str) -> bool {
        [&self.ours, &self.writing]
            .iter()
            .any(|h| h.as_deref() == Some(hash))
    }

    fn set_aside(&mut self, text: &str) {
        if !text.trim().is_empty()
            && text != self.before
            && !self.replaced.iter().any(|r| r == text)
        {
            self.replaced.push(text.to_owned());
        }
    }
}

/// What is in Jellyfin now.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "there", rename_all = "lowercase")]
pub enum There {
    /// Nothing, or what there was before Odiseus.
    Free,
    /// What Odiseus wrote.
    Ours,
    /// Something else.
    Other { text: String },
}

#[derive(Debug, Serialize)]
pub struct Seen {
    #[serde(flatten)]
    pub there: There,
    pub choices: Choices,
}

fn hash(text: &str) -> String {
    Sha256::digest(text.replace('\r', "").as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn kept(record: &Path) -> Result<Kept, String> {
    match fs::read(record) {
        Ok(all) => serde_json::from_slice(&all).map_err(|e| format!("player.json: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Kept::default()),
        Err(e) => Err(format!("player.json: {e}")),
    }
}

fn keep(record: &Path, all: &Kept) -> Result<(), String> {
    let text = serde_json::to_string(all).map_err(|e| e.to_string())?;
    crate::names::put(record, text, None)
}

/// After a restore the record is the one that came in the backup, `brought`: the one there was
/// speaks of the data that is gone.
pub fn bring(brought: &Path, record: &Path) -> Result<(), String> {
    match fs::read(brought) {
        Ok(all) => {
            let folder = record.parent().expect("a file in a folder");
            fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
            crate::names::put(record, all, None)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => match fs::remove_file(record) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("{}: {e}", record.display()))
            }
            _ => Ok(()),
        },
        Err(e) => Err(format!("{}: {e}", brought.display())),
    }
}

fn there(now: &str, kept: &Kept) -> There {
    let written = kept.ours.is_some();
    if kept.wrote(&hash(now)) {
        There::Ours
    } else if (kept.writing.is_some() && now == kept.before) || (!written && now.trim().is_empty())
    {
        There::Free
    } else {
        // Also an empty one after a theme: somebody took it out.
        There::Other {
            text: now.to_owned(),
        }
    }
}

/// Jellyfin, by the port that Caddy publishes on this server.
pub struct Player {
    base: String,
    agent: ureq::Agent,
}

impl Player {
    pub fn new(port: u16) -> Self {
        Player {
            base: format!("http://127.0.0.1:{port}"),
            agent: ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(3))
                .timeout(PATIENCE)
                .redirects(0)
                .build(),
        }
    }

    fn call(&self, method: &str, path: &str, token: &str) -> ureq::Request {
        self.agent
            .request(method, &format!("{}{path}", self.base))
            .set("Authorization", &format!("{DEVICE}, Token=\"{token}\""))
    }

    /// Logs in, does `what`, and leaves no session behind.
    fn entered<T>(
        &self,
        password: &str,
        what: impl FnOnce(&str) -> Result<T, Trouble>,
    ) -> Result<T, Trouble> {
        let login = self
            .agent
            .post(&format!("{}/Users/AuthenticateByName", self.base))
            .set("Authorization", DEVICE)
            .send_json(json!({"Username": "admin", "Pw": password}));
        let token = match login {
            Ok(r) => r.into_json::<Value>().ok().and_then(|v| {
                let token = v["AccessToken"].as_str()?;
                Some(token.to_owned())
            }),
            Err(ureq::Error::Status(401, _)) => return Err(Trouble::Password),
            Err(e) => return Err(Trouble::Failed(format!("Jellyfin: {}", said(e)))),
        };
        let token = token.ok_or_else(|| Trouble::Failed("Jellyfin gave no token".into()))?;
        let done = what(&token);
        let _ = self.call("POST", "/Sessions/Logout", &token).call();
        done
    }

    fn branding(&self, token: &str) -> Result<Value, Trouble> {
        let r = self
            .call("GET", "/System/Configuration/branding", token)
            .call()
            .map_err(|e| Trouble::Failed(format!("Jellyfin: {}", said(e))))?;
        r.into_json()
            .map_err(|e| Trouble::Failed(format!("Jellyfin: {e}")))
    }

    fn css_of(branding: &Value) -> String {
        branding["CustomCss"].as_str().unwrap_or("").to_owned()
    }

    /// Writes `css` and reads it back. The other settings of the same page stay.
    fn write(&self, token: &str, mut branding: Value, css: &str) -> Result<(), Trouble> {
        branding["CustomCss"] = css.into();
        self.call("POST", "/System/Configuration/Branding", token)
            .send_json(branding)
            .map_err(|e| Trouble::Failed(format!("Jellyfin: {}", said(e))))?;
        match Self::css_of(&self.branding(token)?) == css {
            true => Ok(()),
            false => Err(Trouble::Failed("Jellyfin did not keep the text".into())),
        }
    }

    pub fn look(&self, record: &Path, password: &str) -> Result<Seen, Trouble> {
        let kept = kept(record)?;
        self.entered(password, |token| {
            let now = Self::css_of(&self.branding(token)?);
            Ok(Seen {
                there: there(&now, &kept),
                choices: kept.choices.clone().unwrap_or_default(),
            })
        })
    }

    /// Writes the theme. `replace` is the text the person saw and said to change: if there is
    /// another one by now, it is asked again.
    pub fn save(
        &self,
        record: &Path,
        password: &str,
        choices: &Choices,
        words: Language,
        replace: Option<&str>,
    ) -> Result<(), Trouble> {
        let css = theme::css(choices, words)?;
        let mut kept = kept(record)?;
        self.entered(password, |token| {
            let branding = self.branding(token)?;
            let now = Self::css_of(&branding);
            match there(&now, &kept) {
                There::Other { text } if replace != Some(&hash(&text)) => {
                    return Err(Trouble::Other(text));
                }
                There::Ours => {}
                // Odiseus never got to write: this is what there is to give back.
                _ if kept.ours.is_none() => kept.before = now,
                _ => kept.set_aside(&now),
            }
            // Before writing: after a cut, nothing is lost and both are known as its own.
            let new = hash(&css);
            kept.writing = Some(new.clone());
            kept.choices = Some(choices.clone());
            keep(record, &kept)?;
            self.write(token, branding, &css)?;
            kept.ours = Some(new);
            keep(record, &kept)?;
            Ok(())
        })
    }

    /// "As it came": the theme goes, and Jellyfin has again what it had.
    pub fn remove(
        &self,
        record: &Path,
        password: &str,
        replace: Option<&str>,
    ) -> Result<(), Trouble> {
        let mut kept = kept(record)?;
        self.entered(password, |token| {
            let branding = self.branding(token)?;
            let now = Self::css_of(&branding);
            // A theme of Odiseus that it does not remember is not left there saying it went.
            let remembers = kept.writing.is_some();
            if !remembers && !now.starts_with(&format!("/* {}", theme::MARK)) {
                return Ok(());
            }
            match there(&now, &kept) {
                There::Other { text } if replace != Some(&hash(&text)) => {
                    return Err(Trouble::Other(text));
                }
                // Already as it was.
                There::Free => {}
                found => {
                    if found != There::Ours {
                        kept.set_aside(&now);
                        keep(record, &kept)?;
                    }
                    self.write(token, branding, &kept.before)?;
                }
            }
            // Written, not removed: an older one from a restore must not come back.
            let left = Kept {
                replaced: std::mem::take(&mut kept.replaced),
                ..Kept::default()
            };
            keep(record, &left)?;
            Ok(())
        })
    }

    /// The settings file of the web client, with the button that opens `address` added.
    pub fn settings(&self, address: &str, button: &str) -> Result<Vec<u8>, String> {
        let r = self
            .agent
            .get(&format!("{}{}", self.base, crate::compose::PLAYER_SETTINGS))
            .set(crate::compose::PLAIN, "1")
            .timeout(Duration::from_secs(5))
            .call()
            .map_err(said)?;
        let brought: Value = r.into_json().map_err(|e| e.to_string())?;
        serde_json::to_vec_pretty(&with_button(brought, address, button)).map_err(|e| e.to_string())
    }
}

/// The hash of a text of the player, as the page sends it back to say "change that one".
pub fn hash_of(text: &str) -> String {
    hash(text)
}

fn with_button(mut settings: Value, address: &str, button: &str) -> Value {
    let link = json!({"name": button, "url": address, "icon": "palette"});
    match settings["menuLinks"].as_array_mut() {
        Some(all) => all.push(link),
        None => {
            if settings.is_object() {
                settings["menuLinks"] = json!([link]);
            }
        }
    }
    settings
}

/// An error without its address: it could carry what was sent.
fn said(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(status, _) => format!("HTTP {status}"),
        ureq::Error::Transport(t) => t.kind().to_string(),
    }
}

#[cfg(test)]
mod tests;
