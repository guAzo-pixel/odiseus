//! What is in the server and Odiseus did not make (spec: not-managed). It is only looked at.
//!
//! Docker is asked for a few named fields and nothing else: variables, labels, commands and
//! folders of those containers may hold passwords, so they are never even read (R7).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::system::{self, RunError};
use crate::{compose, tunnel, video};

/// The containers of one Compose project, or one that is in none (R1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Group {
    pub name: String,
    /// A Compose project, or a container that is in none.
    pub project: bool,
    pub containers: Vec<One>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct One {
    pub name: String,
    pub state: Status,
    /// While it runs, as `2026-11-03T18:00:00Z`.
    pub since: Option<String>,
    /// In bytes. `None` when it does not run, or Docker did not say.
    pub memory: Option<u64>,
    /// In bytes, without its data.
    pub disk: Option<u64>,
    pub image: String,
    /// As `8090 → 80/tcp`.
    pub ports: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Running,
    /// Docker starts it again and again.
    Failing,
    Stopped,
}

/// Docker did not answer, so nothing can be said (R8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unknown;

/// How Odiseus knows its own: by what it wrote, not by the name alone (R6).
#[derive(Debug, Default)]
pub struct Own {
    /// The compose file that Odiseus writes.
    file: String,
    /// The containers that are written in it.
    names: BTreeSet<String>,
    tunnel: bool,
    /// Downloading a video was added, whose containers come and go.
    videos: bool,
}

impl Own {
    pub fn read(root: &Path) -> Self {
        // Where it is does not depend on who runs the apps.
        let layout = compose::Layout {
            root: root.to_path_buf(),
            ..compose::Layout::standard(0, 0, "")
        };
        let file = layout.compose_file();
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let tunnel = !matches!(tunnel::read(root), Ok(None));
        Own {
            videos: video::added(&layout),
            ..Own::of(file.display().to_string(), &text, tunnel)
        }
    }

    fn of(file: String, text: &str, tunnel: bool) -> Self {
        let names = text
            .lines()
            .filter_map(|l| l.trim().strip_prefix("container_name:"))
            .map(|n| n.trim().trim_matches('"').to_owned())
            .collect();
        Own {
            file,
            names,
            tunnel,
            videos: false,
        }
    }

    fn made(&self, c: &Found) -> bool {
        let name = c.name.trim_start_matches('/');
        let text = |v: &Option<String>| v.clone().unwrap_or_default();
        // The tunnel is started apart, and only while its settings are there.
        if name == tunnel::CONTAINER {
            return self.tunnel && !text(&c.made).is_empty();
        }
        if self.videos
            && text(&c.video) == video::isolate::RUNS
            && c.image.starts_with(video::isolate::IMAGES)
        {
            return true;
        }
        text(&c.project) == "odiseus"
            && text(&c.files).split(',').any(|f| f == self.file)
            && self.names.contains(name)
    }
}

/// One line of `inspect`.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Found {
    id: String,
    name: String,
    status: String,
    started: String,
    image: String,
    project: Option<String>,
    files: Option<String>,
    made: Option<String>,
    video: Option<String>,
    bound: Option<BTreeMap<String, Option<Vec<Bound>>>>,
    open: Option<BTreeMap<String, Option<Vec<Bound>>>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Bound {
    host_ip: String,
    host_port: String,
}

const FIELDS: &str = concat!(
    r#"{"id":{{json .Id}},"name":{{json .Name}},"status":{{json .State.Status}},"#,
    r#""started":{{json .State.StartedAt}},"image":{{json .Config.Image}},"#,
    r#""project":{{json (index .Config.Labels "com.docker.compose.project")}},"#,
    r#""files":{{json (index .Config.Labels "com.docker.compose.project.config_files")}},"#,
    r#""made":{{json (index .Config.Labels "odiseus.config")}},"#,
    r#""video":{{json (index .Config.Labels "odiseus.video")}},"#,
    r#""bound":{{json .HostConfig.PortBindings}},"open":{{json .NetworkSettings.Ports}}}"#,
);

/// Runs `docker` with a time limit and gives what it printed.
pub type Docker<'a> = dyn Fn(&[&str], Duration) -> Result<String, RunError> + 'a;

fn docker(args: &[&str], limit: Duration) -> Result<String, RunError> {
    let o = system::run("docker", args, None, limit)?;
    match o.ok() {
        true => Ok(o.stdout),
        // What Docker says is not kept: it can quote what is in a container.
        false => Err(RunError::Io("docker failed".into())),
    }
}

/// What is in this server that Odiseus did not make.
pub fn look(root: &Path) -> Result<Vec<Group>, Unknown> {
    list(&docker, &Own::read(root))
}

pub fn list(docker: &Docker, own: &Own) -> Result<Vec<Group>, Unknown> {
    let secs = Duration::from_secs;
    // One may be taken away between the two questions, so it is asked twice.
    let found = match ask(docker) {
        Err(Unknown) => ask(docker)?,
        found => found?,
    };
    let theirs: Vec<Found> = found.into_iter().filter(|c| !own.made(c)).collect();
    if theirs.is_empty() {
        return Ok(vec![]);
    }
    // The sizes and the memory take longer. Without them, the list is still true.
    let running: Vec<&str> = theirs
        .iter()
        .filter(|c| c.status == "running")
        .map(|c| c.id.as_str())
        .collect();
    let memory = match running.is_empty() {
        true => BTreeMap::new(),
        false => {
            let mut args = vec![
                "stats",
                "--no-stream",
                "--no-trunc",
                "--format",
                "{{.ID}}\t{{.MemUsage}}",
            ];
            args.extend(&running);
            sizes(docker(&args, secs(15)), |v| v.split('/').next())
        }
    };
    let args = [
        "ps",
        "-a",
        "-s",
        "--no-trunc",
        "--format",
        "{{.ID}}\t{{.Size}}",
    ];
    // "2B (virtual 133MB)": the virtual one has the image in it.
    let disk = sizes(docker(&args, secs(20)), |v| {
        v.split_once("virtual ")
            .and_then(|(_, v)| v.strip_suffix(')'))
    });

    let mut groups: BTreeMap<(String, String), Vec<One>> = BTreeMap::new();
    for c in theirs {
        let name = c.name.trim_start_matches('/').to_owned();
        let project = c.project.unwrap_or_default();
        let state = match c.status.as_str() {
            "running" => Status::Running,
            "restarting" | "dead" => Status::Failing,
            _ => Status::Stopped,
        };
        // Those of no project go by themselves, and never with a project of the same name.
        let key = match project.is_empty() {
            true => (name.clone(), name.clone()),
            false => (project, String::new()),
        };
        groups.entry(key).or_default().push(One {
            since: (state == Status::Running)
                .then(|| c.started.get(..19).map(|s| format!("{s}Z")))
                .flatten(),
            memory: memory.get(&c.id).copied(),
            disk: disk.get(&c.id).copied(),
            ports: ports(c.bound, c.open),
            image: c.image,
            state,
            name,
        });
    }
    Ok(groups
        .into_iter()
        .map(|((name, loose), mut containers)| {
            containers.sort_by(|a, b| a.name.cmp(&b.name));
            Group {
                name,
                project: loose.is_empty(),
                containers,
            }
        })
        .collect())
}

/// Without Docker there is nothing in containers. A Docker that does not answer is another thing.
fn ask(docker: &Docker) -> Result<Vec<Found>, Unknown> {
    let limit = Duration::from_secs(10);
    let ids = match docker(&["ps", "-a", "-q", "--no-trunc"], limit) {
        Ok(ids) => ids,
        Err(RunError::NotFound(_)) => return Ok(vec![]),
        Err(_) => return Err(Unknown),
    };
    let ids: Vec<&str> = ids.split_whitespace().collect();
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let mut args = vec!["inspect", "--type", "container", "-f", FIELDS];
    args.extend(&ids);
    let said = docker(&args, limit).map_err(|_| Unknown)?;
    said.lines()
        .map(|l| serde_json::from_str(l).map_err(|_| Unknown))
        .collect()
}

/// What is published: of a running one, what is open; of a stopped one, what it asks for.
fn ports(
    bound: Option<BTreeMap<String, Option<Vec<Bound>>>>,
    open: Option<BTreeMap<String, Option<Vec<Bound>>>>,
) -> Vec<String> {
    let is_open = open
        .as_ref()
        .is_some_and(|o| o.values().any(Option::is_some));
    let all = if is_open { open } else { bound };
    let mut said = BTreeSet::new();
    for (inside, outside) in all.unwrap_or_default() {
        for b in outside.unwrap_or_default() {
            if b.host_port.is_empty() {
                continue;
            }
            // One that only this server reaches says so.
            let only = matches!(b.host_ip.as_str(), "127.0.0.1" | "::1");
            let from = if only { "127.0.0.1:" } else { "" };
            said.insert((
                b.host_port.parse::<u16>().unwrap_or_default(),
                format!("{from}{} → {inside}", b.host_port),
            ));
        }
    }
    said.into_iter().map(|(_, text)| text).collect()
}

/// Lines of an id, a tab and a size.
fn sizes(
    said: Result<String, RunError>,
    part: impl Fn(&str) -> Option<&str>,
) -> BTreeMap<String, u64> {
    let said = said.unwrap_or_default();
    said.lines()
        .filter_map(|l| l.split_once('\t'))
        .filter_map(|(id, v)| Some((id.to_owned(), bytes(part(v)?)?)))
        .collect()
}

/// "12.5MiB", "133MB", "2B".
fn bytes(text: &str) -> Option<u64> {
    let text = text.trim();
    let at = text.find(|c: char| c.is_ascii_alphabetic())?;
    let (number, unit) = text.split_at(at);
    let unit = match unit {
        "B" => 1u64,
        "kB" => 1000,
        "MB" => 1_000_000,
        "GB" => 1_000_000_000,
        "TB" => 1_000_000_000_000,
        "KiB" => 1 << 10,
        "MiB" => 1 << 20,
        "GiB" => 1 << 30,
        "TiB" => 1 << 40,
        _ => return None,
    };
    let number: f64 = number.trim().parse().ok()?;
    Some((number * unit as f64) as u64)
}

/// The container that publishes each port, as `docker ps` says it (R9).
pub fn publishers() -> BTreeMap<u16, String> {
    let args = ["ps", "--format", "{{.Names}}\t{{.Ports}}"];
    published(&docker(&args, Duration::from_secs(10)).unwrap_or_default())
}

/// "0.0.0.0:8080->80/tcp, :::8080->80/tcp" or "0.0.0.0:8000-8001->8000-8001/tcp".
fn published(said: &str) -> BTreeMap<u16, String> {
    let mut all = BTreeMap::new();
    let caddy = compose::container(compose::CADDY);
    for (name, ports) in said.lines().filter_map(|l| l.split_once('\t')) {
        for one in ports.split(", ") {
            let Some((outside, inside)) = one.split_once("->") else {
                continue;
            };
            if !inside.ends_with("/tcp") {
                continue;
            }
            let Some((_, range)) = outside.rsplit_once(':') else {
                continue;
            };
            let (from, to) = range.split_once('-').unwrap_or((range, range));
            if let (Ok(from), Ok(to)) = (from.parse::<u16>(), to.parse::<u16>()) {
                for port in from..=to {
                    // Odiseus's own Caddy is not hidden by another on another address.
                    if all.get(&port) != Some(&caddy) {
                        all.insert(port, name.to_owned());
                    }
                }
            }
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const FILE: &str = "/srv/odiseus/apps/compose.yaml";

    fn own() -> Own {
        let text = "services:\n  radarr:\n    container_name: \"odiseus-radarr\"\n";
        Own::of(FILE.into(), text, true)
    }

    fn found(id: &str, name: &str, status: &str, more: &str) -> String {
        format!(
            r#"{{"id":"{id}","name":"/{name}","status":"{status}","started":"2026-11-03T18:00:00.5Z","image":"some/{name}:1"{more}}}"#
        )
    }

    fn mine() -> String {
        found(
            "r",
            "odiseus-radarr",
            "running",
            &format!(
                r#","project":"odiseus","files":"{FILE},/srv/odiseus/apps/compose.override.yaml""#
            ),
        )
    }

    /// Docker with these lines of `inspect`.
    fn recorded(lines: Vec<String>) -> impl Fn(&[&str], Duration) -> Result<String, RunError> {
        move |args: &[&str], _| {
            Ok(match (args[0], args.get(1).copied()) {
                ("ps", Some("-a")) if args[2] == "-q" => {
                    (0..lines.len()).map(|i| format!("id{i}\n")).collect()
                }
                ("ps", _) => "a\t2B (virtual 133MB)\nb\t0B (virtual 2.1GB)\n".into(),
                ("inspect", _) => lines.join("\n"),
                ("stats", _) => "a\t12.5MiB / 1.9GiB\n".into(),
                _ => unreachable!("{args:?}"),
            })
        }
    }

    #[test]
    fn with_none_of_others_there_is_nothing() {
        assert_eq!(list(&recorded(vec![]), &own()), Ok(vec![]));
        assert_eq!(list(&recorded(vec![mine()]), &own()), Ok(vec![]));
        let tunnel = found("t", "odiseus-tunnel", "running", r#","made":"abc""#);
        assert_eq!(list(&recorded(vec![mine(), tunnel]), &own()), Ok(vec![]));
        let no_docker = |_: &[&str], _| Err(RunError::NotFound("docker".into()));
        assert_eq!(list(&no_docker, &own()), Ok(vec![]));
    }

    #[test]
    fn a_project_goes_together_and_a_loose_one_by_itself() {
        let project = r#","project":"blog","bound":{"80/tcp":[{"HostIp":"","HostPort":"8090"}]},"open":{"80/tcp":[{"HostIp":"0.0.0.0","HostPort":"8090"},{"HostIp":"::","HostPort":"8090"}]}"#;
        let lines = vec![
            found("a", "blog-web-1", "running", project),
            found("b", "blog-db-1", "exited", r#","project":"blog""#),
            found("c", "tests", "restarting", ""),
            mine(),
        ];
        let all = list(&recorded(lines), &own()).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].name, "blog");
        let [db, web] = &all[0].containers[..] else {
            panic!("two of the blog");
        };
        assert_eq!((db.state, db.since.as_deref()), (Status::Stopped, None));
        assert_eq!(db.disk, Some(2_100_000_000));
        assert_eq!(web.since.as_deref(), Some("2026-11-03T18:00:00Z"));
        assert_eq!(web.memory, Some(13_107_200));
        assert_eq!(web.disk, Some(133_000_000));
        assert_eq!(web.ports, ["8090 → 80/tcp"]);
        assert_eq!(all[1].containers[0].state, Status::Failing);
    }

    #[test]
    fn a_name_of_odiseus_does_not_make_it_ours() {
        // The name of an app, of another project; of one that says it is `odiseus`; one that the
        // user added in the override; and a tunnel where Odiseus has none.
        for more in [
            "",
            r#","project":"odiseus","files":"/home/ana/compose.yaml""#,
        ] {
            let lines = vec![found("x", "odiseus-radarr", "running", more)];
            assert_eq!(list(&recorded(lines), &own()).unwrap().len(), 1, "{more}");
        }
        let added = format!(r#","project":"odiseus","files":"{FILE}""#);
        let lines = vec![found("x", "mine", "running", &added)];
        assert_eq!(list(&recorded(lines), &own()).unwrap().len(), 1);
        let tunnel = vec![found("t", "odiseus-tunnel", "running", r#","made":"abc""#)];
        let without = Own::of(FILE.into(), "", false);
        assert_eq!(list(&recorded(tunnel), &without).unwrap().len(), 1);
    }

    #[test]
    fn the_containers_of_a_video_are_ours_only_when_that_was_added() {
        let one = |image: &str, label: &str| {
            let line = found("v", "busy_curie", "running", label);
            recorded(vec![line.replace("some/busy_curie:1", image)])
        };
        let run = r#","video":"run""#;
        let with = Own {
            videos: true,
            ..own()
        };
        let ours = video::isolate::image();
        assert_eq!(list(&one(&ours, run), &with), Ok(vec![]));
        for (docker, own) in [
            (one(&ours, run), own()),
            (one("some/thing:1", run), with),
            (
                one(&ours, r#","video":"""#),
                Own {
                    videos: true,
                    ..own()
                },
            ),
        ] {
            assert_eq!(list(&docker, &own).unwrap().len(), 1);
        }
    }

    #[test]
    fn nothing_that_may_hold_a_password_is_asked_or_told() {
        for hidden in [
            "Config.Env",
            "Cmd",
            "Mounts",
            "Binds",
            "Args",
            "json .Config.Labels",
        ] {
            assert!(!FIELDS.contains(hidden), "{hidden}");
        }
        // Even if Docker said more, it is not kept.
        let lines = vec![found("a", "db", "running", r#","env":["PASSWORD=s3cr3t"]"#)];
        let asked = RefCell::new(Vec::new());
        let docker = recorded(lines);
        let spy = |args: &[&str], limit| {
            asked.borrow_mut().push(args.join(" "));
            docker(args, limit)
        };
        let said = serde_json::to_string(&list(&spy, &own()).unwrap()).unwrap();
        assert!(!said.contains("s3cr3t"), "{said}");
        // And it is only looked at (R3).
        for a in asked.borrow().iter() {
            let verb = a.split(' ').next().unwrap();
            assert!(["ps", "inspect", "stats"].contains(&verb), "{a}");
        }
    }

    #[test]
    fn a_docker_that_does_not_answer_is_not_an_empty_server() {
        let slow = |_: &[&str], _| Err(RunError::TimedOut("docker".into()));
        assert_eq!(list(&slow, &own()), Err(Unknown));
        let docker = recorded(vec![found("a", "one", "running", "")]);
        let no_inspect = |args: &[&str], limit| match args[0] {
            "inspect" => Err(RunError::Io("docker failed".into())),
            _ => docker(args, limit),
        };
        assert_eq!(list(&no_inspect, &own()), Err(Unknown));
        // Without the sizes, the list is still true.
        let no_sizes = |args: &[&str], limit| match args[0] {
            "stats" => Err(RunError::TimedOut("docker".into())),
            "ps" if args[2] == "-s" => Err(RunError::TimedOut("docker".into())),
            _ => docker(args, limit),
        };
        let all = list(&no_sizes, &own()).unwrap();
        assert_eq!(all[0].containers[0].disk, None);
    }

    #[test]
    fn the_ports_say_which_container_has_them() {
        let said = "blog\t0.0.0.0:8090->80/tcp, :::8090->80/tcp, 53/tcp\nmany\t0.0.0.0:8000-8001->8000-8001/tcp\ndns\t0.0.0.0:5353->53/udp\n";
        let all = published(said);
        assert_eq!(all.keys().copied().collect::<Vec<_>>(), [8000, 8001, 8090]);
        assert_eq!(all[&8090], "blog");
        let both = "odiseus-caddy\t0.0.0.0:80->80/tcp\nother\t[::]:80->80/tcp\n";
        assert_eq!(published(both)[&80], "odiseus-caddy");
    }
}
