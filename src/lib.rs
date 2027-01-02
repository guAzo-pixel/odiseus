//! Odiseus: simple, secure home server management.

pub mod adapters;
pub mod audio;
pub mod backup;
pub mod choice;
pub mod cloudflare;
pub mod code;
pub mod compose;
pub mod computer;
pub mod doctor;
pub mod door;
pub mod downloads;
pub mod drawn;
pub mod engine;
pub mod files;
pub mod home;
pub mod install;
pub mod installed;
pub mod invitations;
pub mod lan;
pub mod languages;
pub mod large;
pub mod leftovers;
pub mod letters;
pub mod library;
pub mod lid;
pub mod listening;
pub mod lock;
pub mod look_out;
pub mod lost;
pub mod media;
pub mod moving;
pub mod names;
pub mod notices;
pub mod others;
pub mod own;
pub mod package;
pub mod page;
pub mod panel;
pub mod photos;
pub mod plan;
pub mod player;
pub mod preflight;
pub mod protection;
pub mod qbit;
pub mod removed;
pub mod saving;
pub mod secrets;
pub mod servarr;
pub mod served;
pub mod server;
pub mod service;
pub mod shown;
pub mod state;
pub mod stick;
pub mod subtitles;
pub mod system;
pub mod theme;
pub mod tunnel;
pub mod update;
pub mod vault;
pub mod video;
pub mod waiting;
pub mod welcome;

// Response bodies and even status text can echo credentials unknown to Odiseus.
fn http_error(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, _) => format!("request failed (HTTP {code})"),
        _ => "could not reach the app".into(),
    }
}

/// Name and version shown by the binary.
pub fn version_line() -> String {
    format!("odiseus {}", env!("CARGO_PKG_VERSION"))
}
