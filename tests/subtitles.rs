//! Telling a real Bazarr of the lab which titles want subtitles (see
//! docs/research/language-profiles.md). Never on a server in use.

use odiseus::media::Bazarr;
use odiseus::servarr::Arr;
use odiseus::subtitles::{self, Account, Kind};

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("set {name}"))
}

#[test]
#[ignore = "needs the lab"]
fn tell_bazarr_what_is_wanted() {
    let arr = Arr::new(
        &env("ODISEUS_LAB_IP"),
        7878,
        "radarr",
        env("ODISEUS_LAB_KEY"),
    );
    let bazarr = Bazarr::new(&env("ODISEUS_LAB_BAZARR_IP"), env("ODISEUS_LAB_BAZARR_KEY"));
    let wanted = subtitles::titles(Kind::Movie, &arr, None).unwrap();
    println!("wanted {wanted:?}");
    let account = Account {
        user: "invented",
        password: "invented",
    };
    subtitles::look(&bazarr, &wanted, Some(&account), &mut Default::default()).unwrap();
}
