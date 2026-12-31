//! The container where the piece works (spec: video-download, R10 to R13): it is there only
//! while it works, it sees one empty folder of its own, and it reaches the internet and
//! nothing else.

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};

use super::address::NOT_INTERNET;
use crate::system;

const DOCKERFILE: &str = include_str!("Dockerfile");
const NETWORK: &str = "odiseus_video";
/// The interface of that network, which the firewall knows it by.
const BRIDGE: &str = "odiseus-video";
const CHAIN: &str = "ODISEUS-VIDEO";
/// The one that downloads. The ones that only look have no name.
pub const WORKER: &str = "odiseus-video";
const LABEL: &str = "odiseus.video";
/// Where all of IPv6 that comes from it is dropped.
const SIX: [&str; 2] = ["INPUT", "FORWARD"];
/// The resolver of the home is of the home, so the container asks these ones.
const DNS: [&str; 2] = ["9.9.9.9", "1.1.1.1"];

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

/// Runs a program and gives what it printed, or why it did not work.
fn ran(program: &str, args: &[&str], stdin: Option<&str>, limit: u64) -> Result<String, String> {
    let o = system::run(program, args, stdin, secs(limit)).map_err(|e| e.to_string())?;
    match o.ok() {
        true => Ok(o.stdout),
        false => Err(format!("{program} {}: {}", args[0], o.stderr.trim())),
    }
}

/// The name of the image says which Dockerfile it is of.
pub fn image() -> String {
    let sum: String = Sha256::digest(DOCKERFILE)
        .iter()
        .take(6)
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("odiseus-video:{sum}")
}

/// Makes the base image if it is not there. All of it comes from pinned images.
pub fn have_image() -> Result<(), String> {
    let name = image();
    if ran("docker", &["image", "inspect", &name], None, 30).is_ok() {
        return Ok(());
    }
    let label = format!("{LABEL}=base");
    let args = ["build", "--label", &label, "-t", &name, "-"];
    ran("docker", &args, Some(DOCKERFILE), 1800).map(drop)
}

/// The addresses that the server itself has, with their networks: the home may use some
/// that look like the internet.
fn own_networks() -> Result<Vec<String>, String> {
    let all = ran("ip", &["-4", "-o", "addr", "show"], None, 10)?;
    Ok(all
        .lines()
        .filter_map(|l| {
            let mut words = l.split_whitespace().skip_while(|w| *w != "inet");
            let text = words.nth(1)?;
            let (ip, bits) = text.split_once('/').unwrap_or((text, "32"));
            ip.parse::<Ipv4Addr>().ok()?;
            bits.parse::<u8>().ok().filter(|b| *b <= 32)?;
            Some(format!("{ip}/{bits}"))
        })
        .collect())
}

fn have_network() -> Result<(), String> {
    if ran("docker", &["network", "inspect", NETWORK], None, 30).is_ok() {
        return Ok(());
    }
    let bridge = format!("com.docker.network.bridge.name={BRIDGE}");
    let args = [
        "network", "create", "--driver", "bridge", "--opt", &bridge, "--label", LABEL, NETWORK,
    ];
    ran("docker", &args, None, 60).map(drop)
}

/// The network of the container and its firewall. Before every run, as a restart of the
/// server forgets the rules. If it cannot be closed, nothing runs.
pub fn close_network() -> Result<(), String> {
    have_network()?;
    let table = |args: &[&str]| {
        let args = [&["-w", "10"], args].concat();
        ran("iptables", &args, None, 30)
    };
    let _ = table(&["-N", CHAIN]);
    table(&["-F", CHAIN])?;
    let mut never: Vec<String> = NOT_INTERNET
        .iter()
        .map(|(ip, bits)| format!("{ip}/{bits}"))
        .collect();
    never.extend(own_networks()?);
    for net in &never {
        table(&["-A", CHAIN, "-d", net, "-j", "DROP"])?;
    }
    // To other apps and to the home it goes through here.
    if table(&["-C", "DOCKER-USER", "-i", BRIDGE, "-j", CHAIN]).is_err() {
        table(&["-I", "DOCKER-USER", "-i", BRIDGE, "-j", CHAIN])?;
    }
    // To the server itself, also to what it publishes, nothing.
    if table(&["-C", "INPUT", "-i", BRIDGE, "-j", "DROP"]).is_err() {
        table(&["-I", "INPUT", "-i", BRIDGE, "-j", "DROP"])?;
    }
    // The network has no IPv6, but the bridge can still speak it with the server.
    for chain in SIX {
        let six = |how: &str| {
            let args = ["-w", "10", how, chain, "-i", BRIDGE, "-j", "DROP"];
            ran("ip6tables", &args, None, 30)
        };
        if six("-C").is_err() {
            six("-I")?;
        }
    }
    Ok(())
}

/// Takes away all that was made for it.
pub fn remove_all() {
    stop_worker();
    let _ = ran("docker", &["network", "rm", NETWORK], None, 60);
    let _ = ran("docker", &["image", "rm", &image()], None, 120);
    for args in [
        &["-D", "DOCKER-USER", "-i", BRIDGE, "-j", CHAIN][..],
        &["-D", "INPUT", "-i", BRIDGE, "-j", "DROP"],
        &["-F", CHAIN],
        &["-X", CHAIN],
    ] {
        let _ = ran("iptables", args, None, 30);
    }
    for chain in SIX {
        let args = ["-D", chain, "-i", BRIDGE, "-j", "DROP"];
        let _ = ran("ip6tables", &args, None, 30);
    }
}

pub fn stop_worker() {
    let _ = ran("docker", &["rm", "-f", WORKER], None, 60);
}

/// The folders a run sees. Without `work`, it sees none of the server.
pub struct Run<'a> {
    pub program: &'a Path,
    pub work: Option<&'a Path>,
    /// The internet, or no network at all.
    pub online: bool,
    pub name: Option<&'a str>,
    /// Who it works as, never root.
    pub user: (u32, u32),
    /// How long it can take, in seconds: the container ends it by itself.
    pub limit: u64,
}

impl Run<'_> {
    /// The arguments of `docker` that run yt-dlp with `args`.
    pub fn args(&self, args: &[&str]) -> Vec<String> {
        let mount = |from: &Path, to: &str, how: &str| {
            format!("type=bind,source={},target={to}{how}", from.display())
        };
        let mut all: Vec<String> = ["run", "--rm", "--init", "--pull=never", "--read-only"]
            .map(str::to_owned)
            .into();
        let mut add = |a: &[&str]| all.extend(a.iter().map(|s| (*s).to_owned()));
        add(&[
            "--cap-drop=ALL",
            "--security-opt=no-new-privileges",
            "--memory=1g",
            "--memory-swap=1g",
            "--pids-limit=256",
            "--tmpfs=/tmp:rw,nosuid,nodev,size=128m",
            "--env=HOME=/tmp",
            "--env=DENO_DIR=/tmp/deno",
            "--env=PYTHONDONTWRITEBYTECODE=1",
        ]);
        add(&["--label", LABEL]);
        if let Some(name) = self.name {
            add(&["--name", name]);
        }
        add(&["--user", &format!("{}:{}", self.user.0, self.user.1)]);
        if self.online {
            add(&["--network", NETWORK]);
            for dns in DNS {
                add(&["--dns", dns]);
            }
        } else {
            add(&["--network=none"]);
        }
        add(&[
            "--mount",
            &mount(self.program, "/engine/yt-dlp", ",readonly"),
        ]);
        if let Some(work) = self.work {
            add(&["--mount", &mount(work, "/work", ""), "--workdir=/work"]);
        }
        let limit = self.limit.to_string();
        add(&[&image(), "timeout", "--kill-after=30", &limit]);
        add(&["python3", "/engine/yt-dlp"]);
        add(args);
        all
    }
}

/// What a program says of its version, tried without any network (R16).
pub fn version(program: &Path, user: (u32, u32)) -> Result<String, String> {
    let run = Run {
        program,
        work: None,
        online: false,
        name: None,
        user,
        limit: 60,
    };
    let args = run.args(&["--ignore-config", "--no-plugin-dirs", "--version"]);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let said = ran("docker", &args, None, 90)?;
    Ok(said.lines().last().unwrap_or_default().trim().to_owned())
}

/// The folder of the program inside the server.
pub fn engine_folder(root: &Path) -> PathBuf {
    root.join("video/engine")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_container_is_closed_and_the_base_is_pinned() {
        let run = Run {
            program: Path::new("/srv/odiseus/video/engine/yt-dlp"),
            work: Some(Path::new("/srv/odiseus/video/work")),
            online: true,
            name: Some(WORKER),
            user: (998, 998),
            limit: 60,
        };
        let args = run.args(&["--", "https://example.org/"]).join(" ");
        for part in [
            "--rm",
            "--read-only",
            "--cap-drop=ALL",
            "--security-opt=no-new-privileges",
            "--memory=1g",
            "--user 998:998",
            "--network odiseus_video",
            "target=/engine/yt-dlp,readonly",
        ] {
            assert!(args.contains(part), "{part}: {args}");
        }
        // One folder to write in, and the address at the end, apart.
        assert_eq!(args.matches("type=bind").count(), 2);
        assert!(args.ends_with("python3 /engine/yt-dlp -- https://example.org/"));
        for line in DOCKERFILE.lines().filter(|l| l.contains("docker.io/")) {
            assert!(line.contains("@sha256:"), "{line}");
        }
    }
}
