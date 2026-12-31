//! Listening to what is downloaded (spec: your-language, R11 to R16).
//!
//! One look at Radarr or Sonarr: the audio of each download of a title that asks for a language
//! is read, while it downloads when the file allows it and always once it is in the library.
//! What is not in the language is refused and another one is searched for.
//!
//! A title asks for a language when its profile is one that Odiseus made for it. Without those
//! profiles this does nothing, and the titles of other profiles are never looked at (R30).

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::audio::{self, Verdict};
use crate::languages::{ALL, App, Language, MIN_SCORE};

/// Refusals of one title after which its language is not tried any more (R15).
pub const ENOUGH: u32 = 5;
/// Looks after which an import that cannot be read is left alone.
const TRIES: u32 = 100;
/// Over this, a download that would replace a file and could not be read is stopped (R14).
const ALMOST: f64 = 0.9;

/// Radarr or Sonarr.
pub trait Api {
    fn get(&self, path: &str) -> Result<Value, String>;
    /// What the app answers, or null.
    fn send(&self, method: &str, path: &str, body: &Value) -> Result<Value, String>;
}

impl Api for crate::servarr::Arr {
    fn get(&self, path: &str) -> Result<Value, String> {
        crate::servarr::Arr::get(self, path)
    }

    fn send(&self, method: &str, path: &str, body: &Value) -> Result<Value, String> {
        crate::servarr::Arr::send(self, method, path, body)
    }
}

/// One torrent of qBittorrent.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Torrent {
    /// From 0 to 1.
    pub progress: f64,
    /// Whether it knows its files already: a magnet link does not at first.
    pub listed: bool,
    /// Its video files, the biggest first, where the containers see them.
    pub videos: Vec<String>,
}

/// The download client.
pub trait Downloads {
    fn torrent(&self, hash: &str) -> Result<Option<Torrent>, String>;
    /// Asks for the ends of each file first, where a video says what it has, and holds the
    /// speed so that it is read before it finishes. False when it already had a limit, which
    /// stays as it is.
    fn hold(&self, hash: &str) -> Result<bool, String>;
    /// Full speed again.
    fn release(&self, hash: &str) -> Result<(), String>;
    fn stop(&self, hash: &str) -> Result<(), String>;
}

/// What `ffprobe -show_streams -print_format json` says of a file. It only reads (R16).
pub trait Probe {
    fn audio(&self, path: &str) -> Result<Value, String>;
}

/// The `ffprobe` that comes with Radarr and Sonarr, run inside their container: it sees the
/// downloads and the library where the apps say they are.
pub struct InContainer {
    pub container: String,
    pub app: App,
    /// `uid:gid`. A downloaded file is not to be trusted: it is never read as root.
    pub user: String,
}

impl Probe for InContainer {
    fn audio(&self, path: &str) -> Result<Value, String> {
        let program = match self.app {
            App::Radarr => "/app/radarr/bin/ffprobe",
            App::Sonarr => "/app/sonarr/bin/ffprobe",
        };
        // Some formats are lists of other files or addresses: only files are opened.
        let args = [
            "exec",
            "-u",
            &self.user,
            &self.container,
            // Inside too: stopping `docker exec` would leave a stuck one running.
            "timeout",
            "45",
            program,
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-show_streams",
            "-print_format",
            "json",
            path,
        ];
        let out = crate::system::run("docker", &args, None, Duration::from_secs(60))
            .map_err(|e| e.to_string())?;
        if !out.ok() {
            return Err(format!("cannot read {path}"));
        }
        serde_json::from_str(&out.stdout).map_err(|e| e.to_string())
    }
}

/// What is remembered between looks, for one app.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Heard {
    /// Since when imports are looked at. Empty until there is something to look at.
    pub since: String,
    /// Downloads whose audio was right, or could not be told apart, by hash.
    pub passed: BTreeSet<String>,
    /// Downloads held until their audio is read.
    pub held: BTreeSet<String>,
    /// Imports already looked at since `since`, by id in the history.
    pub imports: BTreeSet<i64>,
    /// Looks at an import that could not be read, by id in the history.
    pub unread: BTreeMap<i64, u32>,
    /// Records of a download to mark as failed, until the app takes it.
    pub failing: BTreeSet<i64>,
    /// Refusals of each title: a film or an episode, by its id.
    pub refusals: BTreeMap<i64, u32>,
    /// Films or episodes that stayed although their audio does not say that it is the
    /// language, or the accent (R13).
    pub unconfirmed: BTreeSet<i64>,
    /// Films or episodes that kept a file in another language, after enough refusals (R15).
    pub wrong: BTreeSet<i64>,
}

/// What one look did, to say it.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Looked {
    pub refused: Vec<String>,
    /// Titles that reached [`ENOUGH`]: no other one is searched for.
    pub gave_up: Vec<i64>,
    /// What could not be done. The next look tries again.
    pub problems: Vec<String>,
}

/// A title that asks for a language.
#[derive(Debug, Clone)]
struct Asked {
    language: Language,
    original: &'static str,
    has_file: bool,
    /// The release never said it was in the language: it was taken to have the film as it
    /// was filmed (R17), and that is what its audio must be.
    filmed: bool,
}

/// The ISO 639-2 code of a language of the apps, by its English name. Empty when unknown,
/// and then only a file that says nothing is taken as filmed.
fn code_of(name: &str) -> &'static str {
    match name {
        "Arabic" => "ara",
        "Bulgarian" => "bul",
        "Catalan" => "cat",
        "Czech" => "cze",
        "Finnish" => "fin",
        "Greek" => "gre",
        "Hebrew" => "heb",
        "Hungarian" => "hun",
        "Icelandic" => "ice",
        "Persian" => "per",
        "Romanian" => "rum",
        "Thai" => "tha",
        "Ukrainian" => "ukr",
        "Vietnamese" => "vie",
        "English" => "eng",
        "French" => "fre",
        "Spanish" => "spa",
        "German" => "ger",
        "Italian" => "ita",
        "Japanese" => "jpn",
        "Korean" => "kor",
        "Chinese" => "chi",
        "Portuguese" => "por",
        "Russian" => "rus",
        "Swedish" => "swe",
        "Danish" => "dan",
        "Norwegian" => "nor",
        "Dutch" => "dut",
        "Polish" => "pol",
        "Turkish" => "tur",
        "Hindi" => "hin",
        _ => "",
    }
}

/// The languages of the profiles that Odiseus made in this app, by id.
fn profiles(api: &dyn Api) -> Result<BTreeMap<i64, Language>, String> {
    let all = api.get("qualityprofile")?;
    let all = all.as_array().ok_or("no list of profiles")?;
    Ok(all
        .iter()
        .filter_map(|p| {
            let language = ALL.into_iter().find(|l| p["name"] == l.profile_name())?;
            Some((p["id"].as_i64()?, language))
        })
        .collect())
}

/// The film or series of a queue or history record, and the id its refusals count under.
fn asked(app: App, record: &Value, profiles: &BTreeMap<i64, Language>) -> Option<(i64, Asked)> {
    let (title, unit) = match app {
        App::Radarr => (&record["movie"], &record["movie"]),
        App::Sonarr => (&record["series"], &record["episode"]),
    };
    let language = *profiles.get(&title["qualityProfileId"].as_i64()?)?;
    let original = code_of(
        title["originalLanguage"]["name"]
            .as_str()
            .unwrap_or_default(),
    );
    Some((
        unit["id"].as_i64()?,
        Asked {
            language,
            original,
            has_file: unit["hasFile"] == json!(true),
            // Without points it is held to the language.
            filmed: language != Language::AsFilmed
                && record["customFormatScore"]
                    .as_i64()
                    .is_some_and(|points| points < MIN_SCORE),
        },
    ))
}

/// As it was filmed, in a language that Odiseus cannot name, nothing is refused.
fn judge(tracks: &[audio::Track], asked: &Asked) -> Verdict {
    let language = match asked.filmed {
        true => Language::AsFilmed,
        false => asked.language,
    };
    match language {
        Language::AsFilmed if asked.original.is_empty() => Verdict::NotSaid,
        language => audio::verdict(tracks, language, asked.original),
    }
}

/// The files to listen to. A film is its biggest video: what comes with it may be in any
/// language. A series pack has one file for each episode.
fn main_files(app: App, videos: &[String]) -> &[String] {
    match app {
        App::Radarr => &videos[..videos.len().min(1)],
        App::Sonarr => videos,
    }
}

/// The worst that the files say: `None` while some cannot be read and none is wrong.
fn listen(probe: &dyn Probe, files: &[String], asked: &Asked) -> Option<Verdict> {
    let mut all = Some(Verdict::Confirmed);
    for file in files {
        let tracks = probe.audio(file).and_then(|said| audio::tracks(&said));
        match tracks {
            Err(_) => all = None,
            // Nothing to read yet, in a file that is not whole.
            Ok(t) if t.is_empty() => all = None,
            Ok(t) => match judge(&t, asked) {
                Verdict::Wrong => return Some(Verdict::Wrong),
                Verdict::Confirmed => {}
                other => all = all.map(|_| other),
            },
        }
    }
    all
}

/// Remembers whether what stayed was confirmed to be in the language (R13).
fn note(heard: &mut Heard, unit: i64, asked: &Asked, verdict: Verdict) {
    // As it was filmed there is no accent to confirm.
    if asked.filmed || asked.language == Language::AsFilmed || verdict == Verdict::Confirmed {
        heard.unconfirmed.remove(&unit);
    } else {
        heard.unconfirmed.insert(unit);
    }
    heard.wrong.remove(&unit);
}

/// Counts a refusal of each title, and says whether all of them have had enough (R15).
fn count(heard: &mut Heard, units: &[i64], looked: &mut Looked) -> bool {
    let mut all = true;
    for unit in units {
        let n = heard.refusals.entry(*unit).or_default();
        *n += 1;
        if *n >= ENOUGH {
            looked.gave_up.push(*unit);
        } else {
            all = false;
        }
    }
    all
}

/// One title of a download, as the queue lists it. A season pack has one for each episode.
struct Queued {
    id: i64,
    unit: i64,
    asked: Asked,
    title: String,
}

/// The downloads in the queue that ask for a language, by hash.
fn queue(
    app: App,
    api: &dyn Api,
    profiles: &BTreeMap<i64, Language>,
) -> Result<BTreeMap<String, Vec<Queued>>, String> {
    let with = match app {
        App::Radarr => "includeMovie=true",
        App::Sonarr => "includeSeries=true&includeEpisode=true",
    };
    let page = api.get(&format!("queue?page=1&pageSize=1000&{with}"))?;
    let records = page["records"].as_array().ok_or("no queue")?;
    let mut downloads: BTreeMap<String, Vec<_>> = BTreeMap::new();
    for record in records {
        if record["protocol"] != "torrent" {
            continue;
        }
        let (Some(id), Some(hash), Some((unit, asked))) = (
            record["id"].as_i64(),
            record["downloadId"].as_str(),
            asked(app, record, profiles),
        ) else {
            continue;
        };
        let title = record["title"].as_str().unwrap_or_default().to_owned();
        let of = downloads.entry(hash.to_ascii_lowercase()).or_default();
        of.push(Queued {
            id,
            unit,
            asked,
            title,
        });
    }
    Ok(downloads)
}

#[allow(clippy::too_many_arguments)]
fn download(
    app: App,
    api: &dyn Api,
    downloads: &dyn Downloads,
    probe: &dyn Probe,
    heard: &mut Heard,
    looked: &mut Looked,
    hash: &str,
    records: &[Queued],
) -> Result<(), String> {
    let Some(torrent) = downloads.torrent(hash)? else {
        return Ok(());
    };
    let whole = torrent.progress >= 1.0;
    // Without a video there is nothing to wait for: discs and archives are heard when in.
    let nothing = torrent.listed && torrent.videos.is_empty();
    if !whole && !nothing && !heard.held.contains(hash) && downloads.hold(hash)? {
        heard.held.insert(hash.to_owned());
    }
    if torrent.videos.is_empty() {
        if nothing {
            release(downloads, heard, hash)?;
        }
        return Ok(());
    }
    let Queued {
        asked: first,
        title,
        ..
    } = &records[0];
    let replaces = records.iter().any(|r| r.asked.has_file);
    match listen(probe, main_files(app, &torrent.videos), first) {
        Some(Verdict::Wrong) => {
            let units: Vec<i64> = records.iter().map(|r| r.unit).collect();
            let mut after = heard.clone();
            let mut said = Looked::default();
            // One brought as it was filmed says nothing of how hard the language is to find.
            let enough = !first.filmed && count(&mut after, &units, &mut said);
            let ids: Vec<i64> = records.iter().map(|r| r.id).collect();
            api.send(
                "DELETE",
                &format!("queue/bulk?removeFromClient=true&blocklist=true&skipRedownload={enough}"),
                &json!({ "ids": ids }),
            )?;
            // Counted only once the app has refused it.
            heard.refusals = after.refusals;
            heard.held.remove(hash);
            looked.gave_up.extend(said.gave_up);
            looked.refused.push(title.clone());
        }
        Some(verdict) => {
            for record in records {
                note(heard, record.unit, &record.asked, verdict);
            }
            release(downloads, heard, hash)?;
            heard.passed.insert(hash.to_owned());
        }
        None => {
            if replaces && torrent.progress >= ALMOST {
                if !whole {
                    downloads.stop(hash)?;
                }
                looked.problems.push(format!(
                    "cannot read the audio of {title}, which would replace a file"
                ));
            } else if whole {
                // Not passed: it is read again once in the library.
                release(downloads, heard, hash)?;
            }
        }
    }
    Ok(())
}

fn release(downloads: &dyn Downloads, heard: &mut Heard, hash: &str) -> Result<(), String> {
    if heard.held.contains(hash) {
        downloads.release(hash)?;
        heard.held.remove(hash);
    }
    Ok(())
}

/// The file that an import left, if the library still has that very one.
fn library_file(
    app: App,
    api: &dyn Api,
    record: &Value,
    path: &str,
) -> Result<Option<i64>, String> {
    let (list, of) = match app {
        App::Radarr => ("moviefile?movieId", &record["movieId"]),
        App::Sonarr => ("episodefile?seriesId", &record["seriesId"]),
    };
    let of = of.as_i64().ok_or("an import without its title")?;
    // The same place may now have a file that somebody put there.
    let id = record["data"]["fileId"].as_str();
    let Some(id) = id.and_then(|i| i.parse::<i64>().ok()) else {
        return Ok(None);
    };
    let files = api.get(&format!("{list}={of}"))?;
    let files = files.as_array().ok_or("no list of files")?;
    Ok(files
        .iter()
        .any(|f| f["id"] == id && f["path"] == path)
        .then_some(id))
}

/// The record of when the app asked for this download. Without one it was not the app.
fn grabbed(app: App, api: &dyn Api, record: &Value) -> Result<Option<i64>, String> {
    let hash = record["downloadId"].as_str().ok_or("no download")?;
    let history = api.get(&format!(
        "history?page=1&pageSize=100&eventType=1&downloadId={hash}"
    ))?;
    let grabbed = history["records"].as_array().ok_or("no history")?;
    let unit = match app {
        App::Radarr => "movieId",
        App::Sonarr => "episodeId",
    };
    Ok(grabbed
        .iter()
        .find(|g| g[unit] == record[unit])
        .and_then(|g| g["id"].as_i64()))
}

/// Marks as failed what is waiting for it: the app blocklists it and searches again.
fn fail(api: &dyn Api, heard: &mut Heard, looked: &mut Looked) {
    for id in heard.failing.clone() {
        match api.send("POST", &format!("history/failed/{id}"), &Value::Null) {
            Ok(_) => {
                heard.failing.remove(&id);
            }
            Err(e) => looked.problems.push(e),
        }
    }
}

/// One import of a title that asks for a language.
struct Import<'a> {
    record: &'a Value,
    unit: i64,
    asked: Asked,
}

/// Refuses it if its audio is wrong. An error means that it has to be looked at again.
/// `refused` has the downloads already marked as failed in this look.
fn import(
    app: App,
    api: &dyn Api,
    probe: &dyn Probe,
    heard: &mut Heard,
    looked: &mut Looked,
    one: &Import,
    refused: &mut BTreeSet<String>,
) -> Result<(), String> {
    let record = one.record;
    // A file that somebody brought by hand has no download client, though the app may give
    // it the id of a download it is waiting for.
    let client = record["data"]["downloadClient"].as_str();
    let (Some(hash), Some(path), true) = (
        record["downloadId"].as_str(),
        record["data"]["importedPath"].as_str(),
        client.is_some_and(|c| !c.is_empty()),
    ) else {
        return Ok(());
    };
    let hash = hash.to_ascii_lowercase();
    if heard.passed.contains(&hash) {
        return Ok(());
    }
    let Some(file) = library_file(app, api, record, path)? else {
        return Ok(());
    };
    match listen(probe, &[path.to_owned()], &one.asked) {
        Some(Verdict::Wrong) => {}
        Some(verdict) => {
            note(heard, one.unit, &one.asked, verdict);
            return Ok(());
        }
        None => return Err(format!("cannot read the audio of {path}")),
    }
    let Some(grab) = grabbed(app, api, record)? else {
        return Ok(());
    };
    // Enough refusals: it stays, rather than download for ever (R15).
    if !one.asked.filmed
        && heard
            .refusals
            .get(&one.unit)
            .is_some_and(|n| n + 1 >= ENOUGH)
    {
        count(heard, &[one.unit], looked);
        heard.wrong.insert(one.unit);
        return Ok(());
    }
    // The file goes first: with it there, the app would not look for another one.
    let list = match app {
        App::Radarr => "moviefile",
        App::Sonarr => "episodefile",
    };
    api.send("DELETE", &format!("{list}/{file}"), &Value::Null)?;
    // Marking one episode of a pack marks them all: once is enough.
    if refused.insert(hash) {
        heard.failing.insert(grab);
    }
    if !one.asked.filmed {
        count(heard, &[one.unit], looked);
    }
    let title = record["sourceTitle"].as_str().unwrap_or(path);
    looked.refused.push(title.to_owned());
    fail(api, heard, looked);
    Ok(())
}

/// What came into the library since the last look without having been listened to.
fn imports(
    app: App,
    api: &dyn Api,
    probe: &dyn Probe,
    heard: &mut Heard,
    looked: &mut Looked,
    profiles: &BTreeMap<i64, Language>,
    now: &str,
) -> Result<(), String> {
    fail(api, heard, looked);
    let with = match app {
        App::Radarr => "includeMovie=true",
        App::Sonarr => "includeSeries=true&includeEpisode=true",
    };
    // 3 is "imported from a download" in both apps.
    let list = api.get(&format!(
        "history/since?date={}&eventType=3&{with}",
        heard.since
    ))?;
    let mut pending = false;
    let mut seen = BTreeSet::new();
    let mut refused = BTreeSet::new();
    for record in list.as_array().ok_or("no history")? {
        let Some(id) = record["id"].as_i64() else {
            continue;
        };
        seen.insert(id);
        if heard.imports.contains(&id) {
            continue;
        }
        // Those of other profiles are done with too: a title that asks for a language later
        // keeps what it already had (R4).
        if let Some((unit, asked)) = asked(app, record, profiles) {
            let one = Import {
                record,
                unit,
                asked,
            };
            if let Err(e) = import(app, api, probe, heard, looked, &one, &mut refused) {
                looked.problems.push(e);
                let tries = heard.unread.entry(id).or_default();
                *tries += 1;
                if *tries < TRIES {
                    pending = true;
                    continue;
                }
            }
        }
        heard.unread.remove(&id);
        heard.imports.insert(id);
    }
    if !pending {
        now.clone_into(&mut heard.since);
        heard.imports.retain(|id| seen.contains(id));
    }
    Ok(())
}

/// One look at one app. `now` is this moment as the apps write it (RFC 3339, UTC).
/// The caller keeps `heard`, also when something failed.
pub fn look(
    app: App,
    api: &dyn Api,
    downloads: &dyn Downloads,
    probe: &dyn Probe,
    heard: &mut Heard,
    now: &str,
) -> Result<Looked, String> {
    let mut looked = Looked::default();
    let profiles = profiles(api)?;
    if profiles.is_empty() {
        return Ok(looked);
    }
    // What was in the library before is never looked at, nor refused.
    if heard.since.is_empty() {
        now.clone_into(&mut heard.since);
    }
    let queued = queue(app, api, &profiles)?;
    // Removed, or its title asks for no language any more: full speed again.
    for hash in heard.held.clone() {
        if !queued.contains_key(&hash)
            && let Err(e) = release(downloads, heard, &hash)
        {
            looked.problems.push(e);
        }
    }
    for (hash, records) in queued {
        if heard.passed.contains(&hash) {
            continue;
        }
        if let Err(e) = download(
            app,
            api,
            downloads,
            probe,
            heard,
            &mut looked,
            &hash,
            &records,
        ) {
            looked.problems.push(e);
        }
    }
    imports(app, api, probe, heard, &mut looked, &profiles, now)?;
    Ok(looked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// An app that answers from a table, by the start of the path, and notes what it is told.
    #[derive(Default)]
    struct Fake {
        answers: Vec<(&'static str, Value)>,
        sent: RefCell<Vec<String>>,
        torrent: Option<Torrent>,
        did: RefCell<Vec<&'static str>>,
        /// The language of each file; a file that is not here cannot be read.
        files: BTreeMap<&'static str, &'static str>,
    }

    impl Api for Fake {
        fn get(&self, path: &str) -> Result<Value, String> {
            let found = self
                .answers
                .iter()
                .find(|(start, _)| path.starts_with(start));
            found.map(|a| a.1.clone()).ok_or_else(|| path.to_owned())
        }

        fn send(&self, method: &str, path: &str, _: &Value) -> Result<Value, String> {
            self.sent.borrow_mut().push(format!("{method} {path}"));
            Ok(Value::Null)
        }
    }

    impl Downloads for Fake {
        fn torrent(&self, _: &str) -> Result<Option<Torrent>, String> {
            Ok(self.torrent.clone())
        }

        fn hold(&self, _: &str) -> Result<bool, String> {
            self.did.borrow_mut().push("hold");
            Ok(true)
        }

        fn release(&self, _: &str) -> Result<(), String> {
            self.did.borrow_mut().push("release");
            Ok(())
        }

        fn stop(&self, _: &str) -> Result<(), String> {
            self.did.borrow_mut().push("stop");
            Ok(())
        }
    }

    impl Probe for Fake {
        fn audio(&self, path: &str) -> Result<Value, String> {
            let language = self.files.get(path).ok_or("unreadable")?;
            Ok(json!({ "streams": [{ "codec_type": "audio", "tags": { "language": language } }] }))
        }
    }

    const NOW: &str = "2026-12-30T10:00:00Z";

    fn movie(profile: i64, has_file: bool) -> Value {
        json!({ "id": 4, "qualityProfileId": profile, "hasFile": has_file,
                "originalLanguage": { "name": "English" } })
    }

    fn radarr(profile: i64, has_file: bool, progress: f64, file: Option<&'static str>) -> Fake {
        let spanish = Language::SpanishSpain.profile_name();
        let queue = json!({ "records": [{ "id": 11, "downloadId": "ABC", "protocol": "torrent",
            "title": "Invented", "movie": movie(profile, has_file) }] });
        Fake {
            answers: vec![
                (
                    "qualityprofile",
                    json!([{ "id": 7, "name": spanish }, { "id": 1, "name": "Any" }]),
                ),
                ("queue", queue),
                ("history/since", json!([])),
            ],
            torrent: Some(Torrent {
                progress,
                listed: true,
                videos: vec!["/data/torrents/a.mkv".into()],
            }),
            files: file
                .map(|l| ("/data/torrents/a.mkv", l))
                .into_iter()
                .collect(),
            ..Fake::default()
        }
    }

    fn once(fake: &Fake, heard: &mut Heard) -> Looked {
        look(App::Radarr, fake, fake, fake, heard, NOW).unwrap()
    }

    #[test]
    fn a_wrong_download_is_refused_and_another_searched_until_the_fifth() {
        let fake = radarr(7, false, 0.1, Some("eng"));
        let mut heard = Heard::default();
        for n in 1..=ENOUGH {
            let looked = once(&fake, &mut heard);
            assert_eq!(looked.refused, ["Invented"]);
            assert_eq!(looked.gave_up.is_empty(), n < ENOUGH);
            assert_eq!(
                fake.sent.borrow().last().unwrap(),
                &format!(
                    "DELETE queue/bulk?removeFromClient=true&blocklist=true&skipRedownload={}",
                    n == ENOUGH
                )
            );
        }
        assert_eq!(heard.refusals[&4], ENOUGH);
    }

    #[test]
    fn a_right_one_is_held_until_it_is_read_and_looked_at_once() {
        let mut fake = radarr(7, false, 0.1, None);
        let mut heard = Heard::default();
        once(&fake, &mut heard);
        once(&fake, &mut heard);
        assert_eq!(*fake.did.borrow(), ["hold"]);
        fake.files.insert("/data/torrents/a.mkv", "spa");
        once(&fake, &mut heard);
        once(&fake, &mut heard);
        assert_eq!(*fake.did.borrow(), ["hold", "release"]);
        assert!(heard.passed.contains("abc"));
        assert!(fake.sent.borrow().is_empty());
    }

    #[test]
    fn titles_of_other_profiles_are_never_touched() {
        let fake = radarr(1, false, 0.1, Some("eng"));
        let mut heard = Heard::default();
        assert_eq!(once(&fake, &mut heard), Looked::default());
        assert!(fake.did.borrow().is_empty() && fake.sent.borrow().is_empty());
    }

    #[test]
    fn without_profiles_of_odiseus_nothing_happens() {
        let mut fake = radarr(7, false, 0.1, Some("eng"));
        fake.answers[0].1 = json!([{ "id": 7, "name": "Any" }]);
        let mut heard = Heard::default();
        assert_eq!(once(&fake, &mut heard), Looked::default());
        assert_eq!(heard, Heard::default());
    }

    #[test]
    fn what_would_replace_a_file_is_stopped_before_it_ends_unread() {
        let fake = radarr(7, true, 0.95, None);
        once(&fake, &mut Heard::default());
        assert_eq!(*fake.did.borrow(), ["hold", "stop"]);
        // One that replaces nothing goes on, and is looked at again in the library.
        let fake = radarr(7, false, 0.95, None);
        once(&fake, &mut Heard::default());
        assert_eq!(*fake.did.borrow(), ["hold"]);
    }

    fn imported(file: &'static str) -> Fake {
        let mut fake = radarr(7, true, 1.0, None);
        fake.answers[1].1 = json!({ "records": [] });
        fake.answers[2].1 = json!([{ "id": 30, "movieId": 4, "downloadId": "ABC",
            "sourceTitle": "Invented", 
            "data": { "importedPath": "/data/media/a.mkv", "fileId": "90",
                      "downloadClient": "qBittorrent" },
            "movie": movie(7, true) }]);
        fake.answers.extend([
            (
                "moviefile",
                json!([{ "id": 90, "path": "/data/media/a.mkv" }]),
            ),
            (
                "history?",
                json!({ "records": [{ "id": 29, "movieId": 4 }] }),
            ),
        ]);
        fake.files = [("/data/media/a.mkv", file)].into();
        fake
    }

    #[test]
    fn a_wrong_import_leaves_the_library_and_another_is_searched() {
        let fake = imported("eng");
        let mut heard = Heard::default();
        assert_eq!(once(&fake, &mut heard).refused, ["Invented"]);
        assert_eq!(
            *fake.sent.borrow(),
            ["DELETE moviefile/90", "POST history/failed/29"]
        );
        once(&fake, &mut heard);
        assert_eq!(fake.sent.borrow().len(), 2);
    }

    #[test]
    fn a_right_import_stays_and_one_already_heard_is_not_read_again() {
        let fake = imported("spa");
        once(&fake, &mut Heard::default());
        assert!(fake.sent.borrow().is_empty());
        let fake = imported("eng");
        let mut heard = Heard {
            passed: ["abc".to_owned()].into(),
            ..Heard::default()
        };
        once(&fake, &mut heard);
        assert!(fake.sent.borrow().is_empty());
    }

    #[test]
    fn what_somebody_brought_or_had_before_is_never_deleted() {
        // By hand: no download client.
        let mut by_hand = imported("eng");
        by_hand.answers[2].1[0]["data"]["downloadClient"] = Value::Null;
        // Another file in the same place.
        let mut other_file = imported("eng");
        other_file.answers[3].1[0]["id"] = json!(91);
        // Never asked for by the app.
        let mut not_grabbed = imported("eng");
        not_grabbed.answers[4].1 = json!({ "records": [] });
        for fake in [by_hand, other_file, not_grabbed] {
            once(&fake, &mut Heard::default());
            assert!(fake.sent.borrow().is_empty());
        }
        // Imported under another profile, and moved to the language one afterwards.
        let mut fake = imported("eng");
        fake.answers[2].1[0]["movie"] = movie(1, true);
        let mut heard = Heard::default();
        once(&fake, &mut heard);
        fake.answers[2].1[0]["movie"] = movie(7, true);
        once(&fake, &mut heard);
        assert!(fake.sent.borrow().is_empty());
    }

    #[test]
    fn imports_stop_being_refused_after_enough() {
        let fake = imported("eng");
        let mut heard = Heard {
            refusals: [(4, ENOUGH - 1)].into(),
            ..Heard::default()
        };
        assert_eq!(once(&fake, &mut heard).gave_up, [4]);
        assert!(fake.sent.borrow().is_empty());
    }

    #[test]
    fn an_import_that_cannot_be_read_is_looked_at_again() {
        let mut fake = imported("eng");
        fake.files.clear();
        let mut heard = Heard::default();
        once(&fake, &mut heard);
        assert!(heard.imports.is_empty());
        fake.files.insert("/data/media/a.mkv", "eng");
        assert_eq!(once(&fake, &mut heard).refused, ["Invented"]);
    }

    #[test]
    fn a_hold_ends_when_the_title_asks_for_no_language_any_more() {
        let mut fake = radarr(7, false, 0.1, None);
        let mut heard = Heard::default();
        once(&fake, &mut heard);
        fake.answers[1].1 = json!({ "records": [] });
        once(&fake, &mut heard);
        assert_eq!(*fake.did.borrow(), ["hold", "release"]);
    }

    #[test]
    fn as_filmed_in_an_unknown_language_refuses_nothing() {
        let asked = Asked {
            filmed: false,
            language: Language::AsFilmed,
            original: code_of("Klingon"),
            has_file: false,
        };
        let track = audio::Track {
            language: "tlh".into(),
            title: String::new(),
        };
        assert_eq!(judge(&[track], &asked), Verdict::NotSaid);
    }

    #[test]
    fn what_was_brought_as_it_was_filmed_is_held_to_the_original_language() {
        let brought = |file| {
            let mut fake = radarr(7, false, 0.1, Some(file));
            fake.answers[1].1["records"][0]["customFormatScore"] = json!(600);
            fake
        };
        // The original one stays.
        let fake = brought("eng");
        once(&fake, &mut Heard::default());
        assert!(fake.sent.borrow().is_empty());
        // A third language is refused, and says nothing against the one asked for.
        let fake = brought("ger");
        let mut heard = Heard::default();
        assert_eq!(once(&fake, &mut heard).refused, ["Invented"]);
        assert!(heard.refusals.is_empty());
        assert!(fake.sent.borrow()[0].ends_with("skipRedownload=false"));
    }
}
