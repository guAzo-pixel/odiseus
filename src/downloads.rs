//! How the protected downloads are doing (spec: protected-downloads, R9, R10 and R13): what is
//! asked of the running containers, and what is kept of it.

use std::net::Ipv4Addr;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::protection::SERVICE;
use crate::{compose, qbit, server, system};

/// In the folder of state.
pub const FILE: &str = "downloads-health.json";

/// A look older than this says nothing of now: they are every ten minutes or so.
const OLD: u64 = 25 * 60;

/// In the folder of state: what the downloads had before the port of a company was put in them.
const BEFORE: &str = "downloads-port.json";

/// How long the protection has to be failing before the phones are told (R13).
pub const TELL_AFTER: u64 = 30 * 60;

/// Says which address a request comes from, in a line `ip=`.
const TRACE: &str = "https://1.1.1.1/cdn-cgi/trace";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Problem {
    /// The server itself does not reach the internet.
    NoInternet,
    /// The VPN does not answer: its company is down, or the file is not good any more.
    NoAnswer,
    /// The downloads go out with the address of the home. The firewall should not let this be.
    HomeAddress,
    /// The containers of the protection do not run.
    NotRunning,
}

impl Problem {
    pub fn words(self) -> &'static str {
        match self {
            Problem::NoInternet => "this server has no internet",
            Problem::NoAnswer => {
                "the VPN does not answer: its company is down, or the file is not good any more"
            }
            Problem::HomeAddress => "they go out with the address of the home",
            Problem::NotRunning => "the protection does not run",
        }
    }
}

/// What the last look found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Health {
    /// When it was looked at, in seconds since 1970.
    pub at: u64,
    /// The address others see, if it could be asked.
    pub outside: Option<Ipv4Addr>,
    /// The address of the home, if it could be asked.
    pub home: Option<Ipv4Addr>,
    pub problem: Option<Problem>,
    /// Since when there is a problem.
    pub since: Option<u64>,
    /// The port that others can reach (R10).
    pub port: Option<u16>,
}

impl Health {
    /// "Protected" is only said when both addresses are known and they differ (R9).
    pub fn protected(&self) -> bool {
        self.problem.is_none() && matches!((self.outside, self.home), (Some(o), Some(h)) if o != h)
    }

    /// What this look found, after the one before.
    pub fn after(
        before: &Health,
        at: u64,
        runs: bool,
        outside: Option<Ipv4Addr>,
        home: Option<Ipv4Addr>,
        port: Option<u16>,
    ) -> Health {
        let problem = match (runs, outside, home) {
            (false, ..) => Some(Problem::NotRunning),
            (true, Some(o), Some(h)) if o == h => Some(Problem::HomeAddress),
            (true, Some(_), _) => None,
            (true, None, Some(_)) => Some(Problem::NoAnswer),
            (true, None, None) => Some(Problem::NoInternet),
        };
        Health {
            at,
            outside,
            home,
            problem,
            since: problem.map(|_| before.since.unwrap_or(at)),
            port,
        }
    }

    pub fn is_old(&self, now: u64) -> bool {
        now.saturating_sub(self.at) > OLD
    }

    pub fn long_broken(&self, now: u64) -> bool {
        self.since
            .is_some_and(|s| now.saturating_sub(s) >= TELL_AFTER)
    }

    pub fn read(state: &Path) -> Health {
        let text = std::fs::read_to_string(state.join(FILE)).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    pub fn save(&self, state: &Path) -> Result<(), String> {
        crate::protection::write_json(&state.join(FILE), self)
    }

    pub fn forget(state: &Path) {
        let _ = std::fs::remove_file(state.join(FILE));
    }
}

/// The downloads and their data are gone: nothing is remembered of how they were protected. The
/// choice goes before the keys, which without one keep the downloads stopped.
pub fn forget(state: &Path, secrets: &Path) -> Result<(), String> {
    use crate::protection as p;
    let state = [p::FILE, FILE, BEFORE].map(|f| state.join(f));
    let keys = [p::PRIVATE_KEY, p::SHARED_KEY, p::CONF, p::RULES].map(|f| secrets.join(f));
    for file in state.iter().chain(&keys) {
        crate::leftovers::remove(file)?;
    }
    Ok(())
}

fn address_in(trace: &str) -> Option<Ipv4Addr> {
    let ip = trace.lines().find_map(|l| l.strip_prefix("ip="))?;
    ip.trim().parse().ok()
}

fn docker(args: &[&str], limit: u64) -> Option<String> {
    let o = system::run("docker", args, None, Duration::from_secs(limit)).ok()?;
    o.ok().then(|| o.stdout.trim().to_owned())
}

fn inspect(name: &str, format: &str) -> Option<String> {
    docker(&["inspect", "-f", format, name], 15)
}

/// Do the downloads run in the network of the VPN's container as it is now? After that container
/// starts again, they are left without any network.
pub fn joined(downloads: &str) -> bool {
    let downloads = compose::container(downloads);
    let vpn = compose::container(SERVICE);
    let running = |n: &str| inspect(n, "{{.State.Running}}").is_some_and(|r| r == "true");
    let id = inspect(&vpn, "{{.Id}}");
    let mode = inspect(&downloads, "{{.HostConfig.NetworkMode}}");
    running(&vpn)
        && running(&downloads)
        && id.is_some_and(|id| mode == Some(format!("container:{id}")))
        && docker(
            &["exec", &downloads, "test", "-e", "/sys/class/net/eth0"],
            15,
        )
        .is_some()
}

/// The address the downloads go out with, asked from where they are.
pub fn outside_address(downloads: &str) -> Option<Ipv4Addr> {
    let name = compose::container(downloads);
    let out = docker(&["exec", &name, "curl", "-sf", "-m", "10", TRACE], 20)?;
    address_in(&out)
}

/// The address of the home on the internet.
pub fn home_address() -> Option<Ipv4Addr> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(10))
        .build();
    let text = agent.get(TRACE).call().ok()?.into_string().ok()?;
    address_in(&text)
}

/// The port that the company opened, as Gluetun says it.
pub fn forwarded_port() -> Option<u16> {
    let name = compose::container(SERVICE);
    let out = docker(&["exec", &name, "cat", "/tmp/gluetun/forwarded_port"], 15)?;
    out.lines().next()?.trim().parse().ok().filter(|p| *p > 0)
}

/// The port of the downloads, and whether they ask the router for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Ports {
    was: (u16, bool),
    put: u16,
}

fn client(downloads: &str, password: &str) -> Result<qbit::Client, String> {
    let ip = server::address(&compose::container(downloads))
        .ok_or("the downloads have no address yet")?;
    qbit::Client::login(&format!("http://{ip}:8080"), password)
}

fn ports(state: &Path) -> Option<Ports> {
    let text = std::fs::read_to_string(state.join(BEFORE)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Puts the port in the downloads (R10), keeping what they had before.
pub fn set_port(state: &Path, downloads: &str, password: &str, port: u16) -> Result<(), String> {
    let client = client(downloads, password)?;
    let now = client.listening()?;
    if now == (port, false) {
        return Ok(());
    }
    // One that changes keeps what there was before the first.
    let was = ports(state).map_or(now, |p| p.was);
    crate::protection::write_json(&state.join(BEFORE), &Ports { was, put: port })?;
    client.listen_on(port, false)
}

/// Gives back what was there before the port of the company, unless the user changed it since.
pub fn restore_port(state: &Path, downloads: &str, password: &str) -> Result<(), String> {
    let Some(kept) = ports(state) else {
        return Ok(());
    };
    let client = client(downloads, password)?;
    if client.listening()? == (kept.put, false) {
        client.listen_on(kept.was.0, kept.was.1)?;
    }
    std::fs::remove_file(state.join(BEFORE)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(last: u8) -> Option<Ipv4Addr> {
        Some(Ipv4Addr::new(203, 0, 113, last))
    }

    #[test]
    fn protected_is_only_said_with_two_addresses_that_differ() {
        let look = |runs, out, home| Health::after(&Health::default(), 100, runs, out, home, None);
        assert!(look(true, ip(1), ip(2)).protected());
        assert!(!look(true, ip(1), None).protected(), "not checked");
        for (runs, out, home, problem) in [
            (false, None, ip(2), Problem::NotRunning),
            (true, ip(2), ip(2), Problem::HomeAddress),
            (true, None, ip(2), Problem::NoAnswer),
            (true, None, None, Problem::NoInternet),
        ] {
            let h = look(runs, out, home);
            assert_eq!(h.problem, Some(problem));
            assert!(!h.protected());
        }
    }

    #[test]
    fn the_phone_is_told_after_half_an_hour_of_the_same_trouble() {
        let first = Health::after(&Health::default(), 1000, true, None, ip(2), None);
        let later = Health::after(&first, 1000 + TELL_AFTER, true, None, None, None);
        assert_eq!(later.since, Some(1000), "another trouble, the same stop");
        assert!(!first.long_broken(1000 + TELL_AFTER - 1));
        assert!(later.long_broken(1000 + TELL_AFTER));
        let well = Health::after(&later, 5000, true, ip(1), ip(2), Some(4000));
        assert_eq!(well.since, None);
        let dir = tempfile::tempdir().unwrap();
        well.save(dir.path()).unwrap();
        assert_eq!(Health::read(dir.path()), well);
    }

    #[test]
    fn the_address_is_read_from_the_trace() {
        assert_eq!(address_in("fl=1\nip=203.0.113.7\nts=2"), ip(7));
        assert_eq!(address_in("ip=2001:db8::1"), None);
        assert_eq!(address_in("<html>"), None);
    }
}
