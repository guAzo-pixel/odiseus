//! Sonarr, Radarr and Prowlarr through their APIs (spec: installer, R9 and R10).
//! Facts from docs/research/multimedia-wiring.md.

use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::engine::{Apply, Check, Known};
use crate::http_error as err;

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

/// Change only the owned settings; preserve the id and all other app/user fields.
pub fn configure_download_client(
    item: &mut Value,
    wanted: &[(&str, Value)],
    password: &str,
) -> Result<(), String> {
    for (k, v) in wanted {
        if *k == "enable" {
            item["enable"] = v.clone();
        } else {
            set_field(item, k, v.clone())?;
        }
    }
    set_field(item, "password", json!(password))
}

/// Finds a resource by recorded id first, then by the name Odiseus gave it (R2).
/// It must be of the expected `implementation`, and the name must match only one.
pub fn find<'a>(
    list: &'a [Value],
    known_id: Option<&str>,
    name: &str,
    implementation: &str,
) -> Result<Option<&'a Value>, String> {
    let is_impl =
        |x: &&Value| x.get("implementation").and_then(Value::as_str) == Some(implementation);
    if let Some(id) = known_id
        && let Some(x) = list
            .iter()
            .find(|x| x.get("id").map(Value::to_string).as_deref() == Some(id))
    {
        return if is_impl(&x) {
            Ok(Some(x))
        } else {
            Err(format!(
                "the resource with id {id} is no longer a {implementation}"
            ))
        };
    }
    let named: Vec<&Value> = list
        .iter()
        .filter(|x| x.get("name").and_then(Value::as_str) == Some(name))
        .collect();
    match named.as_slice() {
        [] => Ok(None),
        [x] if is_impl(x) => Ok(Some(x)),
        [_] => Err(format!("`{name}` exists but is not a {implementation}")),
        _ => Err(format!(
            "there are {} resources named `{name}`",
            named.len()
        )),
    }
}

// Keep a digest of the entire item in memory until consent. PUT sends even the
// unowned fields back to the app, so a change to any of them invalidates consent.
fn snapshot(item: &Value) -> Known {
    let digest = Sha256::digest(item.to_string());
    Known {
        resource_id: item["id"].as_u64().map(|id| id.to_string()),
        fingerprint: Some(STANDARD.encode(digest)),
    }
}

// External values may contain credentials that the secret store has never seen.
fn display_value(name: &str, value: &Value) -> String {
    match (name, value) {
        ("host" | "category" | "tvCategory" | "movieCategory", Value::String(_))
        | ("syncLevel" | "path", Value::String(_))
        | ("port", Value::Number(_))
        | ("enable", Value::Bool(_)) => value.to_string(),
        ("baseUrl" | "prowlarrUrl" | "url", Value::String(raw)) => {
            if let Ok(url) = url::Url::parse(raw)
                && matches!(url.scheme(), "http" | "https")
            {
                return format!("{}{}", url.origin().ascii_serialization(), url.path());
            }
            "(hidden)".into()
        }
        _ => "(hidden)".into(),
    }
}

/// Compare all owned fields with the recorded fingerprint before reporting drift.
pub fn compare(item: &Value, wanted: &[(&str, Value)], recorded: Option<&str>) -> Option<Check> {
    let current: Vec<_> = wanted
        .iter()
        .map(|&(name, _)| {
            let value = field(item, name).or_else(|| item.get(name));
            (name, value.cloned().unwrap_or(Value::Null))
        })
        .collect();
    for ((name, cur), (_, want)) in current.iter().zip(wanted) {
        if cur == want {
            continue;
        }
        let field = (*name).to_owned();
        if recorded.is_some_and(|fp| fp == fingerprint(&current)) {
            return Some(Check::PlannedUpdate {
                field,
                observed: Known::default(),
            });
        }
        return Some(Check::Changed {
            field,
            current: display_value(name, cur),
            wanted: display_value(name, want),
            secret: false,
            observed: snapshot(item),
        });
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
            _ => Err(format!("expected a list from {path}")),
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

    pub fn check_download_client(
        &self,
        known: &Known,
        wanted: &[(&str, Value)],
    ) -> Result<Check, String> {
        let list = self.list("downloadclient")?;
        let id = known.resource_id.as_deref();
        let Some(item) = find(&list, id, DL_CLIENT_NAME, "QBittorrent")? else {
            return Ok(Check::Missing);
        };
        let id = item["id"]
            .as_u64()
            .ok_or("download client has no valid id")?;
        if let Some(changed) = compare(item, wanted, known.fingerprint.as_deref()) {
            return Ok(changed);
        }
        // The API masks the password. Only the app can test it.
        Ok(match self.test_saved("downloadclient", item)? {
            None => Check::Correct {
                resource_id: Some(id.to_string()),
                fingerprint: fingerprint(wanted),
            },
            Some(why) => Check::Changed {
                field: "connection test (password or address)".into(),
                current: why,
                wanted: "the app reaches qBittorrent".into(),
                secret: false,
                observed: snapshot(item),
            },
        })
    }

    /// Only the initial check may fall back to the marker. Never retarget a PUT.
    pub fn overwrite_download_client(
        &self,
        observed: &Known,
        wanted: &[(&str, Value)],
        password: &str,
    ) -> Result<Apply, String> {
        let id = observed.resource_id.as_deref();
        let Some(id) = id.and_then(|s| s.parse::<u64>().ok()) else {
            return Ok(Apply::Refused("no download client was observed".into()));
        };
        let mut matches = self
            .list("downloadclient")?
            .into_iter()
            .filter(|item| item["id"].as_u64() == Some(id));
        let Some(mut item) = matches.next() else {
            return Ok(Apply::Refused("download client no longer exists".into()));
        };
        let changed = "download client changed since the check";
        if matches.next().is_some()
            || item["implementation"] != "QBittorrent"
            || snapshot(&item) != *observed
        {
            return Ok(Apply::Refused(changed.into()));
        }
        // A masked password may have been fixed while the prompt was open.
        let masked = compare(&item, wanted, None).is_none();
        if masked && self.test_saved("downloadclient", &item)?.is_none() {
            return Ok(Apply::Refused(changed.into()));
        }
        configure_download_client(&mut item, wanted, password)?;
        self.send("PUT", &format!("downloadclient/{id}"), &item)?;
        Ok(Apply::Ok)
    }

    /// Is the admin login set and required for everyone (installer R10)? Checks the
    /// app's settings, that an anonymous visit is sent to the login page, and that the
    /// admin password logs in.
    pub fn login_enforced(&self, password: &str) -> Result<bool, String> {
        let host = self.get("config/host")?;
        let method = host["authenticationMethod"].as_str().unwrap_or_default();
        let required = host["authenticationRequired"].as_str().unwrap_or_default();
        if !method.eq_ignore_ascii_case("forms") || !required.eq_ignore_ascii_case("enabled") {
            return Ok(false);
        }
        let anon = match self.agent.get(&format!("{}/", self.base)).call() {
            Ok(r) => r,
            Err(ureq::Error::Status(_, r)) => r,
            Err(e) => return Err(err(e)),
        };
        let to_login = (300..400).contains(&anon.status())
            && anon
                .header("Location")
                .is_some_and(|l| l.contains("/login"));
        if !to_login && anon.status() != 401 {
            return Ok(false);
        }
        self.login_works(password)
    }

    /// Does the Forms login accept admin and `password`? Success redirects away from the
    /// login page; a wrong login redirects back with `loginFailed`.
    pub fn login_works(&self, password: &str) -> Result<bool, String> {
        let r = self
            .agent
            .post(&format!("{}/login", self.base))
            .send_form(&[
                ("username", "admin"),
                ("password", password),
                ("rememberMe", "true"),
            ]);
        let resp = match r {
            Ok(r) => r,
            Err(ureq::Error::Status(_, r)) => r,
            Err(e) => return Err(err(e)),
        };
        let Some(location) = resp.header("Location").map(str::to_owned) else {
            return Ok(false);
        };
        Ok((300..400).contains(&resp.status())
            && !location.contains("loginFailed")
            && !location.contains("/login"))
    }

    /// Asks the app to test a saved download client or application. `Ok(None)` if it
    /// works, `Ok(Some(reason))` if the app says it does not.
    pub fn test_saved(&self, path: &str, item: &Value) -> Result<Option<String>, String> {
        match self
            .agent
            .post(&self.url(&format!("{path}/test")))
            .set("X-Api-Key", &self.key)
            .send_json(item.clone())
        {
            Ok(_) => Ok(None),
            Err(ureq::Error::Status(code, _)) if (400..500).contains(&code) => {
                Ok(Some(format!("connection test failed (HTTP {code})")))
            }
            Err(e) => Err(err(e)),
        }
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
    use crate::adapters::Operation;
    use crate::engine::{Choice, Outcome, Runner, Stop, Timing, run_with_choices};
    use crate::state::{OpState, State};
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::thread::{self, JoinHandle};
    use std::time::Instant;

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
            json!({"id": 4, "name": "renamed by user", "implementation": "QBittorrent"}),
            json!({"id": 7, "name": DL_CLIENT_NAME, "implementation": "QBittorrent"}),
        ];
        let q = "QBittorrent";
        assert_eq!(
            find(&list, Some("4"), DL_CLIENT_NAME, q).unwrap().unwrap()["id"],
            4
        );
        assert_eq!(
            find(&list, None, DL_CLIENT_NAME, q).unwrap().unwrap()["id"],
            7
        );
        assert!(find(&list, Some("9"), "nope", q).unwrap().is_none());
    }

    #[test]
    fn find_refuses_wrong_type_and_duplicates() {
        let q = "QBittorrent";
        let wrong =
            vec![json!({"id": 1, "name": DL_CLIENT_NAME, "implementation": "Transmission"})];
        assert!(find(&wrong, None, DL_CLIENT_NAME, q).is_err());
        let twice = vec![
            json!({"id": 1, "name": DL_CLIENT_NAME, "implementation": q}),
            json!({"id": 2, "name": DL_CLIENT_NAME, "implementation": q}),
        ];
        assert!(
            find(&twice, None, DL_CLIENT_NAME, q)
                .unwrap_err()
                .contains("2 resources")
        );
    }

    #[test]
    fn compare_reports_the_first_difference() {
        let mut s = schema();
        set_field(&mut s, "host", json!("qbittorrent")).unwrap();
        let wanted = [("host", json!("qbittorrent")), ("port", json!(8080))];
        assert!(compare(&s, &wanted, None).is_none());
        let wanted = [("host", json!("qbittorrent")), ("tvCategory", json!("tv"))];
        match compare(&s, &wanted, None) {
            Some(Check::Changed { field, current, .. }) => {
                assert_eq!(field, "tvCategory");
                assert_eq!(current, "\"tv-sonarr\"");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn drift_hides_unknown_fields_and_strips_credentials_from_both_urls() {
        let item = json!({"fields": [{
            "name": "prowlarrUrl",
            "value": "https://user:password@server:9696/app?token=outside#private"
        }]});
        let target = json!("http://admin:secret@prowlarr:9696/api?key=wanted#private");
        let check = compare(&item, &[("prowlarrUrl", target)], None);
        let Some(Check::Changed {
            current, wanted, ..
        }) = check
        else {
            panic!("expected drift");
        };
        assert_eq!(current, "https://server:9696/app");
        assert_eq!(wanted, "http://prowlarr:9696/api");
        for field in ["username", "password", "apiKey", "other", "baseUrl"] {
            assert_eq!(display_value(field, &json!("external-secret")), "(hidden)");
        }
    }

    /// Minimal HTTP fixture; requests and bodies are inspected after the client runs.
    fn api(responses: Vec<(u16, Value)>) -> (Arr, JoinHandle<Vec<(String, Value)>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let handle = thread::spawn(move || {
            let mut requests = Vec::new();
            for (status, response) in responses {
                let deadline = Instant::now() + Duration::from_secs(5);
                let mut stream = loop {
                    match listener.accept() {
                        Ok((stream, _)) => break stream,
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(Instant::now() < deadline, "expected an HTTP request");
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(e) => panic!("accept: {e}"),
                    }
                };
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut reader = BufReader::new(&stream);
                let mut request = String::new();
                reader.read_line(&mut request).unwrap();
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" || line.is_empty() {
                        break;
                    }
                    if let Some((name, value)) = line.split_once(':')
                        && name.eq_ignore_ascii_case("content-length")
                    {
                        length = value.trim().parse::<usize>().unwrap();
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                drop(reader);
                requests.push((
                    request.trim().into(),
                    serde_json::from_slice(&body).unwrap_or(Value::Null),
                ));
                let body = response.to_string();
                write!(stream, "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
            requests
        });
        (
            Arr::new("127.0.0.1", port, "sonarr", "test-key".into()),
            handle,
        )
    }

    #[test]
    fn only_a_match_on_all_recorded_fields_is_a_planned_update() {
        let client = json!({"id": 7, "implementation": "QBittorrent", "enable": true,
            "fields": [{"name": "host", "value": "old"}]});
        let mut edited = client.clone();
        edited["enable"] = json!(false);
        let (arr, server) = api(vec![(200, json!([client])), (200, json!([edited]))]);
        let old = [("host", json!("old")), ("enable", json!(true))];
        let known = Known {
            resource_id: Some("7".into()),
            fingerprint: Some(fingerprint(&old)),
        };
        let wanted = [("host", json!("new")), ("enable", json!(true))];
        let check = arr.check_download_client(&known, &wanted).unwrap();
        assert!(matches!(check, Check::PlannedUpdate { field, .. } if field == "host"));
        let check = arr.check_download_client(&known, &wanted).unwrap();
        assert!(matches!(check, Check::Changed { .. }));
        assert_eq!(server.join().unwrap().len(), 2);
    }

    #[test]
    fn overwrite_puts_the_existing_client_by_id_and_preserves_unowned_fields() {
        let saved = json!({
            "id": 42, "name": "user renamed it", "implementation": "QBittorrent",
            "enable": false, "priority": 7,
            "fields": [{"name": "host", "value": "user-host"},
                {"name": "password", "value": "********"},
                {"name": "custom", "value": "leave me"}]
        });
        let other = json!({"id": 99, "name": DL_CLIENT_NAME, "implementation": "QBittorrent"});
        let (arr, server) = api(vec![(200, json!([saved, other])), (200, json!({}))]);
        arr.overwrite_download_client(
            &snapshot(&saved),
            &[("host", json!("qbittorrent")), ("enable", json!(true))],
            "new-password",
        )
        .unwrap();
        let requests = server.join().unwrap();
        assert_eq!(requests[0].0, "GET /api/v3/downloadclient HTTP/1.1");
        assert_eq!(requests[1].0, "PUT /api/v3/downloadclient/42 HTTP/1.1");
        let body = &requests[1].1;
        assert_eq!(body["id"], 42);
        assert_eq!(body["priority"], 7);
        assert_eq!(body["name"], "user renamed it");
        assert_eq!(body["enable"], true);
        assert_eq!(field(body, "host"), Some(&json!("qbittorrent")));
        assert_eq!(field(body, "password"), Some(&json!("new-password")));
        assert_eq!(field(body, "custom"), Some(&json!("leave me")));
    }

    #[test]
    fn overwrite_finds_the_unique_marker_when_no_recorded_id_exists() {
        let saved = json!({"id": 7, "name": DL_CLIENT_NAME, "implementation": "QBittorrent",
            "fields": [{"name": "password", "value": "********"}]});
        let list = json!([saved]);
        let (arr, server) = api(vec![(200, list.clone()), (200, list), (200, json!({}))]);
        let wanted = [("enable", json!(true))];
        let check = arr
            .check_download_client(&Known::default(), &wanted)
            .unwrap();
        let Check::Changed { observed, .. } = check else {
            panic!("expected drift");
        };
        arr.overwrite_download_client(&observed, &wanted, "password")
            .unwrap();
        assert_eq!(
            server.join().unwrap()[2].0,
            "PUT /api/v3/downloadclient/7 HTTP/1.1"
        );
    }

    #[test]
    fn overwrite_refuses_missing_replaced_ambiguous_or_edited_clients() {
        let saved = json!({"id": 7, "name": DL_CLIENT_NAME, "implementation": "QBittorrent",
            "fields": [{"name": "password", "value": "********"}]});
        let mut other = saved.clone();
        other["id"] = json!(8);
        let mut edited = saved.clone();
        edited["priority"] = json!(5);
        let duplicate = json!([saved, saved]);
        for list in [json!([]), json!([other]), duplicate, json!([edited])] {
            let (arr, server) = api(vec![(200, json!([saved])), (200, list)]);
            let wanted = [("enable", json!(true))];
            let known = Known {
                resource_id: Some("7".into()),
                fingerprint: None,
            };
            let check = arr.check_download_client(&known, &wanted).unwrap();
            let Check::Changed { observed, .. } = check else {
                panic!("expected drift");
            };
            let result = arr
                .overwrite_download_client(&observed, &wanted, "password")
                .unwrap();
            assert!(matches!(result, Apply::Refused(_)));
            let requests = server.join().unwrap();
            assert_eq!(requests.len(), 2);
            assert!(requests.iter().all(|(line, _)| line.starts_with("GET ")));
        }
    }

    #[test]
    fn http_errors_never_return_response_text() {
        let body = json!({"message": "external-password"});
        let (arr, server) = api(vec![(422, body.clone()), (500, body.clone()), (401, body)]);
        let error = arr.test_saved("applications", &json!({})).unwrap();
        assert_eq!(error.as_deref(), Some("connection test failed (HTTP 422)"));
        assert_eq!(
            arr.test_saved("downloadclient", &json!({})).unwrap_err(),
            "request failed (HTTP 500)"
        );
        assert_eq!(
            arr.list("applications").unwrap_err(),
            "request failed (HTTP 401)"
        );
        server.join().unwrap();
    }

    // Exercise the HTTP adapter and engine together without a Docker daemon.
    impl Runner for Arr {
        fn check(&self, _: &'static Operation, known: &Known) -> Check {
            self.check_download_client(known, &[])
                .unwrap_or_else(Check::CannotCheck)
        }

        fn apply(&self, _: &'static Operation) -> Apply {
            panic!("must not create a replacement")
        }

        fn supports_overwrite(&self, _: &'static Operation) -> bool {
            true
        }

        fn overwrite(&self, _: &'static Operation, observed: &Known) -> Apply {
            self.overwrite_download_client(observed, &[], "password")
                .unwrap_or_else(Apply::Failed)
        }
    }

    #[test]
    fn connection_failure_is_safe_to_show_and_consent_expires_if_client_disappears() {
        const OP: Operation = Operation {
            id: "sonarr.download_client.qbittorrent",
            depends_on: &[],
            after: &[],
            needs_stopped: false,
            owned_fields: &["password"],
            find_by: DL_CLIENT_NAME,
        };
        let client = json!({"id": 7, "name": DL_CLIENT_NAME, "implementation": "QBittorrent"});
        let mut replacement = client.clone();
        replacement["id"] = json!(8);
        let failure = json!({"message": "external-password"});
        let (arr, server) = api(vec![
            (200, json!([client])),
            (400, failure.clone()),
            (200, json!([client])),
            (400, failure),
            (200, json!([replacement])),
        ]);
        let dir = tempfile::tempdir().unwrap();
        let lock = crate::lock::acquire(&dir.path().join("lock")).unwrap();
        let mut state = State::open(&dir.path().join("db"), &lock).unwrap();
        let runner: Arc<dyn Runner> = Arc::new(arr);
        let run = |state: &mut State, choice| {
            run_with_choices(
                &[&OP],
                Arc::clone(&runner),
                state,
                Timing {
                    retry_for: Duration::ZERO,
                    settle: Duration::ZERO,
                    ..Timing::default()
                },
                &str::to_owned,
                &mut |drift| {
                    assert_eq!(drift.current, "connection test failed (HTTP 400)");
                    choice
                },
            )
            .unwrap()
        };
        run(&mut state, Choice::Stop);
        let dump = state.dump().unwrap();
        assert!(dump.contains("HTTP 400"));
        assert!(!dump.contains("external-password"));
        let report = run(&mut state, Choice::Overwrite);
        let Outcome::Stopped { reason, .. } = report.outcome else {
            panic!("expected a stop");
        };
        assert!(matches!(reason, Stop::ApplyFailed(e) if e.contains("no longer exists")));
        let record = state.operation(OP.id).unwrap().unwrap();
        assert_eq!(record.state, OpState::Changed);
        assert_eq!(server.join().unwrap().len(), 5);
    }
}
