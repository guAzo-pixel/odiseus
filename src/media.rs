//! Bazarr, Jellyfin and Seerr through their APIs (spec: installer, R9 and R10).
//! Facts from docs/research/multimedia-wiring.md.

use std::time::Duration;

use serde_json::{Value, json};

fn agent(redirects: u32) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(3))
        .timeout(Duration::from_secs(30))
        .redirects(redirects)
        .build()
}

/// Only the app's own error message, never the whole body: a body may echo tokens or
/// cookies that the secret store does not know about, so redaction could miss them.
fn err(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, r) => {
            let body: Value = r.into_json().unwrap_or(Value::Null);
            let msg = ["message", "error", "Message"]
                .iter()
                .find_map(|k| body.get(*k).and_then(Value::as_str))
                .map(|m| m.chars().take(200).collect::<String>());
            match msg {
                Some(m) => format!("HTTP {code}: {m}"),
                None => format!("HTTP {code}"),
            }
        }
        other => other.to_string(),
    }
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

pub struct Jellyfin {
    base: String,
    agent: ureq::Agent,
}

impl Jellyfin {
    pub fn new(ip: &str) -> Self {
        Jellyfin {
            base: format!("http://{ip}:8096"),
            agent: agent(5),
        }
    }

    pub fn wizard_done(&self) -> Result<bool, String> {
        let v = json_of(
            self.agent
                .get(&format!("{}/System/Info/Public", self.base))
                .call(),
        )?;
        Ok(v["StartupWizardCompleted"].as_bool() == Some(true))
    }

    /// The first-run wizard, as the spike found it. `GET /Startup/User` must come
    /// before setting the user.
    pub fn run_wizard(&self, password: &str) -> Result<(), String> {
        let b = &self.base;
        // Jellyfin answers 503 for a while after its container starts.
        let deadline = std::time::Instant::now() + Duration::from_secs(300);
        while self
            .agent
            .get(&format!("{b}/System/Info/Public"))
            .call()
            .is_err()
        {
            if std::time::Instant::now() > deadline {
                return Err("Jellyfin did not finish starting".into());
            }
            std::thread::sleep(Duration::from_secs(3));
        }
        self.agent
            .get(&format!("{b}/Startup/User"))
            .call()
            .map_err(err)?;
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

/// Seerr keeps a session cookie, so each check or apply logs in on its own client.
/// The cookie is kept by hand: an IP address as host is not matched by cookie stores.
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
}
