use sha2::{Digest, Sha256};

use super::*;

/// The theme without its comments, with the name of each drawing in place of its bytes.
fn plain(c: &Choices) -> String {
    let css = build(c, Language::Es, &|file| match file {
        "letra.woff2" => "FONT".into(),
        _ => format!("<{file}>"),
    })
    .unwrap();
    let mut out = String::new();
    let mut rest = css.as_str();
    while let Some((before, after)) = rest.split_once("/*") {
        out.push_str(before);
        rest = after.split_once("*/").expect("closed").1;
        rest = rest.strip_prefix('\n').unwrap_or(rest);
    }
    out.push_str(rest);
    out
}

/// `design.json` was made with the script of the page Marcos approved.
#[test]
fn every_theme_is_the_one_of_the_design() {
    #[derive(Deserialize)]
    struct Case {
        choices: Choices,
        sha256: String,
    }
    let cases: Vec<Case> = serde_json::from_str(include_str!("design.json")).unwrap();
    assert!(cases.len() > 250);
    for case in cases {
        let got: String = Sha256::digest(plain(&case.choices))
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(got, case.sha256, "{:?}", case.choices);
    }
}

#[test]
fn every_drawing_is_inside() {
    let mut c = Choices::default();
    for ground in [Ground::Black, Ground::Blue, Ground::Wine, Ground::Paper] {
        for sea in [Sea::Odyssey, Sea::Olympus, Sea::Cyclops, Sea::Ithaca] {
            for hull in [Hull::Red, Hull::Blue, Hull::Olive, Hull::Gold] {
                for sail in [
                    Sail::Eye,
                    Sail::Sun,
                    Sail::Waves,
                    Sail::Stripes,
                    Sail::Letter,
                    Sail::Plain,
                ] {
                    for motion in [Motion::Device, Motion::Still] {
                        (c.ground, c.sea, c.hull, c.sail, c.motion) =
                            (ground, sea, hull, sail, motion);
                        for (_, file) in pieces(&c) {
                            assert!(drawings::get(&file).is_some(), "{file}");
                        }
                    }
                }
            }
        }
    }
    assert!(css(&Choices::default(), Language::En).unwrap().len() > 500_000);
}

#[test]
fn only_the_choices_of_the_list_are_taken() {
    for text in [
        r#"{"ground":"green"}"#,
        r#"{"css":"body{}"}"#,
        r#"{"sail":"eye\"}"}"#,
    ] {
        assert!(serde_json::from_str::<Choices>(text).is_err(), "{text}");
    }
    for name in [
        "a\"}body{display:none}",
        "a\\",
        "a\nb",
        "</style>",
        &"a".repeat(25),
    ] {
        let c = Choices {
            name: name.to_string(),
            ..Choices::default()
        };
        assert!(css(&c, Language::Es).is_err(), "{name}");
    }
}
