//! Reading and checking a package (`package.toml`).
//!
//! Spec: docs/specs/package-format.md. The check collects every problem it can find
//! instead of stopping at the first one. Only a TOML syntax error stops it.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::ops::Range;

use serde::Deserialize;
use toml::Spanned;

use crate::adapters::{self, Adapter, FOLDER_ROLES, Operation};

/// One problem found in a package, with the line it is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// 1-based line in `package.toml`, when known.
    pub line: Option<usize>,
    pub message: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(l) => write!(f, "package.toml:{l}: error: {}", self.message),
            None => write!(f, "package.toml: error: {}", self.message),
        }
    }
}

/// A package that passed every check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    pub version: semver::Version,
    pub description: String,
    pub services: Vec<Service>,
    pub folders: Vec<Folder>,
    pub connections: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    pub name: String,
    pub app: String,
    pub image: String,
    pub web_port: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    pub role: String,
    pub default: String,
}

impl Folder {
    /// Does it have what nobody can download again?
    pub fn is_kept(&self) -> bool {
        adapters::KEPT_ROLES.contains(&self.role.as_str())
    }
}

// ---- Raw shape, as written. Every field is optional so a missing key becomes a
// ---- problem with a line instead of stopping the whole parse.

type Extra = BTreeMap<String, toml::Value>;

#[derive(Deserialize)]
struct RawFile {
    package: Option<Spanned<RawMeta>>,
    #[serde(default)]
    service: Vec<Spanned<RawService>>,
    #[serde(default)]
    folder: Vec<Spanned<RawFolder>>,
    #[serde(default)]
    connection: Vec<Spanned<RawConnection>>,
    #[serde(flatten)]
    extra: Extra,
}

#[derive(Deserialize)]
struct RawMeta {
    name: Option<Spanned<toml::Value>>,
    version: Option<Spanned<toml::Value>>,
    description: Option<Spanned<toml::Value>>,
    min_odiseus: Option<Spanned<toml::Value>>,
    #[serde(flatten)]
    extra: Extra,
}

#[derive(Deserialize)]
struct RawService {
    name: Option<Spanned<toml::Value>>,
    app: Option<Spanned<toml::Value>>,
    image: Option<Spanned<toml::Value>>,
    web_port: Option<Spanned<toml::Value>>,
    #[serde(flatten)]
    extra: Extra,
}

#[derive(Deserialize)]
struct RawFolder {
    role: Option<Spanned<toml::Value>>,
    default: Option<Spanned<toml::Value>>,
    #[serde(flatten)]
    extra: Extra,
}

#[derive(Deserialize)]
struct RawConnection {
    from: Option<Spanned<toml::Value>>,
    to: Option<Spanned<toml::Value>>,
    #[serde(flatten)]
    extra: Extra,
}

/// Keys a container definition could use to escape its sandbox (R4).
/// The format has none of them, so they are unknown keys anyway; naming them
/// gives a clearer message.
const FORBIDDEN: &[(&str, &str)] = &[
    ("privileged", "privileged mode is not allowed"),
    ("network_mode", "host networking is not allowed"),
    ("network", "host networking is not allowed"),
    ("devices", "access to host devices is not allowed"),
    ("cap_add", "extra capabilities are not allowed"),
    ("capabilities", "extra capabilities are not allowed"),
    ("volumes", "mounts are decided by Odiseus, not by packages"),
    ("mounts", "mounts are decided by Odiseus, not by packages"),
    ("ports", "only Caddy publishes ports"),
    ("publish", "only Caddy publishes ports"),
    (
        "docker_socket",
        "access to the Docker socket is not allowed",
    ),
    ("user", "the user apps run as is decided by Odiseus"),
];

/// Words that mark a key as holding a secret (R3).
const SECRET_WORDS: &[&str] = &[
    "password", "passwd", "secret", "token", "apikey", "api_key", "key",
];

struct Checker<'a> {
    text: &'a str,
    problems: Vec<Problem>,
}

impl<'a> Checker<'a> {
    fn line_of(&self, offset: usize) -> usize {
        self.text[..offset.min(self.text.len())]
            .bytes()
            .filter(|b| *b == b'\n')
            .count()
            + 1
    }

    fn at(&mut self, span: &Range<usize>, message: impl Into<String>) {
        let line = self.line_of(span.start);
        self.problems.push(Problem {
            line: Some(line),
            message: message.into(),
        });
    }

    fn nowhere(&mut self, message: impl Into<String>) {
        self.problems.push(Problem {
            line: None,
            message: message.into(),
        });
    }

    /// Line of `key = ...` in the table starting at `table`, or the table's first line.
    /// The table runs until the next table header, whatever span the parser reports.
    /// For the top level (`table` starting at 0), headers `[key]` and `[[key]]` count too.
    fn key_line(&self, table: &Range<usize>, key: &str) -> usize {
        if table.start == 0 {
            let mut offset = 0;
            for l in self.text.split_inclusive('\n') {
                let t = l.trim();
                let header = t == format!("[{key}]") || t == format!("[[{key}]]");
                let assign = t
                    .strip_prefix(key)
                    .is_some_and(|r| r.trim_start().starts_with(['=', '.']));
                if header || assign {
                    return self.line_of(offset);
                }
                offset += l.len();
            }
        }
        let start = table.start.min(self.text.len());
        let mut offset = start;
        for (i, l) in self.text[start..].split_inclusive('\n').enumerate() {
            let t = l.trim_start();
            if i > 0 && t.starts_with('[') {
                break;
            }
            if let Some(rest) = t.strip_prefix(key)
                && rest.trim_start().starts_with('=')
            {
                return self.line_of(offset);
            }
            offset += l.len();
        }
        self.line_of(start)
    }

    fn extras(&mut self, table: &Range<usize>, extra: &Extra, place: &str) {
        for (key, value) in extra {
            let line = Some(self.key_line(table, key));
            let lower = key.to_ascii_lowercase();
            let message = if let Some((_, why)) = FORBIDDEN.iter().find(|(k, _)| *k == lower) {
                format!("`{key}` in {place}: {why}")
            } else if value.is_str() && SECRET_WORDS.iter().any(|w| lower.contains(w)) {
                format!(
                    "`{key}` in {place}: secrets must never be written in a package; Odiseus generates them"
                )
            } else {
                format!("unknown key `{key}` in {place}")
            };
            self.problems.push(Problem { line, message });
        }
    }

    /// A required text key: reports it missing or of the wrong type.
    fn required(
        &mut self,
        table: &Range<usize>,
        value: &Option<Spanned<toml::Value>>,
        key: &str,
        place: &str,
    ) -> Option<Spanned<String>> {
        match value {
            None => {
                self.at(table, format!("missing `{key}` in {place}"));
                None
            }
            Some(v) => match v.get_ref().as_str() {
                Some(s) => Some(Spanned::new(v.span(), s.to_owned())),
                None => {
                    self.at(&v.span(), format!("`{key}` in {place} must be text"));
                    None
                }
            },
        }
    }
}

/// `[a-z][a-z0-9-]{0,31}`.
pub fn valid_service_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && name.len() <= 32
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        // Reserved for Odiseus's own reverse proxy and for the VPN of the downloads.
        && name != crate::compose::CADDY
        && name != crate::protection::SERVICE
}

/// The name of a package is the name of a file.
fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && name.len() <= 64
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        // What the first versions called the file of any package.
        && name != "package"
}

/// Reads and checks `package.toml` text. Returns the package, or every problem found.
pub fn check(text: &str) -> Result<Package, Vec<Problem>> {
    let raw: RawFile = match toml::from_str(text) {
        Ok(r) => r,
        Err(e) => {
            let line = e
                .span()
                .map(|s| text[..s.start.min(text.len())].matches('\n').count() + 1);
            return Err(vec![Problem {
                line,
                message: format!("not valid TOML: {}", e.message()),
            }]);
        }
    };
    let mut c = Checker {
        text,
        problems: Vec::new(),
    };

    c.extras(&(0..text.len()), &raw.extra, "the top level");

    // [package]
    let mut meta_out = None;
    match &raw.package {
        None => c.nowhere("missing [package] table"),
        Some(meta) => {
            let span = meta.span();
            let m = meta.get_ref();
            c.extras(&span, &m.extra, "[package]");
            let name = c
                .required(&span, &m.name, "name", "[package]")
                .and_then(|n| {
                    if valid_name(n.get_ref()) {
                        return Some(n.clone().into_inner());
                    }
                    c.at(
                        &n.span(),
                        format!(
                            "`{}` cannot be the name of a package: use up to 64 letters, digits, `-` and `_`",
                            n.get_ref()
                        ),
                    );
                    None
                });
            let version = c
                .required(&span, &m.version, "version", "[package]")
                .and_then(|v| match semver::Version::parse(v.get_ref()) {
                    Ok(ver) => Some(ver),
                    Err(_) => {
                        c.at(
                            &v.span(),
                            format!("`version` is not a semver version: {}", v.get_ref()),
                        );
                        None
                    }
                });
            let description = c
                .required(&span, &m.description, "description", "[package]")
                .map(Spanned::into_inner);
            if let Some(min) = c.required(&span, &m.min_odiseus, "min_odiseus", "[package]") {
                match semver::Version::parse(min.get_ref()) {
                    Err(_) => c.at(
                        &min.span(),
                        format!("`min_odiseus` is not a semver version: {}", min.get_ref()),
                    ),
                    Ok(min_v) => {
                        let running = semver::Version::parse(env!("CARGO_PKG_VERSION"))
                            .expect("crate version is semver");
                        if min_v > running {
                            c.at(
                                &min.span(),
                                format!("needs Odiseus {min_v} or newer; this is {running}"),
                            );
                        }
                    }
                }
            }
            if let (Some(name), Some(version), Some(description)) = (name, version, description) {
                meta_out = Some((name, version, description));
            }
        }
    }

    // [[folder]]
    let mut folders = Vec::new();
    let mut roles_seen: HashMap<String, usize> = HashMap::new();
    for f in &raw.folder {
        let span = f.span();
        let r = f.get_ref();
        c.extras(&span, &r.extra, "[[folder]]");
        let role = c.required(&span, &r.role, "role", "[[folder]]");
        let default = c.required(&span, &r.default, "default", "[[folder]]");
        if let Some(role) = &role {
            let v = role.get_ref();
            if !FOLDER_ROLES.contains(&v.as_str()) {
                c.at(
                    &role.span(),
                    format!(
                        "unknown folder role `{v}`; known roles: {}",
                        FOLDER_ROLES.join(", ")
                    ),
                );
            } else if let Some(first) = roles_seen.insert(v.clone(), c.line_of(role.span().start)) {
                c.at(
                    &role.span(),
                    format!("folder role `{v}` is declared twice (first on line {first})"),
                );
            }
        }
        if let Some(d) = &default {
            let v = d.get_ref();
            if v.is_empty()
                || v.starts_with('/')
                || v.split(['/', '\\']).any(|p| p == "..")
                || v.contains(':')
            {
                c.at(
                    &d.span(),
                    format!("folder path `{v}` must be relative to the data root, without `..`"),
                );
            }
        }
        if let (Some(role), Some(default)) = (role, default) {
            folders.push(Folder {
                role: role.get_ref().clone(),
                default: default.get_ref().clone(),
            });
        }
    }

    // [[service]]
    let mut services = Vec::new();
    let mut by_name: HashMap<String, &'static Adapter> = HashMap::new();
    let mut names_seen: HashMap<String, usize> = HashMap::new();
    let mut apps_seen: HashMap<String, usize> = HashMap::new();
    for s in &raw.service {
        let span = s.span();
        let r = s.get_ref();
        c.extras(&span, &r.extra, "[[service]]");
        let name = c.required(&span, &r.name, "name", "[[service]]");
        let app = c.required(&span, &r.app, "app", "[[service]]");
        let image = c.required(&span, &r.image, "image", "[[service]]");

        // Names become folder names, container names and YAML keys.
        if let Some(n) = &name
            && !valid_service_name(n.get_ref())
        {
            c.at(
                &n.span(),
                format!(
                    "service name `{}` must start with a lowercase letter and use only a-z, 0-9 and -, up to 32 characters, and not be `caddy`",
                    n.get_ref()
                ),
            );
        }
        if let Some(n) = &name
            && let Some(first) = names_seen.insert(n.get_ref().clone(), c.line_of(n.span().start))
        {
            c.at(
                &n.span(),
                format!(
                    "service `{}` is declared twice (first on line {first})",
                    n.get_ref()
                ),
            );
        }
        // Operation ids are per app, so v0.1 allows one service per app.
        if let Some(a) = &app
            && let Some(first) = apps_seen.insert(a.get_ref().clone(), c.line_of(a.span().start))
        {
            c.at(
                &a.span(),
                format!(
                    "app `{}` is used by two services (first on line {first}); only one is allowed",
                    a.get_ref()
                ),
            );
        }
        let adapter = app.as_ref().and_then(|a| {
            let found = adapters::find(a.get_ref());
            if found.is_none() {
                c.at(
                    &a.span(),
                    format!("no built-in adapter for app `{}`", a.get_ref()),
                );
            }
            found
        });
        if let (Some(img), Some(adapter)) = (&image, adapter) {
            check_image(&mut c, img, adapter);
        }
        let web_port = r.web_port.as_ref().and_then(|p| {
            match p.get_ref().as_integer().and_then(|i| u16::try_from(i).ok()) {
                Some(v) if v > 0 => Some(v),
                _ => {
                    c.at(
                        &p.span(),
                        format!(
                            "`web_port` must be between 1 and 65535, not {}",
                            p.get_ref()
                        ),
                    );
                    None
                }
            }
        });
        if let (Some(n), Some(adapter)) = (&name, adapter) {
            by_name.entry(n.get_ref().clone()).or_insert(adapter);
        }
        if let (Some(n), Some(a), Some(i)) = (name, app, image) {
            services.push(Service {
                name: n.get_ref().clone(),
                app: a.get_ref().clone(),
                image: i.get_ref().clone(),
                web_port,
            });
        }
    }

    if !services.is_empty() && meta_out.as_ref().is_some_and(|m| m.0 == "base") {
        c.nowhere("`base` is the name of a server without apps; use another one");
    }

    // Required folder roles.
    let mut needed: Vec<(&str, &str)> = Vec::new();
    for s in &services {
        if let Some(a) = adapters::find(&s.app) {
            for role in a.folders {
                needed.push((role, a.app));
            }
        }
    }
    let mut reported = HashSet::new();
    for (role, app) in needed {
        if !roles_seen.contains_key(role) && reported.insert(role) {
            c.nowhere(format!(
                "folder role `{role}` is needed by `{app}` but no [[folder]] declares it"
            ));
        }
    }

    // [[connection]]
    let mut connections = Vec::new();
    let mut pairs_seen: HashMap<(String, String), usize> = HashMap::new();
    for conn in &raw.connection {
        let span = conn.span();
        let r = conn.get_ref();
        c.extras(&span, &r.extra, "[[connection]]");
        let from = c.required(&span, &r.from, "from", "[[connection]]");
        let to = c.required(&span, &r.to, "to", "[[connection]]");
        let (Some(from), Some(to)) = (from, to) else {
            continue;
        };
        let (f, t) = (from.get_ref().clone(), to.get_ref().clone());
        let mut ok = true;
        for (side, v) in [(from, &f), (to, &t)] {
            if !names_seen.contains_key(v) {
                c.at(
                    &side.span(),
                    format!("connection names service `{v}`, which is not declared"),
                );
                ok = false;
            }
        }
        if f == t {
            c.at(&span, format!("service `{f}` cannot connect to itself"));
            ok = false;
        }
        if let Some(first) = pairs_seen.insert((f.clone(), t.clone()), c.line_of(span.start)) {
            c.at(
                &span,
                format!("connection `{f}` -> `{t}` is listed twice (first on line {first})"),
            );
            ok = false;
        }
        if ok
            && let (Some(fa), Some(ta)) = (by_name.get(&f), by_name.get(&t))
            && !fa.connections.iter().any(|x| x.to_app == ta.app)
        {
            c.at(
                &span,
                format!(
                    "Odiseus does not know how to connect `{}` to `{}`",
                    fa.app, ta.app
                ),
            );
            ok = false;
        }
        if ok {
            connections.push((f, t));
        }
    }

    // Adapter contract: every dependency exists, no cycles.
    if c.problems.is_empty() {
        check_operations(&mut c, &services, &connections);
    }

    if !c.problems.is_empty() {
        c.problems.sort_by_key(|p| p.line.unwrap_or(usize::MAX));
        return Err(c.problems);
    }
    let (name, version, description) = meta_out.expect("no problems means [package] is complete");
    Ok(Package {
        name,
        version,
        description,
        services,
        folders,
        connections,
    })
}

fn check_image(c: &mut Checker<'_>, img: &Spanned<String>, adapter: &Adapter) {
    let v = img.get_ref();
    if adapter.tested_images.contains(&v.as_str()) {
        return;
    }
    let (repo_tag, digest) = match v.split_once('@') {
        Some((rt, d)) => (rt, Some(d)),
        None => (v.as_str(), None),
    };
    let tested = adapter.tested_images.join(", ");
    let message = match digest {
        None => format!("image `{v}` has no digest; use `{tested}`"),
        Some(_)
            if adapter
                .tested_images
                .iter()
                .any(|t| t.starts_with(&format!("{repo_tag}@"))) =>
        {
            format!("image `{v}` has a digest that was not tested; use `{tested}`")
        }
        Some(_) => format!(
            "image `{v}` was not tested with the `{}` adapter; use `{tested}`",
            adapter.app
        ),
    };
    c.at(&img.span(), message);
}

/// Collects the operations the package needs and checks their dependencies.
fn check_operations(c: &mut Checker<'_>, services: &[Service], connections: &[(String, String)]) {
    let app_of: HashMap<&str, &str> = services
        .iter()
        .map(|s| (s.name.as_str(), s.app.as_str()))
        .collect();
    let mut ops: BTreeMap<&'static str, &'static Operation> = BTreeMap::new();
    for o in adapters::host().operations {
        ops.insert(o.id, o);
    }
    for s in services {
        let a = adapters::find(&s.app).expect("adapters already checked");
        for o in a.operations {
            ops.insert(o.id, o);
        }
    }
    for (f, t) in connections {
        let a = adapters::find(app_of[f.as_str()]).expect("adapters already checked");
        let to_app = app_of[t.as_str()];
        if let Some(x) = a.connections.iter().find(|x| x.to_app == to_app) {
            ops.insert(x.operation.id, &x.operation);
        }
    }
    for (id, o) in &ops {
        for d in o.depends_on {
            if !ops.contains_key(d) {
                c.nowhere(format!(
                    "operation `{id}` needs `{d}`, which this package does not include"
                ));
            }
        }
    }
    // Edges: hard dependencies, plus soft ones (`after`) that the package includes.
    let edges: BTreeMap<&str, Vec<&str>> = ops
        .iter()
        .map(|(id, o)| {
            let deps = o
                .depends_on
                .iter()
                .chain(o.after.iter())
                .copied()
                .filter(|d| ops.contains_key(d))
                .collect();
            (*id, deps)
        })
        .collect();
    // Depth-first search for cycles.
    fn visit<'o>(
        id: &'o str,
        edges: &BTreeMap<&'o str, Vec<&'o str>>,
        state: &mut HashMap<&'o str, u8>,
    ) -> Option<&'o str> {
        match state.get(id) {
            Some(1) => return Some(id),
            Some(2) => return None,
            _ => {}
        }
        state.insert(id, 1);
        for d in edges.get(id).map(Vec::as_slice).unwrap_or(&[]) {
            if let Some(cyc) = visit(d, edges, state) {
                return Some(cyc);
            }
        }
        state.insert(id, 2);
        None
    }
    let mut state = HashMap::new();
    for id in edges.keys() {
        if let Some(cyc) = visit(id, &edges, &mut state) {
            c.nowhere(format!(
                "operations depend on each other in a cycle at `{cyc}`"
            ));
            break;
        }
    }
}

/// The packages that Odiseus brings, in the order in which the panel offers them.
pub const OFFICIAL: [&str; 6] = [
    "multimedia",
    "photos",
    "files",
    "music",
    "audiobooks",
    "recipes",
];

/// The apps of these official packages.
pub fn apps(names: &[&str]) -> Vec<&'static str> {
    let all = names.iter().filter_map(|n| check(official(n)?).ok());
    let found = all.flat_map(|p| p.services).map(|s| s.app);
    let known = |app: String| crate::adapters::ADAPTERS.iter().find(|a| a.app == app);
    found.filter_map(known).map(|a| a.app).collect()
}

/// What the apps of these official packages need together, in MB.
pub fn memory(names: &[&str]) -> u64 {
    crate::adapters::memory(apps(names).into_iter())
}

/// The `package.toml` of an official package. They travel inside the program, so that it
/// works alone. A path is never one of them.
pub fn official(name: &str) -> Option<&'static str> {
    match name {
        "multimedia" => Some(include_str!("../packages/multimedia/package.toml")),
        "photos" => Some(include_str!("../packages/photos/package.toml")),
        "files" => Some(include_str!("../packages/files/package.toml")),
        "music" => Some(include_str!("../packages/music/package.toml")),
        "audiobooks" => Some(include_str!("../packages/audiobooks/package.toml")),
        "recipes" => Some(include_str!("../packages/recipes/package.toml")),
        _ => None,
    }
}

/// No apps, only Caddy: what a server with a name needs before its first package. Not in
/// `official`, because over an installed package it would take its apps away.
pub const EMPTY: &str = "[package]\nname = \"base\"\nversion = \"0.1.0\"\ndescription = \"The way in to the panel, without apps.\"\nmin_odiseus = \"0.1.0\"\n";

/// Reads and checks a package, by official name or by folder. Also returns its text.
pub fn read(name: &str) -> Result<(Package, String), Vec<Problem>> {
    match official(name) {
        Some(text) => Ok((check(text)?, text.to_owned())),
        None => read_dir(std::path::Path::new(name)),
    }
}

pub fn check_dir(dir: &std::path::Path) -> Result<Package, Vec<Problem>> {
    read_dir(dir).map(|(package, _)| package)
}

/// Reads and checks a package folder: `package.toml` and nothing else (R1).
pub fn read_dir(dir: &std::path::Path) -> Result<(Package, String), Vec<Problem>> {
    let problem = |message: String| {
        vec![Problem {
            line: None,
            message,
        }]
    };
    let entries = std::fs::read_dir(dir)
        .map_err(|e| problem(format!("cannot read folder {}: {e}", dir.display())))?;
    let mut others = Vec::new();
    for e in entries {
        let e = e.map_err(|e| problem(format!("cannot read folder {}: {e}", dir.display())))?;
        let name = e.file_name().to_string_lossy().into_owned();
        if name != "package.toml" {
            others.push(name);
        }
    }
    let text = std::fs::read_to_string(dir.join("package.toml"))
        .map_err(|e| problem(format!("cannot read package.toml: {e}")))?;
    let result = check(&text);
    if others.is_empty() {
        return result.map(|package| (package, text));
    }
    others.sort();
    let mut problems = result.err().unwrap_or_default();
    problems.push(Problem {
        line: None,
        message: format!(
            "a package folder holds only package.toml; also found: {}",
            others.join(", ")
        ),
    });
    Err(problems)
}
