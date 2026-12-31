//! How each film and series is, for the panel to say it in words (spec: your-language, R20 and
//! R26 to R28). Only what is not in the language, or lacks something, is listed.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::languages::{ALL, App, Language};
use crate::listening::{Api, ENOUGH, Heard};
use crate::subtitles::{self, Kind};
use crate::waiting::{Wait, Waiting};

/// The name of the file with it, in the folder of state.
pub const FILE: &str = "language-titles.json";

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Found {
    /// In the language, though perhaps something else is missing.
    #[default]
    Language,
    /// In the language, but the file does not say the accent (R13).
    Unconfirmed,
    /// Brought as it was filmed.
    Filmed,
    /// Nothing yet.
    None,
}

/// One film, or one series with all its episodes.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Title {
    /// `radarr` or `sonarr`.
    pub app: String,
    /// The id of the film or series.
    pub id: i64,
    pub name: String,
    /// The original language, by its English name.
    pub original: String,
    pub found: Found,
    /// The id of the language of its profile: a title keeps the one it was asked with (R4).
    pub language: String,
    /// Of a series: how many of its episodes are in the language, and how many there are.
    pub in_language: Option<i64>,
    pub episodes: Option<i64>,
    /// Somebody wants it left as it was filmed (R19).
    pub left: bool,
    /// How many searches of the calendar are done.
    pub searched: usize,
    /// When the next one is, in seconds since 1970. `None` once it is each night.
    pub next: Option<u64>,
    /// Enough downloads were refused: the language is not tried any more (R15).
    pub gave_up: bool,
    pub without_subtitles: bool,
}

/// The file that the panel reads.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shown {
    /// The id of the chosen language. Empty while nobody has answered.
    pub language: String,
    pub subtitles: String,
    /// When the titles were looked at, in seconds since 1970. 0 before the first time.
    pub at: u64,
    pub apps: std::collections::BTreeMap<String, Vec<Title>>,
    pub account: subtitles::State,
    /// There is no site to search in, so nothing can be found (R31).
    pub nowhere: bool,
    /// The day's subtitles ran out: Bazarr goes on later by itself (R24).
    pub out_of_subtitles: bool,
    /// What was left as it is, because somebody changed it (R29).
    pub changed_by_others: Vec<String>,
}

/// Whether an app has no site to search in (R31). Odiseus adds none.
pub fn nowhere(api: &dyn Api) -> Result<bool, String> {
    let all = api.get("indexer")?;
    Ok(!all.as_array().ok_or("no list of sites")?.iter().any(|i| {
        [
            "enableRss",
            "enableAutomaticSearch",
            "enableInteractiveSearch",
        ]
        .iter()
        .any(|on| i[*on] == true)
    }))
}

/// What Bazarr still looks subtitles for, by film or series.
pub fn without_subtitles(bazarr: &dyn subtitles::Api) -> Result<BTreeSet<(Kind, i64)>, String> {
    let mut all = BTreeSet::new();
    for (kind, list, of) in [
        (Kind::Movie, "movies", "radarrId"),
        (Kind::Series, "series", "sonarrSeriesId"),
    ] {
        let answer = bazarr.get(&format!("{list}?length=-1"))?;
        for title in answer["data"].as_array().ok_or("no list of titles")? {
            // Without a profile Bazarr looks for nothing.
            let missing = match kind {
                Kind::Movie => title["missing_subtitles"]
                    .as_array()
                    .is_some_and(|m| !m.is_empty()),
                Kind::Series => title["episodeMissingCount"].as_i64() > Some(0),
            };
            if let (true, false, Some(id)) =
                (missing, title["profileId"].is_null(), title[of].as_i64())
            {
                all.insert((kind, id));
            }
        }
    }
    Ok(all)
}

/// The titles of one app that the panel has something to say of.
pub fn titles(
    app: App,
    api: &dyn Api,
    heard: &Heard,
    waiting: &Waiting,
) -> Result<Vec<Title>, String> {
    let profiles = api.get("qualityprofile")?;
    let ours: BTreeMap<i64, Language> = profiles
        .as_array()
        .ok_or("no list of profiles")?
        .iter()
        .filter_map(|p| {
            let language = ALL.into_iter().find(|l| p["name"] == l.profile_name())?;
            Some((p["id"].as_i64()?, language))
        })
        .collect();
    let (path, name) = match app {
        App::Radarr => ("movie", "radarr"),
        App::Sonarr => ("series", "sonarr"),
    };
    let all = api.get(path)?;
    let mut shown = Vec::new();
    for title in all.as_array().ok_or("no list of titles")? {
        let (Some(id), Some(language)) = (
            title["id"].as_i64(),
            title["qualityProfileId"]
                .as_i64()
                .and_then(|p| ours.get(&p)),
        ) else {
            continue;
        };
        let waits: Vec<(i64, &Wait)> = waiting
            .titles
            .iter()
            .filter(|(unit, w)| match app {
                App::Radarr => **unit == id,
                App::Sonarr => w.title == id,
            })
            .map(|(unit, w)| (*unit, w))
            .collect();
        let mut units = BTreeSet::from([id]);
        if app == App::Sonarr {
            units.clear();
            if !(heard.unconfirmed.is_empty() && heard.wrong.is_empty()) {
                let episodes = api.get(&format!("episode?seriesId={id}"))?;
                let episodes = episodes.as_array().ok_or("no list of episodes")?;
                units.extend(episodes.iter().filter_map(|e| e["id"].as_i64()));
            }
        }
        let unconfirmed = !units.is_disjoint(&heard.unconfirmed);
        let wrong = units.intersection(&heard.wrong).count();
        let found = if wrong > 0 || waits.iter().any(|(_, w)| w.has_file) {
            Found::Filmed
        } else if !waits.is_empty() {
            Found::None
        } else if unconfirmed {
            Found::Unconfirmed
        } else {
            Found::Language
        };
        let episodes = (app == App::Sonarr)
            .then(|| title["statistics"]["episodeCount"].as_i64())
            .flatten();
        shown.push(Title {
            app: name.into(),
            id,
            name: title["title"].as_str().unwrap_or_default().into(),
            original: title["originalLanguage"]["name"]
                .as_str()
                .unwrap_or_default()
                .into(),
            found,
            language: language.id().into(),
            in_language: episodes.map(|n| (n - (waits.len() + wrong) as i64).max(0)),
            episodes,
            left: !waits.is_empty() && waits.iter().all(|(u, _)| waiting.left.contains(u)),
            searched: waits.iter().map(|(_, w)| w.done).max().unwrap_or(0),
            next: waits
                .iter()
                .filter(|(u, _)| !waiting.left.contains(u))
                .filter_map(|(_, w)| w.next())
                .min(),
            gave_up: wrong > 0
                || waits
                    .iter()
                    .any(|(u, _)| heard.refusals.get(u).is_some_and(|n| *n >= ENOUGH)),
            without_subtitles: false,
        });
    }
    Ok(shown)
}

/// Whose ids the titles of this app have in Bazarr.
pub fn kind_of(app: &str) -> Kind {
    match app {
        "radarr" => Kind::Movie,
        _ => Kind::Series,
    }
}

/// Marks what has no subtitles and leaves out what there is nothing to say of.
pub fn finish(titles: &mut Vec<Title>, without: &BTreeSet<(Kind, i64)>) {
    for t in titles.iter_mut() {
        t.without_subtitles = without.contains(&(kind_of(&t.app), t.id));
        // Subtitles are only looked for where the audio is another one, whatever was thought.
        if t.without_subtitles && t.found == Found::Language && t.language != "original" {
            t.found = Found::Filmed;
        }
    }
    titles.retain(|t| t.found != Found::Language || t.without_subtitles);
}

/// The films or episodes of one title that are waited for.
pub fn units_of(app: App, waiting: &Waiting, id: i64) -> BTreeSet<i64> {
    waiting
        .titles
        .iter()
        .filter(|(unit, w)| match app {
            App::Radarr => **unit == id,
            App::Sonarr => w.title == id,
        })
        .map(|(unit, _)| *unit)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    struct Fake;

    struct Sites(Value);

    impl Api for Sites {
        fn get(&self, _: &str) -> Result<Value, String> {
            Ok(self.0.clone())
        }

        fn send(&self, _: &str, _: &str, _: &Value) -> Result<Value, String> {
            Err("only looks".into())
        }
    }

    #[test]
    fn without_a_site_that_is_on_there_is_nowhere_to_search() {
        assert_eq!(nowhere(&Sites(json!([]))), Ok(true));
        let off = json!([{ "enableRss": false, "enableAutomaticSearch": false }]);
        assert_eq!(nowhere(&Sites(off)), Ok(true));
        let on = json!([{ "enableRss": false, "enableInteractiveSearch": true }]);
        assert_eq!(nowhere(&Sites(on)), Ok(false));
    }

    impl Api for Fake {
        fn get(&self, path: &str) -> Result<Value, String> {
            Ok(match path {
                "qualityprofile" => json!([{ "id": 5, "name": "Odiseus: German" },
                                           { "id": 1, "name": "Mine" }]),
                "series" => json!([
                    { "id": 1, "title": "Harbour", "qualityProfileId": 5,
                      "originalLanguage": { "name": "English" },
                      "statistics": { "episodeCount": 6 } },
                    { "id": 2, "title": "Theirs", "qualityProfileId": 1 },
                    { "id": 3, "title": "All well", "qualityProfileId": 5,
                      "statistics": { "episodeCount": 2 } },
                ]),
                other => return Err(other.to_owned()),
            })
        }

        fn send(&self, _: &str, _: &str, _: &Value) -> Result<Value, String> {
            Err("only looks".into())
        }
    }

    #[test]
    fn a_series_is_summed_up_and_what_is_well_is_left_out() {
        let wait = |has_file, done| Wait {
            title: 1,
            has_file,
            done,
            since: 100,
            ..Wait::default()
        };
        let waiting = Waiting {
            titles: [(11, wait(true, 6)), (12, wait(false, 1))].into(),
            left: [11].into(),
            ..Waiting::default()
        };
        let mut all = titles(App::Sonarr, &Fake, &Heard::default(), &waiting).unwrap();
        finish(&mut all, &BTreeSet::new());
        assert_eq!(all.len(), 1);
        let one = &all[0];
        assert_eq!((one.name.as_str(), one.found), ("Harbour", Found::Filmed));
        assert_eq!((one.in_language, one.episodes), (Some(4), Some(6)));
        assert!(!one.left);
        // Only the episode that is not left counts for the next search.
        assert_eq!(one.next, Some(100 + 3 * 3600));
        assert_eq!(units_of(App::Sonarr, &waiting, 1), [11, 12].into());
    }
}
