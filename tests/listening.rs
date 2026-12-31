//! Listening against a real Radarr and qBittorrent of the lab (see
//! docs/research/language-profiles.md). Never on a server in use: it refuses downloads.

use std::time::Duration;

use odiseus::languages::{self, App, Language};
use odiseus::listening::{self, Heard, InContainer};
use odiseus::qbit::Client;
use odiseus::servarr::Arr;

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("set {name}"))
}

/// `ODISEUS_LAB_APP` says which app: `radarr` or `sonarr`.
fn app() -> (App, Arr, &'static str) {
    let (app, name, port) = match env("ODISEUS_LAB_APP").as_str() {
        "sonarr" => (App::Sonarr, "sonarr", 8989),
        _ => (App::Radarr, "radarr", 7878),
    };
    let arr = Arr::new(&env("ODISEUS_LAB_IP"), port, name, env("ODISEUS_LAB_KEY"));
    (app, arr, name)
}

/// Makes the Spanish profile and gives it to every invented film.
#[test]
#[ignore = "needs the lab"]
fn give_the_titles_the_spanish_profile() {
    let (app, arr, _) = app();
    let mut records = Default::default();
    let written = languages::write(&arr, app, Language::SpanishSpain, &mut records).unwrap();
    let (list, root) = match app {
        App::Radarr => ("movie", "/data/media/movies"),
        App::Sonarr => ("series", "/data/media/tv"),
    };
    for mut title in arr.list(list).unwrap() {
        let folder = title["title"].as_str().unwrap().replace(' ', ".");
        title["qualityProfileId"] = written.profile.into();
        title["path"] = format!("{root}/{folder}").into();
        arr.send("PUT", &format!("{list}/{}", title["id"]), &title)
            .unwrap();
    }
}

/// Looks every few seconds, as the timer will, and says what happens.
#[test]
#[ignore = "needs the lab"]
fn listen_for_a_while() {
    let (app, arr, name) = app();
    let client =
        Client::login(&env("ODISEUS_LAB_QBIT"), &env("ODISEUS_LAB_QBIT_PASSWORD")).unwrap();
    let probe = InContainer {
        container: name.into(),
        app,
        user: "1000:1000".into(),
    };
    let mut heard = Heard::default();
    let seconds: u64 = env("ODISEUS_LAB_SECONDS").parse().unwrap();
    for n in 0..seconds / 5 {
        let looked = listening::look(
            app,
            &arr,
            &client,
            &probe,
            &mut heard,
            "2026-01-01T00:00:00Z",
        )
        .unwrap();
        println!("{}s {looked:?}\n   {heard:?}", n * 5);
        std::thread::sleep(Duration::from_secs(5));
    }
}
