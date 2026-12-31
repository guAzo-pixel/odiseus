//! The page of the look of the player and what it asks for (spec: player-look).

use std::io::Read;

use axum::Router;
use axum::http::Uri;
use flate2::read::GzDecoder;

use super::*;
use crate::player::{Player, Trouble, hash_of};
use crate::theme::{self, Choices, Language};

macro_rules! samples {
    ($($name:literal),+) => {
        &[$(($name, include_bytes!(concat!("look/sample/", $name, ".html.gz")))),+]
    };
}

/// The screens of the sample, squeezed: a computer, a phone and a television.
const SAMPLES: &[(&str, &[u8])] = samples![
    "pc-inicio",
    "pc-peli",
    "pc-pelis",
    "pc-ver",
    "pc-entrada",
    "movil-inicio",
    "movil-peli",
    "movil-pelis",
    "movil-ver",
    "movil-entrada",
    "tele-inicio",
    "tele-peli",
    "tele-pelis",
    "tele-ver",
    "tele-entrada"
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Preview {
    choices: Choices,
    lang: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Save {
    choices: Choices,
    lang: String,
    #[serde(default)]
    replace: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Remove {
    #[serde(default)]
    replace: Option<String>,
}

fn words(lang: &str) -> Language {
    match lang.starts_with("es") {
        true => Language::Es,
        false => Language::En,
    }
}

fn trouble(t: Trouble) -> Value {
    match t {
        Trouble::Other(text) => {
            json!({"trouble": "other", "hash": hash_of(&text), "text": text})
        }
        Trouble::Password => json!({"trouble": "password"}),
        Trouble::Failed(why) => {
            log(&format!("the look of the player: {why}"));
            json!({"trouble": "away"})
        }
    }
}

impl Panel {
    /// Beside the file of the panel: its service writes nowhere else.
    pub(super) fn look_record(&self) -> std::path::PathBuf {
        self.file.with_file_name("player.json")
    }

    /// The port of the player, if it is installed.
    fn player_port(&self) -> Option<u16> {
        let there = installed::server(&self.state.join("package")).ok()?;
        let app = there.services.iter().find(|s| s.app == "jellyfin")?;
        app.web_port
    }

    /// Does what is asked in the player, for who is in (R5).
    fn of_player(
        &self,
        domain: &str,
        token: Option<&str>,
        ask: impl FnOnce(&Player, &str) -> Result<Value, Trouble>,
    ) -> Result<Response, No> {
        Self::session(&self.live_of(domain), token, Instant::now())?;
        let Some(port) = self.player_port() else {
            return Ok(Json(json!({"trouble": "none"})).into_response());
        };
        let password = self.app_password().map_err(No::Failed)?;
        // One at a time: what is read is what is written over. The others do not wait in line.
        let _one = match self.styling.try_lock() {
            Ok(one) => one,
            Err(std::sync::TryLockError::Poisoned(one)) => one.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => {
                return Ok(Json(json!({"trouble": "busy"})).into_response());
            }
        };
        let said = ask(&Player::new(port), &password).unwrap_or_else(trouble);
        Ok(Json(said).into_response())
    }
}

fn text(kind: &'static str, all: &'static str) -> axum::routing::MethodRouter<Arc<Panel>> {
    get(move || async move { ([(header::CONTENT_TYPE, kind)], all) })
}

fn logo(file: &'static str) -> axum::routing::MethodRouter<Arc<Panel>> {
    get(move || async move {
        match theme::drawing(file) {
            Some(all) => ([(header::CONTENT_TYPE, "image/svg+xml")], all).into_response(),
            None => StatusCode::NOT_FOUND.into_response(),
        }
    })
}

async fn sample(address: Uri, headers: HeaderMap) -> Response {
    let name = address.path().strip_prefix("/look/sample/");
    let name = name.and_then(|n| n.strip_suffix(".html"));
    let Some((_, small)) = SAMPLES.iter().find(|(n, _)| Some(*n) == name) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let kind = (header::CONTENT_TYPE, "text/html; charset=utf-8");
    if takes_gzip(&headers) {
        return ([kind, (header::CONTENT_ENCODING, "gzip")], *small).into_response();
    }
    let mut all = String::new();
    match GzDecoder::new(*small).read_to_string(&mut all) {
        Ok(_) => ([kind], all).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// The player's own settings file with the button added (R1 and R2). Caddy asks here for it,
/// and asks the player itself if nothing answers.
async fn settings(State(panel): Shared, headers: HeaderMap) -> Response {
    let spanish = headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("es"));
    // Anyone at home asks for it: only so many at once, in a line of its own.
    let Ok(place) = Arc::clone(&panel.settings).try_acquire_owned() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let made = tokio::task::spawn_blocking(move || {
        // Taken until the work ends, also if who asked left.
        let _place = place;
        let domain = panel.domain().ok().flatten()?;
        let button = if spanish { "Personalizar" } else { "Customize" };
        let player = Player::new(panel.player_port()?);
        player
            .settings(&format!("https://{domain}/look"), button)
            .ok()
    })
    .await;
    match made {
        Ok(Some(all)) => (
            [
                (header::CONTENT_TYPE, "application/json"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            all,
        )
            .into_response(),
        _ => StatusCode::BAD_GATEWAY.into_response(),
    }
}

pub(super) fn routes() -> Router<Arc<Panel>> {
    Router::new()
        .route(crate::compose::PLAYER_SETTINGS, get(settings))
        .route(
            "/look",
            text(
                "text/html; charset=utf-8",
                include_str!("look/page/index.html"),
            ),
        )
        .route(
            "/look/page.js",
            text(
                "text/javascript; charset=utf-8",
                include_str!("look/page/page.js"),
            ),
        )
        .route(
            "/look/frame.js",
            text(
                "text/javascript; charset=utf-8",
                include_str!("look/page/frame.js"),
            ),
        )
        .route(
            "/look/page.css",
            text(
                "text/css; charset=utf-8",
                include_str!("look/page/page.css"),
            ),
        )
        .route("/look/logo-n.svg", logo("nombre-n.svg"))
        .route("/look/logo-p.svg", logo("nombre-p.svg"))
        .route(
            "/api/player",
            post(|State(p): Shared, Extension(v): Who| {
                apart(p, v, |p, d, t| {
                    p.of_player(d, t, |player, password| {
                        let seen = player.look(&p.look_record(), password)?;
                        Ok(json!(seen))
                    })
                })
            }),
        )
        .route(
            "/api/player/preview",
            post(
                |State(p): Shared, Extension(v): Who, Json(w): Json<Preview>| {
                    apart(p, v, move |p, d, t| {
                        Panel::session(&p.live_of(d), t, Instant::now())?;
                        let said = match theme::css(&w.choices, words(&w.lang)) {
                            Ok(css) => json!({ "css": css }),
                            Err(_) => json!({"trouble": "bad_name"}),
                        };
                        Ok(Json(said).into_response())
                    })
                },
            ),
        )
        .route(
            "/api/player/save",
            post(|State(p): Shared, Extension(v): Who, Json(w): Json<Save>| {
                apart(p, v, move |p, d, t| {
                    p.of_player(d, t, |player, password| {
                        if w.choices.check().is_err() {
                            return Ok(json!({"trouble": "bad_name"}));
                        }
                        let replace = w.replace.as_deref();
                        player.save(
                            &p.look_record(),
                            password,
                            &w.choices,
                            words(&w.lang),
                            replace,
                        )?;
                        log("the look of the player was saved");
                        Ok(json!({}))
                    })
                })
            }),
        )
        .route(
            "/api/player/remove",
            post(
                |State(p): Shared, Extension(v): Who, Json(w): Json<Remove>| {
                    apart(p, v, move |p, d, t| {
                        p.of_player(d, t, |player, password| {
                            player.remove(&p.look_record(), password, w.replace.as_deref())?;
                            log("the look of the player was taken out");
                            Ok(json!({}))
                        })
                    })
                },
            ),
        )
        .route("/look/sample/{name}", get(sample))
}
