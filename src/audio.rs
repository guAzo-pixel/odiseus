//! What the audio of a download really is (spec: your-language, R11 to R16).
//!
//! Titles lie: the profile decides what to download, and this decides what stays. It reads
//! what `ffprobe` says of a file and nothing else. The words for Spanish are those of a
//! check in daily use.

use regex::Regex;
use serde_json::Value;

use crate::languages::Language;

/// One audio track, as `ffprobe -show_streams` lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    /// The language code of the file, in lower case. Empty or `und` when it says none.
    pub language: String,
    pub title: String,
}

/// What the audio says about the language that was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The language and, where there are two, the accent.
    Confirmed,
    /// The language, without saying which accent. It stays, and is never shown as confirmed.
    AccentNotConfirmed,
    /// No track says its language. It stays, and is not shown as confirmed either.
    NotSaid,
    /// Another language, or only the other accent: refused.
    Wrong,
}

/// The audio tracks in the JSON of `ffprobe -show_streams -print_format json`. Tracks for
/// comments or for describing the picture do not count.
pub fn tracks(ffprobe: &Value) -> Result<Vec<Track>, String> {
    let streams = ffprobe["streams"].as_array().ok_or("no streams")?;
    Ok(streams
        .iter()
        .filter(|s| s["codec_type"] == "audio")
        .filter(|s| s["disposition"]["comment"] != 1 && s["disposition"]["visual_impaired"] != 1)
        .map(|s| Track {
            language: s["tags"]["language"]
                .as_str()
                .unwrap_or_default()
                .to_lowercase(),
            title: s["tags"]["title"].as_str().unwrap_or_default().to_owned(),
        })
        .collect())
}

impl Track {
    fn says_nothing(&self) -> bool {
        matches!(self.language.as_str(), "" | "und") && self.title.is_empty()
    }

    /// The language without its country.
    fn code(&self) -> &str {
        self.language.split(['-', '_']).next().unwrap_or_default()
    }

    fn is(&self, codes: &[&str], words: &str) -> bool {
        codes.contains(&self.code()) || found(words, &self.title)
    }
}

fn found(words: &str, text: &str) -> bool {
    Regex::new(&format!("(?i){words}"))
        .expect("a pattern of this file")
        .is_match(text)
}

/// The words of one language: how its tracks are known, and its two accents.
struct Words {
    codes: &'static [&'static str],
    titles: &'static str,
    wanted_accent: Option<&'static str>,
    other_accent: Option<&'static str>,
}

fn words(language: Language) -> Option<Words> {
    let plain = |codes, titles| Words {
        codes,
        titles,
        wanted_accent: None,
        other_accent: None,
    };
    Some(match language {
        Language::SpanishSpain => Words {
            codes: &["spa", "es", "esp"],
            titles: r"(espa[nñ]ol|spanish|castellano|castilian|latino|\bspa\b|\besp\b)",
            wanted_accent: Some(
                r"(castellano|castilian|espa[nñ]a|\bspain\b|\bes[-_]es\b|\beuropean\b|\bcast\b)",
            ),
            other_accent: Some(
                r"(latin|latam|lat\.?\s?am|m[eé]xic|hispanoam|neutro|\bes[-_](419|mx)\b|\blat\b)",
            ),
        },
        Language::FrenchFrance => Words {
            codes: &["fre", "fra", "fr"],
            titles: r"(fran[cç]ais|french|\bvf[fqi2]?\b|\bfre\b)",
            wanted_accent: Some(r"(\bvff\b|truefrench|\bfrance\b|\bfr[-_]fr\b|\beuropean\b)"),
            other_accent: Some(r"(\bvfq\b|qu[eé]b[eé]c|canad|\bfr[-_]ca\b)"),
        },
        Language::German => plain(&["ger", "deu", "de"], r"(\bgerman\b|\bdeutsch\b)"),
        Language::Italian => plain(&["ita", "it"], r"(\bitalian[o]?\b)"),
        Language::English => plain(&["eng", "en"], r"\benglish\b"),
        Language::AsFilmed => return None,
    })
}

/// Whether the tracks are in the chosen language. `original` is the ISO 639-2 code of the
/// language the film was shot in, which only counts for [`Language::AsFilmed`].
pub fn verdict(tracks: &[Track], language: Language, original: &str) -> Verdict {
    let silent = tracks.iter().any(Track::says_nothing);
    let otherwise = if silent {
        Verdict::NotSaid
    } else {
        Verdict::Wrong
    };
    let Some(words) = words(language) else {
        // As it was filmed: that language and not a third one.
        let same = same_codes(original);
        let found = tracks.iter().any(|t| same.contains(&t.code()));
        return if found { Verdict::Confirmed } else { otherwise };
    };
    let mut unsaid = false;
    let mut other = false;
    for track in tracks {
        // An accent may be all the title says, so it is looked for first.
        let tag = format!("{} {}", track.language, track.title);
        let wanted = words.wanted_accent.is_some_and(|w| found(w, &tag));
        let unwanted = words.other_accent.is_some_and(|w| found(w, &tag));
        if !(track.is(words.codes, words.titles) || wanted || unwanted) {
            continue;
        }
        if words.wanted_accent.is_none() {
            return Verdict::Confirmed;
        }
        if unwanted {
            other = true;
        } else if wanted {
            return Verdict::Confirmed;
        } else {
            unsaid = true;
        }
    }
    if unsaid {
        Verdict::AccentNotConfirmed
    } else if other {
        Verdict::Wrong
    } else {
        otherwise
    }
}

/// The codes that files use for one language: ISO 639-2 has two for some.
fn same_codes(code: &str) -> Vec<&str> {
    const PAIRS: [[&str; 3]; 6] = [
        ["eng", "eng", "en"],
        ["spa", "esp", "es"],
        ["fre", "fra", "fr"],
        ["ger", "deu", "de"],
        ["ita", "ita", "it"],
        ["chi", "zho", "zh"],
    ];
    PAIRS
        .iter()
        .find(|p| p.contains(&code))
        .map_or_else(|| vec![code], |p| p.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use Language::{AsFilmed, English, FrenchFrance, German, Italian, SpanishSpain};
    use Verdict::{AccentNotConfirmed, Confirmed, NotSaid, Wrong};
    use serde_json::json;

    fn file(tracks_of: &[(&str, &str)]) -> Vec<Track> {
        let streams: Vec<Value> = tracks_of
            .iter()
            .map(|(language, title)| {
                json!({ "codec_type": "audio", "tags": { "language": language, "title": title } })
            })
            .collect();
        tracks(&json!({ "streams": streams })).unwrap()
    }

    #[test]
    fn each_file_ends_as_it_should() {
        type Case = (Language, &'static [(&'static str, &'static str)], Verdict);
        let cases: &[Case] = &[
            (SpanishSpain, &[("spa", "Castellano")], Confirmed),
            (SpanishSpain, &[("es-ES", "")], Confirmed),
            (SpanishSpain, &[("spa", "")], AccentNotConfirmed),
            (SpanishSpain, &[("spa", "Latino")], Wrong),
            (SpanishSpain, &[("es-419", "")], Wrong),
            (
                SpanishSpain,
                &[("spa", "Latino"), ("spa", "Castellano")],
                Confirmed,
            ),
            (
                SpanishSpain,
                &[("spa", "Latino"), ("spa", "")],
                AccentNotConfirmed,
            ),
            (SpanishSpain, &[("eng", "")], Wrong),
            (SpanishSpain, &[("und", "")], NotSaid),
            (SpanishSpain, &[("", "")], NotSaid),
            (SpanishSpain, &[("", "Español (España)")], Confirmed),
            (SpanishSpain, &[], Wrong),
            (FrenchFrance, &[("fre", "VFF")], Confirmed),
            (FrenchFrance, &[("fra", "")], AccentNotConfirmed),
            (FrenchFrance, &[("fre", "VFQ")], Wrong),
            (FrenchFrance, &[("fre", "Français (Canada)")], Wrong),
            (FrenchFrance, &[("eng", "")], Wrong),
            (German, &[("ger", "")], Confirmed),
            (German, &[("eng", "")], Wrong),
            (Italian, &[("ita", "")], Confirmed),
            (English, &[("eng", "")], Confirmed),
        ];
        for (language, of, expected) in cases {
            assert_eq!(verdict(&file(of), *language, "eng"), *expected, "{of:?}");
        }
    }

    #[test]
    fn as_it_was_filmed_takes_the_original_and_not_a_third_language() {
        assert_eq!(verdict(&file(&[("fra", "")]), AsFilmed, "fre"), Confirmed);
        assert_eq!(verdict(&file(&[("eng", "")]), AsFilmed, "eng"), Confirmed);
        assert_eq!(verdict(&file(&[("ger", "")]), AsFilmed, "eng"), Wrong);
        assert_eq!(verdict(&file(&[("und", "")]), AsFilmed, "eng"), NotSaid);
    }

    #[test]
    fn comments_and_descriptions_are_not_the_film() {
        let said = json!({ "streams": [
            { "codec_type": "video" },
            { "codec_type": "audio", "tags": { "language": "eng" } },
            { "codec_type": "audio", "disposition": { "comment": 1 }, "tags": { "language": "spa" } },
            { "codec_type": "subtitle", "tags": { "language": "spa" } },
        ] });
        let found = tracks(&said).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(verdict(&found, SpanishSpain, "eng"), Wrong);
    }

    /// Small files made for this, read by a real `ffprobe`.
    #[test]
    #[ignore = "needs ffmpeg"]
    fn real_files_say_the_same() {
        use std::process::Command;
        let dir = tempfile::tempdir().unwrap();
        let cases: [(&[(&str, &str)], Verdict); 4] = [
            (&[("spa", "Castellano")], Confirmed),
            (&[("spa", "Latino")], Wrong),
            (&[("eng", ""), ("spa", "")], AccentNotConfirmed),
            (&[("und", "")], NotSaid),
        ];
        for (n, (of, expected)) in cases.into_iter().enumerate() {
            let path = dir.path().join(format!("{n}.mkv"));
            let mut make = Command::new("ffmpeg");
            make.args(["-v", "error"]);
            for _ in of {
                make.args(["-f", "lavfi", "-i", "anullsrc=d=1"]);
            }
            for (i, (language, title)) in of.iter().enumerate() {
                make.args(["-map", &i.to_string()]);
                make.arg(format!("-metadata:s:a:{i}"));
                make.arg(format!("language={language}"));
                make.arg(format!("-metadata:s:a:{i}"));
                make.arg(format!("title={title}"));
            }
            assert!(
                make.args(["-c:a", "aac"])
                    .arg(&path)
                    .status()
                    .unwrap()
                    .success()
            );
            let out = Command::new("ffprobe")
                .args(["-v", "error", "-show_streams", "-print_format", "json"])
                .arg(&path)
                .output()
                .unwrap();
            let said = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(
                verdict(&tracks(&said).unwrap(), SpanishSpain, "eng"),
                expected,
                "{of:?}"
            );
        }
    }
}
