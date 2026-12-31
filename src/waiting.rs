//! What is not in the language is searched for again, and meanwhile it arrives as it was
//! filmed (spec: your-language, R15 and R17 to R20).
//!
//! A film or an episode of a language profile that has no file is searched for 1 and 3 hours
//! after it was first seen. If there is still nothing, its profile is changed to "as it was
//! filmed" for the length of one search and put back, so that the app goes on looking for the
//! language: 8, 24, 48 and 72 hours after, and then once each night. When it appears, the app
//! takes it as a better file, and `listening` checks its audio.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::languages::{ALL, App, Language, MIN_SCORE};
use crate::listening::{Api, ENOUGH, Heard};

const HOUR: u64 = 3600;
/// Hours after a title is first seen at which it is searched for in its language.
const AT: [u64; 6] = [1, 3, 8, 24, 48, 72];
/// From this step on (3 hours), what is still missing is brought as it was filmed.
const FILMED_FROM: usize = 2;
/// Episodes, films or whole seasons searched in one look, and the time it may take: other
/// commands of Odiseus wait while it looks, and so does listening. The rest comes later.
const PER_LOOK: usize = 10;
const LOOK_TIME: Duration = Duration::from_secs(300);
/// Seconds that a search is waited for.
const PATIENCE: u32 = 90;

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
    /// The last search that failed: it is not tried again for an hour.
    pub failed: u64,
    /// The file it has that is known to have come from a download, by its id.
    pub file: i64,
    /// The film or series it belongs to.
    pub title: i64,
    /// Somebody asked to search now (R27).
    pub asked: bool,
    /// It has a file, which is then not in the language.
    pub has_file: bool,
}

impl Wait {
    /// When it is searched for next, in seconds since 1970. `None` once it is each night.
    pub fn next(&self) -> Option<u64> {
        AT.get(self.done).map(|h| self.since + h * HOUR)
    }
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
    if wait.asked {
        return Some(count.max(wait.done));
    }
    if wait.failed > 0 && now.seconds < wait.failed + HOUR {
        return None;
    }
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

/// Puts a profile back, unless somebody chose another one meanwhile.
fn put_back(app: App, api: &dyn Api, title: i64, (from, to): (i64, i64)) -> Result<(), String> {
    let (path, _) = names(app);
    let all = list(api, path)?;
    // Gone, or with another profile: it stays as they left it.
    match all
        .iter()
        .any(|t| t["id"] == title && t["qualityProfileId"] == to)
    {
        true => editor(app, api, title, from),
        false => Ok(()),
    }
}

/// Puts back the profiles that a search left changed. Before anything else looks at the
/// apps. Gives what could not be put back, which the next look tries again.
pub fn restore(
    app: App,
    api: &dyn Api,
    waiting: &mut Waiting,
    save: &mut Save,
) -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    for (title, profiles) in waiting.swapped.clone() {
        match put_back(app, api, title, profiles) {
            Ok(()) => {
                waiting.swapped.remove(&title);
                save(waiting)?;
            }
            Err(e) => problems.push(e),
        }
    }
    Ok(problems)
}

fn names(app: App) -> (&'static str, &'static str) {
    match app {
        App::Radarr => ("movie", "movieId"),
        App::Sonarr => ("series", "seriesId"),
    }
}

/// Runs a command of the app and waits for it. One that takes too long is not a failure:
/// the app goes on with it.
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
    Ok(())
}

/// One download, for one film or episode.
struct Download {
    unit: i64,
    /// The film or series.
    title: i64,
    points: i64,
    /// The id in the queue, when it comes from there.
    queue: i64,
    hash: String,
}

fn download(app: App, record: &Value) -> Option<Download> {
    let (_, of) = names(app);
    let unit = match app {
        App::Radarr => of,
        App::Sonarr => "episodeId",
    };
    Some(Download {
        unit: record[unit].as_i64()?,
        title: record[of].as_i64()?,
        // Without points it is taken as in the language: nothing else is brought.
        points: record["customFormatScore"].as_i64().unwrap_or(MIN_SCORE),
        queue: record["id"].as_i64()?,
        hash: record["downloadId"]
            .as_str()
            .unwrap_or_default()
            .to_ascii_lowercase(),
    })
}

fn queued(app: App, api: &dyn Api) -> Result<Vec<Download>, String> {
    let mut all = Vec::new();
    let mut seen = 0;
    for page in 1.. {
        let answer = api.get(&format!("queue?page={page}&pageSize=1000"))?;
        let records = answer["records"].as_array().ok_or("no queue")?;
        all.extend(records.iter().filter_map(|r| download(app, r)));
        seen += records.len() as u64;
        if records.is_empty() || seen >= answer["totalRecords"].as_u64().unwrap_or(seen) {
            break;
        }
    }
    Ok(all)
}

/// What the app asked to download since this look began. The queue takes a few seconds to
/// show it; the history has it at once.
fn grabbed(app: App, api: &dyn Api, now: &Now) -> Result<Vec<Download>, String> {
    let with = match app {
        App::Radarr => "includeMovie=true",
        App::Sonarr => "includeSeries=true&includeEpisode=true",
    };
    let answer = list(
        api,
        &format!("history/since?date={}&eventType=1&{with}", now.text),
    )?;
    Ok(answer.iter().filter_map(|r| download(app, r)).collect())
}

/// Whether the file came from a download, and not by the hand of somebody.
fn downloaded(api: &dyn Api, file: &Value) -> Result<bool, String> {
    let answer =
        api.get("history?page=1&pageSize=1000&eventType=3&sortKey=date&sortDirection=descending")?;
    let records = answer["records"].as_array().ok_or("no history")?;
    let id = file.to_string();
    Ok(records.iter().any(|r| {
        r["data"]["fileId"].as_str() == Some(id.as_str())
            && r["data"]["downloadClient"]
                .as_str()
                .is_some_and(|c| !c.is_empty())
    }))
}

/// What the films or series of a language profile have.
#[derive(Default)]
struct Found {
    units: Vec<Unit>,
    /// Seasons with some file: they are not asked for whole.
    seasons: BTreeSet<(i64, i64)>,
    /// Episodes with a file.
    files: BTreeSet<i64>,
    /// Files seen for the first time to have come from a download, by film or episode.
    downloaded: BTreeMap<i64, i64>,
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
        // A file whose points cannot be known is taken as in the language, and so is one
        // that somebody brought by hand: neither is searched for again.
        let points = |files: &[Value],
                      unit: i64,
                      file: &Value,
                      seen: &mut BTreeMap<i64, i64>|
         -> Result<i64, String> {
            let points = files
                .iter()
                .find(|f| f["id"] == *file)
                .and_then(|f| f["customFormatScore"].as_i64())
                .unwrap_or(MIN_SCORE);
            if points >= MIN_SCORE || waiting.titles.get(&unit).is_some_and(|w| *file == w.file) {
                return Ok(points);
            }
            // Asked once: the history of a busy library forgets it later.
            Ok(match downloaded(api, file)? {
                true => {
                    seen.insert(unit, file.as_i64().unwrap_or_default());
                    points
                }
                false => MIN_SCORE,
            })
        };
        // Only what arrived after a search as it was filmed (R4).
        let brought = |unit| waiting.titles.get(&unit).is_some_and(|w| w.filmed);
        match app {
            App::Radarr => {
                if title["hasFile"] == json!(true) {
                    // What was there before is not searched again.
                    if brought(id) {
                        let files = list(api, &format!("moviefile?{of}={id}"))?;
                        found.units.push(unit(
                            id,
                            0,
                            Some(points(
                                &files,
                                id,
                                &title["movieFileId"],
                                &mut found.downloaded,
                            )?),
                        ));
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
                        if brought(e) {
                            if files.is_none() {
                                files = Some(list(api, &format!("episodefile?{of}={id}"))?);
                            }
                            let files = files.as_deref().unwrap_or_default();
                            let file =
                                points(files, e, &episode["episodeFileId"], &mut found.downloaded)?;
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

/// The searches to make for these units of a group, and the units of each.
fn searches<'a>(app: App, group: &Group, units: &[&'a Unit]) -> Vec<(Value, Vec<&'a Unit>)> {
    match app {
        App::Radarr => units
            .iter()
            .map(|u| {
                (
                    json!({ "name": "MoviesSearch", "movieIds": [u.id] }),
                    vec![*u],
                )
            })
            .collect(),
        // Only when all of the season is wanted: a pack could write over what is not.
        App::Sonarr if group.whole && units.len() > 1 && units.len() == group.units.len() => {
            let first = units[0];
            let body = json!({ "name": "SeasonSearch", "seriesId": first.title,
                               "seasonNumber": first.season });
            vec![(body, units.to_vec())]
        }
        // One by one: a search of one episode takes no pack of its whole season.
        App::Sonarr => units
            .iter()
            .map(|u| {
                (
                    json!({ "name": "EpisodeSearch", "episodeIds": [u.id] }),
                    vec![*u],
                )
            })
            .collect(),
    }
}

/// One look at one app, while it searches.
struct Work<'a, 'b> {
    app: App,
    api: &'a dyn Api,
    heard: &'a Heard,
    waiting: &'a mut Waiting,
    now: &'a Now<'a>,
    save: &'a mut Save<'b>,
    filmed: Option<i64>,
    until: Instant,
    looked: Looked,
}

impl Work<'_, '_> {
    fn gave_up(&self, unit: &Unit) -> bool {
        self.heard
            .refusals
            .get(&unit.id)
            .is_some_and(|n| *n >= ENOUGH)
    }

    /// One search with the profile changed for its length, so that what else the app does
    /// meanwhile has as little time as can be to use it. Nothing when somebody chose
    /// another profile.
    fn as_filmed(&mut self, units: &[&Unit], body: &Value) -> Result<(), String> {
        let filmed = self
            .filmed
            .ok_or("the profile to bring it as it was filmed is missing")?;
        let (path, _) = names(self.app);
        let (id, profile) = (units[0].title, units[0].profile);
        let title = self.api.get(&format!("{path}/{id}"))?;
        if title["qualityProfileId"] != profile {
            return Ok(());
        }
        let profiles = (profile, filmed);
        self.waiting.swapped.insert(id, profiles);
        // Said before searching: the app may bring it even if this look never hears of it.
        for unit in units {
            if let Some(wait) = self.waiting.titles.get_mut(&unit.id) {
                wait.filmed = true;
            }
        }
        (self.save)(self.waiting)?;
        let done = editor(self.app, self.api, id, filmed).and_then(|()| command(self.api, body));
        // Back even when the search failed. If this fails too, the next look does it.
        put_back(self.app, self.api, id, profiles)?;
        self.waiting.swapped.remove(&id);
        (self.save)(self.waiting)?;
        self.looked.filmed.extend(units.iter().map(|u| u.id));
        done
    }

    /// Searches these units: in their language, and if nothing comes and it is time, as
    /// filmed.
    fn search(&mut self, group: &Group, units: &[(&Unit, usize)]) -> Result<(), String> {
        // A title that could not be put back gets no search until it is.
        let title = units[0].0.title;
        if let Some(profiles) = self.waiting.swapped.get(&title).copied() {
            put_back(self.app, self.api, title, profiles)?;
            self.waiting.swapped.remove(&title);
            (self.save)(self.waiting)?;
        }
        // After enough refusals the language is not tried any more (R15).
        let in_language: Vec<&Unit> = units
            .iter()
            .map(|(u, _)| *u)
            .filter(|u| !self.gave_up(u))
            .collect();
        for (body, _) in searches(self.app, group, &in_language) {
            command(self.api, &body)?;
        }
        let mut coming: BTreeSet<i64> =
            queued(self.app, self.api)?.iter().map(|d| d.unit).collect();
        coming.extend(
            grabbed(self.app, self.api, self.now)?
                .iter()
                .map(|d| d.unit),
        );
        let missing: Vec<&Unit> = units
            .iter()
            .filter(|(u, step)| (*step >= FILMED_FROM || self.gave_up(u)) && u.file.is_none())
            .map(|(u, _)| *u)
            .filter(|u| !coming.contains(&u.id))
            .collect();
        for (body, units) in searches(self.app, group, &missing) {
            self.as_filmed(&units, &body)?;
        }
        Ok(())
    }

    /// A whole season at once, and anything else one by one, each to its end, so that
    /// what there is no time for stays due and what fails holds nothing else back.
    fn group(&mut self, group: &Group) {
        let season = self.app == App::Sonarr && group.whole && group.units.len() > 1;
        let size = if season { group.units.len() } else { 1 };
        for units in group.units.chunks(size) {
            if Instant::now() >= self.until {
                return;
            }
            let done = self.search(group, units);
            for (unit, step) in units {
                let Some(wait) = self.waiting.titles.get_mut(&unit.id) else {
                    continue;
                };
                if done.is_ok() {
                    wait.asked = false;
                    wait.done = *step;
                    wait.last = self.now.seconds;
                    wait.failed = 0;
                } else {
                    wait.asked = false;
                    wait.failed = self.now.seconds;
                }
            }
            if let Err(e) = done {
                self.looked.problems.push(e);
            }
        }
    }

    /// Takes away what a search as it was filmed brought for a file that is not waited
    /// for: one in the language, or one that was there before.
    fn protect(&mut self, keep: &BTreeSet<i64>, series: &BTreeSet<i64>) -> Result<(), String> {
        let unwanted: BTreeSet<String> = grabbed(self.app, self.api, self.now)?
            .into_iter()
            .filter(|d| d.points < MIN_SCORE && series.contains(&d.title))
            .filter(|d| keep.contains(&d.unit))
            .map(|d| d.hash)
            .collect();
        if unwanted.is_empty() {
            return Ok(());
        }
        let mut left = unwanted;
        for attempt in 0..3 {
            if attempt > 0 {
                // Only to hurry the queue: without it, it is still read again.
                let _ = command(self.api, &json!({ "name": "RefreshMonitoredDownloads" }));
                std::thread::sleep(Duration::from_secs(6));
            }
            // Each one goes as soon as it shows: it could finish while the others are awaited.
            let found: Vec<Download> = queued(self.app, self.api)?
                .into_iter()
                .filter(|d| left.contains(&d.hash))
                .collect();
            if !found.is_empty() {
                let ids: Vec<i64> = found.iter().map(|d| d.queue).collect();
                self.api.send(
                    "DELETE",
                    "queue/bulk?removeFromClient=true&blocklist=false&skipRedownload=true",
                    &json!({ "ids": ids }),
                )?;
                for download in &found {
                    left.remove(&download.hash);
                }
            }
            if left.is_empty() {
                return Ok(());
            }
        }
        Err("a download that would replace a good file is not in the queue yet".into())
    }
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
    let looked = Looked::default();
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
    for (unit, file) in &found.downloaded {
        if let Some(wait) = waiting.titles.get_mut(unit) {
            wait.file = *file;
        }
    }

    let coming: BTreeSet<i64> = queued(app, api)?
        .iter()
        .filter(|d| d.points >= MIN_SCORE)
        .map(|d| d.unit)
        .collect();
    let mut groups: BTreeMap<(i64, i64), Group> = BTreeMap::new();
    for unit in units.iter().filter(|u| waits.contains(&u.id)) {
        let wait = waiting.titles.entry(unit.id).or_insert_with(|| Wait {
            since: now.seconds,
            ..Wait::default()
        });
        wait.title = unit.title;
        wait.has_file = unit.file.is_some();
        if waiting.left.contains(&unit.id) || coming.contains(&unit.id) {
            continue;
        }
        let gave_up = heard.refusals.get(&unit.id).is_some_and(|n| *n >= ENOUGH);
        let step = match due(wait, now) {
            Some(step) => step,
            // Enough refusals: as it was filmed at once, without waiting for the calendar.
            None if gave_up && !wait.filmed && wait.failed == 0 && unit.file.is_none() => wait.done,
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
    // Those tried longest ago first, so that one that fails does not keep the rest out.
    let mut groups: Vec<Group> = groups.into_values().collect();
    let tried = |id: i64| waiting.titles.get(&id).map_or(0, |w| w.last.max(w.failed));
    groups.sort_by_key(|g| g.units.iter().map(|(u, _)| tried(u.id)).min());

    let mut work = Work {
        app,
        api,
        heard,
        waiting,
        now,
        save,
        filmed,
        until: Instant::now() + LOOK_TIME,
        looked,
    };
    let mut room = PER_LOOK;
    let mut series = BTreeSet::new();
    for mut group in groups {
        if room == 0 || Instant::now() >= work.until {
            break;
        }
        // A whole season is one search; anything else counts one by one.
        if !group.whole {
            group.units.truncate(room);
        }
        room -= if group.whole { 1 } else { group.units.len() };
        series.extend(group.units.iter().map(|(u, _)| u.title));
        work.group(&group);
    }
    // Also after a failure: an earlier search of the group may have brought something.
    if app == App::Sonarr && !series.is_empty() {
        let keep: BTreeSet<i64> = found.files.difference(&waits).copied().collect();
        if let Err(e) = work.protect(&keep, &series) {
            work.looked.problems.push(e);
        }
    }
    Ok(work.looked)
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
        /// What the history says was asked for during the look.
        grabs: RefCell<Vec<Value>>,
        /// What a search as it was filmed leaves in the queue.
        offers: Vec<Value>,
        /// Whether a search as it was filmed ends badly.
        fails: bool,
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
            if path.starts_with("history/since") {
                return Ok(json!(*self.grabs.borrow()));
            }
            if path.starts_with("movie/") || path.starts_with("series/") {
                return Ok(self.titles.borrow()[0].clone());
            }
            Ok(match start {
                "history" => json!({ "records": self.files.iter()
                    .filter(|f| f["byHand"] != json!(true))
                    .map(|f| json!({ "data": { "fileId": f["id"].to_string(),
                                               "downloadClient": "qBittorrent" } }))
                    .collect::<Vec<_>>() }),
                "qualityprofile" => json!([
                    { "id": 1, "name": "Any" },
                    { "id": 7, "name": Language::SpanishSpain.profile_name() },
                    { "id": 8, "name": Language::AsFilmed.profile_name() },
                ]),
                "movie" | "series" => json!(*self.titles.borrow()),
                "episode" => json!(self.episodes),
                "moviefile" | "episodefile" => json!(self.files),
                "queue" => json!({ "records": *self.queue.borrow() }),
                "command" if self.fails && self.profile() == 8 => json!({ "status": "failed" }),
                "command" => json!({ "status": "completed" }),
                other => return Err(other.to_owned()),
            })
        }

        fn send(&self, method: &str, path: &str, body: &Value) -> Result<Value, String> {
            let said = match path {
                "command" if body["name"] == "RefreshMonitoredDownloads" => {
                    self.queue.borrow_mut().extend(self.grabs.borrow().clone());
                    "refresh".to_owned()
                }
                "command" => {
                    let what = body["name"].as_str().unwrap();
                    if self.profile() == 8 {
                        // At once in the history, and not yet in the queue.
                        self.grabs.borrow_mut().extend(self.offers.clone());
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
                _ => {
                    if path.starts_with("queue/bulk") {
                        assert_eq!(body["ids"], json!([55]));
                    }
                    format!("{method} {path}")
                }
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
            grabs: RefCell::default(),
            offers: Vec::new(),
            fails: false,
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
        waiting.titles.get_mut(&4).unwrap().filmed = true;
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
        assert!(waiting.titles.values().all(|w| w.filmed));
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
                "profile 8",
                "EpisodeSearch as filmed",
                "profile 7",
                "EpisodeSearch",
                "profile 8",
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
        // What the search as filmed of the second one brings, for the first one too.
        fake.offers = vec![json!({ "id": 55, "episodeId": 11, "seriesId": 2,
            "downloadId": "ABC", "customFormatScore": 600 })];
        at(&fake, &mut waiting, &heard, 0, 12);
        at(&fake, &mut waiting, &heard, 3 * HOUR, 12);
        let told = fake.told();
        assert!(told.contains(&"refresh".to_owned()), "{told:?}");
        assert!(told.last().unwrap().starts_with("DELETE queue/bulk"));
    }

    #[test]
    fn a_file_brought_by_hand_is_not_searched_again() {
        let mut fake = film();
        let mut waiting = Waiting::default();
        at(&fake, &mut waiting, &Heard::default(), 0, 12);
        waiting.titles.get_mut(&4).unwrap().filmed = true;
        fake.titles.borrow_mut()[0]["hasFile"] = json!(true);
        fake.titles.borrow_mut()[0]["movieFileId"] = json!(90);
        fake.files = vec![json!({ "id": 90, "customFormatScore": 0, "byHand": true })];
        at(&fake, &mut waiting, &Heard::default(), 9 * DAY, 3);
        assert!(fake.told().is_empty());
        assert!(waiting.titles.is_empty());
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

    #[test]
    fn a_search_that_failed_waits_an_hour() {
        let wait = Wait {
            since: START,
            failed: START + HOUR,
            ..Wait::default()
        };
        let now = |after| Now {
            seconds: START + after,
            text: "",
            hour: 12,
        };
        assert_eq!(due(&wait, &now(HOUR + 60)), None);
        assert_eq!(due(&wait, &now(2 * HOUR)), Some(1));
    }

    #[test]
    fn what_was_searched_as_filmed_is_followed_even_if_that_search_failed() {
        let mut fake = film();
        fake.fails = true;
        let mut waiting = Waiting::default();
        let heard = Heard::default();
        at(&fake, &mut waiting, &heard, 0, 12);
        let now = Now {
            seconds: START + 3 * HOUR,
            text: "",
            hour: 12,
        };
        let looked = look(App::Radarr, &fake, &heard, &mut waiting, &now, &mut |_| {
            Ok(())
        })
        .unwrap();
        assert_eq!(looked.problems.len(), 1);
        assert_eq!(fake.profile(), 7);
        assert!(waiting.titles[&4].filmed);
    }

    #[test]
    fn where_a_file_came_from_is_remembered_when_the_history_forgets() {
        let mut fake = film();
        let mut waiting = Waiting::default();
        let heard = Heard::default();
        at(&fake, &mut waiting, &heard, 0, 12);
        waiting.titles.get_mut(&4).unwrap().filmed = true;
        fake.titles.borrow_mut()[0]["hasFile"] = json!(true);
        fake.titles.borrow_mut()[0]["movieFileId"] = json!(90);
        fake.files = vec![json!({ "id": 90, "customFormatScore": 600 })];
        at(&fake, &mut waiting, &heard, 8 * HOUR, 12);
        fake.files[0]["byHand"] = json!(true);
        fake.told();
        at(&fake, &mut waiting, &heard, 24 * HOUR, 12);
        assert_eq!(fake.told(), ["MoviesSearch"]);
    }
}
