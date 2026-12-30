//! Subtitles for what is not heard in the home's language (spec: your-language, R21 to R25).
//!
//! Bazarr does the work: it uses those inside the file first, looks for the rest in
//! OpenSubtitles.com and tries again every few hours, also after the day's limit. Odiseus
//! only tells it which titles want which language, and with which account.
//!
//! It adds and never takes away (R29, R30): profiles, providers and accounts of the user
//! stay, and so does the profile of a title that already has one.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::languages::{ALL, Language};
use crate::listening;

/// What Odiseus asks of Bazarr. A form may repeat a name, for lists.
pub trait Api {
    fn get(&self, path: &str) -> Result<Value, String>;
    fn post(&self, path: &str, form: &[(&str, &str)]) -> Result<(), String>;
}

impl Api for crate::media::Bazarr {
    fn get(&self, path: &str) -> Result<Value, String> {
        crate::media::Bazarr::get(self, path)
    }

    fn post(&self, path: &str, form: &[(&str, &str)]) -> Result<(), String> {
        crate::media::Bazarr::post(self, path, form)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    Movie,
    Series,
}

/// Bazarr's code of the language. As it was filmed is not one.
fn code(language: Language) -> Option<&'static str> {
    match language {
        Language::SpanishSpain => Some("es"),
        Language::FrenchFrance => Some("fr"),
        Language::German => Some("de"),
        Language::Italian => Some("it"),
        Language::English => Some("en"),
        Language::AsFilmed => None,
    }
}

/// The films or series of one app that ask for subtitles, by the language of their profile.
/// One that is "as it was filmed" by choice (R3) has them in the home's language, when the
/// home has only one.
pub fn titles(
    kind: Kind,
    arr: &dyn listening::Api,
) -> Result<BTreeMap<(Kind, i64), Language>, String> {
    let profiles = arr.get("qualityprofile")?;
    let profiles: BTreeMap<i64, Language> = profiles
        .as_array()
        .ok_or("no list of profiles")?
        .iter()
        .filter_map(|p| {
            let language = ALL.into_iter().find(|l| p["name"] == l.profile_name())?;
            Some((p["id"].as_i64()?, language))
        })
        .collect();
    if profiles.is_empty() {
        return Ok(BTreeMap::new());
    }
    let homes: Vec<Language> = profiles
        .values()
        .copied()
        .filter(|l| *l != Language::AsFilmed)
        .collect();
    let path = match kind {
        Kind::Movie => "movie",
        Kind::Series => "series",
    };
    let all = arr.get(path)?;
    Ok(all
        .as_array()
        .ok_or("no list of titles")?
        .iter()
        .filter_map(|t| {
            let language = *profiles.get(&t["qualityProfileId"].as_i64()?)?;
            let language = match (language, homes.as_slice()) {
                (Language::AsFilmed, [home]) => *home,
                (Language::AsFilmed, _) => return None,
                (language, _) => language,
            };
            Some(((kind, t["id"].as_i64()?), language))
        })
        .collect())
}

/// The account of OpenSubtitles.com (R22). Its password is a secret of Odiseus (R23).
pub struct Account<'a> {
    pub user: &'a str,
    pub password: &'a str,
}

/// What Odiseus already told Bazarr. What the user changes afterwards stays (R29).
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Told {
    /// The account it last wrote, as a fingerprint.
    pub account: Option<String>,
    /// Titles that were given a profile, or had one. Taking it away is respected.
    pub titles: BTreeSet<(Kind, i64)>,
}

fn fingerprint(user: &str, password: &str) -> String {
    Sha256::digest(format!("{user}\0{password}"))
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The language profiles of Bazarr for these languages, by id. Those that are missing are
/// created, along with those the user has, which the same call would otherwise remove.
fn profiles(
    bazarr: &dyn Api,
    languages: &BTreeSet<&'static str>,
    names: &BTreeMap<&'static str, &'static str>,
) -> Result<BTreeMap<&'static str, i64>, String> {
    let have = bazarr.get("system/languages/profiles")?;
    let mut all = have.as_array().ok_or("no list of profiles")?.clone();
    let mut ids = BTreeMap::new();
    let mut next = all.iter().filter_map(|p| p["profileId"].as_i64()).max();
    let mut added = false;
    for code in languages {
        let name = names[code];
        let found = all.iter().find(|p| p["name"] == name);
        if let Some(id) = found.and_then(|p| p["profileId"].as_i64()) {
            ids.insert(*code, id);
            continue;
        }
        let id = next.map_or(1, |n| n + 1);
        next = Some(id);
        added = true;
        ids.insert(*code, id);
        // None when the audio is already in the language.
        all.push(json!({
            "profileId": id, "name": name, "cutoff": null, "originalFormat": null,
            "mustContain": [], "mustNotContain": [], "tag": null,
            "items": [{ "id": 1, "language": code, "audio_exclude": "True",
                        "audio_only_include": "False", "hi": "False", "forced": "False" }],
        }));
    }
    if added {
        let listed = bazarr.get("system/languages")?;
        let mut enabled: BTreeSet<&str> = listed
            .as_array()
            .ok_or("no list of languages")?
            .iter()
            .filter(|l| l["enabled"] == json!(true))
            .filter_map(|l| l["code2"].as_str())
            .collect();
        enabled.extend(languages);
        let text = Value::Array(all).to_string();
        let mut form: Vec<(&str, &str)> =
            enabled.iter().map(|c| ("languages-enabled", *c)).collect();
        form.push(("languages-profiles", &text));
        bazarr.post("system/settings", &form)?;
    }
    Ok(ids)
}

/// Turns OpenSubtitles.com on with the account of the home. Only the first time, and when
/// the home changes its account: what the user set in Bazarr is not written over.
fn provider(bazarr: &dyn Api, account: &Account, told: &mut Told) -> Result<(), String> {
    const NAME: &str = "opensubtitlescom";
    let wanted = fingerprint(account.user, account.password);
    if told.account.as_ref() == Some(&wanted) {
        return Ok(());
    }
    let settings = bazarr.get("system/settings")?;
    let current = &settings[NAME];
    let user = current["username"].as_str().unwrap_or_default();
    let password = current["password"].as_str().unwrap_or_default();
    let mut providers: Vec<&str> = settings["general"]["enabled_providers"]
        .as_array()
        .ok_or("no list of providers")?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let on = providers.contains(&NAME);
    let untouched = match &told.account {
        None => user.is_empty(),
        Some(written) => on && *written == fingerprint(user, password),
    };
    if !untouched {
        // Already so, by hand or by a look that could not remember it.
        if on && user == account.user && password == account.password {
            told.account = Some(wanted);
            return Ok(());
        }
        return Err("the OpenSubtitles.com account in Bazarr was set by hand and stays".into());
    }
    if !on {
        providers.push(NAME);
    }
    let mut form: Vec<(&str, &str)> = providers
        .into_iter()
        .map(|p| ("settings-general-enabled_providers", p))
        .collect();
    form.push(("settings-opensubtitlescom-username", account.user));
    form.push(("settings-opensubtitlescom-password", account.password));
    bazarr.post("system/settings", &form)?;
    told.account = Some(wanted);
    Ok(())
}

/// Gives each title that never had a profile in Bazarr the one of its language.
fn assign(
    bazarr: &dyn Api,
    wanted: &BTreeMap<(Kind, i64), Language>,
    ids: &BTreeMap<&'static str, i64>,
    told: &mut Told,
) -> Result<(), String> {
    for (kind, list, id_of, parameter) in [
        (Kind::Movie, "movies", "radarrId", "radarrid"),
        (Kind::Series, "series", "sonarrSeriesId", "seriesid"),
    ] {
        if !wanted
            .keys()
            .any(|k| k.0 == kind && !told.titles.contains(k))
        {
            continue;
        }
        let answer = bazarr.get(&format!("{list}?length=-1"))?;
        let titles = answer["data"].as_array().ok_or("no list of titles")?;
        // What Bazarr does not know yet gets its profile in a later look.
        for title in titles {
            let Some(id) = title[id_of].as_i64() else {
                continue;
            };
            let Some(profile) = wanted.get(&(kind, id)).and_then(|l| ids.get(code(*l)?)) else {
                continue;
            };
            if told.titles.contains(&(kind, id)) {
                continue;
            }
            if title["profileId"].is_null() {
                bazarr.post(&format!("{list}?{parameter}={id}&profileid={profile}"), &[])?;
            }
            told.titles.insert((kind, id));
        }
    }
    Ok(())
}

/// One look at Bazarr. Without titles that ask for a language it does nothing.
pub fn look(
    bazarr: &dyn Api,
    wanted: &BTreeMap<(Kind, i64), Language>,
    account: Option<&Account>,
    told: &mut Told,
) -> Result<(), String> {
    let names: BTreeMap<&str, &str> = wanted
        .values()
        .filter_map(|l| Some((code(*l)?, l.profile_name())))
        .collect();
    if names.is_empty() {
        return Ok(());
    }
    let languages = names.keys().copied().collect();
    let ids = profiles(bazarr, &languages, &names)?;
    // The titles get their profile even when the account cannot be written.
    let account = account.map_or(Ok(()), |a| provider(bazarr, a, told));
    assign(bazarr, wanted, &ids, told)?;
    account
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// The path and the form of one call.
    type Sent = (String, Vec<(String, String)>);

    struct Fake {
        profiles: Value,
        settings: Value,
        movies: Value,
        sent: RefCell<Vec<Sent>>,
    }

    impl Api for Fake {
        fn get(&self, path: &str) -> Result<Value, String> {
            Ok(match path {
                "system/languages/profiles" => self.profiles.clone(),
                "system/settings" => self.settings.clone(),
                "system/languages" => json!([{ "code2": "en", "enabled": true },
                                             { "code2": "es", "enabled": false }]),
                "movies?length=-1" => json!({ "data": self.movies }),
                other => return Err(other.to_owned()),
            })
        }

        fn post(&self, path: &str, form: &[(&str, &str)]) -> Result<(), String> {
            let form = form
                .iter()
                .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
                .collect();
            self.sent.borrow_mut().push((path.to_owned(), form));
            Ok(())
        }
    }

    fn fake() -> Fake {
        Fake {
            profiles: json!([{ "profileId": 4, "name": "Mine", "items": [] }]),
            settings: json!({ "general": { "enabled_providers": ["podnapisi"] },
                              "opensubtitlescom": { "username": "", "password": "" } }),
            movies: json!([{ "radarrId": 1, "profileId": null },
                           { "radarrId": 2, "profileId": 4 },
                           { "radarrId": 3, "profileId": null }]),
            sent: RefCell::default(),
        }
    }

    fn wanted() -> BTreeMap<(Kind, i64), Language> {
        [1, 2]
            .map(|id| ((Kind::Movie, id), Language::SpanishSpain))
            .into()
    }

    const ACCOUNT: Account = Account {
        user: "home",
        password: "invented",
    };

    #[test]
    fn a_profile_and_the_account_are_added_and_what_the_user_has_stays() {
        let fake = fake();
        let mut told = Told::default();
        look(&fake, &wanted(), Some(&ACCOUNT), &mut told).unwrap();
        let sent = fake.sent.borrow();
        let value = |n: usize, name: &str| -> Vec<&str> {
            sent[n]
                .1
                .iter()
                .filter(|(a, _)| a == name)
                .map(|(_, b)| b.as_str())
                .collect()
        };
        assert_eq!(value(0, "languages-enabled"), ["en", "es"]);
        let profiles: Value = serde_json::from_str(value(0, "languages-profiles")[0]).unwrap();
        assert_eq!(profiles[0]["name"], "Mine");
        assert_eq!(profiles[1]["profileId"], 5);
        assert_eq!(profiles[1]["items"][0]["language"], "es");
        assert_eq!(
            value(1, "settings-general-enabled_providers"),
            ["podnapisi", "opensubtitlescom"]
        );
        // Only the title without a profile of its own.
        assert_eq!(sent[2].0, "movies?radarrid=1&profileid=5");
        assert_eq!(sent.len(), 3);
    }

    #[test]
    fn what_the_user_changes_afterwards_stays() {
        let mut fake = fake();
        let mut told = Told::default();
        look(&fake, &wanted(), Some(&ACCOUNT), &mut told).unwrap();
        fake.sent.borrow_mut().clear();
        fake.profiles = json!([{ "profileId": 5,
            "name": Language::SpanishSpain.profile_name() }]);
        // Turned off, another password, and a title left without subtitles.
        fake.settings = json!({ "general": { "enabled_providers": [] },
            "opensubtitlescom": { "username": "home", "password": "theirs" } });
        look(&fake, &wanted(), Some(&ACCOUNT), &mut told).unwrap();
        assert!(fake.sent.borrow().is_empty());
        // A new account of the home does not write over that either, and says so.
        let new = Account {
            user: "home",
            password: "new",
        };
        assert!(look(&fake, &wanted(), Some(&new), &mut told).is_err());
        assert!(fake.sent.borrow().is_empty());
    }

    #[test]
    fn another_account_found_the_first_time_is_left_alone() {
        let mut fake = fake();
        fake.settings["opensubtitlescom"]["username"] = json!("theirs");
        assert!(look(&fake, &wanted(), Some(&ACCOUNT), &mut Told::default()).is_err());
        let sent = fake.sent.borrow();
        assert!(
            !sent
                .iter()
                .flat_map(|s| &s.1)
                .any(|f| f.0.starts_with("settings-"))
        );
    }

    #[test]
    fn without_titles_that_ask_for_a_language_nothing_is_asked_of_bazarr() {
        let fake = fake();
        look(
            &fake,
            &BTreeMap::new(),
            Some(&ACCOUNT),
            &mut Told::default(),
        )
        .unwrap();
        assert!(fake.sent.borrow().is_empty());
    }

    #[test]
    fn a_title_as_filmed_by_choice_has_the_subtitles_of_the_home() {
        struct Arr(Vec<Language>);
        impl listening::Api for Arr {
            fn get(&self, path: &str) -> Result<Value, String> {
                Ok(match path {
                    "qualityprofile" => Value::Array(
                        self.0
                            .iter()
                            .enumerate()
                            .map(|(n, l)| json!({ "id": n, "name": l.profile_name() }))
                            .collect(),
                    ),
                    _ => json!([{ "id": 9, "qualityProfileId": 0 }]),
                })
            }

            fn send(&self, _: &str, _: &str, _: &Value) -> Result<Value, String> {
                Err("only looks".into())
            }
        }
        let one = Arr(vec![Language::AsFilmed, Language::German]);
        assert_eq!(
            titles(Kind::Movie, &one).unwrap()[&(Kind::Movie, 9)],
            Language::German
        );
        let two = Arr(vec![
            Language::AsFilmed,
            Language::German,
            Language::Italian,
        ]);
        assert!(titles(Kind::Movie, &two).unwrap().is_empty());
    }
}
