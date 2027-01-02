//! Explains why an app does not load (spec: doctor). Reads only.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;

use crate::adapters::{HOST, LOGINS, Operation};
use crate::compose;
use crate::engine::{self, Check, Known, Runner, Timing, timed};
use crate::state::{OpRecord, OpState};
use crate::system;
use crate::update::explain;

/// Below this, databases start to fail.
const LOW_SPACE: u64 = crate::preflight::MIN_FREE_INSTALLED;

const NOT_RUNNING: &str = "not running";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Right,
    Manual,
    Wrong(String),
    /// Not looked at: this operation, which it needs, is not right.
    Blocked(String),
}

/// What kind of thing is wrong. The panel has words for each, in the user's language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// The disk with the data is not there.
    Disk,
    Space,
    /// An update that was cut.
    Update,
    /// The name or its certificates.
    Name,
    /// The access from outside home.
    Outside,
    /// A backup that was cut left the apps stopped.
    Backup,
    /// There is no recent backup.
    Copies,
    /// Another program has a port.
    Port,
    /// The rule that keeps the ports for the home is not there.
    Network,
    /// A container that does not run.
    Stopped,
    /// It runs, but does not answer.
    Silent,
    Missing,
    Unfinished,
    /// Somebody changed it.
    Changed,
    /// Odiseus made it, and somebody took it away.
    Gone,
    /// This Odiseus wants it otherwise.
    Newer,
    Unknown,
}

/// What would really help. The panel has a button for each, except `Words`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Action {
    Repair,
    Restart {
        app: String,
    },
    /// Carry on with an update.
    Update {
        app: String,
    },
    /// Keep somebody's change, or put back what Odiseus had, if it can. `seen` stands for the
    /// change that was looked at: a later one needs another yes.
    Decide {
        id: String,
        replace: bool,
        seen: String,
    },
    /// Give this operation back to Odiseus; then it can repair.
    Release {
        id: String,
    },
    Words,
}

/// Something that explains everything else, with its remedy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cause {
    pub kind: Kind,
    pub fact: String,
    pub remedy: String,
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// The app, `caddy` or `host`.
    pub about: String,
    pub what: String,
    pub id: String,
    pub status: Status,
    /// `install` skips this operation, because this one, which it needs, is manual.
    pub held_by: Option<String>,
    /// It was changed, and `install` can only keep the change or stop.
    pub cannot_overwrite: bool,
    /// Of what is wrong.
    pub kind: Kind,
    /// `install` would go on and correct it without asking.
    pub repairs: bool,
    pub seen: String,
}

/// The first manual operation that keeps `install` from running `op`.
pub fn held_by(
    plan: &[&'static Operation],
    records: &BTreeMap<String, OpRecord>,
    op: &'static Operation,
) -> Option<String> {
    let was_done = |id: &str| records.get(id).is_some_and(|r| r.finished);
    let mut needs: BTreeSet<&str> = BTreeSet::from([op.id]);
    for o in plan.iter().rev() {
        if needs.contains(o.id) {
            let after = o.after.iter().filter(|d| !was_done(d));
            needs.extend(o.depends_on.iter().chain(after));
        }
    }
    let manual = |id: &str| records.get(id).is_some_and(|r| r.state == OpState::Manual);
    plan.iter()
        .map(|o| o.id)
        .find(|id| needs.contains(id) && manual(id))
        .map(str::to_owned)
}

/// What was seen besides the operations' own checks.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    /// Most important first.
    pub first: Vec<Cause>,
    /// Docker's status text by container name, such as `Exited (137) 2 minutes ago`.
    pub containers: BTreeMap<String, String>,
    pub out_of_memory: BTreeSet<String>,
    /// Known messages found in each container's log.
    pub log_messages: BTreeMap<String, Vec<&'static str>>,
    /// False when Docker did not list its containers: then nothing is known about them.
    pub containers_listed: bool,
    /// Programs other than our Caddy on ports that Caddy needs.
    pub ports_taken: BTreeMap<u16, String>,
}

impl Facts {
    pub fn caddy_runs(&self) -> bool {
        let caddy = self.containers.get(&compose::container(compose::CADDY));
        caddy.is_some_and(|s| s.starts_with("Up"))
    }
}

/// Without these, looking further says nothing.
fn needed(id: &str) -> bool {
    matches!(
        id,
        "host.docker" | "host.user" | "host.layout" | "host.caddy_start"
    ) || id.ends_with(".start")
        || id.ends_with(".ready")
}

fn is_container(id: &str) -> bool {
    id == "host.caddy_start" || id.ends_with(".start")
}

/// Names and paths come from the apps: they must not look like lines of ours.
fn one_line(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(500)
        .collect()
}

/// `ops` and everything they depend on, in plan order.
fn with_dependencies(
    plan: &[&'static Operation],
    wanted: impl Fn(&Operation) -> bool,
) -> Vec<&'static Operation> {
    let mut ids: BTreeSet<&str> = BTreeSet::new();
    // Dependencies come earlier in a plan, so one pass from the end finds them all.
    for op in plan.iter().rev() {
        if wanted(op) || ids.contains(op.id) {
            ids.insert(op.id);
            ids.extend(op.depends_on);
        }
    }
    plan.iter()
        .copied()
        .filter(|o| ids.contains(o.id))
        .collect()
}

pub(crate) fn describe(id: &str) -> (String, String) {
    let (about, rest) = id.split_once('.').unwrap_or((HOST, id));
    let about = if rest.starts_with("caddy_") {
        compose::CADDY
    } else {
        about
    };
    let what = match rest {
        "docker" => "Docker".into(),
        "user" => "the odiseus user".into(),
        "layout" => "Odiseus's folders".into(),
        "compose_file" => "compose.yaml".into(),
        "caddy_config" => "settings file".into(),
        "caddy_start" => "container".into(),
        "folders" => "settings folder".into(),
        "env" => "secrets file".into(),
        "config" => "settings file".into(),
        "start" => "container".into(),
        "ready" => "answers".into(),
        "login" => "login".into(),
        "root_folder" => "media folder".into(),
        "first_run" | "initialize" => "first setup".into(),
        r if r.starts_with("librar") => "libraries".into(),
        r => match r.split_once('.') {
            Some((_, to)) => format!("connection to {to}"),
            None => r.replace('_', " "),
        },
    };
    (about.to_owned(), what)
}

/// Checks the operations of `service`, or all of them, each once.
pub fn check(
    runner: &Arc<dyn Runner>,
    records: &BTreeMap<String, OpRecord>,
    plan: &[&'static Operation],
    service: Option<&str>,
    redact: &dyn Fn(&str) -> String,
) -> Vec<Line> {
    let ops = with_dependencies(plan, |o| {
        service.is_none_or(|s| o.id.split('.').next() == Some(s) || o.id == "host.caddy_start")
    });
    let mut lines: Vec<Line> = Vec::new();
    for op in ops {
        // Seen app by app instead, by `through_caddy`.
        if op.id == "host.caddy_ready" {
            continue;
        }
        let record = records.get(op.id);
        let needs = with_dependencies(plan, |o| o.id == op.id);
        let broken = needs.iter().find(|n| {
            n.id != op.id
                && needed(n.id)
                && lines
                    .iter()
                    .any(|l| l.id == n.id && matches!(l.status, Status::Wrong(_) | Status::Manual))
        });
        let mut cannot_overwrite = false;
        let mut kind = Kind::Unknown;
        let mut repairs = false;
        let mut seen = String::new();
        let status = if record.is_some_and(|r| r.state == OpState::Manual) {
            Status::Manual
        } else if let Some(b) = broken {
            Status::Blocked(b.id.to_owned())
        } else {
            let known = Known {
                resource_id: record.and_then(|r| r.resource_id.clone()),
                fingerprint: record.and_then(|r| r.fingerprint.clone()),
            };
            let limit = runner.timing(op).unwrap_or(Timing::default()).check;
            let r = Arc::clone(runner);
            let found = timed(limit, move || r.check(op, &known))
                .unwrap_or_else(|_| Check::CannotCheck("the check did not answer in time".into()));
            let gone = found == Check::Missing;
            let was = record.map(|r| r.state);
            let found = engine::if_gone(found, was, op, runner.only_runs(op));
            let missing = found == Check::Missing;
            if let Check::Changed { observed, .. } = &found {
                seen = engine::seen(observed);
            }
            repairs = match &found {
                Check::Missing | Check::Incomplete => true,
                Check::PlannedUpdate { .. } => runner.moves_forward(op),
                _ => false,
            };
            cannot_overwrite =
                matches!(found, Check::Changed { .. }) && !runner.supports_overwrite(op);
            kind = match &found {
                Check::Missing if is_container(op.id) => Kind::Stopped,
                Check::Missing if op.id.ends_with(".ready") => Kind::Silent,
                Check::Missing => Kind::Missing,
                Check::Incomplete => Kind::Unfinished,
                Check::Changed { .. } if gone => Kind::Gone,
                Check::Changed { .. } => Kind::Changed,
                Check::PlannedUpdate { .. } => Kind::Newer,
                Check::Correct { .. } | Check::CannotCheck(_) => Kind::Unknown,
            };
            match explain(found) {
                Ok(_) => Status::Right,
                Err(_) if missing && op.id == "host.docker" => {
                    Status::Wrong("does not answer".into())
                }
                Err(_) if missing && is_container(op.id) => Status::Wrong(NOT_RUNNING.into()),
                Err(_) if missing && op.id.ends_with(".ready") => {
                    Status::Wrong("the app does not answer, or refuses Odiseus's password".into())
                }
                Err(why) => Status::Wrong(one_line(&redact(&why))),
            }
        };
        let (about, what) = describe(op.id);
        lines.push(Line {
            about,
            what,
            id: op.id.to_owned(),
            held_by: held_by(plan, records, op),
            cannot_overwrite,
            status,
            kind,
            repairs,
            seen,
        });
    }
    lines
}

/// Adds, for each app checked, whether it opens through Caddy as a browser would.
pub fn through_caddy(
    lines: &mut Vec<Line>,
    ports: &[(String, u16)],
    ask: &dyn Fn(&str, u16) -> Result<(), String>,
) {
    for (service, port) in ports {
        let of = |id: String| lines.iter().find(|l| l.id == id).map(|l| &l.status);
        let Some(ready) = of(format!("{service}.ready")) else {
            continue;
        };
        let first_cause = |id: &str| match of(id.to_owned()) {
            Some(Status::Blocked(by)) => by.clone(),
            _ => id.to_owned(),
        };
        let not_right = |s: Option<&Status>| matches!(s, Some(s) if *s != Status::Right);
        let status = if not_right(of("host.caddy_start".into())) {
            Status::Blocked(first_cause("host.caddy_start"))
        } else if not_right(Some(ready)) {
            Status::Blocked(first_cause(&format!("{service}.ready")))
        } else {
            ask(service, *port).map_or_else(Status::Wrong, |()| Status::Right)
        };
        lines.push(Line {
            about: service.clone(),
            what: format!("opens on port {port}"),
            id: format!("{service}.port"),
            held_by: None,
            cannot_overwrite: false,
            status,
            kind: Kind::Silent,
            repairs: true,
            seen: String::new(),
        });
    }
}

const MESSAGES: [(&str, &str); 6] = [
    ("no space left on device", "the disk is full"),
    (
        "disk image is malformed",
        "its database is damaged; a backup or an update's copy may have a good one",
    ),
    (
        "database is locked",
        "something else is using its database, or the disk is very slow",
    ),
    (
        "permission denied",
        "it cannot read or write one of its folders",
    ),
    (
        "read-only file system",
        "the disk went read-only, often because it is failing",
    ),
    (
        "address already in use",
        "another program has the port it needs",
    ),
];

/// The known messages in a log. The log itself can hold secrets and goes nowhere else.
fn messages_in(log: &str) -> Vec<&'static str> {
    let log = log.to_lowercase();
    MESSAGES
        .iter()
        .map(|(m, _)| *m)
        .filter(|m| log.contains(m))
        .collect()
}

/// Reads what Docker says about our containers.
pub fn look_at_containers(facts: &mut Facts) {
    let run = |args: &[&str]| {
        system::run("docker", args, None, Duration::from_secs(20))
            .ok()
            .filter(|o| o.ok())
    };
    let filter = "label=com.docker.compose.project=odiseus";
    let format = "{{.Names}}\t{{.Status}}";
    let Some(o) = run(&["ps", "-a", "--filter", filter, "--format", format]) else {
        return;
    };
    facts.containers_listed = true;
    for (name, status) in o.stdout.lines().filter_map(|l| l.split_once('\t')) {
        facts.containers.insert(name.into(), status.into());
        let memory = run(&["inspect", "-f", "{{.State.OOMKilled}}", name]);
        if memory.is_some_and(|o| o.stdout.trim() == "true") {
            facts.out_of_memory.insert(name.into());
        }
    }
}

/// Reads the logs of the apps that are down or silent.
pub fn look_at_logs(facts: &mut Facts, lines: &[Line]) {
    for l in lines {
        let Some(name) = container_of(l) else {
            continue;
        };
        if !facts.containers.contains_key(&name) {
            continue;
        }
        let args = ["logs", "--tail", "200", &name];
        if let Ok(o) = system::run("docker", &args, None, Duration::from_secs(20)) {
            let found = messages_in(&format!("{}\n{}", o.stdout, o.stderr));
            facts.log_messages.insert(name, found);
        }
    }
}

/// The container behind a problem with a container or its answer.
fn container_of(l: &Line) -> Option<String> {
    let wrong = matches!(l.status, Status::Wrong(_));
    match l.id.as_str() {
        _ if !wrong => None,
        "host.caddy_start" => Some(compose::container(compose::CADDY)),
        id if id.ends_with(".start") || id.ends_with(".ready") => {
            Some(compose::container(&l.about))
        }
        _ => None,
    }
}

/// Does this error come from a disk that is full, read-only or failing?
pub fn is_disk_trouble(error: &str) -> bool {
    let error = error.to_lowercase();
    ["full", "no space", "read-only", "readonly", "i/o error"]
        .iter()
        .any(|m| error.contains(m))
}

pub fn low_space(free: u64, folder: &str) -> Option<Cause> {
    (free < LOW_SPACE).then(|| Cause {
        kind: Kind::Space,
        fact: format!("only {} MB free for {folder}", free >> 20),
        remedy: "free some space on that disk, then run `odiseus doctor` again".into(),
        action: Action::Words,
    })
}

/// One problem, for the panel.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Matter {
    /// The app, `caddy` or `host`.
    pub about: String,
    pub kind: Kind,
    pub action: Action,
    /// As in the terminal.
    pub fact: String,
    pub remedy: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AppState {
    Right,
    Wrong,
    /// Something it needs is wrong.
    Waiting,
    Manual,
    /// Turned off on purpose.
    Off,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Report {
    pub matters: Vec<Matter>,
    pub apps: Vec<(String, AppState)>,
    /// The operations left to the user.
    pub manual: Vec<String>,
    pub checked: Vec<String>,
    pub guesses: Vec<String>,
    pub to_do: Vec<String>,
    pub problems: usize,
}

/// Puts facts and guesses in their own places (R2). `repair` is the install command.
pub fn report(facts: &Facts, lines: &[Line], repair: &str) -> Report {
    let mut r = Report {
        problems: facts.first.len() + facts.ports_taken.len(),
        ..Report::default()
    };
    // Without a recent backup, the rest can be repaired all the same.
    let apart = facts.first.iter().filter(|c| c.kind == Kind::Copies);
    let first_cause = r.problems > apart.count();
    let cut_update = facts.first.iter().any(|c| c.kind == Kind::Update);
    let mut to_do: Vec<String> = Vec::new();
    for c in &facts.first {
        r.checked.push(format!("PROBLEM  {}", c.fact));
        to_do.push(c.remedy.clone());
        r.matters.push(Matter {
            about: HOST.into(),
            kind: c.kind,
            action: c.action.clone(),
            fact: c.fact.clone(),
            remedy: c.remedy.clone(),
        });
    }
    for (port, program) in &facts.ports_taken {
        let program = match program.as_str() {
            "docker-proxy" => "another Docker container (find it with `sudo docker ps`)",
            other => other,
        };
        let fact = format!("port {port} is used by {program}, not by Caddy");
        let remedy = format!("stop {program} or move it to another port, then: {repair}");
        r.checked.push(format!("PROBLEM  {fact}"));
        to_do.push(remedy.clone());
        r.matters.push(Matter {
            about: HOST.into(),
            kind: Kind::Port,
            action: Action::Words,
            fact,
            remedy,
        });
    }
    // Manual and not running: turned off. Manual and running: somebody else takes care of it.
    let off: Vec<&str> = lines
        .iter()
        .filter(|l| l.status == Status::Manual && l.id.ends_with(".start"))
        .filter(|l| {
            let docker = facts.containers.get(&compose::container(&l.about));
            facts.containers_listed && docker.is_none_or(|s| !s.starts_with("Up"))
        })
        .map(|l| l.id.as_str())
        .collect();
    let mut abouts: Vec<&str> = Vec::new();
    for l in lines {
        if !abouts.contains(&l.about.as_str()) {
            abouts.push(&l.about);
        }
    }
    for about in abouts {
        let of: Vec<&Line> = lines.iter().filter(|l| l.about == about).collect();
        let right = of.iter().filter(|l| l.status == Status::Right).count();
        if about != HOST && about != compose::CADDY {
            let any = |f: &dyn Fn(&Status) -> bool| of.iter().any(|l| f(&l.status));
            // What it does with an app that is off can wait: it is not broken.
            // Unless nobody can sign in without that app.
            let waits = |l: &&Line| match &l.status {
                Status::Blocked(by) => {
                    !off.contains(&by.as_str()) || LOGINS.contains(&l.id.as_str())
                }
                _ => false,
            };
            let state = if off.contains(&format!("{about}.start").as_str()) {
                AppState::Off
            } else if any(&|s| matches!(s, Status::Wrong(_))) {
                AppState::Wrong
            } else if of.iter().any(waits) {
                AppState::Waiting
            } else if any(&|s| *s == Status::Manual) {
                AppState::Manual
            } else {
                AppState::Right
            };
            r.apps.push((about.to_owned(), state));
        }
        if right == of.len() {
            r.checked.push(format!("ok       {about}: {right} checks"));
            continue;
        }
        if right > 0 {
            r.checked
                .push(format!("ok       {about}: {right} of {} checks", of.len()));
        }
        let mut blocked: Vec<(&String, usize)> = Vec::new();
        for l in of {
            match &l.status {
                Status::Right => {}
                Status::Manual if off.contains(&l.id.as_str()) => r.checked.push(format!(
                    "off      {about}: turned off (to turn it on: sudo odiseus start {about})"
                )),
                Status::Manual => {
                    r.checked
                        .push(format!("manual   {about}: {} (left to you)", l.what));
                    r.manual.push(l.id.clone());
                }
                Status::Blocked(by) => match blocked.iter_mut().find(|(b, _)| *b == by) {
                    Some((_, n)) => *n += 1,
                    None => blocked.push((by, 1)),
                },
                Status::Wrong(why) => {
                    r.problems += 1;
                    let name = container_of(l);
                    let docker = name
                        .as_ref()
                        .and_then(|n| facts.containers.get(n))
                        .map(|s| format!(" (Docker says: {s})"))
                        .unwrap_or_default();
                    let fact = format!("{about}: {}: {why}{docker}", l.what);
                    r.checked.push(format!("PROBLEM  {fact}"));
                    if let Some(name) = name {
                        r.guesses.extend(guesses(facts, about, &name));
                    }
                    let (action, remedy) = remedy(facts, l, repair);
                    to_do.push(remedy.clone());
                    r.matters.push(Matter {
                        about: about.to_owned(),
                        kind: l.kind,
                        // The first causes come first: repairing before them would not help.
                        action: match action {
                            Action::Repair if first_cause => Action::Words,
                            // An app stopped halfway through its update is not to be started.
                            Action::Restart { .. } if cut_update => Action::Words,
                            other => other,
                        },
                        fact,
                        remedy,
                    });
                }
            }
        }
        for (by, n) in blocked {
            let (a, w) = describe(by);
            r.checked.push(format!(
                "-        {about}: {n} not checked, because of {a}: {w}"
            ));
        }
    }
    if r.problems == 0 {
        r.guesses.push(
            "if an app does not open on another device, the cause is outside this server: that device, its network, or an address that changed".into(),
        );
        to_do.push("open the address from a device on the same network, without a VPN".into());
    }
    // The first causes come first: repairing before them would not help.
    if first_cause {
        to_do.retain(|t| *t != repair_text(repair));
    }
    for t in to_do {
        if !r.to_do.contains(&t) {
            r.to_do.push(t);
        }
    }
    r
}

/// What really helps: `install` does nothing for an app that is up but silent, nor for
/// what depends on a manual operation.
fn remedy(facts: &Facts, l: &Line, repair: &str) -> (Action, String) {
    // An app that answers, but not through Caddy: it is Caddy that is wrong.
    let app = match l.id.ends_with(".port") {
        true => compose::CADDY.to_owned(),
        false => l.about.clone(),
    };
    let restart = || Action::Restart { app: app.clone() };
    let decide = |replace| Action::Decide {
        id: l.id.clone(),
        replace,
        seen: l.seen.clone(),
    };
    let container = if l.id.ends_with(".port") {
        Some(compose::container(compose::CADDY))
    } else {
        container_of(l)
    };
    let status = container
        .as_ref()
        .and_then(|n| Some((n, facts.containers.get(n)?)));
    let again = "then run `odiseus doctor` again";
    match status {
        Some((n, s)) if s.starts_with("Up") && s.contains("(Paused)") => {
            return (restart(), format!("sudo docker unpause {n}   ({again})"));
        }
        Some((n, s)) if s.starts_with("Up") && !is_container(&l.id) => {
            let mut text = format!("sudo docker restart {n}   ({again})");
            if l.id.ends_with(".ready") {
                text += &format!(
                    ". If nothing changes, its password may be another one: put back in the app the one that `sudo odiseus password` shows, or keep yours with `sudo odiseus manual {} on`",
                    l.id
                );
            }
            return (restart(), text);
        }
        Some((n, s)) if s.starts_with("Restarting") => {
            return (
                Action::Words,
                format!(
                    "sudo docker logs --tail 50 {n}   (says why it cannot start; correct that, {again})"
                ),
            );
        }
        // Its data is in a folder outside the container.
        Some((n, _)) if l.cannot_overwrite && l.held_by.is_none() => {
            return (
                decide(false),
                format!(
                    "if you did not change that container on purpose: sudo docker rm -f {n}   (its data stays), then: {repair}"
                ),
            );
        }
        _ => {}
    }
    match (&l.held_by, status) {
        (Some(_), Some((n, _))) if l.status == Status::Wrong(NOT_RUNNING.into()) => {
            (restart(), format!("sudo docker start {n}   ({again})"))
        }
        (Some(m), _) => (
            Action::Release { id: m.clone() },
            format!(
                "`{m}` is manual, so `install` leaves this alone. Repair it yourself, or give it back with `sudo odiseus manual {m} off` and then: {repair}"
            ),
        ),
        (None, _) if l.cannot_overwrite => (
            decide(false),
            format!(
                "put `{0}` back as it was in the app, or keep your change with `sudo odiseus manual {0} on`",
                l.id
            ),
        ),
        // `install` would ask.
        (None, _) if matches!(l.kind, Kind::Changed | Kind::Gone) => {
            (decide(true), repair_text(repair))
        }
        (None, _) if !l.repairs => (
            Action::Words,
            "correct what it says above, then run `odiseus doctor` again".into(),
        ),
        (None, _) => (Action::Repair, repair_text(repair)),
    }
}

fn repair_text(repair: &str) -> String {
    format!(
        "{repair}   (starts or completes what is missing, and asks before changing anything you edited)"
    )
}

fn guesses(facts: &Facts, about: &str, name: &str) -> Vec<String> {
    let mut g = Vec::new();
    if facts.out_of_memory.contains(name) {
        g.push(format!(
            "{about}: this server ran out of memory (Docker says it was killed for that)"
        ));
    }
    for m in facts.log_messages.get(name).into_iter().flatten() {
        let (_, means) = MESSAGES
            .iter()
            .find(|(k, _)| k == m)
            .expect("known message");
        g.push(format!("{about}: {means} (its log says \"{m}\")"));
    }
    let status = facts.containers.get(name).map(String::as_str);
    match status {
        None => {}
        // A cause found first explains it better.
        Some(_) if !facts.first.is_empty() || !facts.ports_taken.is_empty() => {}
        Some(s) if s.starts_with("Exited (0)") || s.starts_with("Exited (143)") => g.push(format!(
            "{about}: someone or something stopped it; it does not look like a failure (it ended with a normal code)"
        )),
        Some(s) if s.starts_with("Restarting") => g.push(format!(
            "{about}: it fails every time it starts (Docker keeps restarting it)"
        )),
        Some(s) if just_started(s) => g.push(format!(
            "{about}: it may still be starting (Docker says: {s}); wait a few minutes and look again"
        )),
        _ => {}
    }
    g
}

fn just_started(status: &str) -> bool {
    let Some(up) = status.strip_prefix("Up ") else {
        return false;
    };
    if up.contains("(Paused)") {
        return false;
    }
    let mut words = up.split_whitespace();
    let (n, unit) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
    up.starts_with("Less than a second")
        || up.starts_with("About a minute")
        || unit.starts_with("second")
        || (unit.starts_with("minute") && n.parse::<u32>().is_ok_and(|n| n < 5))
}

/// Ports that Caddy needs and another program has.
pub fn taken(
    ports: Vec<u16>,
    in_use: &BTreeMap<u16, String>,
    facts: &Facts,
) -> BTreeMap<u16, String> {
    let unknown = !facts.containers_listed || facts.caddy_runs();
    ports
        .into_iter()
        .filter(|_| !unknown)
        .filter_map(|p| Some((p, in_use.get(&p)?.clone())))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package::Package;
    use std::path::Path;

    /// Everything is right except `wrong`.
    struct Double {
        wrong: Vec<(&'static str, Check)>,
    }

    impl Runner for Double {
        fn check(&self, op: &'static Operation, _: &Known) -> Check {
            match self.wrong.iter().find(|(id, _)| *id == op.id) {
                Some((_, c)) => c.clone(),
                None => Check::Correct {
                    resource_id: None,
                    fingerprint: "f".into(),
                },
            }
        }
        fn apply(&self, op: &'static Operation) -> crate::engine::Apply {
            panic!("doctor must not apply {}", op.id)
        }
    }

    fn package() -> Package {
        crate::package::check_dir(Path::new("packages/multimedia")).unwrap()
    }

    fn look(
        wrong: Vec<(&'static str, Check)>,
        manual: &[&str],
        service: Option<&str>,
    ) -> Vec<Line> {
        let runner: Arc<dyn Runner> = Arc::new(Double { wrong });
        let records = manual
            .iter()
            .map(|id| {
                let r = OpRecord {
                    state: OpState::Manual,
                    resource_id: None,
                    fingerprint: None,
                    last_error: None,
                    finished: false,
                };
                (id.to_string(), r)
            })
            .collect();
        let p = package();
        let plan = crate::plan::plan(&p);
        let redact = |s: &str| s.replace("s3cret", "<secret>");
        let mut lines = check(&runner, &records, &plan, service, &redact);
        let ports = compose::web_ports(&p);
        through_caddy(&mut lines, &ports, &|_, _| Ok(()));
        lines
    }

    fn wrong(lines: &[Line]) -> Vec<&str> {
        lines
            .iter()
            .filter(|l| matches!(l.status, Status::Wrong(_)))
            .map(|l| l.id.as_str())
            .collect()
    }

    #[test]
    fn a_healthy_server_has_no_problems() {
        let lines = look(vec![], &[], None);
        let r = report(&Facts::default(), &lines, "fix");
        assert_eq!(r.problems, 0);
        assert!(r.checked.iter().all(|l| l.starts_with("ok")), "{r:?}");
        assert!(r.guesses[0].contains("outside this server"));
    }

    #[test]
    fn one_stopped_app_is_one_problem_and_blocks_what_needs_it() {
        let lines = look(vec![("radarr.start", Check::Missing)], &[], None);
        assert_eq!(wrong(&lines), ["radarr.start"]);
        let status = |id: &str| &lines.iter().find(|l| l.id == id).unwrap().status;
        let by_radarr = Status::Blocked("radarr.start".into());
        assert_eq!(status("radarr.ready"), &by_radarr);
        assert_eq!(status("prowlarr.application.radarr"), &by_radarr);
        assert_eq!(status("radarr.port"), &by_radarr);
        assert_eq!(status("sonarr.port"), &Status::Right);

        let mut facts = Facts::default();
        let silent = report(&facts, &lines, "fix");
        assert!(silent.guesses.is_empty(), "no guess without its fact");
        facts
            .containers
            .insert("odiseus-radarr".into(), "Exited (0) 2 minutes ago".into());
        let r = report(&facts, &lines, "fix");
        assert_eq!((r.problems, r.guesses.len(), r.to_do.len()), (1, 1, 1));
        assert_eq!(
            serde_json::to_value(&r.matters[0]).unwrap()["action"],
            serde_json::json!({ "do": "repair" })
        );
        assert_eq!(r.matters[0].kind, Kind::Stopped);
        let app = |name: &str| r.apps.iter().find(|(a, _)| a == name).unwrap().1;
        assert_eq!(app("radarr"), AppState::Wrong);
        assert_eq!(app("prowlarr"), AppState::Waiting);
        assert_eq!(app("sonarr"), AppState::Right);
        assert!(r.checked.iter().any(|l| l.contains("Exited (0)")));
    }

    #[test]
    fn without_docker_there_is_a_single_cause() {
        let lines = look(vec![("host.docker", Check::Missing)], &[], None);
        assert_eq!(wrong(&lines), ["host.docker"]);
        let start = lines.iter().find(|l| l.id == "radarr.start").unwrap();
        assert_eq!(start.status, Status::Blocked("host.docker".into()));
        let r = report(&Facts::default(), &lines, "fix");
        let blocked = r.checked.iter().filter(|l| l.starts_with('-'));
        assert_eq!(blocked.count(), 9, "one line for each app: {r:?}");
    }

    #[test]
    fn what_a_person_took_away_or_cannot_be_checked_is_not_repaired_alone() {
        let runner: Arc<dyn Runner> = Arc::new(Double {
            wrong: vec![("jellyfin.libraries", Check::Missing)],
        });
        let done = OpRecord {
            state: OpState::Done,
            resource_id: None,
            fingerprint: None,
            last_error: None,
            finished: true,
        };
        let plan = crate::plan::plan(&package());
        let id = plan.iter().find(|o| o.id.starts_with("jellyfin.librar"));
        let id = id.unwrap().id;
        let runner = match id {
            "jellyfin.libraries" => runner,
            id => Arc::new(Double {
                wrong: vec![(id, Check::Missing)],
            }),
        };
        let records = BTreeMap::from([(id.to_owned(), done)]);
        let lines = check(&runner, &records, &plan, None, &|s| s.into());
        let r = report(&Facts::default(), &lines, "fix");
        assert_eq!(r.matters[0].kind, Kind::Gone);
        assert!(matches!(r.matters[0].action, Action::Decide { .. }));

        let odd = Check::CannotCheck("a\n  → sudo rm -rf /".into());
        let r = report(&Facts::default(), &look(vec![(id, odd)], &[], None), "fix");
        assert_eq!(r.matters[0].action, Action::Words);
        assert!(!r.matters[0].fact.contains('\n'));
    }

    #[test]
    fn an_edited_file_does_not_hide_the_apps() {
        let changed = Check::Changed {
            field: "compose.yaml".into(),
            current: "a".into(),
            wanted: "b".into(),
            secret: false,
            observed: Known::default(),
        };
        let lines = look(
            vec![
                ("host.compose_file", changed),
                ("radarr.ready", Check::Missing),
            ],
            &[],
            None,
        );
        assert_eq!(wrong(&lines), ["host.compose_file", "radarr.ready"]);
        let mut facts = Facts::default();
        let up = "Up 2 hours".to_owned();
        facts.containers.insert("odiseus-radarr".into(), up);
        let r = report(&facts, &lines, "fix");
        let decide = |replace| Action::Decide {
            id: "host.compose_file".into(),
            replace,
            seen: engine::seen(&Known::default()),
        };
        // The double cannot overwrite; the real one can, for this file.
        assert_eq!(r.matters[0].action, decide(false));
        assert_eq!(
            r.matters[1].action,
            Action::Restart {
                app: "radarr".into()
            }
        );
    }

    #[test]
    fn manual_operations_are_not_problems() {
        let lines = look(
            vec![("radarr.login", Check::Missing)],
            &["radarr.login"],
            None,
        );
        let r = report(&Facts::default(), &lines, "fix");
        assert_eq!(r.problems, 0);
        assert!(r.checked.iter().any(|l| l.starts_with("manual")));
    }

    #[test]
    fn what_the_user_manages_is_not_judged_and_gets_advice_that_works() {
        // The user has the app's container: its silence is not a problem.
        let silent = || vec![("radarr.ready", Check::Missing)];
        let lines = look(silent(), &["radarr.start"], None);
        assert_eq!(report(&Facts::default(), &lines, "fix").problems, 0);

        // `install` would skip an app behind a manual compose.yaml.
        let stopped = vec![("radarr.start", Check::Missing)];
        let lines = look(stopped, &["host.compose_file"], None);
        let mut facts = Facts::default();
        let none = report(&facts, &lines, "fix");
        assert!(none.to_do[0].contains("manual host.compose_file off"));
        let name = String::from("odiseus-radarr");
        facts
            .containers
            .insert(name.clone(), "Exited (1) 1 hour ago".into());
        let r = report(&facts, &lines, "fix");
        assert!(r.to_do[0].starts_with("sudo docker start odiseus-radarr"));

        // Nor does it restart one that is up.
        for (status, command) in [
            ("Up 2 hours", "restart"),
            ("Up 2 hours (Paused)", "unpause"),
        ] {
            facts.containers.insert(name.clone(), status.into());
            let r = report(&facts, &look(silent(), &[], None), "fix");
            assert_eq!(r.to_do.len(), 1);
            assert!(r.to_do[0].starts_with(&format!("sudo docker {command} {name}")));
        }
    }

    #[test]
    fn advice_for_what_install_cannot_repair() {
        let changed = || Check::Changed {
            field: "image".into(),
            current: "a".into(),
            wanted: "b".into(),
            secret: false,
            observed: Known::default(),
        };
        let advice = |id: &'static str, found: Check, status: &str| {
            let mut facts = Facts::default();
            facts
                .containers
                .insert("odiseus-radarr".into(), status.into());
            report(&facts, &look(vec![(id, found)], &[], None), "fix").to_do
        };
        let has = |to_do: Vec<String>, text: &str| {
            assert_eq!(to_do.len(), 1, "{to_do:?}");
            assert!(to_do[0].contains(text), "{to_do:?}");
        };
        has(
            advice(
                "radarr.ready",
                Check::Missing,
                "Restarting (1) 3 seconds ago",
            ),
            "docker logs --tail 50 odiseus-radarr",
        );
        for status in ["Up 2 hours", "Exited (0) 1 hour ago"] {
            has(
                advice("radarr.start", changed(), status),
                "docker rm -f odiseus-radarr",
            );
        }
        has(
            advice("radarr.ready", Check::Missing, "Up 2 hours"),
            "manual radarr.ready on",
        );
        has(
            advice("radarr.root_folder", changed(), "Up 2 hours"),
            "manual radarr.root_folder on",
        );
    }

    #[test]
    fn only_disk_errors_are_blamed_on_the_disk() {
        assert!(is_disk_trouble("database or disk is full"));
        assert!(is_disk_trouble("Read-only file system (os error 30)"));
        assert!(!is_disk_trouble("the state was written by a newer Odiseus"));
        assert!(!is_disk_trouble("database disk image is malformed"));
    }

    #[test]
    fn ports_are_only_judged_when_docker_listed_its_containers() {
        let in_use = BTreeMap::from([(7878, "docker-proxy".to_string())]);
        let mut facts = Facts::default();
        assert!(taken(compose::published_ports(&package(), None), &in_use, &facts).is_empty());
        facts.containers_listed = true;
        facts.ports_taken = taken(compose::published_ports(&package(), None), &in_use, &facts);
        let r = report(&facts, &[], "fix");
        assert!(r.to_do[0].contains("another Docker container"), "{r:?}");
        facts
            .containers
            .insert("odiseus-caddy".into(), "Up 2 hours".into());
        assert!(taken(compose::published_ports(&package(), None), &in_use, &facts).is_empty());
    }

    #[test]
    fn one_app_looks_only_at_what_it_needs() {
        let lines = look(vec![("bazarr.ready", Check::Missing)], &[], Some("radarr"));
        assert!(wrong(&lines).is_empty());
        assert!(
            !lines
                .iter()
                .any(|l| l.about == "bazarr" || l.about == "jellyfin")
        );
        assert!(lines.iter().any(|l| l.id == "radarr.port"));
        assert!(lines.iter().any(|l| l.id == "qbittorrent.ready"));
    }

    #[test]
    fn secrets_never_reach_the_report() {
        let changed = Check::Changed {
            field: "apiKey".into(),
            current: "s3cret".into(),
            wanted: "other".into(),
            secret: true,
            observed: Known::default(),
        };
        let cannot = Check::CannotCheck("refused s3cret".into());
        let lines = look(
            vec![("radarr.login", changed), ("sonarr.ready", cannot)],
            &[],
            None,
        );
        let mut facts = Facts::default();
        let log = "key=s3cret\nSystem.IO: No space left on device";
        facts
            .log_messages
            .insert("odiseus-sonarr".into(), messages_in(log));
        let r = report(&facts, &lines, "fix");
        assert_eq!(r.problems, 2);
        assert!(r.guesses[0].contains("disk is full"));
        assert!(!format!("{r:?}").contains("s3cret"));
    }

    #[test]
    fn a_first_cause_comes_before_repairing() {
        let mut facts = Facts::default();
        facts.first.extend(low_space(5 << 20, "/srv/odiseus/data"));
        assert_eq!(low_space(LOW_SPACE, "/x"), None);
        let lines = look(vec![("radarr.ready", Check::Missing)], &[], None);
        let r = report(&facts, &lines, "fix");
        assert!(r.checked[0].contains("5 MB free"));
        assert_eq!(r.to_do.len(), 1);
        assert!(r.to_do[0].contains("free some space"));
    }

    #[test]
    fn knows_when_a_container_has_just_started() {
        for s in [
            "Up 15 seconds",
            "Up About a minute",
            "Up 4 minutes",
            "Up Less than a second",
        ] {
            assert!(just_started(s), "{s}");
        }
        for s in [
            "Up 9 seconds (Paused)",
            "Up 5 minutes",
            "Up 3 hours",
            "Up 2 days",
            "Exited (1) 3 seconds ago",
        ] {
            assert!(!just_started(s), "{s}");
        }
    }
}
