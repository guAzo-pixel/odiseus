//! Sonarr, Radarr and Prowlarr through their APIs (spec: installer, R9 and R10).
//! Facts from docs/research/multimedia-wiring.md.

use std::time::Duration;

use serde_json::{Value, json};

use crate::engine::Check;

/// Names Odiseus gives the resources it creates, so a check can find them again.
pub const DL_CLIENT_NAME: &str = "qBittorrent (Odiseus)";

pub fn app_name(app: &str) -> &'static str {
    match app {
        "sonarr" => "Sonarr",
        "radarr" => "Radarr",
        _ => "Prowlarr",
    }
}

pub fn application_name(target_app: &str) -> String {
    format!("{} (Odiseus)", app_name(target_app))
}

/// One Servarr app reached from the host.
pub struct Arr {
    pub base: String,
    pub version: &'static str,
    pub key: String,
    agent: ureq::Agent,
}

fn err(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, r) => {
            let body = r.into_string().unwrap_or_default();
            format!(
                "HTTP {code}: {}",
                body.chars().take(300).collect::<String>()
            )
        }
        other => other.to_string(),
    }
}

/// Sets `fields[name].value`. Fails if the field does not exist, so a renamed field in a
/// new app version is noticed instead of silently ignored.
pub fn set_field(item: &mut Value, name: &str, value: Value) -> Result<(), String> {
    let fields = item
        .get_mut("fields")
        .and_then(Value::as_array_mut)
        .ok_or("no fields in the schema")?;
    let f = fields
        .iter_mut()
        .find(|f| f.get("name").and_then(Value::as_str) == Some(name))
        .ok_or_else(|| format!("the app has no field `{name}`"))?;
    f["value"] = value;
    Ok(())
}

pub fn field<'a>(item: &'a Value, name: &str) -> Option<&'a Value> {
    item.get("fields")?
        .as_array()?
        .iter()
        .find(|f| f.get("name").and_then(Value::as_str) == Some(name))?
        .get("value")
}

/// Finds a resource by recorded id first, then by the name Odiseus gave it (R2).
pub fn find<'a>(list: &'a [Value], known_id: Option<&str>, name: &str) -> Option<&'a Value> {
    known_id
        .and_then(|id| {
            list.iter()
                .find(|x| x.get("id").map(Value::to_string).as_deref() == Some(id))
        })
        .or_else(|| {
            list.iter()
                .find(|x| x.get("name").and_then(Value::as_str) == Some(name))
        })
}

/// Compares owned values; returns a Changed check for the first that differs.
pub fn compare(item: &Value, wanted: &[(&str, Value)]) -> Option<Check> {
    for (name, want) in wanted {
        let cur = field(item, name)
            .or_else(|| item.get(*name))
            .cloned()
            .unwrap_or(Value::Null);
        if &cur != want {
            return Some(Check::Changed {
                field: (*name).to_owned(),
                current: cur.to_string(),
                wanted: want.to_string(),
                secret: false,
            });
        }
    }
    None
}

pub fn fingerprint(wanted: &[(&str, Value)]) -> String {
    wanted
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(";")
}

impl Arr {
    pub fn new(ip: &str, port: u16, app: &str, key: String) -> Self {
        Arr {
            base: format!("http://{ip}:{port}"),
            version: if app == "prowlarr" { "v1" } else { "v3" },
            key,
            agent: ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(3))
                .timeout(Duration::from_secs(20))
                .redirects(0)
                .build(),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}/api/{}/{path}", self.base, self.version)
    }

    pub fn get(&self, path: &str) -> Result<Value, String> {
        self.agent
            .get(&self.url(path))
            .set("X-Api-Key", &self.key)
            .call()
            .map_err(err)?
            .into_json()
            .map_err(|e| e.to_string())
    }

    pub fn list(&self, path: &str) -> Result<Vec<Value>, String> {
        match self.get(path)? {
            Value::Array(a) => Ok(a),
            other => Err(format!("expected a list from {path}, got {other}")),
        }
    }

    pub fn send(&self, method: &str, path: &str, body: &Value) -> Result<Value, String> {
        let r = self
            .agent
            .request(method, &self.url(path))
            .set("X-Api-Key", &self.key)
            .send_json(body.clone())
            .map_err(err)?;
        Ok(r.into_json().unwrap_or(Value::Null))
    }

    /// Takes the schema item for `implementation` (a download client or application).
    pub fn schema_item(&self, path: &str, implementation: &str) -> Result<Value, String> {
        self.list(&format!("{path}/schema"))?
            .into_iter()
            .find(|x| x.get("implementation").and_then(Value::as_str) == Some(implementation))
            .ok_or_else(|| format!("the app offers no `{implementation}` in {path}"))
    }

    /// Does the Forms login accept admin and `password`? A wrong login redirects back to
    /// the login page with `loginFailed`.
    pub fn login_works(&self, password: &str) -> Result<bool, String> {
        let r = self
            .agent
            .post(&format!("{}/login", self.base))
            .send_form(&[
                ("username", "admin"),
                ("password", password),
                ("rememberMe", "on"),
            ]);
        let resp = match r {
            Ok(r) => r,
            Err(ureq::Error::Status(_, r)) => r,
            Err(e) => return Err(e.to_string()),
        };
        let location = resp.header("Location").unwrap_or_default().to_owned();
        Ok((300..400).contains(&resp.status()) && !location.contains("loginFailed"))
    }

    /// Sets the admin login and requires it for every address (installer R10).
    pub fn set_login(&self, password: &str) -> Result<(), String> {
        let mut host = self.get("config/host")?;
        let id = host.get("id").cloned().unwrap_or(json!(1));
        host["authenticationMethod"] = json!("forms");
        host["authenticationRequired"] = json!("enabled");
        host["username"] = json!("admin");
        host["password"] = json!(password);
        host["passwordConfirmation"] = json!(password);
        self.send("PUT", &format!("config/host/{id}"), &host)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schema() -> Value {
        json!({"name":"", "implementation":"QBittorrent", "fields":[
            {"name":"host","value":"localhost"}, {"name":"port","value":8080},
            {"name":"tvCategory","value":"tv-sonarr"}]})
    }

    #[test]
    fn set_field_changes_existing_and_refuses_unknown() {
        let mut s = schema();
        set_field(&mut s, "host", json!("qbittorrent")).unwrap();
        assert_eq!(field(&s, "host"), Some(&json!("qbittorrent")));
        assert!(
            set_field(&mut s, "hostname", json!("x"))
                .unwrap_err()
                .contains("no field")
        );
    }

    #[test]
    fn find_by_id_then_by_name() {
        let list = vec![
            json!({"id": 4, "name": "renamed by user"}),
            json!({"id": 7, "name": DL_CLIENT_NAME}),
        ];
        assert_eq!(find(&list, Some("4"), DL_CLIENT_NAME).unwrap()["id"], 4);
        assert_eq!(find(&list, None, DL_CLIENT_NAME).unwrap()["id"], 7);
        assert!(find(&list, Some("9"), "nope").is_none());
    }

    #[test]
    fn compare_reports_the_first_difference() {
        let mut s = schema();
        set_field(&mut s, "host", json!("qbittorrent")).unwrap();
        let wanted = [("host", json!("qbittorrent")), ("port", json!(8080))];
        assert!(compare(&s, &wanted).is_none());
        let wanted = [("host", json!("qbittorrent")), ("tvCategory", json!("tv"))];
        match compare(&s, &wanted) {
            Some(Check::Changed { field, current, .. }) => {
                assert_eq!(field, "tvCategory");
                assert_eq!(current, "\"tv-sonarr\"");
            }
            other => panic!("{other:?}"),
        }
    }
}
