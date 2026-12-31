//! How each film and series is, for the panel to say it in words (spec: your-language, R20 and
//! R26 to R28). Only what is not in the language, or lacks something, is listed.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::languages::{ALL, App};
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
    /// What was left as it is, because somebody changed it (R29).
    pub changed_by_others: Vec<String>,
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
    let ours: BTreeSet<i64> = profiles
        .as_array()
        .ok_or("no list of profiles")?
        .iter()
        .filter(|p| ALL.into_iter().any(|l| p["name"] == l.profile_name()))
        .filter_map(|p| p["id"].as_i64())
        .collect();
    let (path, name) = match app {
        App::Radarr => ("movie", "radarr"),
        App::Sonarr => ("series", "sonarr"),
    };
    let all = api.get(path)?;
    let mut shown = Vec::new();
    for title in all.as_array().ok_or("no list of titles")? {
        let (Some(id), true) = (
            title["id"].as_i64(),
            title["qualityProfileId"]
                .as_i64()
                .is_some_and(|p| ours.contains(&p)),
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
        let unconfirmed = match app {
            App::Radarr => heard.unconfirmed.contains(&id),
            App::Sonarr => {
                !heard.unconfirmed.is_empty() && {
                    let episodes = api.get(&format!("episode?seriesId={id}"))?;
                    episodes
                        .as_array()
                        .ok_or("no list of episodes")?
                        .iter()
                        .filter_map(|e| e["id"].as_i64())
                        .any(|e| heard.unconfirmed.contains(&e))
                }
            }
        };
        let found = if waits.iter().any(|(_, w)| w.has_file) {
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
            in_language: episodes.map(|n| (n - waits.len() as i64).max(0)),
            episodes,
            left: !waits.is_empty() && waits.iter().all(|(u, _)| waiting.left.contains(u)),
            searched: waits.iter().map(|(_, w)| w.done).max().unwrap_or(0),
            next: waits
                .iter()
                .filter(|(u, _)| !waiting.left.contains(u))
                .filter_map(|(_, w)| w.next())
                .min(),
            gave_up: waits
                .iter()
                .any(|(u, _)| heard.refusals.get(u).is_some_and(|n| *n >= ENOUGH)),
            without_subtitles: false,
        });
    }
    Ok(shown)
}

/// Marks what has no subtitles and leaves out what there is nothing to say of.
pub fn finish(titles: &mut Vec<Title>, without: &BTreeSet<(Kind, i64)>) {
    for t in titles.iter_mut() {
        let kind = match t.app.as_str() {
            "radarr" => Kind::Movie,
            _ => Kind::Series,
        };
        t.without_subtitles = without.contains(&(kind, t.id));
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
