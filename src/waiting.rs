//! What is not in the language is searched for again, and meanwhile it arrives as it was
//! filmed (spec: your-language, R15 and R17 to R20).
//!
//! A film or an episode of a language profile that has no file is searched for 1 and 3 hours
//! after it was first seen. If there is still nothing, its profile is changed to "as it was
//! filmed" for the length of one search and put back, so that the app goes on looking for the
//! language: 8, 24, 48 and 72 hours after, and then once each night. When it appears, the app
//! takes it as a better file, and `listening` checks its audio.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::languages::{ALL, App, Language, MIN_SCORE};
use crate::listening::{Api, ENOUGH, Heard};

const HOUR: u64 = 3600;
/// Hours after a title is first seen at which it is searched for in its language.
const AT: [u64; 6] = [1, 3, 8, 24, 48, 72];
/// From this step on (3 hours), what is still missing is brought as it was filmed.
const FILMED_FROM: usize = 2;
/// Searches of one look. Others need the apps too: the rest wait for the next look.
const PER_LOOK: usize = 5;
/// Seconds that a search is waited for.
const PATIENCE: u32 = 120;

/// One film or episode that is not in its language yet.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wait {
    /// When it was first seen wanting a file, in seconds since 1970.
    pub since: u64,
    /// Steps of the calendar already done.
    pub done: usize,
    /// The last search.
    pub last: u64,
    /// Whether it was already searched as it was filmed.
    pub filmed: bool,
}

/// What is remembered between looks, for one app.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Waiting {
    /// By film or episode id.
    pub titles: BTreeMap<i64, Wait>,
    /// Films or series whose profile is changed for a search, with the two profiles: the
    /// one to put back and the one it has meanwhile.
    pub swapped: BTreeMap<i64, (i64, i64)>,
    /// Films or episodes that somebody wants to leave as they were filmed (R19).
    pub left: BTreeSet<i64>,
}

#[derive(Debug, Clone, Copy)]
pub struct Now<'a> {
    pub seconds: u64,
    /// The same moment as the apps write it (RFC 3339, UTC).
    pub text: &'a str,
    /// The hour of the day where the server is, 0 to 23.
    pub hour: u32,
}

/// Keeps what is remembered. Called before a profile is changed, so that it is put back
/// even if the server stops in the middle.
pub type Save<'a> = dyn FnMut(&Waiting) -> Result<(), String> + 'a;

/// One film or episode that could be searched for.
struct Unit {
    id: i64,
    /// The film or series.
    title: i64,
    season: i64,
    /// Its language profile.
    profile: i64,
    /// The points of its file, when it has one.
    file: Option<i64>,
}

fn list(api: &dyn Api, path: &str) -> Result<Vec<Value>, String> {
    match api.get(path)? {
        Value::Array(a) => Ok(a),
        _ => Err(format!("expected a list from {path}")),
    }
}

/// The steps of the calendar that are due, counting those already done.
fn due(wait: &Wait, now: &Now) -> Option<usize> {
    let age = now.seconds.saturating_sub(wait.since);
    let count = AT.iter().filter(|h| age >= **h * HOUR).count();
    if count > wait.done {
        return Some(count);
    }
    // Once each night; and after a day and a half without one, at any hour.
    let quiet = now.seconds.saturating_sub(wait.last);
    let night = (2..6).contains(&now.hour) && quiet >= 12 * HOUR;
    (count == AT.len() && (night || quiet >= 36 * HOUR)).then_some(count)
}

fn editor(app: App, api: &dyn Api, title: i64, profile: i64) -> Result<(), String> {
    let (path, ids) = match app {
        App::Radarr => ("movie/editor", "movieIds"),
        App::Sonarr => ("series/editor", "seriesIds"),
    };
    api.send(
        "PUT",
        path,
        &json!({ ids: [title], "qualityProfileId": profile }),
    )
    .map(drop)
}

/// Puts back the profiles that a search left changed. Before anything else looks at the apps.
pub fn restore(
    app: App,
    api: &dyn Api,
    waiting: &mut Waiting,
    save: &mut Save,
) -> Result<(), String> {
    if waiting.swapped.is_empty() {
        return Ok(());
    }
    let (path, _) = names(app);
    let all = list(api, path)?;
    for (title, (from, to)) in waiting.swapped.clone() {
        // Gone, or somebody chose another profile meanwhile: it stays as they left it.
        let ours = all
            .iter()
            .any(|t| t["id"] == title && t["qualityProfileId"] == to);
        if ours {
            editor(app, api, title, from)?;
        }
        waiting.swapped.remove(&title);
        save(waiting)?;
    }
    Ok(())
}

fn names(app: App) -> (&'static str, &'static str) {
    match app {
        App::Radarr => ("movie", "movieId"),
        App::Sonarr => ("series", "seriesId"),
    }
}

/// Runs a command of the app and waits for it.
fn command(api: &dyn Api, body: &Value) -> Result<(), String> {
    let sent = api.send("POST", "command", body)?;
    let id = sent["id"].as_i64().ok_or("the search did not start")?;
    for n in 0..PATIENCE {
        if n > 0 {
            std::thread::sleep(Duration::from_secs(1));
        }
        match api.get(&format!("command/{id}"))?["status"].as_str() {
            Some("completed") => return Ok(()),
            Some("queued" | "started") => {}
            other => return Err(format!("the search ended as {other:?}")),
        }
    }
    Err("the search takes too long".into())
}

/// The points of each download of the queue, by film or episode.
fn queued(app: App, api: &dyn Api) -> Result<Vec<(i64, i64, i64)>, String> {
    let unit = match app {
        App::Radarr => "movieId",
        App::Sonarr => "episodeId",
    };
    let page = api.get("queue?page=1&pageSize=1000")?;
    let records = page["records"].as_array().ok_or("no queue")?;
    Ok(records
        .iter()
        .filter_map(|r| {
            // Without points it is taken as in the language: nothing else is brought.
            let points = r["customFormatScore"].as_i64().unwrap_or(MIN_SCORE);
            Some((r[unit].as_i64()?, points, r["id"].as_i64()?))
        })
        .collect())
}

/// What the films or series of a language profile have.
#[derive(Default)]
struct Found {
    units: Vec<Unit>,
    /// Seasons with some file: they are not asked for whole.
    seasons: BTreeSet<(i64, i64)>,
    /// Episodes with a file.
    files: BTreeSet<i64>,
}

fn units(
    app: App,
    api: &dyn Api,
    profiles: &BTreeMap<i64, Language>,
    waiting: &Waiting,
    now: &Now,
) -> Result<Found, String> {
    let (path, of) = names(app);
    let mut found = Found::default();
    for title in list(api, path)? {
        let (Some(id), Some(profile)) = (title["id"].as_i64(), title["qualityProfileId"].as_i64())
        else {
            continue;
        };
        let asks = profiles
            .get(&profile)
            .is_some_and(|l| *l != Language::AsFilmed);
        if !asks || title["monitored"] != json!(true) {
            continue;
        }
        let unit = |unit, season, file| Unit {
            id: unit,
            title: id,
            season,
            profile,
            file,
        };
        // A file whose points cannot be known is taken as in the language.
        let points = |files: &[Value], file: &Value| {
            let found = files.iter().find(|f| f["id"] == *file);
            found
                .and_then(|f| f["customFormatScore"].as_i64())
                .unwrap_or(MIN_SCORE)
        };
        match app {
            App::Radarr => {
                if title["hasFile"] == json!(true) {
                    // What was there before is not searched again (R4).
                    if waiting.titles.contains_key(&id) {
                        let files = list(api, &format!("moviefile?{of}={id}"))?;
                        found
                            .units
                            .push(unit(id, 0, Some(points(&files, &title["movieFileId"]))));
                    }
                } else if title["isAvailable"] == json!(true) {
                    found.units.push(unit(id, 0, None));
                }
            }
            App::Sonarr => {
                let episodes = list(api, &format!("episode?{of}={id}"))?;
                let mut files = None;
                for episode in &episodes {
                    let (Some(e), Some(season)) =
                        (episode["id"].as_i64(), episode["seasonNumber"].as_i64())
                    else {
                        continue;
                    };
                    if episode["hasFile"] == json!(true) {
                        found.seasons.insert((id, season));
                        found.files.insert(e);
                        if waiting.titles.contains_key(&e) {
                            if files.is_none() {
                                files = Some(list(api, &format!("episodefile?{of}={id}"))?);
                            }
                            let files = files.as_deref().unwrap_or_default();
                            let file = points(files, &episode["episodeFileId"]);
                            found.units.push(unit(e, season, Some(file)));
                        }
                    } else if episode["monitored"] == json!(true)
                        && episode["airDateUtc"].as_str().is_some_and(|d| d < now.text)
                    {
                        found.units.push(unit(e, season, None));
                    }
                }
            }
        }
    }
    Ok(found)
}

/// The searches of the episodes of one season, or of one film.
struct Group<'a> {
    units: Vec<(&'a Unit, usize)>,
    /// Every episode of the season that could be wanted is here, and none has a file.
    whole: bool,
}

fn search(app: App, group: &Group, units: &[&Unit]) -> Vec<Value> {
    let ids: Vec<i64> = units.iter().map(|u| u.id).collect();
    match app {
        App::Radarr => vec![json!({ "name": "MoviesSearch", "movieIds": ids })],
        App::Sonarr if group.whole && ids.len() > 1 => {
            let first = group.units[0].0;
            vec![json!({ "name": "SeasonSearch", "seriesId": first.title,
                         "seasonNumber": first.season })]
        }
        // One by one: a search of one episode takes no pack of its whole season, which
        // could write over episodes that are already in the language.
        App::Sonarr => ids
            .iter()
            .map(|id| json!({ "name": "EpisodeSearch", "episodeIds": [id] }))
            .collect(),
    }
}

/// Searches one group: in its language, and if nothing comes and it is time, as filmed.
#[allow(clippy::too_many_arguments)]
fn work(
    app: App,
    api: &dyn Api,
    group: &Group,
    heard: &Heard,
    waiting: &mut Waiting,
    filmed_profile: Option<i64>,
    save: &mut Save,
    brought: &mut Vec<i64>,
) -> Result<(), String> {
    let gave_up = |u: &Unit| heard.refusals.get(&u.id).is_some_and(|n| *n >= ENOUGH);
    // After enough refusals the language is not tried any more (R15).
    let in_language: Vec<&Unit> = group
        .units
        .iter()
        .map(|(u, _)| *u)
        .filter(|u| !gave_up(u))
        .collect();
    if !in_language.is_empty() {
        for body in search(app, group, &in_language) {
            command(api, &body)?;
        }
    }
    let downloading: BTreeSet<i64> = queued(app, api)?.into_iter().map(|q| q.0).collect();
    let missing: Vec<&Unit> = group
        .units
        .iter()
        .filter(|(u, step)| (*step >= FILMED_FROM || gave_up(u)) && u.file.is_none())
        .map(|(u, _)| *u)
        .filter(|u| !downloading.contains(&u.id))
        .collect();
    let Some(first) = missing.first() else {
        return Ok(());
    };
    let filmed = filmed_profile.ok_or("the profile to bring it as it was filmed is missing")?;
    waiting.swapped.insert(first.title, (first.profile, filmed));
    save(waiting)?;
    let done = editor(app, api, first.title, filmed).and_then(|()| {
        search(app, group, &missing)
            .iter()
            .try_for_each(|body| command(api, body))
    });
    // Back even when the search failed. If this fails too, the next look does it.
    editor(app, api, first.title, first.profile)?;
    waiting.swapped.remove(&first.title);
    save(waiting)?;
    done?;
    for unit in missing {
        if let Some(wait) = waiting.titles.get_mut(&unit.id) {
            wait.filmed = true;
            brought.push(unit.id);
        }
    }
    Ok(())
}

/// What one look did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Looked {
    /// Films or episodes searched for as they were filmed.
    pub filmed: Vec<i64>,
    pub problems: Vec<String>,
}

/// One look at one app. The caller keeps `waiting`, also when something failed, and has
/// already called [`restore`].
pub fn look(
    app: App,
    api: &dyn Api,
    heard: &Heard,
    waiting: &mut Waiting,
    now: &Now,
    save: &mut Save,
) -> Result<Looked, String> {
    let mut looked = Looked::default();
    let all = list(api, "qualityprofile")?;
    let profiles: BTreeMap<i64, Language> = all
        .iter()
        .filter_map(|p| {
            let language = ALL.into_iter().find(|l| p["name"] == l.profile_name())?;
            Some((p["id"].as_i64()?, language))
        })
        .collect();
    let filmed = profiles
        .iter()
        .find(|p| *p.1 == Language::AsFilmed)
        .map(|p| *p.0);
    if profiles.values().all(|l| *l == Language::AsFilmed) {
        return Ok(looked);
    }
    let found = units(app, api, &profiles, waiting, now)?;
    let units = &found.units;

    // Arrived in the language, or nothing to wait for any more.
    let waits: BTreeSet<i64> = units
        .iter()
        .filter(|u| u.file.is_none_or(|points| points < MIN_SCORE))
        .map(|u| u.id)
        .collect();
    waiting.titles.retain(|id, _| waits.contains(id));

    let queue = queued(app, api)?;
    let coming: BTreeSet<i64> = queue
        .iter()
        .filter(|q| q.1 >= MIN_SCORE)
        .map(|q| q.0)
        .collect();
    let mut groups: BTreeMap<(i64, i64), Group> = BTreeMap::new();
    for unit in units.iter().filter(|u| waits.contains(&u.id)) {
        let wait = waiting.titles.entry(unit.id).or_insert_with(|| Wait {
            since: now.seconds,
            ..Wait::default()
        });
        if waiting.left.contains(&unit.id) || coming.contains(&unit.id) {
            continue;
        }
        let gave_up = heard.refusals.get(&unit.id).is_some_and(|n| *n >= ENOUGH);
        let step = match due(wait, now) {
            Some(step) => step,
            // Enough refusals: as it was filmed at once, without waiting for the calendar.
            None if gave_up && !wait.filmed && unit.file.is_none() => wait.done,
            None => continue,
        };
        // With enough refusals and a file already, there is nothing left to search.
        if gave_up && unit.file.is_some() {
            continue;
        }
        let group = groups
            .entry((unit.title, unit.season))
            .or_insert_with(|| Group {
                units: Vec::new(),
                whole: false,
            });
        group.units.push((unit, step));
    }
    for (key, group) in &mut groups {
        let wanted = units.iter().filter(|u| (u.title, u.season) == *key).count();
        group.whole = !found.seasons.contains(key) && group.units.len() == wanted;
    }
    for group in groups.values().take(PER_LOOK) {
        let done = work(
            app,
            api,
            group,
            heard,
            waiting,
            filmed,
            save,
            &mut looked.filmed,
        );
        match done {
            Ok(()) => {
                for (unit, step) in &group.units {
                    if let Some(wait) = waiting.titles.get_mut(&unit.id) {
                        wait.done = *step;
                        wait.last = now.seconds;
                    }
                }
            }
            Err(e) => looked.problems.push(e),
        }
    }
    // A search as it was filmed must not write over a file that is not waited for: one in
    // the language, or one that was there before.
    if !looked.filmed.is_empty() && app == App::Sonarr {
        for (unit, points, id) in queued(app, api)? {
            if points < MIN_SCORE && found.files.contains(&unit) && !waits.contains(&unit) {
                api.send(
                    "DELETE",
                    &format!(
                        "queue/{id}?removeFromClient=true&blocklist=false&skipRedownload=true"
                    ),
                    &Value::Null,
                )?;
            }
        }
    }
    Ok(looked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const DAY: u64 = 24 * HOUR;
    const START: u64 = 1000 * DAY;

    /// An app with what is in it. It notes what it is told, and applies profile changes.
    struct Fake {
        app: App,
        titles: RefCell<Vec<Value>>,
        episodes: Vec<Value>,
        files: Vec<Value>,
        queue: RefCell<Vec<Value>>,
        /// What a search as it was filmed leaves in the queue.
        offers: Vec<Value>,
        sent: RefCell<Vec<String>>,
    }

    impl Fake {
        fn profile(&self) -> i64 {
            self.titles.borrow()[0]["qualityProfileId"]
                .as_i64()
                .unwrap()
        }

        /// What was asked since the last time, without the answers it gave.
        fn told(&self) -> Vec<String> {
            self.sent.borrow_mut().drain(..).collect()
        }
    }

    impl Api for Fake {
        fn get(&self, path: &str) -> Result<Value, String> {
            let start = path.split(['?', '/']).next().unwrap_or_default();
            Ok(match start {
                "qualityprofile" => json!([
                    { "id": 1, "name": "Any" },
                    { "id": 7, "name": Language::SpanishSpain.profile_name() },
                    { "id": 8, "name": Language::AsFilmed.profile_name() },
                ]),
                "movie" | "series" => json!(*self.titles.borrow()),
                "episode" => json!(self.episodes),
                "moviefile" | "episodefile" => json!(self.files),
                "queue" => json!({ "records": *self.queue.borrow() }),
                "command" => json!({ "status": "completed" }),
                other => return Err(other.to_owned()),
            })
        }

        fn send(&self, method: &str, path: &str, body: &Value) -> Result<Value, String> {
            let said = match path {
                "command" => {
                    let what = body["name"].as_str().unwrap();
                    if self.profile() == 8 {
                        self.queue.borrow_mut().extend(self.offers.clone());
                        format!("{what} as filmed")
                    } else {
                        what.to_owned()
                    }
                }
                "movie/editor" | "series/editor" => {
                    let profile = body["qualityProfileId"].clone();
                    self.titles.borrow_mut()[0]["qualityProfileId"] = profile.clone();
                    format!("profile {profile}")
                }
                _ => format!("{method} {path}"),
            };
            self.sent.borrow_mut().push(said);
            Ok(json!({ "id": 3 }))
        }
    }

    fn film() -> Fake {
        Fake {
            app: App::Radarr,
            titles: RefCell::new(vec![json!({ "id": 4, "qualityProfileId": 7,
                "monitored": true, "isAvailable": true, "hasFile": false })]),
            episodes: Vec::new(),
            files: Vec::new(),
            queue: RefCell::default(),
            offers: Vec::new(),
            sent: RefCell::default(),
        }
    }

    fn series(episodes: i64) -> Fake {
        Fake {
            app: App::Sonarr,
            titles: RefCell::new(vec![json!({ "id": 2, "qualityProfileId": 7,
                "monitored": true })]),
            episodes: (1..=episodes)
                .map(|n| {
                    json!({ "id": 10 + n, "seasonNumber": 1, "monitored": true,
                            "hasFile": false, "airDateUtc": "2020-01-01T00:00:00Z" })
                })
                .collect(),
            ..film()
        }
    }

    /// One look, so long after the first one.
    fn at(fake: &Fake, waiting: &mut Waiting, heard: &Heard, after: u64, hour: u32) -> Looked {
        let now = Now {
            seconds: START + after,
            text: "2026-12-30T10:00:00Z",
            hour,
        };
        let looked = look(fake.app, fake, heard, waiting, &now, &mut |_| Ok(())).unwrap();
        assert_eq!(looked.problems, Vec::<String>::new());
        looked
    }

    #[test]
    fn a_missing_film_is_searched_at_one_and_three_hours_and_then_brought_as_filmed() {
        let fake = film();
        let mut waiting = Waiting::default();
        let heard = Heard::default();
        let mut look = |after| {
            at(&fake, &mut waiting, &heard, after, 12);
            fake.told()
        };
        assert!(look(0).is_empty());
        assert!(look(HOUR - 1).is_empty());
        assert_eq!(look(HOUR), ["MoviesSearch"]);
        assert!(look(2 * HOUR).is_empty());
        assert_eq!(
            look(3 * HOUR),
            [
                "MoviesSearch",
                "profile 8",
                "MoviesSearch as filmed",
                "profile 7"
            ]
        );
        assert_eq!(fake.profile(), 7);
        assert!(look(4 * HOUR).is_empty());
    }

    #[test]
    fn what_arrived_as_filmed_is_searched_in_its_language_until_it_arrives() {
        let mut fake = film();
        let mut waiting = Waiting::default();
        let heard = Heard::default();
        at(&fake, &mut waiting, &heard, 0, 12);
        fake.titles.borrow_mut()[0]["hasFile"] = json!(true);
        fake.titles.borrow_mut()[0]["movieFileId"] = json!(90);
        fake.files = vec![json!({ "id": 90, "customFormatScore": 600 })];
        for hours in [8, 24, 48, 72] {
            at(&fake, &mut waiting, &heard, hours * HOUR, 12);
            assert_eq!(fake.told(), ["MoviesSearch"], "at {hours} hours");
        }
        // Then once each night, and never by day.
        at(&fake, &mut waiting, &heard, 4 * DAY, 12);
        assert!(fake.told().is_empty());
        at(&fake, &mut waiting, &heard, 4 * DAY + 14 * HOUR, 3);
        assert_eq!(fake.told(), ["MoviesSearch"]);
        at(&fake, &mut waiting, &heard, 4 * DAY + 15 * HOUR, 4);
        assert!(fake.told().is_empty());
        fake.files = vec![json!({ "id": 90, "customFormatScore": 10600 })];
        at(&fake, &mut waiting, &heard, 9 * DAY, 3);
        assert!(fake.told().is_empty());
        assert!(waiting.titles.is_empty());
    }

    #[test]
    fn what_was_there_before_or_asks_for_no_language_is_left_alone() {
        let had = film();
        had.titles.borrow_mut()[0]["hasFile"] = json!(true);
        let other = film();
        other.titles.borrow_mut()[0]["qualityProfileId"] = json!(1);
        let filmed = film();
        filmed.titles.borrow_mut()[0]["qualityProfileId"] = json!(8);
        for fake in [had, other, filmed] {
            let mut waiting = Waiting::default();
            at(&fake, &mut waiting, &Heard::default(), 0, 12);
            at(&fake, &mut waiting, &Heard::default(), 5 * DAY, 3);
            assert!(fake.told().is_empty());
            assert!(waiting.titles.is_empty());
        }
    }

    #[test]
    fn a_download_in_the_language_is_waited_for_and_one_left_is_not_searched() {
        let fake = film();
        fake.queue
            .borrow_mut()
            .push(json!({ "id": 1, "movieId": 4, "customFormatScore": 10600 }));
        let mut waiting = Waiting::default();
        at(&fake, &mut waiting, &Heard::default(), 0, 12);
        at(&fake, &mut waiting, &Heard::default(), 5 * HOUR, 12);
        assert!(fake.told().is_empty());
        fake.queue.borrow_mut().clear();
        waiting.left.insert(4);
        at(&fake, &mut waiting, &Heard::default(), 6 * HOUR, 12);
        assert!(fake.told().is_empty());
    }

    #[test]
    fn after_enough_refusals_it_is_brought_as_filmed_at_once() {
        let fake = film();
        let mut waiting = Waiting::default();
        let heard = Heard {
            refusals: [(4, ENOUGH)].into(),
            ..Heard::default()
        };
        at(&fake, &mut waiting, &heard, 0, 12);
        assert_eq!(
            fake.told(),
            ["profile 8", "MoviesSearch as filmed", "profile 7"]
        );
        at(&fake, &mut waiting, &heard, 60, 12);
        assert!(fake.told().is_empty());
    }

    #[test]
    fn a_whole_season_is_asked_for_together_and_a_part_of_it_episode_by_episode() {
        let fake = series(2);
        let mut waiting = Waiting::default();
        let heard = Heard::default();
        at(&fake, &mut waiting, &heard, 0, 12);
        at(&fake, &mut waiting, &heard, 3 * HOUR, 12);
        assert_eq!(
            fake.told(),
            [
                "SeasonSearch",
                "profile 8",
                "SeasonSearch as filmed",
                "profile 7"
            ]
        );
        // With an episode already there, no pack of the season can be taken.
        let mut fake = series(3);
        fake.episodes[0]["hasFile"] = json!(true);
        let mut waiting = Waiting::default();
        at(&fake, &mut waiting, &heard, 0, 12);
        at(&fake, &mut waiting, &heard, 3 * HOUR, 12);
        assert_eq!(
            fake.told(),
            [
                "EpisodeSearch",
                "EpisodeSearch",
                "profile 8",
                "EpisodeSearch as filmed",
                "EpisodeSearch as filmed",
                "profile 7"
            ]
        );
    }

    #[test]
    fn a_search_as_filmed_never_writes_over_an_episode_in_the_language() {
        let mut fake = series(2);
        let mut waiting = Waiting::default();
        let heard = Heard::default();
        fake.episodes[0]["hasFile"] = json!(true);
        fake.episodes[0]["episodeFileId"] = json!(90);
        fake.files = vec![json!({ "id": 90, "customFormatScore": 10600 })];
        // Followed since before its file arrived.
        waiting.titles.insert(
            11,
            Wait {
                since: START,
                ..Wait::default()
            },
        );
        fake.offers = vec![json!({ "id": 55, "episodeId": 11, "customFormatScore": 600 })];
        waiting.titles.insert(
            12,
            Wait {
                since: START,
                ..Wait::default()
            },
        );
        // The first one is in its language: it is forgotten, but its file is still minded.
        at(&fake, &mut waiting, &heard, 3 * HOUR, 12);
        assert!(fake.told().contains(
            &"DELETE queue/55?removeFromClient=true&blocklist=false&skipRedownload=true".to_owned()
        ));
    }

    #[test]
    fn a_profile_left_changed_is_put_back_unless_somebody_chose_another() {
        let fake = film();
        fake.titles.borrow_mut()[0]["qualityProfileId"] = json!(8);
        let mut waiting = Waiting {
            swapped: [(4, (7, 8))].into(),
            ..Waiting::default()
        };
        restore(App::Radarr, &fake, &mut waiting, &mut |_| Ok(())).unwrap();
        assert_eq!(fake.profile(), 7);
        assert!(waiting.swapped.is_empty());
        fake.titles.borrow_mut()[0]["qualityProfileId"] = json!(1);
        waiting.swapped.insert(4, (7, 8));
        restore(App::Radarr, &fake, &mut waiting, &mut |_| Ok(())).unwrap();
        assert_eq!(fake.profile(), 1);
    }
}
