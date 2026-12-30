//! The calendar against a real Radarr or Sonarr and qBittorrent of the lab (see
//! docs/research/language-profiles.md). Never on a server in use: it searches, changes
//! profiles and refuses downloads.

use odiseus::languages::App;
use odiseus::listening::{self, Heard, InContainer};
use odiseus::qbit::Client;
use odiseus::servarr::Arr;
use odiseus::waiting::{self, Now, Waiting};

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("set {name}"))
}

/// One look, as the timer will take, so many hours after the first one. What is remembered
/// is kept in `ODISEUS_LAB_STATE`, so that the calendar can be walked through at will.
#[test]
#[ignore = "needs the lab"]
fn look_at_an_hour() {
    let (app, name, port) = match env("ODISEUS_LAB_APP").as_str() {
        "sonarr" => (App::Sonarr, "sonarr", 8989),
        _ => (App::Radarr, "radarr", 7878),
    };
    let arr = Arr::new(&env("ODISEUS_LAB_IP"), port, name, env("ODISEUS_LAB_KEY"));
    let client =
        Client::login(&env("ODISEUS_LAB_QBIT"), &env("ODISEUS_LAB_QBIT_PASSWORD")).unwrap();
    let probe = InContainer {
        container: name.into(),
        app,
        user: "1000:1000".into(),
    };
    let file = env("ODISEUS_LAB_STATE");
    let (mut heard, mut waiting): (Heard, Waiting) = std::fs::read(&file)
        .map(|text| serde_json::from_slice(&text).unwrap())
        .unwrap_or_default();
    let hours: u64 = env("ODISEUS_LAB_HOURS").parse().unwrap();
    let now = Now {
        seconds: 1_800_000_000 + hours * 3600,
        // What the app grabbed from here on is what this look brought.
        text: &env("ODISEUS_LAB_NOW"),
        hour: 12,
    };
    let mut save = |_: &Waiting| Ok(());
    waiting::restore(app, &arr, &mut waiting, &mut save).unwrap();
    let listened = listening::look(
        app,
        &arr,
        &client,
        &probe,
        &mut heard,
        "2026-01-01T00:00:00Z",
    );
    println!("listening {listened:?}");
    let looked = waiting::look(app, &arr, &heard, &mut waiting, &now, &mut save);
    println!("waiting {looked:?}\n{waiting:?}");
    let kept = serde_json::to_string(&(heard, waiting)).unwrap();
    std::fs::write(file, kept).unwrap();
}
