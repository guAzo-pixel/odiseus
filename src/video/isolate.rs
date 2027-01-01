//! The container where the piece works (spec: video-download, R10 to R13): it is there only
//! while it works, it sees one empty folder of its own, and it reaches the internet and
//! nothing else.

use std::io::{Read, Write};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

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
/// What that label says in a container, and the name of the images: how its containers are known.
pub const RUNS: &str = "run";
pub const IMAGES: &str = "odiseus-video:";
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
    format!("{IMAGES}{sum}")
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
pub(crate) fn own_networks() -> Result<Vec<String>, String> {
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

/// The rules of one table, for `iptables-restore`: the chain is replaced at once, so a
/// download that is running is never left without it.
fn rules(table: &str, never: &[String]) -> String {
    let mut all = format!("*{table}\n:{CHAIN} - [0:0]\n");
    for net in never {
        all.push_str(&format!("-A {CHAIN} -d {net} -j DROP\n"));
    }
    all + "COMMIT\n"
}

/// The network of the container and its firewall. Before every run, as a restart of the
/// server forgets the rules. If it cannot be closed, nothing runs.
pub fn close_network() -> Result<(), String> {
    have_network()?;
    let mut never: Vec<String> = NOT_INTERNET
        .iter()
        .map(|(ip, bits)| format!("{ip}/{bits}"))
        .collect();
    never.extend(own_networks()?);
    // `raw` comes before whatever accepts in the other tables (a firewall, a VPN of the
    // server). The other one is a second wall.
    let both = rules("raw", &never) + &rules("filter", &never);
    ran(
        "iptables-restore",
        &["-w", "10", "--noflush"],
        Some(&both),
        30,
    )?;
    let first = |program: &str, table: &str, chain: &str, to: &str| {
        let with = |how: &str| {
            let args = ["-w", "10", "-t", table, how, chain, "-i", BRIDGE, "-j", to];
            ran(program, &args, None, 30)
        };
        match with("-C") {
            Ok(_) => Ok(()),
            Err(_) => with("-I").map(drop),
        }
    };
    first("iptables", "raw", "PREROUTING", CHAIN)?;
    // To other apps and to the home it goes through here.
    first("iptables", "filter", "DOCKER-USER", CHAIN)?;
    // To the server itself, also to what it publishes, nothing.
    first("iptables", "filter", "INPUT", "DROP")?;
    // The network has no IPv6, but the bridge can still speak it with the server.
    first("ip6tables", "raw", "PREROUTING", "DROP")
}

/// Every container of this function, also the ones that only look.
fn remove_containers() {
    let filter = format!("label={LABEL}");
    let all = ran("docker", &["ps", "-aq", "--filter", &filter], None, 30);
    for id in all.unwrap_or_default().split_whitespace() {
        let _ = ran("docker", &["rm", "-f", id], None, 60);
    }
}

/// Takes away all that was made for it.
pub fn remove_all() -> Result<(), String> {
    remove_containers();
    // The firewall stays while the network is there.
    if ran("docker", &["network", "inspect", NETWORK], None, 30).is_ok() {
        ran("docker", &["network", "rm", NETWORK], None, 60)?;
    }
    let _ = ran("docker", &["image", "rm", &image()], None, 120);
    let off = |program: &str, args: &[&str]| drop(ran(program, args, None, 30));
    for (table, chain, to) in [
        ("raw", "PREROUTING", CHAIN),
        ("filter", "DOCKER-USER", CHAIN),
        ("filter", "INPUT", "DROP"),
    ] {
        off(
            "iptables",
            &["-t", table, "-D", chain, "-i", BRIDGE, "-j", to],
        );
    }
    off(
        "ip6tables",
        &["-t", "raw", "-D", "PREROUTING", "-i", BRIDGE, "-j", "DROP"],
    );
    for table in ["raw", "filter"] {
        off("iptables", &["-t", table, "-F", CHAIN]);
        off("iptables", &["-t", table, "-X", CHAIN]);
    }
    Ok(())
}

pub fn stop_worker() {
    let _ = ran("docker", &["rm", "-f", WORKER], None, 60);
}

/// What a container said: as much as is kept of it.
pub struct Said {
    pub success: bool,
    pub out: String,
    /// Only its end, which is where it says what went wrong.
    pub errors: String,
}

/// Of what it prints. More than that is thrown away, or it would fill the memory.
const MOST_SAID: usize = 8 * 1024 * 1024;

fn head(mut from: impl Read) -> Vec<u8> {
    let mut all = Vec::new();
    let _ = (&mut from).take(MOST_SAID as u64).read_to_end(&mut all);
    let _ = std::io::copy(&mut from, &mut std::io::sink());
    all
}

fn tail(mut from: impl Read) -> Vec<u8> {
    let (mut all, mut piece) = (Vec::new(), [0; 4096]);
    while let Ok(n @ 1..) = from.read(&mut piece) {
        all.extend_from_slice(&piece[..n]);
        if all.len() > 64 * 1024 {
            all.drain(..all.len() - 32 * 1024);
        }
    }
    all
}

/// Runs `docker` with `input` written to it. `watch` is called each second, and ends it
/// when it gives an error.
pub fn capture<E>(
    args: &[String],
    input: &str,
    mut watch: impl FnMut() -> Result<(), E>,
    broke: impl Fn(String) -> E,
) -> Result<Said, E> {
    let io = |e: std::io::Error| broke(e.to_string());
    let mut child = Command::new("docker")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(io)?;
    // Short, so it does not wait for who reads it.
    if let Some(mut pipe) = child.stdin.take() {
        let _ = pipe.write_all(input.as_bytes());
    }
    let out = child.stdout.take().expect("piped");
    let errors = child.stderr.take().expect("piped");
    let out = std::thread::spawn(move || head(out));
    let errors = std::thread::spawn(move || tail(errors));
    let mut ticks = 0u32;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(io)? {
            break status;
        }
        std::thread::sleep(Duration::from_millis(200));
        ticks += 1;
        if ticks.is_multiple_of(5)
            && let Err(why) = watch()
        {
            let _ = child.kill();
            let _ = child.wait();
            return Err(why);
        }
    };
    let text = |t: std::thread::JoinHandle<Vec<u8>>| {
        String::from_utf8_lossy(&t.join().unwrap_or_default()).into_owned()
    };
    Ok(Said {
        success: status.success(),
        out: text(out),
        errors: text(errors),
    })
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
    /// The largest file it can write, in bytes.
    pub largest: Option<u64>,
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
        // What it prints is not kept in the disk, and it can be written to.
        add(&["--log-driver=none", "--interactive"]);
        add(&["--label", &format!("{LABEL}={RUNS}")]);
        if let Some(largest) = self.largest {
            add(&["--ulimit", &format!("fsize={largest}")]);
        }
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
        largest: None,
    };
    let args = run.args(&["--ignore-config", "--no-plugin-dirs", "--version"]);
    let start = Instant::now();
    let watch = || match start.elapsed() > secs(90) {
        true => Err("it did not start in time".to_owned()),
        false => Ok(()),
    };
    let said = capture(&args, "", watch, |e| e)?;
    match said.success {
        true => Ok(said
            .out
            .lines()
            .last()
            .unwrap_or_default()
            .trim()
            .to_owned()),
        false => Err(said.errors.trim().to_owned()),
    }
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
            largest: None,
        };
        let args = run.args(&["--batch-file", "-"]).join(" ");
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
        // One folder to write in, and the address is not among the arguments.
        assert_eq!(args.matches("type=bind").count(), 2);
        assert!(args.ends_with("python3 /engine/yt-dlp --batch-file -"));
        assert!(rules("raw", &["10.0.0.0/8".into()]).contains("-d 10.0.0.0/8 -j DROP\n"));
        for line in DOCKERFILE.lines().filter(|l| l.contains("docker.io/")) {
            assert!(line.contains("@sha256:"), "{line}");
        }
    }
}
