//! Protected downloads (spec: protected-downloads): the file a VPN company gives, what was chosen
//! for the downloads, and the container that gives the downloads their network.
//!
//! The downloads have no network of their own while they are not open: they share that of one
//! container, `vpn`, whose firewall only lets out what goes inside the VPN, or nothing.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};

use base64::Engine as _;
use serde::{Deserialize, Serialize};

/// The service and container in which the downloads are, when they are not open.
pub const SERVICE: &str = "vpn";

/// Gluetun (MIT), pinned (R15).
pub const IMAGE: &str = "qmcgaw/gluetun:v3.41.4@sha256:b395fc6795b153dbbbee49e30a44b3684dc111e924d4ccdf0b48d9c42a40a3f6";

/// The file with the choice, in the folder of state. It has no secret in it.
pub const FILE: &str = "downloads.json";
/// The names of the secrets.
pub const PRIVATE_KEY: &str = "downloads.private_key";
pub const SHARED_KEY: &str = "downloads.preshared_key";
/// The file that Gluetun reads, made from the choice and the secrets, among them.
pub const CONF: &str = "downloads.conf";

/// More firewall rules for Gluetun, made from the choice.
pub const RULES: &str = "downloads.rules";

/// A WireGuard file is a few hundred bytes.
const LARGEST: usize = 8 * 1024;

/// Why a file is not used. Nothing of the file is in it: it could be a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Not the file of a WireGuard connection.
    NotOne,
    /// It asks to run something.
    Orders,
    /// Something is missing or cut: the name of what.
    Incomplete(&'static str),
    /// Something is not what it should be: the name of what.
    Wrong(&'static str),
    /// More than one server.
    ManyServers,
    /// Only IPv6, which the downloads do not use.
    NoIpv4,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::NotOne => write!(f, "this is not a WireGuard file"),
            Refused::Orders => write!(
                f,
                "this file asks to run orders on the server, so it is not used"
            ),
            Refused::Incomplete(what) => write!(f, "the file is not complete: it has no {what}"),
            Refused::Wrong(what) => write!(f, "the file is damaged: its {what} is not right"),
            Refused::ManyServers => write!(f, "the file has more than one server"),
            Refused::NoIpv4 => write!(f, "the file has no IPv4 address"),
        }
    }
}

/// What is needed of the file, and nothing else (R8). It has no `Debug`: it holds keys.
pub struct Wireguard {
    pub private_key: String,
    pub shared_key: Option<String>,
    pub public_key: String,
    /// The IPv4 addresses of this end, such as `10.2.0.2/32`.
    pub addresses: Vec<String>,
    /// The server, by name or address.
    pub host: String,
    pub port: u16,
}

/// Reads and checks a WireGuard file (R8, R6).
pub fn read(text: &str) -> Result<Wireguard, Refused> {
    if text.len() > LARGEST {
        return Err(Refused::NotOne);
    }
    #[derive(PartialEq)]
    enum Part {
        None,
        Interface,
        Peer,
    }
    let mut part = Part::None;
    let (mut interfaces, mut peers) = (0, 0);
    let (mut private_key, mut shared_key, mut public_key) = (None, None, None);
    let (mut address, mut endpoint) = (None, None);
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        match line.to_ascii_lowercase().as_str() {
            "[interface]" => {
                part = Part::Interface;
                interfaces += 1;
                continue;
            }
            "[peer]" => {
                part = Part::Peer;
                peers += 1;
                if peers > 1 {
                    return Err(Refused::ManyServers);
                }
                continue;
            }
            _ => {}
        }
        let (key, value) = line.split_once('=').ok_or(Refused::NotOne)?;
        let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
        // What `wg-quick` would run.
        if matches!(
            key.as_str(),
            "preup" | "postup" | "predown" | "postdown" | "saveconfig"
        ) {
            return Err(Refused::Orders);
        }
        let slot = match (&part, key.as_str()) {
            (Part::Interface, "privatekey") => &mut private_key,
            (Part::Interface, "address") => &mut address,
            (Part::Peer, "publickey") => &mut public_key,
            (Part::Peer, "presharedkey") => &mut shared_key,
            (Part::Peer, "endpoint") => &mut endpoint,
            // Odiseus sets these by itself.
            (Part::Interface, "dns" | "mtu" | "listenport" | "table" | "fwmark") => continue,
            (Part::Peer, "allowedips" | "persistentkeepalive") => continue,
            _ => return Err(Refused::NotOne),
        };
        // `Address` can be in several lines.
        match (slot, key.as_str()) {
            (slot @ None, _) => *slot = Some(value.to_owned()),
            (Some(before), "address") => {
                before.push(',');
                before.push_str(value);
            }
            _ => return Err(Refused::NotOne),
        }
    }
    if interfaces == 0 {
        return Err(Refused::NotOne);
    }
    if interfaces > 1 {
        return Err(Refused::NotOne);
    }
    let private_key = key(private_key, "PrivateKey")?;
    let public_key = key(public_key, "PublicKey")?;
    let shared_key = match shared_key {
        Some(k) => Some(key(Some(k), "PresharedKey")?),
        None => None,
    };
    let addresses = ipv4_addresses(&address.ok_or(Refused::Incomplete("Address"))?)?;
    let endpoint = endpoint.ok_or(Refused::Incomplete("Endpoint"))?;
    let (host, port) = endpoint
        .rsplit_once(':')
        .ok_or(Refused::Wrong("Endpoint"))?;
    let port: u16 = port.parse().map_err(|_| Refused::Wrong("Endpoint"))?;
    if host.starts_with('[') {
        return Err(Refused::NoIpv4);
    }
    let name = !host.is_empty()
        && host.len() <= 253
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    if !name || port == 0 {
        return Err(Refused::Wrong("Endpoint"));
    }
    Ok(Wireguard {
        private_key,
        shared_key,
        public_key,
        addresses,
        host: host.to_owned(),
        port,
    })
}

/// A key is 32 bytes in base64.
fn key(value: Option<String>, what: &'static str) -> Result<String, Refused> {
    let value = value.ok_or(Refused::Incomplete(what))?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(&value);
    match bytes {
        Ok(b) if b.len() == 32 => Ok(value),
        _ => Err(Refused::Wrong(what)),
    }
}

fn ipv4_addresses(list: &str) -> Result<Vec<String>, Refused> {
    let mut four = Vec::new();
    for one in list.split(',').map(str::trim).filter(|a| !a.is_empty()) {
        let (ip, bits) = one.split_once('/').unwrap_or((one, ""));
        let ip: IpAddr = ip.parse().map_err(|_| Refused::Wrong("Address"))?;
        let most = if ip.is_ipv4() { 32 } else { 128 };
        let bits: u8 = match bits {
            "" => most,
            b => b.parse().map_err(|_| Refused::Wrong("Address"))?,
        };
        if bits > most {
            return Err(Refused::Wrong("Address"));
        }
        if ip.is_ipv4() {
            four.push(format!("{ip}/{bits}"));
        }
    }
    if four.is_empty() {
        return Err(Refused::NoIpv4);
    }
    Ok(four)
}

/// The IPv4 address of the server of the VPN. It is asked from the home: it is the only name
/// that has to be.
pub fn address_of(host: &str, port: u16) -> Result<Ipv4Addr, String> {
    let all = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("the server of the VPN, {host}, was not found: {e}"))?;
    all.filter_map(|a| match a {
        SocketAddr::V4(a) => Some(*a.ip()),
        SocketAddr::V6(_) => None,
    })
    .find(|ip| !ip.is_loopback() && !ip.is_unspecified())
    .ok_or_else(|| format!("the server of the VPN, {host}, has no IPv4 address"))
}

/// Who the VPN is from. It says how a port is opened (R10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Company {
    Proton,
    Airvpn,
    Mullvad,
    Other,
}

/// What of a VPN is not secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vpn {
    pub company: Company,
    pub public_key: String,
    pub addresses: Vec<String>,
    pub host: String,
    /// The address of `host` when it was last looked up.
    pub ip: Ipv4Addr,
    pub port: u16,
    /// Changes with anything in the file that Gluetun reads, so its container is made again.
    pub stamp: u64,
    /// A port that was opened on the page of the company (AirVPN).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_port: Option<u16>,
}

/// What was chosen for the downloads.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "lowercase")]
pub enum Choice {
    /// Nobody has answered, on a server that already downloaded: nothing is cut (R3).
    #[default]
    Unasked,
    /// Nothing is downloaded until one chooses (R1, R14).
    Held,
    /// Without protection, because the user said so (R2).
    Open,
    Vpn(Vpn),
}

impl Choice {
    /// Reads the choice. A file that cannot be understood is an error, never "open".
    pub fn read(state: &Path) -> Result<Choice, String> {
        let file = state.join(FILE);
        match std::fs::read_to_string(&file) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Choice::Unasked),
            Err(e) => Err(format!("{}: {e}", file.display())),
        }
    }

    pub fn save(&self, state: &Path) -> Result<(), String> {
        write_json(&state.join(FILE), self)
    }

    pub fn gate(&self) -> Gate {
        match self {
            Choice::Unasked | Choice::Open => Gate::Open,
            Choice::Held => Gate::Held,
            Choice::Vpn(v) => Gate::Vpn {
                forwards: v.company == Company::Proton,
                open_port: v.open_port,
                stamp: v.stamp,
            },
        }
    }
}

/// What the downloads are behind, as far as `compose.yaml` cares.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Gate {
    /// The network of the other apps, as always.
    #[default]
    Open,
    /// A firewall that lets nothing out.
    Held,
    Vpn {
        /// The company tells which port it opened, and Gluetun asks for it.
        forwards: bool,
        open_port: Option<u16>,
        stamp: u64,
    },
}

/// The file that Gluetun reads. It holds the keys.
pub fn conf(vpn: &Vpn, private_key: &str, shared_key: Option<&str>) -> String {
    let shared = shared_key.map_or(String::new(), |k| format!("PresharedKey = {k}\n"));
    format!(
        "[Interface]\nPrivateKey = {private_key}\nAddress = {}\n\n[Peer]\nPublicKey = {}\n{shared}Endpoint = {}:{}\n",
        vpn.addresses.join(","),
        vpn.public_key,
        vpn.ip,
        vpn.port
    )
}

/// What carries the address of the VPN goes out by the VPN or not at all. Gluetun lets what is
/// already open go out by any way, and while it connects again the route to the VPN is not there
/// for a moment.
pub fn rules(vpn: &Vpn) -> String {
    // The address alone: a wider prefix of the file could cover the network of the apps.
    let drop = |a: &String| {
        let one = a.split('/').next().unwrap_or(a);
        format!("iptables -I OUTPUT ! -o tun0 -s {one}/32 -j DROP\n")
    };
    vpn.addresses.iter().map(drop).collect()
}

/// A number that changes with the text of the file of Gluetun. The keys in it are too long to be
/// found from it.
pub fn stamp(conf: &str) -> u64 {
    use sha2::Digest as _;
    let digest = sha2::Sha256::digest(conf.as_bytes());
    u64::from_be_bytes(digest[..8].try_into().expect("32 bytes"))
}

/// Writes one of the files of state at once.
pub fn write_json<T: Serialize>(file: &Path, what: &T) -> Result<(), String> {
    use std::io::Write as _;
    let said = |e: std::io::Error| format!("{}: {e}", file.display());
    let folder = file.parent().ok_or("a file without a folder")?;
    let mut tmp = tempfile::NamedTempFile::new_in(folder).map_err(said)?;
    let text = serde_json::to_string(what).map_err(|e| e.to_string())?;
    tmp.write_all(text.as_bytes()).map_err(said)?;
    tmp.as_file().sync_all().map_err(said)?;
    tmp.persist(file).map_err(|e| said(e.error))?;
    Ok(())
}

/// The firewall of a server that waits: the way out goes away, and what is left is dropped.
const HOLD: &str = "trap 'exit 0' TERM; ip route del default; \
iptables -P OUTPUT DROP && iptables -A OUTPUT -o lo -j ACCEPT && \
iptables -A OUTPUT -m conntrack --ctstate ESTABLISHED,RELATED -j ACCEPT || exit 1; \
ip -6 route del default 2>/dev/null; ip6tables -P OUTPUT DROP 2>/dev/null; sleep 2147483647 & wait";

/// The `vpn` service of `compose.yaml`, without its label. `alias`: the name by which the other
/// apps reach the downloads. `conf`: the file of [`conf`].
pub fn block(gate: Gate, alias: &str, secrets: &Path, tz: &str) -> Option<String> {
    let (forwards, open_port, stamp, held) = match gate {
        Gate::Open => return None,
        Gate::Held => (false, None, 0, true),
        Gate::Vpn {
            forwards,
            open_port,
            stamp,
        } => (forwards, open_port, stamp, false),
    };
    let q = |s: &str| serde_json::Value::from(s).to_string();
    let mut y = String::new();
    y.push_str(&format!(
        "    container_name: {}\n",
        q(&crate::compose::container(SERVICE))
    ));
    y.push_str(&format!("    image: {}\n", q(IMAGE)));
    y.push_str("    restart: unless-stopped\n");
    y.push_str(&format!(
        "    networks:\n      apps: {{aliases: [{}]}}\n",
        q(alias)
    ));
    // Names are not asked through the home: what Docker does not know goes to Gluetun.
    y.push_str("    dns: [\"127.0.0.1\"]\n");
    y.push_str("    security_opt: [\"no-new-privileges:true\"]\n");
    // Its own network is all it can manage, and only Odiseus asks for this (R16).
    y.push_str("    cap_drop: [\"ALL\"]\n    cap_add: [\"NET_ADMIN\"]\n");
    if held {
        y.push_str("    entrypoint: [\"/bin/sh\", \"-c\"]\n");
        y.push_str(&format!("    command: [{}]\n", q(HOLD)));
        y.push_str("    healthcheck: {disable: true}\n");
        return Some(y);
    }
    y.push_str("    devices: [\"/dev/net/tun:/dev/net/tun\"]\n");
    y.push_str("    environment:\n");
    let mut env = vec![
        ("TZ", tz.to_owned()),
        ("VPN_SERVICE_PROVIDER", "custom".into()),
        ("VPN_TYPE", "wireguard".into()),
        ("WIREGUARD_ALLOWED_IPS", "0.0.0.0/0".into()),
        // What it writes about its settings has pieces of the key.
        ("LOG_LEVEL", "warn".into()),
        // Only for who is inside.
        ("HTTP_CONTROL_SERVER_ADDRESS", "127.0.0.1:8000".into()),
        ("VERSION_INFORMATION", "off".into()),
        ("BLOCK_MALICIOUS", "off".into()),
        // As it is: it has no capability to give its files to another user, and without that it
        // gives up the port.
        ("PUID", "0".into()),
        ("PGID", "0".into()),
        ("ODISEUS_CHOICE", format!("{stamp:016x}")),
    ];
    if forwards {
        env.push(("VPN_PORT_FORWARDING", "on".into()));
        env.push(("VPN_PORT_FORWARDING_PROVIDER", "protonvpn".into()));
    }
    if let Some(port) = open_port {
        env.push(("FIREWALL_VPN_INPUT_PORTS", port.to_string()));
    }
    for (name, value) in env {
        y.push_str(&format!("      {name}: {}\n", q(&value)));
    }
    y.push_str("    volumes:\n");
    for (file, to) in [
        (CONF, "/gluetun/wireguard/wg0.conf"),
        (RULES, "/iptables/post-rules.txt"),
    ] {
        // A missing one is an error, not a folder that Docker makes in its place.
        y.push_str(&format!(
            "      - {{type: bind, source: {}, target: {}, read_only: true, bind: {{create_host_path: false}}}}\n",
            q(&secrets.join(file).to_string_lossy()),
            q(to)
        ));
    }
    Some(y)
}

/// What the downloads run before their own start. It does not start them until the firewall is
/// there (R12). If the VPN's container starts again, the downloads are left without any network
/// until they are started again too: nothing leaks meanwhile.
pub fn wait_for(gate: Gate) -> Option<String> {
    let not_yet = match gate {
        Gate::Open => return None,
        // The way out is still there.
        Gate::Held => "grep -q '^eth0[[:blank:]]00000000[[:blank:]]' /proc/net/route",
        // Gluetun makes it after its firewall.
        Gate::Vpn { .. } => "! [ -e /sys/class/net/tun0 ]",
    };
    // The networks of Odiseus have no IPv6. If somebody gives them a way out by it, the downloads
    // wait: the firewall of IPv6 cannot be seen from here.
    let six = r"grep -q '^0\{32\} 00 .*eth0' /proc/net/ipv6_route";
    // While it waits it must still end when asked to.
    Some(format!(
        "trap 'exit 0' TERM; while {not_yet} || {six} || ! [ -e /sys/class/net/eth0 ]; do sleep 1 & wait; done; exec /init"
    ))
}

/// Do the settings of Docker Compose, with the user's override, still keep the downloads in?
/// `config` is `docker compose config --format json`; `downloads` is the name of their service.
pub fn check_effective(config: &str, gate: Gate, downloads: &str) -> Result<(), String> {
    let Some(wait) = wait_for(gate) else {
        return Ok(());
    };
    let config: serde_json::Value = serde_json::from_str(config)
        .map_err(|e| format!("Docker Compose did not say its settings: {e}"))?;
    let changed = |what: &str| {
        Err(format!(
            "compose.override.yaml changes {what}, which keeps the downloads protected. Take that out first"
        ))
    };
    let qbit = &config["services"][downloads];
    if qbit["network_mode"] != format!("service:{SERVICE}") {
        return changed("the network of the downloads");
    }
    if qbit["entrypoint"] != serde_json::json!(["/bin/sh", "-c"])
        || qbit["command"] != serde_json::json!([wait])
    {
        return changed("how the downloads start");
    }
    let vpn = &config["services"][SERVICE];
    let held = matches!(gate, Gate::Held);
    if !vpn["network_mode"].is_null()
        || vpn["image"] != IMAGE
        || (held
            && (vpn["entrypoint"] != serde_json::json!(["/bin/sh", "-c"])
                || vpn["command"] != serde_json::json!([HOLD])))
        || (!held && !(vpn["entrypoint"].is_null() && vpn["command"].is_null()))
    {
        return changed("the VPN of the downloads");
    }
    Ok(())
}

/// Where the file for Gluetun is.
pub fn conf_path(secrets: &Path) -> PathBuf {
    secrets.join(CONF)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=";
    const PEER: &str = "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=";

    fn file() -> String {
        format!(
            "# Key for server\n[Interface]\nPrivateKey = {KEY}\nAddress = 10.2.0.2/32, fd00::2/128\nDNS = 10.2.0.1\n\n[Peer]\n# NL\nPublicKey = {PEER}\nAllowedIPs = 0.0.0.0/0\nEndpoint = 198.51.100.7:51820\n"
        )
    }

    #[test]
    fn a_good_file_gives_only_what_is_needed() {
        let w = read(&file()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(w.private_key, KEY);
        assert_eq!(w.public_key, PEER);
        assert_eq!(w.shared_key, None);
        assert_eq!(w.addresses, ["10.2.0.2/32"]);
        assert_eq!((w.host.as_str(), w.port), ("198.51.100.7", 51820));
        // As Windows saves it, with a name for the server.
        let other = file()
            .replace("198.51.100.7", "europe3.vpn.example.org")
            .replace('\n', "\r\n");
        let w = read(&format!("\u{feff}{other}")).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(w.host, "europe3.vpn.example.org");
    }

    fn refused(text: &str) -> Refused {
        match read(text) {
            Err(e) => e,
            Ok(_) => panic!("accepted: {text}"),
        }
    }

    #[test]
    fn orders_inside_are_refused() {
        for order in ["PostUp", "PreUp", "PostDown", "preDown", "SaveConfig"] {
            let bad = file().replace("DNS = 10.2.0.1", &format!("{order} = rm -rf /"));
            assert_eq!(refused(&bad), Refused::Orders, "{order}");
        }
        let unknown = file().replace("DNS = 10.2.0.1", "Script = x");
        assert_eq!(refused(&unknown), Refused::NotOne);
    }

    #[test]
    fn a_file_cut_in_half_is_refused() {
        let whole = file();
        for cut in 0..whole.len() - 8 {
            if whole.is_char_boundary(cut) {
                let half = &whole[..cut];
                // Without the last digits of the port it is still a file.
                if !half.contains("198.51.100.7:") {
                    assert!(read(half).is_err(), "{half}");
                }
            }
        }
        assert_eq!(refused(""), Refused::NotOne);
        assert_eq!(refused("hello"), Refused::NotOne);
    }

    #[test]
    fn what_is_wrong_is_said_without_showing_it() {
        let bad = file().replace(KEY, "c2hvcnQ=");
        let said = refused(&bad).to_string();
        assert!(said.contains("PrivateKey"), "{said}");
        assert!(!said.contains("c2hvcnQ"), "{said}");
        let six = file().replace("10.2.0.2/32, ", "");
        assert_eq!(refused(&six), Refused::NoIpv4);
        let two = format!("{}[Peer]\nPublicKey = {PEER}\n", file());
        assert_eq!(refused(&two), Refused::ManyServers);
    }

    #[test]
    fn the_file_for_gluetun_has_the_address_that_was_looked_up() {
        let w = read(&file()).unwrap_or_else(|e| panic!("{e}"));
        let vpn = Vpn {
            company: Company::Proton,
            public_key: w.public_key.clone(),
            addresses: w.addresses.clone(),
            host: "a.example.org".into(),
            ip: Ipv4Addr::new(203, 0, 113, 9),
            port: w.port,
            stamp: 1,
            open_port: None,
        };
        let text = conf(&vpn, &w.private_key, None);
        let again = read(&text).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(again.host, "203.0.113.9");
        let json = serde_json::to_string(&Choice::Vpn(vpn.clone())).unwrap();
        assert!(!json.contains(KEY), "no key in the state");
        assert_eq!(
            serde_json::from_str::<Choice>(&json).unwrap(),
            Choice::Vpn(vpn)
        );
    }

    #[test]
    fn an_override_that_takes_the_downloads_out_is_refused() {
        let gate = Gate::Vpn {
            forwards: false,
            stamp: 1,
            open_port: None,
        };
        let good = serde_json::json!({"services": {
            "qbittorrent": {
                "network_mode": "service:vpn",
                "entrypoint": ["/bin/sh", "-c"],
                "command": [wait_for(gate).unwrap()],
            },
            "vpn": {"image": IMAGE, "entrypoint": null, "command": null},
        }});
        let check = |v: &serde_json::Value| check_effective(&v.to_string(), gate, "qbittorrent");
        assert_eq!(check(&good), Ok(()));
        for (service, key, value) in [
            ("qbittorrent", "network_mode", serde_json::json!("host")),
            ("qbittorrent", "network_mode", serde_json::Value::Null),
            ("qbittorrent", "command", serde_json::json!(["exec /init"])),
            ("vpn", "network_mode", serde_json::json!("host")),
            ("vpn", "entrypoint", serde_json::json!(["sh"])),
            ("vpn", "image", serde_json::json!("other")),
        ] {
            let mut bad = good.clone();
            bad["services"][service][key] = value;
            assert!(check(&bad).is_err(), "{service} {key}");
        }
        // Open downloads are the user's to set.
        assert_eq!(check_effective("", Gate::Open, "qbittorrent"), Ok(()));
    }

    #[test]
    fn the_address_of_the_vpn_only_goes_by_the_vpn() {
        let w = read(&file()).unwrap_or_else(|e| panic!("{e}"));
        let vpn = Vpn {
            company: Company::Other,
            public_key: w.public_key,
            addresses: w.addresses,
            host: w.host,
            ip: Ipv4Addr::new(203, 0, 113, 9),
            port: w.port,
            stamp: 1,
            open_port: None,
        };
        assert_eq!(
            rules(&vpn),
            "iptables -I OUTPUT ! -o tun0 -s 10.2.0.2/32 -j DROP\n"
        );
    }

    #[test]
    fn a_choice_that_cannot_be_read_does_not_open_the_downloads() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Choice::read(dir.path()), Ok(Choice::Unasked));
        std::fs::write(dir.path().join(FILE), "{\"mode\":\"held\"}").unwrap();
        assert_eq!(Choice::read(dir.path()), Ok(Choice::Held));
        std::fs::write(dir.path().join(FILE), "{\"mode\":\"vp").unwrap();
        assert!(Choice::read(dir.path()).is_err());
    }
}
