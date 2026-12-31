//! The language the home chose for films and series (spec: your-language, R1 to R4).
//!
//! Odiseus writes the profile of that language in Radarr and Sonarr, and the one of "as it was
//! filmed", which is needed when the language is not found (R17). Seerr asks for everything
//! new with the chosen one. What is already in the library keeps its profile (R4).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::languages::{Language, Records};

/// The name under which it is kept in the state.
pub const SETTING: &str = "language";

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    /// The id of the chosen language. Empty until somebody answers, and nothing is done (R30).
    pub language: String,
    /// The id of the language of the subtitles of what is heard as it was filmed.
    pub subtitles: String,
    /// What Odiseus left in each app, to tell its work from a change by others (R29).
    pub records: BTreeMap<String, Records>,
    /// Names of what was left as it is, because somebody changed it.
    pub changed_by_others: Vec<String>,
}

impl Choice {
    pub fn language(&self) -> Option<Language> {
        Language::from_id(&self.language)
    }

    pub fn subtitles(&self) -> Option<Language> {
        Language::from_id(&self.subtitles)
    }

    /// Takes a new answer. The subtitles are in the chosen language; who wants everything as
    /// it was filmed says in which one, and it cannot be that.
    pub fn answer(&mut self, language: &str, subtitles: Option<&str>) -> Result<Language, String> {
        let chosen = Language::from_id(language).ok_or("that is not a language of Odiseus")?;
        let subtitles = match (chosen, subtitles) {
            (Language::AsFilmed, Some(id)) => Language::from_id(id)
                .filter(|l| *l != Language::AsFilmed)
                .ok_or("that is not a language for subtitles")?,
            (Language::AsFilmed, None) => {
                return Err("say in which language the subtitles are".into());
            }
            (chosen, _) => chosen,
        };
        chosen.id().clone_into(&mut self.language);
        subtitles.id().clone_into(&mut self.subtitles);
        Ok(chosen)
    }
}

/// What Odiseus asks of Seerr.
pub trait Seerr {
    fn get(&self, path: &str) -> Result<Value, String>;
    fn put(&self, path: &str, body: Value) -> Result<(), String>;
}

impl Seerr for crate::media::Seerr {
    fn get(&self, path: &str) -> Result<Value, String> {
        crate::media::Seerr::get(self, path)
    }

    fn put(&self, path: &str, body: Value) -> Result<(), String> {
        self.send("PUT", path, Some(body)).map(drop)
    }
}

/// Makes Seerr ask with this profile what is asked for from now on. `kind` is `radarr` or
/// `sonarr`, and `name` how Odiseus called that server there. The rest of it stays.
pub fn default_profile(
    seerr: &dyn Seerr,
    kind: &str,
    name: &str,
    id: i64,
    profile: &str,
) -> Result<(), String> {
    let all = seerr.get(&format!("settings/{kind}"))?;
    let mut server = all
        .as_array()
        .and_then(|a| a.iter().find(|s| s["name"] == name))
        .cloned()
        .ok_or_else(|| format!("{name} is not connected to Seerr"))?;
    let at = server["id"].as_i64().ok_or("a server without an id")?;
    let fields = server.as_object_mut().ok_or("not a server")?;
    // It is in the address, and Seerr refuses it in the body.
    fields.remove("id");
    fields.insert("activeProfileId".into(), json!(id));
    fields.insert("activeProfileName".into(), json!(profile));
    // Japanese animation follows the same rule (R17).
    if kind == "sonarr" {
        fields.insert("activeAnimeProfileId".into(), json!(id));
        fields.insert("activeAnimeProfileName".into(), json!(profile));
    }
    seerr.put(&format!("settings/{kind}/{at}"), server)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Fake(RefCell<Vec<(String, Value)>>);

    impl Seerr for Fake {
        fn get(&self, _: &str) -> Result<Value, String> {
            Ok(json!([{ "id": 0, "name": "theirs", "activeProfileId": 1 },
                      { "id": 3, "name": "sonarr", "activeProfileId": 1,
                        "activeDirectory": "/data/media/tv" }]))
        }

        fn put(&self, path: &str, body: Value) -> Result<(), String> {
            self.0.borrow_mut().push((path.to_owned(), body));
            Ok(())
        }
    }

    #[test]
    fn only_the_profile_of_the_server_of_odiseus_changes() {
        let fake = Fake(RefCell::default());
        default_profile(&fake, "sonarr", "sonarr", 7, "Odiseus: German").unwrap();
        let sent = fake.0.borrow();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].0, "settings/sonarr/3");
        assert_eq!(sent[0].1["activeProfileId"], 7);
        assert_eq!(sent[0].1["activeAnimeProfileId"], 7);
        assert_eq!(sent[0].1["activeDirectory"], "/data/media/tv");
        assert!(sent[0].1.get("id").is_none());
        assert!(default_profile(&fake, "radarr", "radarr", 7, "x").is_err());
    }

    #[test]
    fn as_filmed_needs_a_language_for_the_subtitles() {
        let mut choice = Choice::default();
        assert!(choice.answer("original", None).is_err());
        assert!(choice.answer("original", Some("original")).is_err());
        assert!(choice.answer("xx", None).is_err());
        assert!(choice.language().is_none());
        choice.answer("original", Some("es-ES")).unwrap();
        assert_eq!(choice.language(), Some(Language::AsFilmed));
        assert_eq!(choice.subtitles(), Some(Language::SpanishSpain));
        choice.answer("de", Some("es-ES")).unwrap();
        assert_eq!(choice.subtitles(), Some(Language::German));
    }
}
