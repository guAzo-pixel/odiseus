//! Who reaches what Caddy publishes (spec: security-v1, R1 to R5): the networks of the home,
//! and nobody else. The rule is in the `raw` table, which comes before Docker, a firewall of the
//! server and a VPN. The tunnel does not pass through it: it comes by a network of Docker.

use std::fs;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::system;

const CHAIN: &str = "ODISEUS-LAN";

/// Private and link-local networks, the server itself, and the range of a VPN such as Tailscale.
const ALWAYS: [&str; 6] = [
    "127.0.0.0/8",
    "10.0.0.0/8",
    "172.16.0.0/12",
    "192.168.0.0/16",
    "169.254.0.0/16",
    "100.64.0.0/10",
];

/// A smaller prefix would be a large part of the internet.
const WIDEST: u8 = 8;

/// A network that the owner added, such as `203.0.113.0/24`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    address: Ipv4Addr,
    bits: u8,
}

impl Range {
    fn holds(self, other: Range) -> bool {
        let mask = u32::MAX << (32 - u32::from(self.bits));
        other.bits >= self.bits && u32::from(other.address) & mask == u32::from(self.address)
    }
}

impl std::str::FromStr for Range {
    type Err = String;

    /// One address, or one with its prefix. What is beyond the prefix is dropped.
    fn from_str(text: &str) -> Result<Self, String> {
        let bad = || format!("`{text}` is not a network such as 203.0.113.0/24, or one address");
        let (address, bits) = text.split_once('/').unwrap_or((text, "32"));
        let address: Ipv4Addr = address.parse().map_err(|_| bad())?;
        let bits: u8 = bits.parse().ok().filter(|b| *b <= 32).ok_or_else(bad)?;
        if bits < WIDEST {
            return Err(format!(
                "`{text}` is too wide: /{WIDEST} is the widest network that can be allowed"
            ));
        }
        let mask = u32::MAX << (32 - u32::from(bits));
        Ok(Range {
            address: Ipv4Addr::from(u32::from(address) & mask),
            bits,
        })
    }
}

impl std::fmt::Display for Range {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.address, self.bits)
    }
}

fn file(state: &Path) -> PathBuf {
    state.join("networks")
}

/// The networks that the owner added.
pub fn added(state: &Path) -> Result<Vec<Range>, String> {
    let path = file(state);
    let failed = |e: String| format!("{}: {e}", path.display());
    match fs::read_to_string(&path) {
        Ok(text) => text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.trim().parse().map_err(failed))
            .collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(failed(e.to_string())),
    }
}

fn write(state: &Path, all: &[Range]) -> Result<(), String> {
    let text: String = all.iter().map(|r| format!("{r}\n")).collect();
    let path = file(state);
    let failed = |e: std::io::Error| format!("{}: {e}; run as root", path.display());
    let mut new = tempfile::NamedTempFile::new_in(state).map_err(failed)?;
    std::io::Write::write_all(&mut new, text.as_bytes()).map_err(failed)?;
    new.persist(&path).map_err(|e| failed(e.error))?;
    Ok(())
}

pub fn allow(state: &Path, range: Range) -> Result<(), String> {
    let mut all = added(state)?;
    if !all.contains(&range) {
        all.push(range);
    }
    write(state, &all)
}

/// Says if it was there.
pub fn remove(state: &Path, range: Range) -> Result<bool, String> {
    let mut all = added(state)?;
    let before = all.len();
    all.retain(|r| *r != range);
    let was = all.len() != before;
    if was {
        write(state, &all)?;
    }
    Ok(was)
}

/// The networks that the server is directly connected to and that are not in `ALWAYS`: a home
/// may use addresses that look like the internet.
pub fn connected() -> Result<Vec<Range>, String> {
    Ok(beyond_always(&crate::video::own_networks()?))
}

/// Of these, the ones that have to be allowed by name. One as wide as the internet does not count.
fn beyond_always(networks: &[String]) -> Vec<Range> {
    let always: Vec<Range> = ALWAYS.iter().filter_map(|n| n.parse().ok()).collect();
    let mut all: Vec<Range> = Vec::new();
    for net in networks.iter().filter_map(|n| n.parse::<Range>().ok()) {
        if !always.iter().any(|a| a.holds(net)) && !all.contains(&net) {
            all.push(net);
        }
    }
    all
}

/// For `iptables-restore`: the chain is replaced at once, so it is never half written.
fn rules(ports: &[u16], allowed: &[String]) -> String {
    let mut all = format!("*raw\n:{CHAIN} - [0:0]\n-A {CHAIN} -i lo -j RETURN\n");
    for net in allowed {
        all.push_str(&format!("-A {CHAIN} -s {net} -j RETURN\n"));
    }
    for port in ports {
        all.push_str(&format!(
            "-A {CHAIN} -p tcp -m tcp --dport {port} -j DROP\n"
        ));
    }
    all + "COMMIT\n"
}

/// What comes to an address of the server by TCP goes through the chain.
fn jump(how: &str) -> [&str; 14] {
    [
        "-w",
        "10",
        "-t",
        "raw",
        how,
        "PREROUTING",
        "-p",
        "tcp",
        "-m",
        "addrtype",
        "--dst-type",
        "LOCAL",
        "-j",
        CHAIN,
    ]
}

fn iptables(program: &str, args: &[&str], stdin: Option<&str>) -> Result<String, String> {
    let o =
        system::run(program, args, stdin, Duration::from_secs(30)).map_err(|e| e.to_string())?;
    match o.ok() {
        true => Ok(o.stdout),
        false => Err(format!("{program}: {}", o.stderr.trim())),
    }
}

fn allowed(state: &Path) -> Result<Vec<String>, String> {
    let mut all: Vec<String> = ALWAYS.iter().map(|n| (*n).to_owned()).collect();
    all.extend(connected()?.iter().map(Range::to_string));
    for net in added(state)?.iter().map(Range::to_string) {
        if !all.contains(&net) {
            all.push(net);
        }
    }
    Ok(all)
}

/// Lets only those networks reach these ports. Repeating it changes nothing.
pub fn apply(state: &Path, ports: &[u16]) -> Result<(), String> {
    let all = rules(ports, &allowed(state)?);
    iptables("iptables-restore", &["-w", "10", "--noflush"], Some(&all))?;
    match iptables("iptables", &jump("-C"), None) {
        Ok(_) => Ok(()),
        Err(_) => iptables("iptables", &jump("-I"), None).map(drop),
    }
}

/// Is the rule as it has to be: for these ports, and for nobody more or less?
pub fn check(state: &Path, ports: &[u16]) -> Result<(), String> {
    if ports.is_empty() {
        return Ok(());
    }
    iptables("iptables", &jump("-C"), None)?;
    let there = iptables("iptables", &["-w", "10", "-t", "raw", "-S", CHAIN], None)?;
    match same_rules(&there, &rules(ports, &allowed(state)?)) {
        true => Ok(()),
        false => Err("it is not up to date".into()),
    }
}

/// The order of the networks does not matter, but all of them come before what is dropped.
fn same_rules(there: &str, wanted: &str) -> bool {
    let read = |text: &str| {
        let lines: Vec<&str> = text.lines().filter(|l| l.starts_with("-A ")).collect();
        let first_drop = lines.iter().position(|l| l.ends_with(" DROP"));
        let late = first_drop.is_some_and(|i| lines[i..].iter().any(|l| l.ends_with(" RETURN")));
        let mut sorted: Vec<String> = lines.iter().map(|l| (*l).to_owned()).collect();
        sorted.sort();
        (sorted, late)
    };
    read(there) == read(wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_network_is_read_and_what_is_beyond_its_prefix_dropped() {
        let read = |t: &str| t.parse::<Range>().map(|r| r.to_string());
        assert_eq!(read("203.0.113.7/24").unwrap(), "203.0.113.0/24");
        assert_eq!(read("203.0.113.7").unwrap(), "203.0.113.7/32");
        assert_eq!(read("25.0.0.0/8").unwrap(), "25.0.0.0/8");
        for bad in [
            "0.0.0.0/0",
            "128.0.0.0/1",
            "1.2.3.4/33",
            "home",
            "::1",
            "1.2.3.4/",
        ] {
            assert!(read(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn what_the_owner_adds_is_kept_and_taken_away() {
        let d = tempfile::tempdir().unwrap();
        let net: Range = "203.0.113.0/24".parse().unwrap();
        assert_eq!(added(d.path()).unwrap(), []);
        allow(d.path(), net).unwrap();
        allow(d.path(), net).unwrap();
        assert_eq!(added(d.path()).unwrap(), [net]);
        assert!(remove(d.path(), net).unwrap());
        assert!(!remove(d.path(), net).unwrap());
        assert_eq!(added(d.path()).unwrap(), []);
    }

    #[test]
    fn the_allowed_return_before_anything_is_dropped() {
        let text = rules(&[8096, 443], &["192.168.0.0/16".into()]);
        assert_eq!(
            text,
            "*raw\n:ODISEUS-LAN - [0:0]\n-A ODISEUS-LAN -i lo -j RETURN\n\
             -A ODISEUS-LAN -s 192.168.0.0/16 -j RETURN\n\
             -A ODISEUS-LAN -p tcp -m tcp --dport 8096 -j DROP\n\
             -A ODISEUS-LAN -p tcp -m tcp --dport 443 -j DROP\nCOMMIT\n"
        );
    }

    #[test]
    fn of_the_connected_networks_only_the_unusual_ones_are_added() {
        let seen = [
            "127.0.0.1/8",
            "192.168.1.46/24",
            "203.0.113.5/24",
            "203.0.113.6/24",
            "10.0.0.1/0",
            "172.32.0.1/16",
        ];
        let got = beyond_always(&seen.map(str::to_owned));
        let got: Vec<String> = got.iter().map(Range::to_string).collect();
        assert_eq!(got, ["203.0.113.0/24", "172.32.0.0/16"]);
    }

    #[test]
    fn a_rule_that_lets_in_more_or_less_is_not_the_same() {
        let wanted = rules(&[80], &["10.0.0.0/8".into(), "192.168.0.0/16".into()]);
        let there = "-N ODISEUS-LAN\n-A ODISEUS-LAN -i lo -j RETURN\n\
                     -A ODISEUS-LAN -s 192.168.0.0/16 -j RETURN\n\
                     -A ODISEUS-LAN -s 10.0.0.0/8 -j RETURN\n\
                     -A ODISEUS-LAN -p tcp -m tcp --dport 80 -j DROP\n";
        assert!(same_rules(there, &wanted));
        let less = there.replace("-A ODISEUS-LAN -s 10.0.0.0/8 -j RETURN\n", "");
        assert!(!same_rules(&less, &wanted));
        let more = there.to_owned() + "-A ODISEUS-LAN -s 203.0.113.0/24 -j RETURN\n";
        assert!(!same_rules(&more, &wanted));
        let first = "-A ODISEUS-LAN -p tcp -m tcp --dport 80 -j DROP\n".to_owned()
            + &there.replace("-A ODISEUS-LAN -p tcp -m tcp --dport 80 -j DROP\n", "");
        assert!(!same_rules(&first, &wanted));
    }
}
