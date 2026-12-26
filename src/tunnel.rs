//! The tunnel: the same addresses away from home (spec: docs/specs/tunnel.md). It is a container
//! of Tailscale that announces only the address of this server, and takes port 443 of it to a
//! door of Caddy that nothing else reaches.

use std::fs;
use std::net::Ipv4Addr;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::compose;
use crate::{names, system};

const IMAGE: &str = "tailscale/tailscale:v1.106.6@sha256:b6f00ab1c0a8423591e587847c58ac21f64c043fc644a161a7f85791dbd94f45";
pub const CONTAINER: &str = "odiseus-tunnel";
/// Only Caddy and the tunnel are in it.
pub const NETWORK: &str = "odiseus_tunnel";
/// The name of Caddy in that network, and there only: listening on it is listening there.
pub const DOOR: &str = "tunnel-door";
pub const DOOR_PORT: u16 = 8443;
/// The addresses of that network: Caddy believes who comes only from here. They are reserved for
/// documents, so no home and no other program has them.
pub const SUBNET: &str = "198.51.100.240/29";
/// Where the user approves the address and turns off the expiry of the key.
/// Where the app of each device is got from.
pub const GET: &str = "https://tailscale.com/download";
/// Where another person is invited.
pub const INVITE: &str = "https://login.tailscale.com/admin/users";
pub const SITE: &str = "https://login.tailscale.com/admin/machines";
/// With less than this, the end of the key is said as a problem.
const SOON: i64 = 30;

/// What runs in the container. The address gets to port 443 and nowhere else, as nothing is
/// forwarded. Signing in goes on until it is done, also when the key has expired. The links in
/// what it says are cut off: whoever opens one gets this server in their network.
const SCRIPT: &str = r#"
iptables-nft -t nat -A PREROUTING -i tailscale0 -p tcp --dport 443 -j REDIRECT --to-ports 443 || exit 1
tailscaled --no-logs-no-support --state=/var/lib/tailscale/tailscaled.state 2>&1 | while read -r line; do echo "${line%%http*}"; done &
main=$!
join() {
  tailscale up --login-server="$CONTROL" --hostname=odiseus --accept-dns=false --advertise-routes="$ADDRESS/32" &&
  tailscale serve --bg --tcp=443 --proxy-protocol=2 "tcp://$DOOR"
}
{
  until join; do sleep 3; done
  while sleep 10; do tailscale status || join; done
} >/dev/null 2>&1 &
wait $main
exit 1
"#;

/// Of a server that opens away from home. Nothing here is in a backup: two servers with the
/// same identity would fight.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tunnel {
    /// The one that is announced: where the name points.
    pub address: Ipv4Addr,
    /// Who the server signs in with. The lab has its own.
    pub control: String,
}

fn folder(root: &Path) -> PathBuf {
    root.join("cache/tunnel")
}

fn identity(root: &Path) -> PathBuf {
    folder(root).join("identity")
}

fn file(root: &Path) -> PathBuf {
    folder(root).join("on.json")
}

/// Is it on? `root` is `/srv/odiseus`.
pub fn read(root: &Path) -> Result<Option<Tunnel>, String> {
    let path = file(root);
    let failed = |e: String| format!("{}: {e}", path.display());
    match fs::read(&path) {
        Ok(text) => serde_json::from_slice(&text)
            .map(Some)
            .map_err(|e| failed(e.to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(failed(e.to_string())),
    }
}

/// While its container is replaced: if that is cut, the timer goes on.
fn starting(root: &Path) -> PathBuf {
    folder(root).join("starting")
}

pub fn save(root: &Path, tunnel: &Tunnel) -> Result<(), String> {
    for dir in [root.join("cache"), folder(root), identity(root)] {
        // The first one is also of the apps, which go through it.
        let mode = if dir.ends_with("cache") { 0o755 } else { 0o700 };
        match fs::DirBuilder::new().mode(mode).create(&dir) {
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => {
                return Err(format!("{}: {e}", dir.display()));
            }
            _ => {}
        }
    }
    let text = serde_json::to_string(tunnel).map_err(|e| e.to_string())?;
    names::put(&file(root), text, None)
}

impl Tunnel {
    pub fn new(address: Ipv4Addr) -> Self {
        let control = std::env::var("ODISEUS_TAILSCALE");
        Tunnel {
            address,
            control: control.unwrap_or("https://controlplane.tailscale.com".into()),
        }
    }

    /// The arguments of `docker` for its container.
    fn container(&self, root: &Path) -> Vec<String> {
        let state = format!("{}:/var/lib/tailscale", identity(root).display());
        let env = [
            format!("CONTROL={}", self.control),
            format!("ADDRESS={}", self.address),
            format!("DOOR={DOOR}:{DOOR_PORT}"),
            "TS_DEBUG_FIREWALL_MODE=nftables".into(),
        ];
        let mut args: Vec<&str> = vec!["run", "-d", "--init", "--name", CONTAINER];
        args.extend(["--hostname", "odiseus", "--network", NETWORK]);
        args.extend(["--restart", "unless-stopped", "--read-only"]);
        args.extend(["--tmpfs", "/tmp", "--tmpfs", "/run", "--tmpfs", "/var/run"]);
        args.extend(["--cap-drop", "ALL", "--cap-add", "NET_ADMIN"]);
        args.extend(["--cap-add", "NET_RAW", "--device", "/dev/net/tun"]);
        args.extend(["--security-opt", "no-new-privileges:true"]);
        args.extend(["--sysctl", "net.ipv4.ip_forward=0"]);
        args.extend(["--log-opt", "max-size=5m", "--log-opt", "max-file=2"]);
        args.extend(env.iter().flat_map(|e| ["-e", e]));
        args.extend(["-v", &state, "--entrypoint", "sh"]);
        let mut args: Vec<String> = args.into_iter().map(str::to_owned).collect();
        let print = compose::fingerprint(&format!("{args:?} {IMAGE} {SCRIPT}"));
        args.extend(["--label".into(), format!("odiseus.config={print}")]);
        args.extend([IMAGE.into(), "-c".into(), SCRIPT.into()]);
        args
    }

    /// Its container as it has to be, running.
    pub fn start(&self, root: &Path) -> Result<(), String> {
        let args = self.container(root);
        let done = || match fs::remove_file(starting(root)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        };
        if container() == Some(("running".into(), label(&args))) {
            return done();
        }
        names::put(&starting(root), "", None)?;
        remove()?;
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        docker(&args, 120)?;
        done()
    }

    /// Was its container made by another version, or for another address, or was that cut? One
    /// that somebody stopped or took away is left so.
    pub fn is_old(&self, root: &Path) -> bool {
        let old = |(status, l): (String, String)| {
            matches!(status.as_str(), "running" | "restarting") && l != label(&self.container(root))
        };
        starting(root).exists() || container().is_some_and(old)
    }
}

fn label(args: &[String]) -> String {
    let label = args.iter().find_map(|a| a.strip_prefix("odiseus.config="));
    label.unwrap_or_default().to_owned()
}

fn docker(args: &[&str], seconds: u64) -> Result<String, String> {
    let o = system::run("docker", args, None, Duration::from_secs(seconds));
    let o = o.map_err(|e| e.to_string())?;
    match o.ok() {
        true => Ok(o.stdout),
        false => Err(format!("docker {}: {}", args[0], o.stderr.trim())),
    }
}

/// How it is for Docker, such as `running`, and with which settings it was made.
fn container() -> Option<(String, String)> {
    let format = "{{.State.Status}} {{index .Config.Labels \"odiseus.config\"}}";
    let args = ["inspect", "--type", "container", "-f", format, CONTAINER];
    let out = docker(&args, 15).ok()?;
    let (status, label) = out.trim().split_once(' ')?;
    Some((status.to_owned(), label.to_owned()))
}

/// The image, before anything that is working is touched.
pub fn fetch() -> Result<(), String> {
    if docker(&["image", "inspect", IMAGE], 30).is_ok() {
        return Ok(());
    }
    docker(&["pull", "-q", IMAGE], 900).map(|_| ())
}

fn remove() -> Result<(), String> {
    let out = docker(&["rm", "-f", CONTAINER], 60);
    match out {
        // Older versions of Docker fail when it is not there.
        Err(e) if !e.contains("No such container") => Err(e),
        _ => Ok(()),
    }
}

/// Signs the server out and forgets who it was. It says if Tailscale may still have it.
pub fn end(root: &Path) -> Result<bool, String> {
    let known = fs::read_dir(identity(root)).is_ok_and(|mut d| d.next().is_some());
    let told = docker(&["exec", CONTAINER, "tailscale", "logout"], 30).is_ok();
    remove()?;
    match fs::remove_dir_all(folder(root)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(known && !told),
    }
}

pub fn make_network() -> Result<(), String> {
    match docker(&["network", "create", "--subnet", SUBNET, NETWORK], 60) {
        Err(e) if !e.contains("already exists") => Err(e),
        _ => Ok(()),
    }
}

/// Did somebody take Caddy out of the network? It would not start again: it finds no door.
pub fn is_out(caddy: &str) -> bool {
    let format = "{{range $name, $_ := .NetworkSettings.Networks}}{{$name}} {{end}}";
    docker(&["inspect", "--type", "container", "-f", format, caddy], 15)
        .is_ok_and(|all| !all.split_whitespace().any(|n| n == NETWORK))
}

/// Takes Caddy into the network, with the name of its door.
pub fn let_in(caddy: &str) -> Result<(), String> {
    make_network()?;
    let args = ["network", "connect", "--alias", DOOR, NETWORK, caddy];
    match docker(&args, 60) {
        Err(e) if !e.contains("already exists") => Err(e),
        _ => Ok(()),
    }
}

/// Once Caddy is out of it.
pub fn remove_network() {
    let _ = docker(&["network", "rm", NETWORK], 30);
}

/// How the tunnel is, as far as this server knows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "stage", rename_all = "lowercase")]
pub enum Seen {
    /// The container does not run, or does not answer yet.
    Stopped,
    /// Nobody has signed in with it, or not any more. The link comes some seconds later.
    SignIn { link: Option<String> },
    /// Signed in, without connection.
    Offline { account: String },
    /// The user has to approve it on the website.
    Approve { account: String, needs: Needs },
    Ready {
        account: String,
        /// Days until its key ends. None: it does not.
        expires: Option<i64>,
    },
}

/// What is not approved yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Needs {
    Server,
    Address,
}

/// Asks the container. It takes a moment.
pub fn look() -> Seen {
    look_at(status().as_ref())
}

/// All that Tailscale says of its network.
pub fn status() -> Option<Value> {
    let args = ["exec", CONTAINER, "tailscale", "status", "--json"];
    serde_json::from_str(&docker(&args, 10).ok()?).ok()
}

pub fn look_at(said: Option<&Value>) -> Seen {
    match said {
        Some(v) => seen(v, names::now() as i64),
        // The program is there before what it asks to.
        None if container().is_some_and(|(status, _)| status == "running") => {
            Seen::SignIn { link: None }
        }
        None => Seen::Stopped,
    }
}

/// The link to sign in may have got old. Starting again gives another one, some seconds later.
/// It only does something while the tunnel itself says that nobody has signed in: one that does
/// not answer may be in use. False: it did nothing.
pub fn another_link() -> Result<bool, String> {
    match status().map(|v| seen(&v, 0)) {
        Some(Seen::SignIn { .. }) => docker(&["restart", "-t", "2", CONTAINER], 60).map(|_| true),
        _ => Ok(false),
    }
}

/// Does the tunnel get to who gives the link? Asked in its container: the service of the panel
/// does not go out to the internet. None: it cannot be asked.
pub fn reaches(control: &str) -> Option<bool> {
    let (host, port) = place(control);
    let try_it = format!("timeout 5 nc -z -w 3 {host} {port} 2>/dev/null && echo yes || echo no");
    let said = docker(&["exec", CONTAINER, "sh", "-c", &try_it], 10).ok()?;
    match said.trim() {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}

/// The name and the port of an address of the web. Only what a shell takes as it is.
fn place(address: &str) -> (String, u16) {
    let (usual, rest) = match address.split_once("://") {
        Some(("http", rest)) => (80, rest),
        Some((_, rest)) => (443, rest),
        None => (443, address),
    };
    let rest = rest.split('/').next().unwrap_or_default();
    let (host, port) = rest.split_once(':').unwrap_or((rest, ""));
    let plain = |c: &char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-');
    let host = host.chars().filter(plain).collect();
    (host, port.parse().unwrap_or(usual))
}

fn seen(status: &Value, now: i64) -> Seen {
    let me = &status["Self"];
    let user = status["User"].get(me["UserID"].to_string());
    let account = user.and_then(|u| u["LoginName"].as_str());
    let account = account.unwrap_or_default().to_owned();
    let approved = me["PrimaryRoutes"]
        .as_array()
        .is_some_and(|r| !r.is_empty());
    match status["BackendState"].as_str().unwrap_or_default() {
        // It knows who it is, but it started without internet.
        "NoState" if status["HaveNodeKey"] == true => Seen::Offline { account },
        "NeedsLogin" | "NoState" => {
            let link = status["AuthURL"].as_str();
            let link = link.filter(|l| l.starts_with("https://") || l.starts_with("http://"));
            Seen::SignIn {
                link: link.map(str::to_owned),
            }
        }
        "NeedsMachineAuth" => Seen::Approve {
            account,
            needs: Needs::Server,
        },
        "Running" if me["Online"] != true => Seen::Offline { account },
        "Running" if !approved => Seen::Approve {
            account,
            needs: Needs::Address,
        },
        "Running" => Seen::Ready {
            account,
            // One that is not understood ends now: better than to say that it never does.
            expires: me["KeyExpiry"]
                .as_str()
                .map(|end| seconds(end).unwrap_or(now))
                // A date without a value is the year 1.
                .filter(|end| *end > 0)
                .map(|end| (end - now).div_euclid(86400)),
        },
        _ => Seen::Offline { account },
    }
}

/// Unix seconds of `2027-06-20T10:00:00Z`.
pub fn seconds(date: &str) -> Option<i64> {
    let part = |a: usize, z: usize| date.get(a..z)?.parse::<i64>().ok();
    let (y, m, d) = (part(0, 4)?, part(5, 7)?, part(8, 10)?);
    // Days from the first of March of the year 0: February is the last month so.
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let days = 365 * y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400);
    let days = days + (153 * m + 2) / 5 + d - 1 - 719_468;
    Some(days * 86400 + part(11, 13)? * 3600 + part(14, 16)? * 60 + part(17, 19)?)
}

/// What doctor says of it, with the remedy.
pub fn trouble(seen: &Seen) -> Option<(String, String)> {
    let away = "the access from outside home";
    let again = "sudo odiseus outside on";
    let (fact, remedy) = match seen {
        Seen::Ready { expires, .. } => match expires {
            Some(days) if *days < SOON => (
                format!("{away} ends in {} days", (*days).max(0)),
                format!(
                    "choose \"Disable key expiry\" in the menu of `odiseus`, or sign in again: {SITE}"
                ),
            ),
            _ => return None,
        },
        Seen::Stopped => (format!("{away} is stopped"), format!("run: {again}")),
        Seen::SignIn { .. } => (
            format!("{away} is not signed in to Tailscale"),
            format!("run `{again}` and open its link, or do it in the panel"),
        ),
        Seen::Offline { .. } => (
            format!("{away} is not connected"),
            "check that this server has internet; it connects again by itself".into(),
        ),
        Seen::Approve { .. } => (
            format!("{away} waits for you to approve the address of this server"),
            format!(
                "find `odiseus` at {SITE}. If it asks to approve the server itself, do that first. Then choose it in the list, press \"Review\" in \"Subnets\", mark the address and save"
            ),
        ),
    };
    Some((fact, remedy))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tunnel() -> Tunnel {
        Tunnel {
            address: [192, 168, 1, 10].into(),
            control: "https://control.example".into(),
        }
    }

    /// As version 1.106 answers, without what is not read.
    fn running(online: bool, routes: Value, expiry: Option<&str>) -> Value {
        let mut v = json!({
            "BackendState": "Running", "AuthURL": "",
            "Self": {"UserID": 4_503_599_627_i64, "Online": online, "PrimaryRoutes": routes},
            "User": {"4503599627": {"LoginName": "ana@example.com"}},
            "Health": ["Subnet routing is enabled, but IP forwarding is disabled."]
        });
        if let Some(e) = expiry {
            v["Self"]["KeyExpiry"] = json!(e);
        }
        v
    }

    #[test]
    fn says_how_it_is() {
        let now = 1_800_000_000; // 2027-01-15T08:00:00Z
        let account = "ana@example.com".to_owned();
        let route = json!(["192.168.1.10/32"]);
        let signed_out = |link: &str| json!({"BackendState": "NeedsLogin", "AuthURL": link});
        let cases = [
            (signed_out(""), Seen::SignIn { link: None }, true),
            (
                signed_out("javascript:alert(1)"),
                Seen::SignIn { link: None },
                true,
            ),
            (
                signed_out("https://login.example/a/1"),
                Seen::SignIn {
                    link: Some("https://login.example/a/1".into()),
                },
                true,
            ),
            (
                json!({"BackendState": "NeedsMachineAuth"}),
                Seen::Approve {
                    account: String::new(),
                    needs: Needs::Server,
                },
                true,
            ),
            (
                json!({"BackendState": "NoState", "HaveNodeKey": true, "Self": {"UserID": 0}}),
                Seen::Offline {
                    account: String::new(),
                },
                true,
            ),
            (
                running(false, route.clone(), None),
                Seen::Offline {
                    account: account.clone(),
                },
                true,
            ),
            (
                running(true, Value::Null, None),
                Seen::Approve {
                    account: account.clone(),
                    needs: Needs::Address,
                },
                true,
            ),
            (
                running(true, route.clone(), None),
                Seen::Ready {
                    account: account.clone(),
                    expires: None,
                },
                false,
            ),
            (
                running(true, route.clone(), Some("2027-07-14T08:00:00Z")),
                Seen::Ready {
                    account: account.clone(),
                    expires: Some(180),
                },
                false,
            ),
            (
                running(true, route.clone(), Some("0001-01-01T00:00:00Z")),
                Seen::Ready {
                    account: account.clone(),
                    expires: None,
                },
                false,
            ),
            (
                running(true, route.clone(), Some("soon")),
                Seen::Ready {
                    account: account.clone(),
                    expires: Some(0),
                },
                true,
            ),
            (
                running(true, route, Some("2027-02-13T07:59:59Z")),
                Seen::Ready {
                    account,
                    expires: Some(28),
                },
                true,
            ),
        ];
        for (status, wanted, bad) in cases {
            let got = seen(&status, now);
            assert_eq!(got, wanted);
            assert_eq!(trouble(&got).is_some(), bad, "{got:?}");
        }
        assert!(trouble(&Seen::Stopped).is_some());
    }

    #[test]
    fn knows_where_one_signs_in() {
        for (address, host, port) in [
            ("https://control.example", "control.example", 443),
            ("http://172.17.0.1:18080/a", "172.17.0.1", 18080),
            ("http://lab", "lab", 80),
            ("https://a.example;reboot $(x)", "a.examplerebootx", 443),
        ] {
            assert_eq!(place(address), (host.to_owned(), port));
        }
    }

    #[test]
    fn dates_are_seconds() {
        for (date, wanted) in [
            ("1970-01-01T00:00:00Z", 0),
            ("2027-01-15T08:00:00Z", 1_800_000_000),
            ("2024-02-29T23:59:59.5Z", 1_709_251_199),
        ] {
            assert_eq!(seconds(date), Some(wanted), "{date}");
        }
        assert_eq!(seconds("soon"), None);
    }

    #[test]
    fn its_container_has_little() {
        let args = tunnel().container(Path::new("/srv/odiseus"));
        let docker = args.split(|a| a == IMAGE).next().unwrap();
        let line = docker.join(" ");
        for wanted in [
            "--read-only",
            "--cap-drop ALL",
            "net.ipv4.ip_forward=0",
            "no-new-privileges:true",
            "--network odiseus_tunnel",
            "ADDRESS=192.168.1.10",
            "/srv/odiseus/cache/tunnel/identity:/var/lib/tailscale",
        ] {
            assert!(line.contains(wanted), "{wanted}");
        }
        for never in [" -p ", "--publish", "--privileged", "docker.sock"] {
            assert!(!line.contains(never), "{never}");
        }
        assert!(IMAGE.contains("@sha256:") && args.iter().any(|a| a == IMAGE));
        // Another address or version is another container.
        let mut moved = tunnel();
        moved.address = [192, 168, 1, 11].into();
        let other = moved.container(Path::new("/srv/odiseus"));
        assert_ne!(label(&args), label(&other));
        assert_eq!(label(&args).len(), 16);
    }

    #[test]
    fn it_is_remembered_in_a_private_folder_apart() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        assert_eq!(read(d.path()), Ok(None));
        save(d.path(), &tunnel()).unwrap();
        save(d.path(), &tunnel()).unwrap();
        assert_eq!(read(d.path()), Ok(Some(tunnel())));
        for private in [folder(d.path()), identity(d.path())] {
            let mode = fs::metadata(private).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
        assert!(!starting(d.path()).exists());
        fs::write(file(d.path()), "{").unwrap();
        assert!(read(d.path()).is_err());
    }
}
