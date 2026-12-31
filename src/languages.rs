//! Films and series in one's language: what each language asks Radarr and Sonarr for
//! (spec: your-language, "The profile" and R5 to R8).
//!
//! All languages share one recipe, and each brings its own words. The words and points of
//! Spanish from Spain are those of a profile in daily use. Those for French start from the
//! recipes of TRaSH Guides (<https://github.com/TRaSH-Guides/Guides>, MIT licence,
//! Copyright (c) 2021 TRaSH), pinned here and never downloaded while running.
//!
//! What Odiseus writes in an app it owns, and nothing else (R29, decision 0012): a format or a
//! profile that somebody changed is left as it is until they are asked.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::servarr::Arr;

/// Under this, nothing counts as being in the chosen language (R5).
pub const MIN_SCORE: i64 = 1500;

const CLEARLY: i64 = 10000;
const LOCAL_WRITING: i64 = 8500;
const ACCENT_NOT_SAID: i64 = 1500;
/// Enough that no picture can make up for it (R6).
const NEVER: i64 = -30000;
const MANY_LANGUAGES: i64 = -3000;

// Language ids, the same in Radarr and Sonarr.
const ORIGINAL: i64 = -2;
const ENGLISH: i64 = 1;
const FRENCH: i64 = 2;
const SPANISH: i64 = 3;
const GERMAN: i64 = 4;
const ITALIAN: i64 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum App {
    Radarr,
    Sonarr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    SpanishSpain,
    FrenchFrance,
    German,
    Italian,
    English,
    AsFilmed,
}

/// The languages of the first group, in the order in which they are offered.
pub const ALL: [Language; 6] = [
    Language::SpanishSpain,
    Language::FrenchFrance,
    Language::German,
    Language::Italian,
    Language::English,
    Language::AsFilmed,
];

impl Language {
    /// Stable id, for the state and the API.
    pub fn id(self) -> &'static str {
        match self {
            Language::SpanishSpain => "es-ES",
            Language::FrenchFrance => "fr-FR",
            Language::German => "de",
            Language::Italian => "it",
            Language::English => "en",
            Language::AsFilmed => "original",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        ALL.into_iter().find(|l| l.id() == id)
    }

    /// The name of the profile in Radarr and Sonarr. "Odiseus" says whose it is (R29).
    pub fn profile_name(self) -> &'static str {
        match self {
            Language::SpanishSpain => "Odiseus: Spanish from Spain",
            Language::FrenchFrance => "Odiseus: French from France",
            Language::German => "Odiseus: German",
            Language::Italian => "Odiseus: Italian",
            Language::English => "Odiseus: English",
            Language::AsFilmed => "Odiseus: as it was filmed",
        }
    }
}

/// One thing a release must be. All those of a format must hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    /// A .NET regular expression on the title, not case sensitive unless it says `(?-i)`.
    Title(&'static str),
    NotTitle(&'static str),
    /// A language the app reads in the release.
    Language(i64),
    NotLanguage(i64),
    Resolution(u32),
    /// Over `.0` and up to `.1`, in GB.
    Size(u32, u32),
}

/// A custom format and the points it gives in one profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Format {
    /// Unique in the app: formats are shared by all its profiles.
    pub name: &'static str,
    pub score: i64,
    pub when: Vec<Condition>,
}

fn format(name: &'static str, score: i64, when: &[Condition]) -> Format {
    Format {
        name,
        score,
        when: when.to_vec(),
    }
}

use Condition::{NotLanguage, NotTitle, Resolution, Size, Title};

const ES_CLEAR: &str = r"(\bcastellano\b|[\[(]cast[\])]|(?:\b(?:19|20)\d{2}\b|\b(?:480|576|720|1080|2160)p\b|\bbluray\b|\bweb[-_. ]?dl\b).{0,120}\bcast\b|\bes[-_. ]es\b|\b(?:spanish|espa[nñ]ol)[ ._(-]+(?:spain|espa[nñ]a)\b|\b(?:spain|espa[nñ]a)[ ._(-]+(?:spanish|espa[nñ]ol)\b)";
const ES_AS_WRITTEN: &str = r"(?-i)\bSPANISH\b";
const ES_ANY: &str = r"(\bspanish\b|\bespa[nñ]ol\b|\besp\b|\bspa\b)";
const ES_LATIN: &str = r"(latino|\blat\b|latam|\bes[-_. ]?(419|mx)\b|\bmexicano\b)";
const ES_MANY: &str = r"(\b(french|fran[cç]ais|german|deutsch|italian|italiano|portuguese|portugu[eê]s|russian|polish|czech|hungarian|turkish|hindi|japanese|korean|chinese|ukrainian|dutch|swedish|norwegian|danish|finnish|thai|arabic|hebrew|greek|romanian)\b.{0,80}(spanish|espa[nñ]ol|\bspa\b|\besp\b)|(spanish|espa[nñ]ol|\bspa\b|\besp\b).{0,80}\b(french|fran[cç]ais|german|deutsch|italian|italiano|portuguese|portugu[eê]s|russian|polish|czech|hungarian|turkish|hindi|japanese|korean|chinese|ukrainian|dutch|swedish|norwegian|danish|finnish|thai|arabic|hebrew|greek|romanian)\b|\bQxR\b|\br00t\b)";

// `VF2` carries both accents.
const FR_CLEAR: &str = r"\b(TRUEFRENCH|VFF|VFI|VF2)\b";
const FR_AS_WRITTEN: &str = r"(?-i)\bFRENCH\b";
const FR_QUEBEC: &str = r"\b(VFQ|VQ|\d{3,4}p[ .]CAN?|MULTi[ .](FR(A|ENCH)[ .])?CAN?)\b";
const FR_MANY: &str = r"(\b(spanish|german|italian|portuguese|russian|polish|czech|hungarian|turkish|hindi|japanese|korean|chinese|dutch|swedish|norwegian|danish|finnish|thai|arabic)\b.{0,80}\bfrench\b|\bfrench\b.{0,80}\b(spanish|german|italian|portuguese|russian|polish|czech|hungarian|turkish|hindi|japanese|korean|chinese|dutch|swedish|norwegian|danish|finnish|thai|arabic)\b)";
const FR_SUBTITLES: &str = r"\b(VOST[A-Z]*|SUBFR(A|ENCH)?)\b";

const DE_SUBTITLES: &str = r"\b(ger(man)?[ ._-]?sub(s|bed)?|sub(s|bed)?[ ._-]?ger(man)?|OmU)\b";
const DE_AUDIO_TOO: &str = r"\b(DL|ML|dubbed|synced)\b";

const IT_SUBTITLES: &str = r"\b(sub[ ._-]?ita|ita[ ._-]?subs?)\b";
// Named twice: once for the audio and once for the subtitles.
const IT_AUDIO_TOO: &str = r"\bita(lian)?\b.*\bita(lian)?\b";

/// The words of one language.
fn words(language: Language) -> Vec<Format> {
    use Condition::Language as Audio;
    // A film shot in the language does not need to say so (R8).
    let shot_in = |name, id| format(name, ACCENT_NOT_SAID, &[Audio(id), Audio(ORIGINAL)]);
    match language {
        Language::SpanishSpain => vec![
            format("Odiseus: Spanish from Spain", CLEARLY, &[Title(ES_CLEAR)]),
            format(
                "Odiseus: SPANISH as sites in Spain write it",
                LOCAL_WRITING,
                &[Title(ES_AS_WRITTEN), NotTitle(ES_LATIN), NotTitle(ES_MANY)],
            ),
            format(
                "Odiseus: Spanish, accent not said",
                ACCENT_NOT_SAID,
                &[Title(ES_ANY), NotTitle(ES_LATIN)],
            ),
            format(
                "Odiseus: only Latin American Spanish",
                NEVER,
                &[Title(ES_LATIN), NotTitle(ES_CLEAR)],
            ),
            format(
                "Odiseus: Spanish in a list of many languages",
                MANY_LANGUAGES,
                &[Title(ES_MANY)],
            ),
            shot_in("Odiseus: shot in Spanish", SPANISH),
        ],
        Language::FrenchFrance => vec![
            format("Odiseus: French from France", CLEARLY, &[Title(FR_CLEAR)]),
            format(
                "Odiseus: FRENCH as sites in France write it",
                LOCAL_WRITING,
                &[
                    Title(FR_AS_WRITTEN),
                    NotTitle(FR_QUEBEC),
                    NotTitle(FR_MANY),
                    NotTitle(FR_SUBTITLES),
                ],
            ),
            format(
                "Odiseus: French, accent not said",
                ACCENT_NOT_SAID,
                &[Audio(FRENCH), NotTitle(FR_QUEBEC), NotTitle(FR_MANY)],
            ),
            format(
                "Odiseus: only French from Quebec",
                NEVER,
                &[Title(FR_QUEBEC), NotTitle(FR_CLEAR)],
            ),
            format(
                "Odiseus: only French subtitles",
                NEVER,
                &[Title(FR_SUBTITLES), NotTitle(FR_CLEAR)],
            ),
            shot_in("Odiseus: shot in French", FRENCH),
        ],
        Language::German => vec![
            format("Odiseus: German", CLEARLY, &[Audio(GERMAN)]),
            format(
                "Odiseus: only German subtitles",
                NEVER,
                &[Title(DE_SUBTITLES), NotTitle(DE_AUDIO_TOO)],
            ),
        ],
        Language::Italian => vec![
            format("Odiseus: Italian", CLEARLY, &[Audio(ITALIAN)]),
            format(
                "Odiseus: only Italian subtitles",
                NEVER,
                &[Title(IT_SUBTITLES), NotTitle(IT_AUDIO_TOO)],
            ),
        ],
        Language::English => vec![format("Odiseus: English", CLEARLY, &[Audio(ENGLISH)])],
        // A dubbed release is not the film as it was filmed.
        Language::AsFilmed => vec![format(
            "Odiseus: not as it was filmed",
            NEVER,
            &[NotLanguage(ORIGINAL)],
        )],
    }
}

/// The picture, the same for every language.
fn picture(app: App) -> Vec<Format> {
    let mut all = vec![
        format("Odiseus: 4K", 1000, &[Resolution(2160)]),
        format("Odiseus: 1080p", 600, &[Resolution(1080)]),
        format("Odiseus: HEVC", 300, &[Title(r"(x265|h265|h\.265|hevc)")]),
        format("Odiseus: AV1", -6000, &[Title(r"\bav1\b")]),
        format(
            "Odiseus: artificially enlarged",
            -20000,
            &[Title(
                r"\b(?:upscal|uscal)(?:e|ed|ing)\b|ai[ ._-]*enhanced|\bRIFE\b",
            )],
        ),
    ];
    // A series release may be an episode or a whole season, so its size says nothing here.
    // The limits for series are to be measured first (R10).
    if app == App::Radarr {
        all.push(format(
            "Odiseus: absurd size for 1080p",
            -20000,
            &[Resolution(1080), Size(15, 1000)],
        ));
        all.push(format(
            "Odiseus: absurd size for 4K",
            -20000,
            &[Resolution(2160), Size(35, 1000)],
        ));
    }
    all
}

/// Every format of the profile of one language, with its points.
pub fn formats(language: Language, app: App) -> Vec<Format> {
    let mut all = words(language);
    all.extend(picture(app));
    all
}

/// Under this the profile takes nothing. A film as it was filmed has no words to show.
pub fn min_score(language: Language) -> i64 {
    match language {
        Language::AsFilmed => 0,
        _ => MIN_SCORE,
    }
}

/// The body that creates `format` in Radarr or Sonarr.
pub fn format_body(format: &Format) -> Value {
    let specifications: Vec<Value> = format
        .when
        .iter()
        .enumerate()
        .map(|(n, condition)| {
            let value = |v: Value| json!([{ "name": "value", "value": v }]);
            let (implementation, negate, fields) = match *condition {
                Title(r) => ("ReleaseTitleSpecification", false, value(json!(r))),
                NotTitle(r) => ("ReleaseTitleSpecification", true, value(json!(r))),
                Condition::Language(id) => ("LanguageSpecification", false, value(json!(id))),
                NotLanguage(id) => ("LanguageSpecification", true, value(json!(id))),
                Resolution(p) => ("ResolutionSpecification", false, value(json!(p))),
                Size(min, max) => (
                    "SizeSpecification",
                    false,
                    json!([{ "name": "min", "value": min }, { "name": "max", "value": max }]),
                ),
            };
            json!({
                "name": format!("{} {}", format.name, n + 1),
                "implementation": implementation,
                "negate": negate,
                "required": true,
                "fields": fields,
            })
        })
        .collect();
    json!({
        "name": format.name,
        "includeCustomFormatWhenRenaming": false,
        "specifications": specifications,
    })
}

/// The qualities a profile takes, by the name the apps give them.
const QUALITIES: [&str; 9] = [
    "HDTV-720p",
    "WEB 720p",
    "Bluray-720p",
    "HDTV-1080p",
    "WEB 1080p",
    "Bluray-1080p",
    "HDTV-2160p",
    "WEB 2160p",
    "Bluray-2160p",
];
const GROUP_ID: i64 = 1900;

fn item_name(item: &Value) -> Option<&str> {
    item["name"]
        .as_str()
        .or_else(|| item["quality"]["name"].as_str())
}

/// The body of the profile, made from the app's own `qualityprofile/schema`, which must
/// already list the formats of the language.
pub fn profile_body(language: Language, app: App, schema: &Value) -> Result<Value, String> {
    let mut profile = schema.clone();
    let items = schema["items"].as_array().ok_or("no qualities")?;
    // All the good qualities count the same: what decides is the points.
    let mut taken = Vec::new();
    let mut left = Vec::new();
    let mut found = 0;
    for item in items {
        if item_name(item).is_some_and(|n| QUALITIES.contains(&n)) {
            found += 1;
            let inside = match item["items"].as_array() {
                Some(group) if !group.is_empty() => group.clone(),
                _ => vec![item.clone()],
            };
            for mut quality in inside {
                quality["allowed"] = json!(true);
                taken.push(quality);
            }
        } else {
            let mut item = item.clone();
            item["allowed"] = json!(false);
            left.push(item);
        }
    }
    if found != QUALITIES.len() {
        return Err("the app does not have the qualities Odiseus knows".into());
    }
    // The apps order the list from worst to best.
    left.push(json!({ "id": GROUP_ID, "name": "Odiseus", "allowed": true, "items": taken }));
    profile["items"] = json!(left);
    profile["cutoff"] = json!(GROUP_ID);

    let ours = formats(language, app);
    let listed = profile["formatItems"]
        .as_array_mut()
        .ok_or("no formats in the profile")?;
    let mut scored = 0;
    for entry in listed {
        let found = ours.iter().find(|f| entry["name"] == json!(f.name));
        scored += usize::from(found.is_some());
        entry["score"] = json!(found.map_or(0, |f| f.score));
    }
    if scored != ours.len() {
        return Err("some formats of the language are not in the app yet".into());
    }

    profile["name"] = json!(language.profile_name());
    profile["upgradeAllowed"] = json!(true);
    profile["minFormatScore"] = json!(min_score(language));
    profile["minUpgradeFormatScore"] = json!(1);
    // The best picture of each app, on top of the language said clearly.
    let picture = if app == App::Radarr { 1300 } else { 900 };
    let base = if language == Language::AsFilmed {
        0
    } else {
        CLEARLY
    };
    profile["cutoffFormatScore"] = json!(base + picture);
    // Radarr also searches by the title in this language (R9). Sonarr has no such setting.
    if app == App::Radarr {
        let id = match language {
            Language::SpanishSpain => SPANISH,
            Language::FrenchFrance => FRENCH,
            Language::German => GERMAN,
            Language::Italian => ITALIAN,
            Language::English => ENGLISH,
            Language::AsFilmed => ORIGINAL,
        };
        profile["language"] = json!({ "id": id });
    }
    Ok(profile)
}

/// What Odiseus decides of a format, whatever else the app says about it.
fn format_content(format: &Value) -> Value {
    let specifications: Vec<Value> = format["specifications"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|s| {
            // The app lists the fields with their labels and help; only the values are ours.
            let fields: BTreeMap<&str, &Value> = s["fields"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|f| Some((f["name"].as_str()?, &f["value"])))
                .filter(|(name, _)| *name != "exceptLanguage")
                .collect();
            json!([s["implementation"], s["negate"], s["required"], fields])
        })
        .collect();
    json!(specifications)
}

/// What Odiseus decides of a profile.
fn profile_content(profile: &Value) -> Value {
    let mut scores: Vec<(&str, i64)> = profile["formatItems"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| Some((f["name"].as_str()?, f["score"].as_i64()?)))
        .filter(|(_, score)| *score != 0)
        .collect();
    scores.sort_unstable();
    let mut qualities = Vec::new();
    for item in profile["items"].as_array().into_iter().flatten() {
        if item["allowed"] != json!(true) {
            continue;
        }
        match item["items"].as_array() {
            Some(group) if !group.is_empty() => {
                qualities.extend(group.iter().filter_map(item_name));
            }
            _ => qualities.extend(item_name(item)),
        }
    }
    json!([
        scores,
        qualities,
        profile["upgradeAllowed"],
        profile["minFormatScore"],
        profile["cutoffFormatScore"],
        profile["minUpgradeFormatScore"],
        profile["language"]["id"],
    ])
}

fn fingerprint(content: &Value) -> String {
    Sha256::digest(content.to_string())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// What to do with one format or profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Create,
    Keep,
    /// It is as Odiseus left it, and the recipe is newer.
    Update,
    /// Somebody else changed it: it is not written again without asking.
    Ask,
}

fn step(current: Option<&Value>, wanted: &Value, recorded: Option<&String>) -> Step {
    match current {
        None => Step::Create,
        Some(current) if current == wanted => Step::Keep,
        Some(current) if recorded == Some(&fingerprint(current)) => Step::Update,
        Some(_) => Step::Ask,
    }
}

/// What Odiseus left in one app, by name, to tell its own work from a change by others.
pub type Records = BTreeMap<String, String>;

/// What writing the profile of a language did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Written {
    /// The id of the profile in the app.
    pub profile: i64,
    /// Names of what was left as it is, because somebody changed it.
    pub changed_by_others: Vec<String>,
}

fn by_name<'a>(list: &'a [Value], name: &str) -> Option<&'a Value> {
    list.iter().find(|x| x["name"] == json!(name))
}

/// Writes one format or profile, unless somebody else changed it, and gives its id.
fn put(
    arr: &Arr,
    path: &str,
    have: &[Value],
    mut body: Value,
    content: fn(&Value) -> Value,
    records: &mut Records,
    written: &mut Written,
) -> Result<i64, String> {
    let name = body["name"].as_str().ok_or("no name")?.to_owned();
    let key = format!("{path}/{name}");
    let current = by_name(have, &name);
    let wanted = content(&body);
    let id = current.and_then(|c| c["id"].as_i64());
    let id = match step(current.map(content).as_ref(), &wanted, records.get(&key)) {
        Step::Create => arr.send("POST", path, &body)?["id"].as_i64(),
        Step::Update => {
            body["id"] = json!(id);
            arr.send("PUT", &format!("{path}/{}", body["id"]), &body)?;
            id
        }
        Step::Keep => id,
        Step::Ask => {
            written.changed_by_others.push(name);
            return id.ok_or_else(|| "the app gave no id".into());
        }
    };
    records.insert(key, fingerprint(&wanted));
    id.ok_or_else(|| "the app gave no id".into())
}

/// Creates in an app the formats and the profile of a language, or brings up to date those
/// that are still as Odiseus left them. Those of the user are never touched.
/// The caller keeps `records`, also when this fails half way.
pub fn write(
    arr: &Arr,
    app: App,
    language: Language,
    records: &mut Records,
) -> Result<Written, String> {
    let mut written = Written::default();
    let have = arr.list("customformat")?;
    for format in formats(language, app) {
        put(
            arr,
            "customformat",
            &have,
            format_body(&format),
            format_content,
            records,
            &mut written,
        )?;
    }
    let schema = arr.get("qualityprofile/schema")?;
    written.profile = put(
        arr,
        "qualityprofile",
        &arr.list("qualityprofile")?,
        profile_body(language, app, &schema)?,
        profile_content,
        records,
        &mut written,
    )?;
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_still_as_odiseus_left_it_is_written_again() {
        let old = json!("old");
        let new = json!("new");
        let left = fingerprint(&old);
        assert_eq!(step(None, &new, None), Step::Create);
        assert_eq!(step(Some(&new), &new, None), Step::Keep);
        assert_eq!(step(Some(&old), &new, Some(&left)), Step::Update);
        let theirs = json!("theirs");
        assert_eq!(step(Some(&theirs), &new, Some(&left)), Step::Ask);
        // The same name, never written by Odiseus.
        assert_eq!(step(Some(&theirs), &new, None), Step::Ask);
    }

    #[test]
    fn what_the_app_adds_to_a_format_does_not_count_as_a_change() {
        for f in formats(Language::German, App::Radarr) {
            let sent = format_body(&f);
            let mut answered = sent.clone();
            answered["id"] = json!(7);
            for spec in answered["specifications"].as_array_mut().unwrap() {
                spec["implementationName"] = json!("Language");
                for field in spec["fields"].as_array_mut().unwrap() {
                    field["label"] = json!("Value");
                }
            }
            assert_eq!(format_content(&answered), format_content(&sent));
        }
    }

    #[test]
    fn ids_go_both_ways() {
        for language in ALL {
            assert_eq!(Language::from_id(language.id()), Some(language));
        }
    }

    #[test]
    fn a_format_name_means_the_same_in_every_profile() {
        let mut seen = std::collections::HashMap::new();
        for app in [App::Radarr, App::Sonarr] {
            for language in ALL {
                for f in formats(language, app) {
                    assert!(f.name.starts_with("Odiseus: "));
                    let when = seen.entry(f.name).or_insert_with(|| f.when.clone());
                    assert_eq!(*when, f.when, "{}", f.name);
                }
            }
        }
    }

    #[test]
    fn picture_alone_never_makes_a_release_count_as_the_language() {
        let best: i64 = 1000 + 300;
        assert!(best < MIN_SCORE);
    }
}
