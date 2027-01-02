//! Passwordless entry from the panel to the player (first-entry, R7 to R10 and R13 to R15).

use axum::response::Html;
use base64::{Engine as _, engine::general_purpose::STANDARD};

use super::*;
use crate::compose::PLAYER_ENTRY;
use crate::media::{Jellyfin, NoViewer, viewer_name};

pub(super) const ISSUE: &str = "/api/player/entry";
pub(super) const NUMBER: &str = "/api/player/number";
const LIFE: Duration = Duration::from_secs(60);
const LENGTH: usize = 32;

#[derive(Deserialize, Serialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
enum Viewer {
    New,
    Creating { name: String },
    Ready { id: String },
}

fn read_viewer(path: &Path) -> Result<Viewer, No> {
    let failed = || No::Failed("could not read player-entry.json".into());
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| failed()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && !path.is_symlink() => Ok(Viewer::New),
        Err(_) => Err(failed()),
    }
}

pub(super) struct Ticket {
    hash: String,
    session: String,
    user: String,
    until: Instant,
}

fn take(live: &mut Live, ticket: &str, now: Instant) -> Option<(String, String)> {
    live.player_tickets.retain(|t| now < t.until);
    let wanted = hash(ticket);
    let at = live.player_tickets.iter().position(|t| t.hash == wanted)?;
    let ticket = live.player_tickets.remove(at)?;
    let session = live
        .sessions
        .iter()
        .find(|s| s.token == ticket.session && now.duration_since(s.began) < SESSION_LIFE)?;
    let device = hash(&format!("{}\0{}", ticket.user, session.who));
    Some((ticket.user, device))
}

fn unavailable() -> No {
    No::Failed("could not enter the player without a password".into())
}

impl Panel {
    fn viewer_file(&self) -> PathBuf {
        self.folder().join("player-entry.json")
    }

    pub(super) fn player_entry_state(&self) -> &'static str {
        if matches!(read_viewer(&self.viewer_file()), Ok(Viewer::New)) {
            "new"
        } else {
            "ready"
        }
    }

    fn entry_port(&self) -> Option<u16> {
        let package = installed::server(&self.state.join("package")).ok()?;
        package
            .services
            .iter()
            .find(|s| s.name == "jellyfin" && s.app == "jellyfin")?
            .web_port
    }

    pub(super) fn player_entry_available(&self) -> bool {
        self.entry_port().is_some() && self.player_entry_configured()
    }

    fn player_entry_configured(&self) -> bool {
        // An older Caddy configuration still opens the player through the password sheet.
        fs::read_to_string(self.layout().caddy_config())
            .is_ok_and(|config| config.contains(PLAYER_ENTRY))
    }

    fn entry_player(&self) -> Result<Jellyfin, No> {
        self.entry_port()
            .filter(|_| self.player_entry_configured())
            .map(Jellyfin::for_entry)
            .ok_or_else(unavailable)
    }

    // The caller holds the player_entry lock through account lookup and use.
    fn find_or_create_viewer(
        &self,
        player: &Jellyfin,
        name: Option<&str>,
    ) -> Result<Option<String>, No> {
        let file = self.viewer_file();
        let id = match read_viewer(&file)? {
            Viewer::Ready { id } => {
                Uuid::parse_str(&id).map_err(|_| unavailable())?;
                let password = self.app_password().map_err(|_| unavailable())?;
                let exists = player
                    .with_viewer_admin(&password, |token| player.viewer_exists(token, &id))
                    .ok_or_else(unavailable)?
                    .map_err(|_| unavailable())?;
                if !exists {
                    write_json(&file, &Viewer::New).map_err(|_| unavailable())?;
                    return Ok(None);
                }
                id
            }
            Viewer::Creating { .. } => return Err(unavailable()),
            Viewer::New => {
                let Some(name) = name else {
                    return Ok(None);
                };
                let name = viewer_name(name).ok_or(No::Name)?;
                let password = self.app_password().map_err(|_| unavailable())?;
                write_json(&file, &Viewer::Creating { name: name.into() })
                    .map_err(|_| unavailable())?;
                match player.with_viewer_admin(&password, |token| player.add_viewer(token, name)) {
                    Some(Ok(id)) => {
                        write_json(&file, &Viewer::Ready { id: id.clone() })
                            .map_err(|_| unavailable())?;
                        id
                    }
                    Some(Err(NoViewer::MayHaveCreated(_))) => return Err(unavailable()),
                    failure => {
                        write_json(&file, &Viewer::New).map_err(|_| unavailable())?;
                        return Err(match failure {
                            Some(Err(NoViewer::Taken)) => No::Taken,
                            Some(Err(NoViewer::BadName)) => No::Name,
                            _ => unavailable(),
                        });
                    }
                }
            }
        };
        Ok(Some(id))
    }

    fn number_viewer(&self, domain: &str, cookie: Option<&str>) -> Result<Value, No> {
        Self::session(&self.live_of(domain), cookie, Instant::now())?;
        let player = self.entry_player()?;
        let _turn = self.player_entry.try_lock().map_err(|_| No::Busy)?;
        let id = match read_viewer(&self.viewer_file())? {
            Viewer::New => return Ok(json!({"name_needed": true})),
            Viewer::Creating { .. } => return Err(unavailable()),
            Viewer::Ready { id } => id,
        };
        Uuid::parse_str(&id).map_err(|_| unavailable())?;
        let password = self.app_password().map_err(|_| unavailable())?;
        let user = player
            .with_viewer_admin(&password, |token| player.viewer(token, &id))
            .ok_or_else(unavailable)?
            .map_err(|_| unavailable())?;
        match user {
            Some(user) => {
                let name = user["Name"].as_str().ok_or_else(unavailable)?;
                Ok(json!({"name": name}))
            }
            None => Ok(json!({"name_needed": true})),
        }
    }

    fn allow_number(&self, domain: &str, cookie: Option<&str>, body: &[u8]) -> Result<Value, No> {
        Self::recent(&self.live_of(domain), cookie, Instant::now())?;
        let number: Number = serde_json::from_slice(body).map_err(|_| No::PlayerNumber)?;
        let code = player_number(&number.code).ok_or(No::PlayerNumber)?;
        let player = self.entry_player()?;
        let _turn = self.player_entry.try_lock().map_err(|_| No::Busy)?;
        let name = number.name.as_deref();
        let mut id = self.find_or_create_viewer(&player, name)?;
        if id.is_none() && name.is_some() {
            // The first lookup cleared a record for a viewer deleted in Jellyfin.
            id = self.find_or_create_viewer(&player, name)?;
        }
        let Some(id) = id else {
            return Ok(json!({"name_needed": true}));
        };
        Uuid::parse_str(&id).map_err(|_| unavailable())?;
        let password = self.app_password().map_err(|_| unavailable())?;
        let authorized = player
            .with_viewer_admin(&password, |token| {
                if !player.viewer_exists(token, &id).map_err(|_| unavailable())? {
                    return Err(unavailable());
                }
                player
                    .authorize_number(token, &id, &code)
                    .map_err(|_| unavailable())
            })
            .ok_or_else(unavailable)??;
        if !authorized {
            return Err(No::PlayerNumber);
        }
        log("a device was let into the player");
        Ok(json!({}))
    }

    fn issue_player_ticket(
        &self,
        domain: &str,
        cookie: Option<&str>,
        name: Option<&str>,
    ) -> Result<Value, No> {
        Self::session(&self.live_of(domain), cookie, Instant::now())?;
        let player = self.entry_player()?;
        let _turn = self.player_entry.try_lock().map_err(|_| No::Busy)?;
        let Some(id) = self.find_or_create_viewer(&player, name)? else {
            return Ok(json!({"name_needed": true}));
        };
        let mut live = self.live();
        let now = Instant::now();
        if live.domain != domain {
            return Err(No::Enter);
        }
        let session = Self::session(&live, cookie, now)?.token.clone();
        let ticket = random(LENGTH)?;
        live.player_tickets.retain(|t| now < t.until);
        remember(
            &mut live.player_tickets,
            Ticket {
                hash: hash(&ticket),
                session,
                user: id,
                until: now + LIFE,
            },
        );
        Ok(json!({"url": format!("https://jellyfin.{domain}{PLAYER_ENTRY}#{ticket}")}))
    }

    fn spend_player_ticket(&self, domain: &str, ticket: &str) -> Response {
        let entry = {
            let mut live = self.live();
            if live.domain != domain {
                return StatusCode::FORBIDDEN.into_response();
            }
            take(&mut live, ticket, Instant::now())
        };
        let Some((id, device)) = entry else {
            return StatusCode::FORBIDDEN.into_response();
        };
        self.player_session(&id, &device).map_or_else(
            || StatusCode::SERVICE_UNAVAILABLE.into_response(),
            |credentials| Json(credentials).into_response(),
        )
    }

    fn player_session(&self, id: &str, device: &str) -> Option<Value> {
        let _turn = self.player_entry.try_lock().ok()?;
        if !matches!(read_viewer(&self.viewer_file()), Ok(Viewer::Ready { id: saved }) if saved == id)
            || Uuid::parse_str(id).is_err()
        {
            return None;
        }
        let player = Jellyfin::for_entry(self.entry_port()?);
        let password = self.app_password().ok()?;
        player.with_viewer_admin(&password, |token| player.viewer_session(token, id, device))?
    }
}

#[derive(Deserialize)]
struct Name {
    name: Option<String>,
}

#[derive(Deserialize)]
struct Number {
    code: String,
    name: Option<String>,
}

fn player_number(code: &str) -> Option<String> {
    let code = code.replace(' ', "");
    (code.len() == 6 && code.bytes().all(|c| c.is_ascii_digit())).then_some(code)
}

fn script() -> &'static str {
    static SCRIPT: OnceLock<String> = OnceLock::new();
    SCRIPT.get_or_init(|| include_str!("panel/player-entry.js").replace("\r\n", "\n"))
}

pub(super) fn csp() -> &'static str {
    static CSP: OnceLock<String> = OnceLock::new();
    CSP.get_or_init(|| {
        let hash = STANDARD.encode(Sha256::digest(script().as_bytes()));
        format!(
            "default-src 'none'; script-src 'sha256-{hash}'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
        )
    })
}

pub(super) fn routes() -> Router<Arc<Panel>> {
    Router::new()
        .route(
            ISSUE,
            post(|State(p): Shared, Extension(v): Who, body: Bytes| {
                apart(p, v, move |p, d, t| {
                    // JSON extractor errors can echo input. Only return fixed messages here.
                    let name: Name = serde_json::from_slice(&body).map_err(|_| No::Name)?;
                    Ok(Json(p.issue_player_ticket(d, t, name.name.as_deref())?).into_response())
                })
            }),
        )
        .route(
            NUMBER,
            get(|State(p): Shared, Extension(v): Who| {
                apart(p, v, |p, d, t| {
                    Ok(Json(p.number_viewer(d, t)?).into_response())
                })
            })
            .post(|State(p): Shared, Extension(v): Who, body: Bytes| {
                apart(p, v, move |p, d, t| {
                    Ok(Json(p.allow_number(d, t, &body)?).into_response())
                })
            }),
        )
        .route(
            PLAYER_ENTRY,
            get(|| async {
                Html(include_str!("panel/player-entry.html").replace("<!-- script -->", script()))
            })
            .post(
                |State(p): Shared, Extension(v): Who, body: Bytes| async move {
                    if body.len() != LENGTH {
                        return StatusCode::FORBIDDEN.into_response();
                    }
                    apart(p, v, move |p, d, _| {
                        Ok(std::str::from_utf8(&body).map_or_else(
                            |_| StatusCode::FORBIDDEN.into_response(),
                            |ticket| p.spend_player_ticket(d, ticket),
                        ))
                    })
                    .await
                },
            ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_player_number_has_six_ascii_digits_and_can_contain_spaces() {
        assert_eq!(player_number(" 012 345 "), Some("012345".into()));
        for code in ["12345", "1234567", "123\t456", "123-456", "１２３４５６"] {
            assert_eq!(player_number(code), None);
        }
    }

    #[test]
    fn a_ticket_is_spent_once_before_expiry_and_while_its_panel_session_lives() {
        let now = Instant::now();
        let session = Session {
            token: hash("panel session"),
            who: "Browser".into(),
            began: now,
        };
        let ticket = |value: &str, until| Ticket {
            hash: hash(value),
            session: session.token.clone(),
            user: "the recorded id".into(),
            until,
        };
        let mut live = Live {
            player_tickets: VecDeque::from([
                ticket("one", now + LIFE),
                ticket("two", now + LIFE),
                ticket("three", now + LIFE),
                ticket("four", now + LIFE + LIFE),
            ]),
            sessions: VecDeque::from([session]),
            ..Live::default()
        };
        assert_eq!(take(&mut live, "unknown", now), None);
        let (id, device) = take(&mut live, "one", now).unwrap();
        assert_eq!(id, "the recorded id");
        assert_eq!(device, hash("the recorded id\0Browser"));
        assert_eq!(take(&mut live, "one", now), None);
        assert_eq!(take(&mut live, "two", now), Some((id, device)));
        assert_eq!(take(&mut live, "three", now + LIFE), None);
        live.sessions.clear();
        assert_eq!(take(&mut live, "four", now + LIFE), None);
    }

    #[test]
    fn an_interrupted_or_unreadable_viewer_record_cannot_start_another_creation() {
        let d = tempfile::tempdir().unwrap();
        let state = d.path().join("state");
        let packages = state.join("package");
        fs::create_dir_all(&packages).unwrap();
        let package = package::official("multimedia").unwrap();
        fs::write(packages.join("multimedia.toml"), package).unwrap();
        let panel = Panel::new(
            d.path().join("panel.json"),
            state,
            Arc::new(Jobs::new(d.path().join("jobs"), Box::new(|_| Ok(())))),
        );
        assert!(!panel.player_entry_available());
        let caddy = panel.layout().caddy_config();
        fs::create_dir_all(caddy.parent().unwrap()).unwrap();
        let domain = "h.duckdns.org";
        let config = compose::caddy_config(&package::check(package).unwrap(), Some(domain), false);
        fs::write(caddy, config).unwrap();
        assert!(panel.player_entry_available());
        let cookie = Panel::begin(&mut panel.live_of(domain), None, "Browser", Instant::now())
            .unwrap_or_else(|_| panic!("could not start a panel session"));
        let file = panel.viewer_file();
        assert_eq!(
            panel.number_viewer(domain, Some(&cookie)).unwrap(),
            json!({"name_needed": true})
        );
        assert!(!file.exists());
        for contents in [r#"{"state":"creating","name":"Ana"}"#, "broken"] {
            fs::write(&file, contents).unwrap();
            assert!(matches!(
                panel.issue_player_ticket(domain, Some(&cookie), Some("Ana")),
                Err(No::Failed(_))
            ));
            assert!(matches!(
                panel.allow_number(domain, Some(&cookie), br#"{"code":"123 456","name":"Ana"}"#),
                Err(No::Failed(_))
            ));
            assert_eq!(fs::read_to_string(&file).unwrap(), contents);
            assert!(panel.live().player_tickets.is_empty());
        }
    }
}
