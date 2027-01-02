//! The apps through their APIs (specs: installer, R9 and R10; small-catalog, R5 and R6).
//! Facts from docs/research/multimedia-wiring.md.

use std::time::Duration;

use serde_json::{Value, json};

use crate::http_error as err;

fn agent(redirects: u32) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(3))
        .timeout(Duration::from_secs(30))
        .redirects(redirects)
        .build()
}

fn json_of(r: Result<ureq::Response, ureq::Error>) -> Result<Value, String> {
    r.map_err(err)?.into_json().map_err(|e| e.to_string())
}

/// Reads `auth.apikey` from Bazarr's config.yaml (Bazarr makes its own key).
pub fn bazarr_key(config_yaml: &str) -> Option<String> {
    let mut in_auth = false;
    for line in config_yaml.lines() {
        if !line.starts_with(' ') {
            in_auth = line.trim_end() == "auth:";
            continue;
        }
        if in_auth && let Some(v) = line.trim().strip_prefix("apikey:") {
            let v = v.trim().trim_matches('\'').trim_matches('"');
            return (!v.is_empty()).then(|| v.to_owned());
        }
    }
    None
}

pub struct Bazarr {
    base: String,
    key: String,
    agent: ureq::Agent,
}

impl Bazarr {
    pub fn new(ip: &str, key: String) -> Self {
        Bazarr {
            base: format!("http://{ip}:6767"),
            key,
            agent: agent(0),
        }
    }

    pub fn get(&self, path: &str) -> Result<Value, String> {
        json_of(
            self.agent
                .get(&format!("{}/api/{path}", self.base))
                .set("X-API-KEY", &self.key)
                .call(),
        )
    }

    pub fn post(&self, path: &str, form: &[(&str, &str)]) -> Result<(), String> {
        self.agent
            .post(&format!("{}/api/{path}", self.base))
            .set("X-API-KEY", &self.key)
            .send_form(form)
            .map_err(err)?;
        Ok(())
    }

    pub fn settings(&self) -> Result<Value, String> {
        json_of(
            self.agent
                .get(&format!("{}/api/system/settings", self.base))
                .set("X-API-KEY", &self.key)
                .call(),
        )
    }

    pub fn save(&self, form: &[(&str, &str)]) -> Result<(), String> {
        self.agent
            .post(&format!("{}/api/system/settings", self.base))
            .set("X-API-KEY", &self.key)
            .send_form(form)
            .map_err(err)?;
        Ok(())
    }

    pub fn status(&self) -> Result<Value, String> {
        json_of(
            self.agent
                .get(&format!("{}/api/system/status", self.base))
                .set("X-API-KEY", &self.key)
                .call(),
        )
    }

    /// Are API requests without the key refused?
    pub fn refuses_anonymous(&self) -> Result<bool, String> {
        match self
            .agent
            .get(&format!("{}/api/system/status", self.base))
            .call()
        {
            Ok(_) => Ok(false),
            Err(ureq::Error::Status(401 | 403, _)) => Ok(true),
            Err(e) => Err(err(e)),
        }
    }

    /// Does the form login accept admin and `password`?
    pub fn login_works(&self, password: &str) -> Result<bool, String> {
        match self
            .agent
            .post(&format!("{}/api/system/account?action=login", self.base))
            .send_form(&[("username", "admin"), ("password", password)])
        {
            Ok(r) => Ok(r.status() < 300),
            Err(ureq::Error::Status(401 | 403, _)) => Ok(false),
            Err(e) => Err(err(e)),
        }
    }
}

pub const JF_AUTH: &str =
    "MediaBrowser Client=\"Odiseus\", Device=\"server\", DeviceId=\"odiseus\", Version=\"0.1\"";
const JF_ENTRY_ADMIN: &str = "MediaBrowser Client=\"Odiseus\", Device=\"panel\", DeviceId=\"odiseus-entry\", Version=\"0.1\"";

pub struct Jellyfin {
    base: String,
    agent: ureq::Agent,
}

#[derive(Debug, PartialEq, Eq)]
pub enum NoViewer {
    BadName,
    Taken,
    NotCreated(String),
    MayHaveCreated(String),
}

/// The names that an account of the player can have here.
pub fn viewer_name(name: &str) -> Option<&str> {
    let name = name.trim();
    ((1..=20).contains(&name.chars().count())
        // Jellyfin refuses a name of only signs, such as `..`.
        && name.chars().any(char::is_alphanumeric)
        && name.chars().all(|c| {
            c.is_alphanumeric() || matches!(c, ' ' | '-' | '\'' | '.' | '_' | '@' | '+')
        }))
    .then_some(name)
}

impl Jellyfin {
    pub fn new(ip: &str) -> Self {
        Jellyfin {
            base: format!("http://{ip}:8096"),
            agent: agent(5),
        }
    }

    /// The local port published by Caddy. Never forward credentials through a redirect.
    pub(crate) fn for_entry(port: u16) -> Self {
        Self {
            base: format!("http://127.0.0.1:{port}"),
            agent: agent(0),
        }
    }

    pub(crate) fn with_viewer_admin<T>(
        &self,
        password: &str,
        use_token: impl FnOnce(&str) -> T,
    ) -> Option<T> {
        let login: Value = self
            .agent
            .post(&format!("{}/Users/AuthenticateByName", self.base))
            .set("Authorization", JF_ENTRY_ADMIN)
            .send_json(json!({"Username": "admin", "Pw": password}))
            .ok()?
            .into_json()
            .ok()?;
        let token = login["AccessToken"].as_str().filter(|t| !t.is_empty())?;
        let result = (login["User"]["Policy"]["IsAdministrator"] == true).then(|| use_token(token));
        let _ = self
            .agent
            .post(&format!("{}/Sessions/Logout", self.base))
            .set(
                "Authorization",
                &format!("{JF_ENTRY_ADMIN}, Token=\"{token}\""),
            )
            .call();
        result
    }

    fn is_viewer(user: &Value, id: &str) -> bool {
        user["Id"].as_str() == Some(id) && user["Policy"]["IsAdministrator"] == false
    }

    pub(crate) fn viewer_exists(&self, token: &str, id: &str) -> Result<bool, String> {
        self.viewer(token, id).map(|user| user.is_some())
    }

    pub(crate) fn viewer(&self, token: &str, id: &str) -> Result<Option<Value>, String> {
        let response = self
            .agent
            .get(&format!("{}/Users/{id}", self.base))
            .set(
                "Authorization",
                &format!("{JF_ENTRY_ADMIN}, Token=\"{token}\""),
            )
            .call();
        match response {
            Err(ureq::Error::Status(404, _)) => Ok(None),
            Ok(r) if (200..300).contains(&r.status()) => {
                let user = r.into_json().map_err(|e| e.to_string())?;
                if Self::is_viewer(&user, id) {
                    Ok(Some(user))
                } else {
                    Err("Jellyfin did not return the recorded viewer".into())
                }
            }
            _ => Err("Could not look up the Jellyfin viewer".into()),
        }
    }

    pub(crate) fn authorize_number(
        &self,
        token: &str,
        id: &str,
        code: &str,
    ) -> Result<bool, &'static str> {
        let failed = "Could not authorize Quick Connect";
        match self
            .agent
            .post(&format!("{}/QuickConnect/Authorize", self.base))
            .set(
                "Authorization",
                &format!("{JF_ENTRY_ADMIN}, Token=\"{token}\""),
            )
            .query("code", code)
            .query("userId", id)
            .call()
        {
            Err(ureq::Error::Status(404, _)) => Ok(false),
            Ok(r) if (200..300).contains(&r.status()) => r.into_json().map_err(|_| failed),
            _ => Err(failed),
        }
    }

    pub(crate) fn viewer_session(&self, token: &str, id: &str, device: &str) -> Option<Value> {
        if !self.viewer_exists(token, id).ok()? {
            return None;
        }
        let client = format!(
            "MediaBrowser Client=\"Jellyfin Web\", Device=\"Browser\", DeviceId=\"{device}\", Version=\"12.2.0\""
        );
        let ask =
            |method: &str, path: &str| self.agent.request(method, &format!("{}{path}", self.base));
        let pending: Value = ask("POST", "/QuickConnect/Initiate")
            .set("Authorization", &client)
            .call()
            .ok()?
            .into_json()
            .ok()?;
        let code = pending["Code"].as_str()?;
        let secret = pending["Secret"].as_str().filter(|s| !s.is_empty())?;
        if !self.authorize_number(token, id, code).ok()? {
            return None;
        }
        let login: Value = ask("POST", "/Users/AuthenticateWithQuickConnect")
            .set("Authorization", &client)
            .send_json(json!({"Secret": secret}))
            .ok()?
            .into_json()
            .ok()?;
        if !Self::is_viewer(&login["User"], id) {
            return None;
        }
        let server = login["ServerId"].as_str().filter(|s| !s.is_empty())?;
        let token = login["AccessToken"].as_str().filter(|s| !s.is_empty())?;
        Some(json!({"Id": server, "UserId": id, "AccessToken": token}))
    }

    pub fn wizard_done(&self) -> Result<bool, String> {
        let v = json_of(
            self.agent
                .get(&format!("{}/System/Info/Public", self.base))
                .call(),
        )?;
        // While it starts, a temporary server always answers `startupWizardCompleted: false`,
        // with a small `s`. Only the real one knows.
        v["StartupWizardCompleted"]
            .as_bool()
            .ok_or_else(|| "Jellyfin is still starting".into())
    }

    /// The first-run wizard, as the spike found it. `GET /Startup/User` must come
    /// before setting the user.
    pub fn run_wizard(&self, password: &str) -> Result<(), String> {
        self.wizard(password, Duration::from_secs(300), Duration::from_secs(3))
    }

    fn wizard(&self, password: &str, limit: Duration, pause: Duration) -> Result<(), String> {
        let b = &self.base;
        // While it starts, a temporary server answers `/System/Info/Public` as if it were
        // ready. Only the real one gives the first user, and asking changes nothing.
        let deadline = std::time::Instant::now() + limit;
        while let Err(e) = json_of(self.agent.get(&format!("{b}/Startup/User")).call())
            .and_then(|v| v["Name"].as_str().map(drop).ok_or("no first user".into()))
        {
            if std::time::Instant::now() > deadline {
                return Err(format!("Jellyfin did not finish starting: {e}"));
            }
            std::thread::sleep(pause);
        }
        self.agent
            .post(&format!("{b}/Startup/Configuration"))
            .send_json(json!({"UICulture":"es-ES","MetadataCountryCode":"ES","PreferredMetadataLanguage":"es"}))
            .map_err(err)?;
        self.agent
            .post(&format!("{b}/Startup/User"))
            .send_json(json!({"Name":"admin","Password":password}))
            .map_err(err)?;
        self.agent
            .post(&format!("{b}/Startup/RemoteAccess"))
            .send_json(json!({"EnableRemoteAccess":true,"EnableAutomaticPortMapping":false}))
            .map_err(err)?;
        self.agent
            .post(&format!("{b}/Startup/Complete"))
            .call()
            .map_err(err)?;
        Ok(())
    }

    /// Logs in as admin; `Ok(None)` if the password is refused.
    pub fn token(&self, password: &str) -> Result<Option<String>, String> {
        match self
            .agent
            .post(&format!("{}/Users/AuthenticateByName", self.base))
            .set("Authorization", JF_AUTH)
            .send_json(json!({"Username":"admin","Pw":password}))
        {
            Ok(r) => {
                let v: Value = r.into_json().map_err(|e| e.to_string())?;
                Ok(v["AccessToken"].as_str().map(str::to_owned))
            }
            Err(ureq::Error::Status(401, _)) => Ok(None),
            Err(e) => Err(err(e)),
        }
    }

    /// Is the token's user an administrator, and are anonymous requests refused?
    pub fn admin_only(&self, token: &str) -> Result<bool, String> {
        let me = json_of(
            self.agent
                .get(&format!("{}/Users/Me", self.base))
                .set("Authorization", &format!("{JF_AUTH}, Token=\"{token}\""))
                .call(),
        )?;
        let admin = me["Policy"]["IsAdministrator"] == json!(true);
        let anon = self.agent.get(&format!("{}/Users", self.base)).call();
        let refused = matches!(anon, Err(ureq::Error::Status(401 | 403, _)));
        Ok(admin && refused)
    }

    /// An account only for watching, with a password that nobody keeps (first-entry, R7 and R15).
    pub fn add_viewer(&self, token: &str, name: &str) -> Result<String, NoViewer> {
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        use ring::rand::{SecureRandom, SystemRandom};

        let name = viewer_name(name).ok_or(NoViewer::BadName)?;
        let auth = format!("{JF_AUTH}, Token=\"{token}\"");
        let users_url = format!("{}/Users", self.base);
        let not_created = |message: &str| NoViewer::NotCreated(message.into());
        let may_have_created = |message: &str| NoViewer::MayHaveCreated(message.into());
        let users = json_of(
            self.agent
                .get(&users_url)
                .set("Authorization", &auth)
                .call(),
        )
        .map_err(|_| not_created("Could not list Jellyfin users"))?;
        let users = users
            .as_array()
            .ok_or_else(|| not_created("Invalid Jellyfin user list"))?;
        let folded_name = name.to_lowercase();
        for user in users {
            let existing = user["Name"]
                .as_str()
                .ok_or_else(|| not_created("Missing name in Jellyfin user list"))?;
            if existing.to_lowercase() == folded_name {
                return Err(NoViewer::Taken);
            }
        }

        let mut bytes = [0; 32];
        SystemRandom::new()
            .fill(&mut bytes)
            .map_err(|_| not_created("Could not generate a viewer password"))?;
        let response = self
            .agent
            .post(&format!("{users_url}/New"))
            .set("Authorization", &auth)
            .send_json(json!({"Name": name, "Password": STANDARD.encode(bytes)}));
        let response = match response {
            Ok(r) if (200..300).contains(&r.status()) => r,
            Err(ureq::Error::Status(400..=499, _)) => {
                return Err(not_created("Could not create Jellyfin viewer"));
            }
            _ => return Err(may_have_created("Could not create Jellyfin viewer")),
        };
        let mut created: Value = response
            .into_json()
            .map_err(|_| may_have_created("Invalid Jellyfin viewer creation response"))?;
        let id = created["Id"]
            .as_str()
            .filter(|id| {
                !id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
            })
            .ok_or_else(|| may_have_created("Jellyfin did not return a valid viewer ID"))?
            .to_owned();
        if users.iter().any(|user| {
            user["Id"]
                .as_str()
                .is_some_and(|existing| existing.eq_ignore_ascii_case(&id))
        }) {
            return Err(may_have_created("Jellyfin returned an existing user ID"));
        }

        let user_url = format!("{users_url}/{id}");
        let policy = created.get_mut("Policy").and_then(Value::as_object_mut);
        let message = if let Some(policy) = policy {
            for key in [
                "IsAdministrator",
                // With it, an account can empty its own password or change its name.
                "EnableUserPreferenceAccess",
                "EnablePublicSharing",
                "EnableContentDeletion",
                "EnableCollectionManagement",
                "EnableSubtitleManagement",
                "EnableLyricManagement",
                "EnableRemoteControlOfOtherUsers",
                "EnableLiveTvManagement",
            ] {
                policy.insert(key.into(), json!(false));
            }
            policy.insert("EnableContentDeletionFromFolders".into(), json!([]));
            if self
                .agent
                .post(&format!("{user_url}/Policy"))
                .set("Authorization", &auth)
                .send_json(policy)
                .is_ok_and(|r| (200..300).contains(&r.status()))
            {
                return Ok(id);
            }
            "Could not set Jellyfin viewer policy"
        } else {
            "Jellyfin did not return a viewer policy"
        };
        if self
            .agent
            .delete(&user_url)
            .set("Authorization", &auth)
            .call()
            .is_ok_and(|r| (200..300).contains(&r.status()))
        {
            return Err(not_created(message));
        }
        Err(NoViewer::MayHaveCreated(format!(
            "{message}. Could not delete the new Jellyfin viewer"
        )))
    }

    pub fn libraries(&self, token: &str) -> Result<Vec<Value>, String> {
        let v = json_of(
            self.agent
                .get(&format!("{}/Library/VirtualFolders", self.base))
                .set("Authorization", &format!("{JF_AUTH}, Token=\"{token}\""))
                .call(),
        )?;
        Ok(v.as_array().cloned().unwrap_or_default())
    }

    pub fn add_library(
        &self,
        token: &str,
        name: &str,
        kind: &str,
        path: &str,
    ) -> Result<(), String> {
        self.agent
            .post(&format!("{}/Library/VirtualFolders", self.base))
            .query("name", name)
            .query("collectionType", kind)
            .query("refreshLibrary", "true")
            .set("Authorization", &format!("{JF_AUTH}, Token=\"{token}\""))
            .send_json(json!({"LibraryOptions":{"PathInfos":[{"Path":path}]}}))
            .map_err(err)?;
        Ok(())
    }
}

/// OpenCloud, asked directly and not through Caddy. `name` is the address by which it opens:
/// it answers only to that one.
pub struct OpenCloud {
    base: String,
    name: String,
    agent: ureq::Agent,
}

impl OpenCloud {
    pub fn new(ip: &str, name: &str) -> Self {
        OpenCloud {
            base: format!("http://{ip}:9200"),
            name: name.to_owned(),
            agent: agent(0),
        }
    }

    fn ask(&self, method: &str, path: &str) -> ureq::Request {
        let r = self.agent.request(method, &format!("{}{path}", self.base));
        r.set("Host", &self.name).set("X-Forwarded-Proto", "https")
    }

    /// Its page answers seconds before the parts that give the files.
    pub fn is_ready(&self) -> bool {
        let capabilities = self.ask("GET", "/ocs/v1.php/cloud/capabilities").call();
        // There is no such link, and only the part with the files can say so.
        let no_link = self.ask("PROPFIND", "/remote.php/dav/public-files/odiseus");
        capabilities.is_ok() && matches!(no_link.call(), Err(ureq::Error::Status(404, _)))
    }

    /// Does the login of Odiseus open it?
    pub fn admin_enters(&self, password: &str) -> Result<bool, String> {
        let origin = format!("https://{}", self.name);
        let r = self
            .ask("POST", "/signin/v1/identifier/_/logon")
            .set("Origin", &origin)
            .set("Referer", &format!("{origin}/signin/v1/identifier"))
            .set("Kopano-Konnect-XSRF", "1")
            .send_json(json!({
                "params": ["admin", password, "1"],
                "hello": {
                    "scope": "openid", "client_id": "web", "flow": "oidc",
                    "redirect_uri": format!("{origin}/oidc-callback.html")
                },
                "state": "odiseus"
            }))
            .map_err(err)?;
        match r.status() {
            // Refused, without a word.
            204 => Ok(false),
            _ => Ok(json_of(Ok(r))?["success"] == json!(true)),
        }
    }
}

/// Seerr keeps a session cookie, so each check or apply logs in on its own client.
/// The cookie is kept by hand: an IP address as host is not matched by cookie stores.
/// The mail that opens Immich, which asks for one. It is only a name: nothing is sent to it.
pub const IMMICH_USER: &str = "admin@odiseus.local";

pub struct Immich {
    base: String,
    agent: ureq::Agent,
}

impl Immich {
    pub fn new(ip: &str) -> Self {
        Immich {
            base: format!("http://{ip}:2283/api"),
            agent: agent(0),
        }
    }

    /// Whoever makes the first account rules Immich.
    pub fn has_admin(&self) -> Result<bool, String> {
        let v = json_of(
            self.agent
                .get(&format!("{}/server/config", self.base))
                .call(),
        )?;
        v["isInitialized"]
            .as_bool()
            .ok_or_else(|| "Immich does not say if it has an administrator".into())
    }

    pub fn make_admin(&self, password: &str) -> Result<(), String> {
        self.agent
            .post(&format!("{}/auth/admin-sign-up", self.base))
            .send_json(json!({"email": IMMICH_USER, "password": password, "name": "admin"}))
            .map_err(err)?;
        Ok(())
    }

    /// Does the login of Odiseus open it, and as an administrator?
    pub fn admin_enters(&self, password: &str) -> Result<bool, String> {
        let login = self
            .agent
            .post(&format!("{}/auth/login", self.base))
            .send_json(json!({"email": IMMICH_USER, "password": password}));
        let session = match login {
            Err(ureq::Error::Status(401, _)) => return Ok(false),
            r => json_of(r)?,
        };
        // Or each look at it would leave one more open session.
        if let Some(token) = session["accessToken"].as_str() {
            let _ = self
                .agent
                .post(&format!("{}/auth/logout", self.base))
                .set("Authorization", &format!("Bearer {token}"))
                .call();
        }
        Ok(session["isAdmin"] == json!(true))
    }

    /// Turns the finding of faces and of things in the photos on or off, and nothing else. Says
    /// if it was not like that already.
    pub fn find_faces(&self, password: &str, on: bool) -> Result<bool, String> {
        let login = self
            .agent
            .post(&format!("{}/auth/login", self.base))
            .send_json(json!({"email": IMMICH_USER, "password": password}));
        let session = json_of(login)?;
        let token = session["accessToken"]
            .as_str()
            .ok_or("Immich gave no session")?;
        let token = format!("Bearer {token}");
        let config = format!("{}/system-config", self.base);
        let done = (|| {
            let mut all = json_of(self.agent.get(&config).set("Authorization", &token).call())?;
            let ml = all["machineLearning"]
                .as_object_mut()
                .ok_or("Immich has no settings for finding faces")?;
            if ml.get("enabled") == Some(&json!(on)) {
                return Ok(false);
            }
            ml.insert("enabled".into(), json!(on));
            self.agent
                .put(&config)
                .set("Authorization", &token)
                .send_json(all)
                .map_err(err)?;
            Ok(true)
        })();
        let _ = self
            .agent
            .post(&format!("{}/auth/logout", self.base))
            .set("Authorization", &token)
            .call();
        done
    }
}

/// The mail of Odiseus in Mealie, which asks for one and sends nothing to it.
pub const MEALIE_MAIL: &str = "admin@odiseus.local";
/// The account that Mealie brings, the same everywhere until it is changed.
const MEALIE_FIRST: (&str, &str) = ("changeme@example.com", "MyPassword");

pub struct Navidrome {
    base: String,
    agent: ureq::Agent,
}

impl Navidrome {
    pub fn new(ip: &str) -> Self {
        Navidrome {
            base: format!("http://{ip}:4533"),
            agent: agent(0),
        }
    }

    /// Whoever makes the first account rules it. Its page says if there is one.
    pub fn has_admin(&self) -> Result<bool, String> {
        let page = self.agent.get(&format!("{}/app/", self.base)).call();
        let page = page
            .map_err(err)?
            .into_string()
            .map_err(|e| e.to_string())?;
        // The settings of the page are a string inside a script.
        let page = page.replace('\\', "");
        match (
            page.contains("\"firstTime\":true"),
            page.contains("\"firstTime\":false"),
        ) {
            (true, false) => Ok(false),
            (false, true) => Ok(true),
            _ => Err("Navidrome does not say if it has an administrator".into()),
        }
    }

    pub fn make_admin(&self, password: &str) -> Result<(), String> {
        self.agent
            .post(&format!("{}/auth/createAdmin", self.base))
            .send_json(json!({"username": "admin", "password": password}))
            .map_err(err)?;
        Ok(())
    }

    pub fn admin_enters(&self, password: &str) -> Result<bool, String> {
        let login = self
            .agent
            .post(&format!("{}/auth/login", self.base))
            .send_json(json!({"username": "admin", "password": password}));
        match login {
            Err(ureq::Error::Status(401, _)) => Ok(false),
            r => Ok(json_of(r)?["isAdmin"] == json!(true)),
        }
    }
}

pub struct Audiobookshelf {
    base: String,
    agent: ureq::Agent,
}

impl Audiobookshelf {
    pub fn new(ip: &str) -> Self {
        Audiobookshelf {
            base: format!("http://{ip}:13378"),
            agent: agent(0),
        }
    }

    pub fn has_admin(&self) -> Result<bool, String> {
        let v = json_of(self.agent.get(&format!("{}/status", self.base)).call())?;
        v["isInit"]
            .as_bool()
            .ok_or_else(|| "Audiobookshelf does not say if it has an administrator".into())
    }

    pub fn make_admin(&self, password: &str) -> Result<(), String> {
        self.agent
            .post(&format!("{}/init", self.base))
            .send_json(json!({"newRoot": {"username": "admin", "password": password}}))
            .map_err(err)?;
        Ok(())
    }

    /// The token of the administrator. None if it does not enter.
    pub fn token(&self, password: &str) -> Result<Option<String>, String> {
        let login = self
            .agent
            .post(&format!("{}/login", self.base))
            .send_json(json!({"username": "admin", "password": password}));
        let v = match login {
            Err(ureq::Error::Status(401, _)) => return Ok(None),
            r => json_of(r)?,
        };
        let token = v["user"]["accessToken"].as_str();
        let token = token.or_else(|| v["user"]["token"].as_str());
        Ok(token.map(str::to_owned))
    }

    /// The folders of each library, with its name.
    pub fn libraries(&self, token: &str) -> Result<Vec<(String, Vec<String>)>, String> {
        let v = json_of(
            self.agent
                .get(&format!("{}/api/libraries", self.base))
                .set("Authorization", &format!("Bearer {token}"))
                .call(),
        )?;
        let all = v["libraries"]
            .as_array()
            .ok_or("Audiobookshelf does not list its libraries")?;
        let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
        Ok(all
            .iter()
            .map(|l| {
                let folders = l["folders"].as_array().map(Vec::as_slice);
                let folders = folders.unwrap_or_default().iter();
                (
                    text(&l["name"]),
                    folders.map(|f| text(&f["fullPath"])).collect(),
                )
            })
            .collect())
    }

    /// It makes the folder if it is not there.
    pub fn add_library(
        &self,
        token: &str,
        name: &str,
        kind: &str,
        path: &str,
    ) -> Result<(), String> {
        self.agent
            .post(&format!("{}/api/libraries", self.base))
            .set("Authorization", &format!("Bearer {token}"))
            .send_json(json!({"name": name, "mediaType": kind, "folders": [{"fullPath": path}]}))
            .map_err(err)?;
        Ok(())
    }
}

pub struct Mealie {
    base: String,
    agent: ureq::Agent,
}

impl Mealie {
    pub fn new(ip: &str) -> Self {
        Mealie {
            base: format!("http://{ip}:9000/api"),
            agent: agent(0),
        }
    }

    /// Has the account that it brings been made ours? Asked without trying any password:
    /// after five wrong ones it closes the account for a day.
    pub fn has_admin(&self) -> Result<bool, String> {
        let v = json_of(
            self.agent
                .get(&format!("{}/app/about/startup-info", self.base))
                .call(),
        )?;
        let first = v["isFirstLogin"].as_bool();
        first
            .map(|f| !f)
            .ok_or_else(|| "Mealie does not say if it has an administrator".into())
    }

    fn token(&self, user: &str, password: &str) -> Result<Option<String>, String> {
        let login = self
            .agent
            .post(&format!("{}/auth/token", self.base))
            .send_form(&[("username", user), ("password", password)]);
        match login {
            Err(ureq::Error::Status(401, _)) => Ok(None),
            r => Ok(json_of(r)?["access_token"].as_str().map(str::to_owned)),
        }
    }

    /// Changes the password and then the mail of the account that it brings. A cut between
    /// the two goes on where it was.
    pub fn make_admin(&self, password: &str) -> Result<(), String> {
        if let Some(token) = self.token(MEALIE_FIRST.0, MEALIE_FIRST.1)? {
            self.agent
                .put(&format!("{}/users/password", self.base))
                .set("Authorization", &format!("Bearer {token}"))
                .send_json(json!({"currentPassword": MEALIE_FIRST.1, "newPassword": password}))
                .map_err(err)?;
        }
        // Always a new one: Mealie may refuse a token from before the password changed.
        let token = self
            .token("admin", password)?
            .ok_or("somebody changed the account of Mealie before Odiseus did")?;
        let me = json_of(
            self.agent
                .get(&format!("{}/users/self", self.base))
                .set("Authorization", &format!("Bearer {token}"))
                .call(),
        )?;
        let id = me["id"].as_str().ok_or("Mealie does not say who entered")?;
        let url = format!("{}/users/{id}", self.base);
        let mut new = me.clone();
        new["email"] = json!(MEALIE_MAIL);
        new["fullName"] = json!("admin");
        self.agent
            .put(&url)
            .set("Authorization", &format!("Bearer {token}"))
            .send_json(new)
            .map_err(err)?;
        Ok(())
    }

    pub fn admin_enters(&self, password: &str) -> Result<bool, String> {
        Ok(self.token("admin", password)?.is_some())
    }
}

pub struct Seerr {
    base: String,
    agent: ureq::Agent,
    cookie: std::sync::Mutex<Option<String>>,
}

impl Seerr {
    pub fn new(ip: &str) -> Self {
        Seerr {
            base: format!("http://{ip}:5055/api/v1"),
            agent: agent(0),
            cookie: std::sync::Mutex::new(None),
        }
    }

    fn req(&self, method: &str, path: &str) -> ureq::Request {
        let r = self.agent.request(method, &format!("{}/{path}", self.base));
        match self.cookie.lock().ok().and_then(|c| c.clone()) {
            Some(c) => r.set("Cookie", &c),
            None => r,
        }
    }

    pub fn public(&self) -> Result<Value, String> {
        json_of(
            self.agent
                .get(&format!("{}/settings/public", self.base))
                .call(),
        )
    }

    /// Logs in with the Jellyfin admin. `server` adds the Jellyfin address, which Seerr
    /// accepts only the first time ("hostname already configured" afterwards).
    pub fn login(&self, password: &str, server: Option<(&str, u16)>) -> Result<bool, String> {
        let mut body = json!({"username":"admin","password":password});
        if let Some((host, port)) = server {
            body["hostname"] = json!(host);
            body["port"] = json!(port);
            body["useSsl"] = json!(false);
            body["urlBase"] = json!("");
            body["email"] = json!("admin@odiseus.local");
            body["serverType"] = json!(2);
        }
        match self.req("POST", "auth/jellyfin").send_json(body) {
            Ok(r) => {
                let session = r
                    .all("set-cookie")
                    .into_iter()
                    .filter_map(|c| c.split(';').next())
                    .collect::<Vec<_>>()
                    .join("; ");
                if let Ok(mut c) = self.cookie.lock() {
                    *c = (!session.is_empty()).then_some(session);
                }
                // Seerr stores the session after answering: a request sent at once can
                // still be refused with 403 (seen in the lab).
                std::thread::sleep(Duration::from_millis(500));
                Ok(true)
            }
            Err(ureq::Error::Status(401 | 403 | 500, _)) => Ok(false),
            Err(e) => Err(err(e)),
        }
    }

    pub fn get(&self, path: &str) -> Result<Value, String> {
        json_of(self.req("GET", path).call())
    }

    pub fn send(&self, method: &str, path: &str, body: Option<Value>) -> Result<Value, String> {
        let req = self.req(method, path);
        let r = match body {
            Some(b) => req.send_json(b),
            None => req.call(),
        };
        Ok(r.map_err(err)?.into_json().unwrap_or(Value::Null))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_bazarr_key_only_from_auth() {
        let y = "analytics:\n  apikey: nope\nauth:\n  apikey: d7772d8d1f23\n  type: null\nplex:\n  apikey: ''\n";
        assert_eq!(bazarr_key(y).as_deref(), Some("d7772d8d1f23"));
        assert_eq!(bazarr_key("auth:\n  apikey: ''\n"), None);
        assert_eq!(bazarr_key("general:\n  x: 1\n"), None);
    }

    /// Answers each request with the next of `answers` and returns the request lines.
    fn serve(
        answers: &'static [(u16, &'static str)],
    ) -> (String, std::thread::JoinHandle<Vec<String>>) {
        serve_with(answers, |request, _| request)
    }

    fn serve_with<T: Send + 'static>(
        answers: &'static [(u16, &'static str)],
        record: impl Fn(String, Vec<u8>) -> T + Send + 'static,
    ) -> (String, std::thread::JoinHandle<Vec<T>>) {
        use std::io::{BufRead, BufReader, Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let seen = std::thread::spawn(move || {
            let mut seen = Vec::new();
            for (status, body) in answers {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream);
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    let line = line.trim().to_lowercase();
                    if let Some(n) = line.strip_prefix("content-length:") {
                        length = n.trim().parse().unwrap();
                    }
                    if line.is_empty() {
                        break;
                    }
                }
                let mut request_body = vec![0; length];
                reader.read_exact(&mut request_body).unwrap();
                let n = body.len();
                write!(
                    reader.get_mut(),
                    "HTTP/1.1 {status} X\r\nContent-Length: {n}\r\nConnection: close\r\n\r\n{body}"
                )
                .unwrap();
                let request = first.split(' ').take(2).collect::<Vec<_>>().join(" ");
                seen.push(record(request, request_body));
            }
            seen
        });
        (base, seen)
    }

    #[test]
    fn navidrome_says_in_its_page_if_it_has_an_administrator() {
        let (base, _seen) = serve(&[
            (200, r#"<script>"{\"firstTime\":true,\"x\":1}"</script>"#),
            (200, r#"<script>"{\"firstTime\":false}"</script>"#),
            (200, "<html>loading</html>"),
        ]);
        let n = Navidrome {
            base,
            agent: agent(0),
        };
        assert_eq!(n.has_admin(), Ok(false));
        assert_eq!(n.has_admin(), Ok(true));
        assert!(n.has_admin().is_err());
    }

    #[test]
    fn mealie_goes_on_after_a_cut_between_password_and_mail() {
        let (base, seen) = serve(&[
            (401, "{}"),
            (200, r#"{"access_token":"t"}"#),
            (200, r#"{"id":"7","email":"changeme@example.com"}"#),
            (200, "{}"),
        ]);
        let m = Mealie {
            base,
            agent: agent(0),
        };
        m.make_admin("secret").unwrap();
        let expected = [
            "POST /auth/token",
            "POST /auth/token",
            "GET /users/self",
            "PUT /users/7",
        ];
        assert_eq!(seen.join().unwrap(), expected);
    }

    #[test]
    fn mealie_enters_again_after_changing_the_password() {
        let (base, seen) = serve(&[
            (200, r#"{"access_token":"old"}"#),
            (200, "{}"),
            (200, r#"{"access_token":"new"}"#),
            (200, r#"{"id":"7","email":"changeme@example.com"}"#),
            (200, "{}"),
        ]);
        let m = Mealie {
            base,
            agent: agent(0),
        };
        m.make_admin("secret").unwrap();
        let expected = [
            "POST /auth/token",
            "PUT /users/password",
            "POST /auth/token",
            "GET /users/self",
            "PUT /users/7",
        ];
        assert_eq!(seen.join().unwrap(), expected);
    }

    #[test]
    fn a_starting_jellyfin_is_not_one_without_its_first_setup() {
        let (base, _seen) = serve(&[
            (200, r#"{"startupWizardCompleted":false}"#),
            (503, "loading"),
            (200, r#"{"StartupWizardCompleted":false}"#),
            (200, r#"{"StartupWizardCompleted":true}"#),
        ]);
        let j = Jellyfin {
            base,
            agent: agent(5),
        };
        assert!(j.wizard_done().is_err());
        assert!(j.wizard_done().is_err());
        assert_eq!(j.wizard_done(), Ok(false));
        assert_eq!(j.wizard_done(), Ok(true));
    }

    #[test]
    fn the_wizard_waits_for_the_real_jellyfin() {
        // Its temporary server answers first: with an error, and with a page.
        let (base, seen) = serve(&[
            (503, ""),
            (200, "<html>starting</html>"),
            (200, r#"{"Name":"abc"}"#),
            (204, ""),
            (204, ""),
            (204, ""),
            (204, ""),
        ]);
        let j = Jellyfin {
            base,
            agent: agent(5),
        };
        j.wizard("pw", Duration::from_secs(10), Duration::from_millis(1))
            .unwrap();
        assert_eq!(
            seen.join().unwrap(),
            [
                "GET /Startup/User",
                "GET /Startup/User",
                "GET /Startup/User",
                "POST /Startup/Configuration",
                "POST /Startup/User",
                "POST /Startup/RemoteAccess",
                "POST /Startup/Complete",
            ]
        );
    }

    #[test]
    fn jellyfin_creates_a_viewer_with_a_restricted_policy() {
        use base64::{Engine as _, engine::general_purpose::STANDARD};

        let (base, seen) = serve_with(
            &[
                (200, "[]"),
                (
                    200,
                    r#"{"Id":"viewer-1","Policy":{
                        "IsAdministrator":true,
                        "EnableUserPreferenceAccess":true,
                        "EnablePublicSharing":true,
                        "EnableContentDeletion":true,
                        "EnableContentDeletionFromFolders":["films"],
                        "EnableCollectionManagement":true,
                        "EnableSubtitleManagement":true,
                        "EnableLyricManagement":true,
                        "EnableRemoteControlOfOtherUsers":true,
                        "EnableLiveTvManagement":true,
                        "EnableAllFolders":true
                    }}"#,
                ),
                (204, ""),
            ],
            |request, body| (request, body),
        );
        let j = Jellyfin {
            base,
            agent: agent(5),
        };
        assert_eq!(j.add_viewer("token", "  Éva + ٢  "), Ok("viewer-1".into()));

        let seen = seen.join().unwrap();
        assert_eq!(
            seen.iter()
                .map(|(line, _)| line.as_str())
                .collect::<Vec<_>>(),
            [
                "GET /Users",
                "POST /Users/New",
                "POST /Users/viewer-1/Policy"
            ]
        );
        let new_user: Value = serde_json::from_slice(&seen[1].1).unwrap();
        assert_eq!(new_user["Name"], "Éva + ٢");
        let password = new_user["Password"].as_str().unwrap();
        assert!(
            STANDARD
                .decode(password)
                .is_ok_and(|bytes| bytes.len() == 32)
        );
        let policy: Value = serde_json::from_slice(&seen[2].1).unwrap();
        assert_eq!(
            policy,
            json!({
                "IsAdministrator": false,
                "EnableUserPreferenceAccess": false,
                "EnablePublicSharing": false,
                "EnableContentDeletion": false,
                "EnableContentDeletionFromFolders": [],
                "EnableCollectionManagement": false,
                "EnableSubtitleManagement": false,
                "EnableLyricManagement": false,
                "EnableRemoteControlOfOtherUsers": false,
                "EnableLiveTvManagement": false,
                "EnableAllFolders": true,
            })
        );
    }

    #[test]
    fn quick_connect_uses_the_recorded_id_and_only_returns_viewer_credentials() {
        let (base, seen) = serve_with(
            &[
                (200, r#"{"Id":"viewer","Policy":{"IsAdministrator":false}}"#),
                (200, r#"{"Code":"123456","Secret":"quick-connect-secret"}"#),
                (200, "true"),
                (
                    200,
                    r#"{"ServerId":"player","AccessToken":"viewer-token","User":{"Id":"viewer","Policy":{"IsAdministrator":false}}}"#,
                ),
            ],
            |request, body| (request, serde_json::from_slice::<Value>(&body).ok()),
        );
        let player = Jellyfin {
            base,
            agent: agent(0),
        };
        let session = player.viewer_session("admin-token", "viewer", "browser");
        assert_eq!(
            session,
            Some(json!({"Id": "player", "UserId": "viewer", "AccessToken": "viewer-token"}))
        );
        let requests = seen.join().unwrap();
        assert_eq!(requests[0].0, "GET /Users/viewer");
        assert_eq!(requests[1].0, "POST /QuickConnect/Initiate");
        assert_eq!(
            requests[2].0,
            "POST /QuickConnect/Authorize?code=123456&userId=viewer"
        );
        assert_eq!(requests[3].0, "POST /Users/AuthenticateWithQuickConnect");
        assert_eq!(
            requests[3].1,
            Some(json!({"Secret": "quick-connect-secret"}))
        );
    }

    #[test]
    fn quick_connect_distinguishes_an_unknown_number_from_a_player_failure() {
        let (base, seen) = serve(&[(404, ""), (200, "false"), (503, "")]);
        let player = Jellyfin {
            base,
            agent: agent(0),
        };
        assert_eq!(player.authorize_number("token", "viewer", "123456"), Ok(false));
        assert_eq!(player.authorize_number("token", "viewer", "123456"), Ok(false));
        assert!(player.authorize_number("token", "viewer", "123456").is_err());
        assert_eq!(
            seen.join().unwrap(),
            ["POST /QuickConnect/Authorize?code=123456&userId=viewer"; 3]
        );
    }

    #[test]
    fn quick_connect_refuses_a_recorded_user_who_is_now_an_administrator() {
        let (base, seen) = serve(&[(200, r#"{"Id":"viewer","Policy":{"IsAdministrator":true}}"#)]);
        let player = Jellyfin {
            base,
            agent: agent(0),
        };
        assert!(
            player
                .viewer_session("admin-token", "viewer", "browser")
                .is_none()
        );
        assert_eq!(seen.join().unwrap(), ["GET /Users/viewer"]);
    }

    #[test]
    fn only_a_jellyfin_404_means_the_recorded_viewer_is_gone() {
        let (base, seen) = serve(&[
            (200, r#"{"Id":"viewer","Policy":{"IsAdministrator":false}}"#),
            (404, ""),
            (403, ""),
            (503, ""),
            (200, "{}"),
        ]);
        let j = Jellyfin {
            base,
            agent: agent(0),
        };
        assert_eq!(j.viewer_exists("token", "viewer"), Ok(true));
        assert_eq!(j.viewer_exists("token", "viewer"), Ok(false));
        for _ in 0..3 {
            assert!(j.viewer_exists("token", "viewer").is_err());
        }
        assert_eq!(seen.join().unwrap(), ["GET /Users/viewer"; 5]);
    }

    #[test]
    fn jellyfin_leaves_an_existing_user_alone() {
        let (base, seen) = serve(&[(200, r#"[{"Name":"ÉVA","Id":"existing-1"}]"#)]);
        let j = Jellyfin {
            base,
            agent: agent(5),
        };
        assert_eq!(j.add_viewer("token", " éva "), Err(NoViewer::Taken));
        assert_eq!(seen.join().unwrap(), ["GET /Users"]);
    }

    #[test]
    fn jellyfin_rejects_bad_viewer_names_before_sending_requests() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let j = Jellyfin {
            base: format!("http://{}", listener.local_addr().unwrap()),
            agent: agent(5),
        };
        for name in [" \t ", "..", "one/two", "one\ttwo", "abcdefghijklmnopqrstu"] {
            assert_eq!(j.add_viewer("token", name), Err(NoViewer::BadName));
        }
        listener.set_nonblocking(true).unwrap();
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }

    #[test]
    fn jellyfin_creation_failures_distinguish_refusal_from_uncertainty() {
        let (base, seen) = serve(&[
            (503, ""),
            (200, "[]"),
            (400, ""),
            (200, "[]"),
            (503, ""),
            // The server closes after this list, leaving the following POST without a response.
            (200, "[]"),
        ]);
        let j = Jellyfin {
            base,
            agent: agent(0),
        };
        for _ in 0..2 {
            assert!(matches!(
                j.add_viewer("token", "Eva"),
                Err(NoViewer::NotCreated(_))
            ));
        }
        for _ in 0..2 {
            assert!(matches!(
                j.add_viewer("token", "Eva"),
                Err(NoViewer::MayHaveCreated(_))
            ));
        }
        assert_eq!(
            seen.join().unwrap(),
            [
                "GET /Users",
                "GET /Users",
                "POST /Users/New",
                "GET /Users",
                "POST /Users/New",
                "GET /Users",
            ]
        );
    }

    #[test]
    fn jellyfin_deletes_the_new_viewer_if_its_policy_is_refused() {
        let (base, seen) = serve(&[
            (200, "[]"),
            (200, r#"{"Id":"viewer-1","Policy":{}}"#),
            (403, "{}"),
            (204, ""),
        ]);
        let j = Jellyfin {
            base,
            agent: agent(5),
        };
        let failure = NoViewer::NotCreated("Could not set Jellyfin viewer policy".into());
        assert_eq!(j.add_viewer("token", "Eva"), Err(failure));
        assert_eq!(
            seen.join().unwrap(),
            [
                "GET /Users",
                "POST /Users/New",
                "POST /Users/viewer-1/Policy",
                "DELETE /Users/viewer-1",
            ]
        );
    }

    #[test]
    fn jellyfin_deletes_the_new_viewer_if_its_policy_is_missing() {
        let (base, seen) = serve(&[(200, "[]"), (200, r#"{"Id":"viewer-1"}"#), (204, "")]);
        let j = Jellyfin {
            base,
            agent: agent(5),
        };
        let failure = NoViewer::NotCreated("Jellyfin did not return a viewer policy".into());
        assert_eq!(j.add_viewer("token", "Eva"), Err(failure));
        assert_eq!(
            seen.join().unwrap(),
            ["GET /Users", "POST /Users/New", "DELETE /Users/viewer-1"]
        );
    }

    #[test]
    fn a_failed_cleanup_may_leave_the_new_viewer_in_jellyfin() {
        let (base, seen) = serve(&[(200, "[]"), (200, r#"{"Id":"viewer-1"}"#), (503, "")]);
        let j = Jellyfin {
            base,
            agent: agent(0),
        };
        assert!(matches!(
            j.add_viewer("token", "Eva"),
            Err(NoViewer::MayHaveCreated(_))
        ));
        assert_eq!(
            seen.join().unwrap(),
            ["GET /Users", "POST /Users/New", "DELETE /Users/viewer-1"]
        );
    }
}
