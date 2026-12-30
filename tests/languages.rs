//! What must happen to a release in each language (spec: your-language, R5 to R9).
//!
//! The titles are invented. `the_table` answers them with a small copy of how the apps score,
//! so it runs anywhere. `the_real_apps_answer_the_same` asks the pinned Radarr and Sonarr,
//! through an indexer made for the test (see docs/research/language-profiles.md).

use odiseus::languages::{App, Condition, Language, formats, min_score};

// The ids of the apps.
const EN: i64 = 1;
const FR: i64 = 2;
const ES: i64 = 3;
const DE: i64 = 4;
const IT: i64 = 5;
/// "Spanish (Latino)", which the apps tell apart from Spanish. Radarr's id; Sonarr's is 34.
const LA: i64 = 37;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    /// It is in the chosen language and accent.
    Clear,
    /// It may be taken, and the audio will say.
    Unsure,
    Refused,
}
use Outcome::{Clear, Refused, Unsure};

struct Case {
    language: Language,
    /// The original language of the invented film.
    original: i64,
    /// What follows the name of the film in the release title.
    rest: &'static str,
    /// The languages the apps read in it. `original` when the title names none.
    read: &'static [i64],
    gigabytes: u32,
    outcome: Outcome,
}

const fn case(
    language: Language,
    original: i64,
    rest: &'static str,
    read: &'static [i64],
    outcome: Outcome,
) -> Case {
    Case {
        language,
        original,
        rest,
        read,
        gigabytes: 8,
        outcome,
    }
}

const fn sized(mut c: Case, gigabytes: u32) -> Case {
    c.gigabytes = gigabytes;
    c
}

const SPAIN: Language = Language::SpanishSpain;
const FRANCE: Language = Language::FrenchFrance;
const GERMAN: Language = Language::German;
const ITALIAN: Language = Language::Italian;
const ENGLISH: Language = Language::English;
const FILMED: Language = Language::AsFilmed;

#[rustfmt::skip]
const TABLE: &[Case] = &[
    // Spanish from Spain
    case(SPAIN, EN, "Castellano.1080p.BluRay.x264-AAA", &[ES], Clear),
    // A film that only says it this way is refused: Radarr reads no Spanish in it, and the
    // profile asks for Spanish so as to search by the translated title (R9). Series take it.
    case(SPAIN, EN, "1080p.BluRay.[Cast].x264-AAB", &[EN], Refused),
    case(SPAIN, EN, "SPANISH.1080p.BluRay.x264-AAC", &[ES], Clear),
    case(SPAIN, EN, "Spanish.1080p.BluRay.x264-AAD", &[ES], Unsure),
    case(SPAIN, EN, "Latino.1080p.BluRay.x264-AAE", &[LA], Refused),
    case(SPAIN, EN, "SPANISH.LATINO.1080p.BluRay.x264-AAF", &[ES, LA], Refused),
    case(SPAIN, EN, "Latino.2160p.BluRay.x265-AAG", &[LA], Refused),
    case(SPAIN, EN, "Castellano.Latino.1080p.BluRay.x264-AAH", &[ES, LA], Clear),
    case(SPAIN, EN, "1080p.BluRay.x264-AAI", &[EN], Refused),
    case(SPAIN, EN, "2160p.BluRay.x265-AAJ", &[EN], Refused),
    case(SPAIN, EN, "FRENCH.SPANISH.1080p.BluRay.x264-AAK", &[FR, ES], Refused),
    case(SPAIN, ES, "1080p.BluRay.x264-AAL", &[ES], Unsure),
    case(SPAIN, EN, "Castellano.1080p.BluRay.AV1-AAM", &[ES], Clear),
    case(SPAIN, EN, "Spanish.1080p.BluRay.AV1-AAN", &[ES], Refused),
    sized(case(SPAIN, EN, "Castellano.1080p.BluRay.x264-AAO", &[ES], Refused), 30),

    // French from France
    case(FRANCE, EN, "TRUEFRENCH.1080p.BluRay.x264-BAA", &[FR], Clear),
    case(FRANCE, EN, "MULTi.VFF.1080p.BluRay.x264-BAB", &[FR], Clear),
    case(FRANCE, EN, "FRENCH.1080p.BluRay.x264-BAC", &[FR], Clear),
    case(FRANCE, EN, "French.1080p.BluRay.x264-BAD", &[FR], Unsure),
    case(FRANCE, EN, "VFQ.1080p.BluRay.x264-BAE", &[FR], Refused),
    case(FRANCE, EN, "VF2.1080p.BluRay.x264-BAF", &[FR], Clear),
    case(FRANCE, EN, "1080p.BluRay.x264-BAG", &[EN], Refused),
    case(FRANCE, EN, "VOSTFR.1080p.BluRay.x264-BAH", &[EN], Refused),
    case(FRANCE, EN, "SPANISH.FRENCH.1080p.BluRay.x264-BAI", &[ES, FR], Refused),
    case(FRANCE, FR, "1080p.BluRay.x264-BAJ", &[FR], Unsure),

    // German
    case(GERMAN, EN, "German.DL.1080p.BluRay.x264-CAA", &[DE, EN], Clear),
    case(GERMAN, EN, "German.1080p.BluRay.x264-CAB", &[DE], Clear),
    case(GERMAN, EN, "German.Subbed.1080p.BluRay.x264-CAC", &[DE], Refused),
    case(GERMAN, EN, "1080p.BluRay.x264-CAD", &[EN], Refused),
    case(GERMAN, DE, "1080p.BluRay.x264-CAE", &[DE], Clear),

    // Italian
    case(ITALIAN, EN, "iTALiAN.1080p.BluRay.x264-DAA", &[IT], Clear),
    case(ITALIAN, EN, "ITA.ENG.1080p.BluRay.x264-DAB", &[IT, EN], Clear),
    case(ITALIAN, EN, "ENG.Sub.ITA.1080p.BluRay.x264-DAC", &[EN, IT], Refused),
    case(ITALIAN, EN, "1080p.BluRay.x264-DAD", &[EN], Refused),
    case(ITALIAN, IT, "1080p.BluRay.x264-DAE", &[IT], Clear),

    // English
    case(ENGLISH, EN, "1080p.BluRay.x264-EAA", &[EN], Clear),
    case(ENGLISH, ES, "ENGLISH.1080p.BluRay.x264-EAB", &[EN], Clear),
    case(ENGLISH, ES, "1080p.BluRay.x264-EAC", &[ES], Refused),

    // As it was filmed
    case(FILMED, EN, "1080p.BluRay.x264-FAA", &[EN], Unsure),
    case(FILMED, EN, "German.1080p.BluRay.x264-FAB", &[DE], Refused),
    case(FILMED, EN, "German.DL.1080p.BluRay.x264-FAC", &[DE, EN], Unsure),
    case(FILMED, ES, "1080p.BluRay.x264-FAD", &[ES], Unsure),
];

fn resolution(title: &str) -> u32 {
    [2160, 1080, 720]
        .into_iter()
        .find(|p| title.contains(&format!("{p}p")))
        .unwrap_or(0)
}

/// How the apps decide, in small: a format counts when all it asks for holds.
/// The points of a title, and whether a format of the chosen accent is among those that count.
fn score(case: &Case, app: App, title: &str) -> (i64, bool) {
    let matches = |r: &str| {
        regex::RegexBuilder::new(r)
            .case_insensitive(true)
            .build()
            .expect(r)
            .is_match(title)
    };
    let audio = |id: i64| {
        case.read
            .contains(&if id == -2 { case.original } else { id })
    };
    let counted: Vec<i64> = formats(case.language, app)
        .iter()
        .filter(|f| {
            f.when.iter().all(|c| match *c {
                Condition::Title(r) => matches(r),
                Condition::NotTitle(r) => !matches(r),
                Condition::Language(id) => audio(id),
                Condition::NotLanguage(id) => !audio(id),
                Condition::Resolution(p) => resolution(title) == p,
                Condition::Size(min, max) => case.gigabytes > min && case.gigabytes <= max,
            })
        })
        .map(|f| f.score)
        .collect();
    (counted.iter().sum(), counted.iter().any(|s| *s >= 8500))
}

fn outcome(language: Language, (score, clear): (i64, bool)) -> Outcome {
    if score < min_score(language) {
        Refused
    } else if clear {
        Clear
    } else {
        Unsure
    }
}

/// Radarr also refuses what lacks the language of the profile.
fn radarr_refuses(case: &Case) -> bool {
    let wanted = match case.language {
        SPAIN => ES,
        FRANCE => FR,
        GERMAN => DE,
        ITALIAN => IT,
        ENGLISH => EN,
        FILMED => case.original,
    };
    !case.read.contains(&wanted)
}

#[test]
fn the_table() {
    let mut wrong = Vec::new();
    for case in TABLE {
        let title = format!("Invented.Harbour.2020.{}", case.rest);
        let score = score(case, App::Radarr, &title);
        let got = if radarr_refuses(case) {
            Refused
        } else {
            outcome(case.language, score)
        };
        let score = score.0;
        if got != case.outcome {
            wrong.push(format!(
                "{} {title}: {got:?} ({score}), expected {:?}",
                case.language.id(),
                case.outcome
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn series_refuse_and_accept_the_same_words() {
    for case in TABLE.iter().filter(|c| c.gigabytes < 15) {
        let title = format!("Invented.Harbour.S01E01.{}", case.rest);
        let got = outcome(case.language, score(case, App::Sonarr, &title));
        // Sonarr has no language of the profile, so only the points speak.
        let expected = if case.rest.contains("[Cast]") {
            Clear
        } else {
            case.outcome
        };
        assert_eq!(got, expected, "{} {title}", case.language.id());
    }
}

mod real {
    //! The same table, answered by the apps.

    use super::*;
    use odiseus::languages::{ALL, MIN_SCORE, Records, write};
    use odiseus::servarr::Arr;
    use serde_json::{Value, json};
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// The releases the indexer offers now: title and size.
    type Offered = Arc<Mutex<Vec<(String, u64)>>>;

    fn env(name: &str) -> String {
        std::env::var(name).unwrap_or_else(|_| panic!("set {name}"))
    }

    /// A Torznab indexer that offers what the test puts in it.
    fn indexer(offered: Offered) -> u16 {
        let listener = TcpListener::bind("0.0.0.0:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut request = String::new();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                reader.read_line(&mut request).unwrap();
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap() > 2 {
                    line.clear();
                }
                let body = if request.contains("t=caps") {
                    r#"<caps><searching><search available="yes" supportedParams="q"/><tv-search available="yes" supportedParams="q,season,ep"/><movie-search available="yes" supportedParams="q"/></searching><categories><category id="2000" name="Movies"/><category id="5000" name="TV"/></categories></caps>"#.to_string()
                } else {
                    let category = if request.contains("t=tvsearch") || request.contains("cat=5") {
                        5000
                    } else {
                        2000
                    };
                    let items: String = offered
                        .lock()
                        .unwrap()
                        .iter()
                        .enumerate()
                        .map(|(n, (title, size))| {
                            format!(
                                r#"<item><title>{title}</title><guid>{title}-{n}</guid><pubDate>Mon, 01 Jun 2026 10:00:00 +0000</pubDate><size>{size}</size><link>http://invented.invalid/{n}.torrent</link><category>{category}</category><enclosure url="http://invented.invalid/{n}.torrent" length="{size}" type="application/x-bittorrent"/><torznab:attr name="seeders" value="9"/><torznab:attr name="category" value="{category}"/></item>"#
                            )
                        })
                        .collect();
                    format!(
                        r#"<?xml version="1.0"?><rss version="2.0" xmlns:torznab="http://torznab.com/schemas/2015/feed"><channel>{items}</channel></rss>"#
                    )
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        port
    }

    fn named(list: &[Value], name: &str) -> Option<i64> {
        list.iter()
            .find(|x| x["name"] == json!(name))
            .and_then(|x| x["id"].as_i64())
    }

    /// Writes the formats and the profile of a language; gives the id of the profile.
    fn set_up(arr: &Arr, app: App, language: Language, records: &mut Records) -> i64 {
        let written = write(arr, app, language, records).unwrap();
        assert_eq!(
            written.changed_by_others,
            Vec::<String>::new(),
            "use new apps"
        );
        written.profile
    }

    /// Writing again changes nothing, and what somebody changed is left as it is (R29).
    fn respects_others(arr: &Arr, app: App, records: &mut Records) {
        let language = Language::SpanishSpain;
        let before = arr.list("qualityprofile").unwrap();
        let first = write(arr, app, language, records).unwrap();
        assert_eq!(first.changed_by_others, Vec::<String>::new());
        assert_eq!(arr.list("qualityprofile").unwrap(), before);

        let mut profile = arr
            .get(&format!("qualityprofile/{}", first.profile))
            .unwrap();
        profile["minFormatScore"] = json!(2000);
        let path = format!("qualityprofile/{}", first.profile);
        arr.send("PUT", &path, &profile).unwrap();
        let again = write(arr, app, language, records).unwrap();
        assert_eq!(again.changed_by_others, [language.profile_name()]);
        assert_eq!(arr.get(&path).unwrap()["minFormatScore"], json!(2000));
        profile["minFormatScore"] = json!(MIN_SCORE);
        arr.send("PUT", &path, &profile).unwrap();
    }

    fn add_indexer(arr: &Arr, url: &str) {
        let name = "Invented (languages test)";
        if let Some(id) = named(&arr.list("indexer").unwrap(), name) {
            arr.send("DELETE", &format!("indexer/{id}"), &Value::Null)
                .unwrap();
        }
        let mut item = arr.schema_item("indexer", "Torznab").unwrap();
        item["name"] = json!(name);
        item["enableRss"] = json!(false);
        item["enableAutomaticSearch"] = json!(false);
        item["enableInteractiveSearch"] = json!(true);
        odiseus::servarr::set_field(&mut item, "baseUrl", json!(url)).unwrap();
        arr.send("POST", "indexer?forceSave=true", &item).unwrap();
    }

    fn original_name(language: i64) -> &'static str {
        match language {
            FR => "Fr",
            ES => "Es",
            DE => "De",
            IT => "It",
            _ => "En",
        }
    }

    #[test]
    #[ignore = "needs a lab Radarr and Sonarr"]
    fn the_real_apps_answer_the_same() {
        let offered: Offered = Arc::default();
        let port = indexer(offered.clone());
        let url = format!("http://{}:{port}", env("ODISEUS_LAB_HOST"));
        let mut wrong = Vec::new();
        for (app, name, port) in [(App::Radarr, "radarr", 7878), (App::Sonarr, "sonarr", 8989)] {
            let key = env(&format!("ODISEUS_LAB_{}_KEY", name.to_uppercase()));
            let arr = Arr::new("127.0.0.1", port, name, key);
            // The app tries the indexer when it is added, and wants to see something.
            *offered.lock().unwrap() =
                vec![("Invented.Harbour.En.2020.S01E01.1080p".into(), 1 << 30)];
            add_indexer(&arr, &url);
            let library = arr
                .list(if app == App::Radarr {
                    "movie"
                } else {
                    "series"
                })
                .unwrap();
            let mut records = Records::new();
            for language in ALL {
                let profile = set_up(&arr, app, language, &mut records);
                for original in [EN, FR, ES, DE, IT] {
                    let cases: Vec<&Case> = TABLE
                        .iter()
                        .filter(|c| c.language == language && c.original == original)
                        .filter(|c| app == App::Radarr || c.gigabytes < 15)
                        .collect();
                    if cases.is_empty() {
                        continue;
                    }
                    let film = format!("Invented Harbour {}", original_name(original));
                    let mut item = library
                        .iter()
                        .find(|x| x["title"] == json!(film))
                        .unwrap_or_else(|| panic!("seed `{film}` first"))
                        .clone();
                    let id = item["id"].as_i64().unwrap();
                    item["qualityProfileId"] = json!(profile);
                    let dotted = film.replace(' ', ".");
                    let title = |c: &Case| match app {
                        App::Radarr => format!("{dotted}.2020.{}", c.rest),
                        App::Sonarr => format!("{dotted}.S01E01.{}", c.rest),
                    };
                    *offered.lock().unwrap() = cases
                        .iter()
                        // An episode is a quarter of a film, or Sonarr finds it too large.
                        .map(|c| {
                            let size = u64::from(c.gigabytes) << 30;
                            (title(c), if app == App::Radarr { size } else { size / 4 })
                        })
                        .collect();
                    let search = match app {
                        App::Radarr => {
                            arr.send("PUT", &format!("movie/{id}"), &item).unwrap();
                            format!("release?movieId={id}")
                        }
                        App::Sonarr => {
                            arr.send("PUT", &format!("series/{id}"), &item).unwrap();
                            let episodes = arr.list(&format!("episode?seriesId={id}")).unwrap();
                            format!("release?episodeId={}", episodes[0]["id"])
                        }
                    };
                    let answers = arr.list(&search).unwrap();
                    for case in cases {
                        let title = title(case);
                        let Some(answer) = answers.iter().find(|a| a["title"] == json!(title))
                        else {
                            wrong.push(format!("{name} {}: no answer for {title}", language.id()));
                            continue;
                        };
                        let refused = answer["rejected"] == json!(true);
                        let expected_refusal = match app {
                            App::Sonarr if case.rest.contains("[Cast]") => false,
                            _ => case.outcome == Refused,
                        };
                        let (points, _) = score(case, app, &title);
                        let mut read: Vec<i64> = answer["languages"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .filter_map(|l| l["id"].as_i64())
                            .map(|id| {
                                if app == App::Sonarr && id == 34 {
                                    LA
                                } else {
                                    id
                                }
                            })
                            .collect();
                        let mut expected = case.read.to_vec();
                        read.sort_unstable();
                        expected.sort_unstable();
                        if refused != expected_refusal
                            || answer["customFormatScore"] != json!(points)
                            || read != expected
                        {
                            wrong.push(format!(
                                "{name} {} {title}: rejected={refused} score={} (table {points}) read={read:?} (table {expected:?}) {}",
                                language.id(),
                                answer["customFormatScore"],
                                answer["rejections"]
                            ));
                        }
                    }
                }
            }
            respects_others(&arr, app, &mut records);
        }
        assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    }
}
