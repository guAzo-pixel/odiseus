//! The generated `compose.yaml` (spec: installer, R7) and the server layout (decision 0016).

use std::path::{Path, PathBuf};

use crate::package::{Package, Service};
use crate::protection::{self, Gate};
use std::collections::BTreeSet;

/// Where things live on the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// `/srv/odiseus` in production.
    pub root: PathBuf,
    /// `/srv/odiseus/data` unless given with `--data-root`.
    pub data_root: PathBuf,
    pub uid: u32,
    pub gid: u32,
    pub tz: String,
    /// The name of this server, such as `myhouse.duckdns.org` (names-and-https).
    pub domain: Option<String>,
    /// Folders of the data that stayed here after their package was removed, and that no other
    /// app must see.
    pub hidden: Vec<String>,
    /// It opens away from home too, through the tunnel. Only with a name.
    pub outside: bool,
    /// What the downloads are behind (protected-downloads).
    pub downloads: Gate,
}

impl Layout {
    pub fn standard(uid: u32, gid: u32, tz: &str) -> Self {
        let root = PathBuf::from("/srv/odiseus");
        Layout {
            data_root: root.join("data"),
            root,
            uid,
            gid,
            tz: tz.to_owned(),
            domain: None,
            hidden: Vec::new(),
            outside: false,
            downloads: Gate::Open,
        }
    }
    pub fn apps(&self) -> PathBuf {
        self.root.join("apps")
    }
    pub fn app_config(&self, service: &str) -> PathBuf {
        self.apps().join(service)
    }
    /// What an app makes again by itself, so it is in no backup.
    pub fn cache(&self, service: &str) -> PathBuf {
        self.root.join("cache").join(service)
    }
    /// The folder of an app that Odiseus makes before it starts.
    pub fn app_folder(&self, s: &Service) -> PathBuf {
        match s.app.as_str() {
            "immich" | "immich-ml" | "immich-cache" => self.cache(&s.name),
            _ => self.app_config(&s.name),
        }
    }
    /// Does this app have something of its own that a backup must have?
    pub fn is_saved(&self, s: &Service) -> bool {
        self.app_folder(s) == self.app_config(&s.name)
    }
    pub fn state(&self) -> PathBuf {
        self.root.join("state")
    }
    pub fn secrets(&self) -> PathBuf {
        self.root.join("secrets")
    }
    pub fn env_file(&self, service: &str) -> PathBuf {
        self.secrets().join(format!("{service}.env"))
    }
    pub fn compose_file(&self) -> PathBuf {
        self.apps().join("compose.yaml")
    }
    pub fn override_file(&self) -> PathBuf {
        self.apps().join("compose.override.yaml")
    }
}

/// Name of the container for a service.
pub fn container(service: &str) -> String {
    format!("odiseus-{service}")
}

/// Apps that take their API key and login settings from an env file.
pub fn uses_env_file(app: &str) -> bool {
    matches!(
        app,
        "sonarr" | "radarr" | "prowlarr" | "immich" | "immich-db" | "opencloud" | "navidrome"
    )
}

/// Where an app keeps its data inside its container.
pub fn config_mount(app: &str) -> &'static str {
    match app {
        "seerr" => "/app/config",
        "immich" | "immich-ml" => "/cache",
        "immich-db" => "/var/lib/postgresql/data",
        "immich-cache" => "/data",
        "opencloud" => "/var/lib/opencloud",
        "navidrome" => "/data",
        "mealie" => "/app/data",
        _ => "/config",
    }
}

/// A double-quoted YAML string (YAML accepts JSON string syntax).
fn q(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn p(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Does this app get the whole data folder?
fn has_data(app: &str) -> bool {
    !matches!(
        app,
        "seerr" | "prowlarr" | "opencloud" | "navidrome" | "audiobookshelf" | "mealie"
    ) && !app.starts_with("immich")
}

/// Where an app with the whole data folder must find nothing: what cannot be downloaded again,
/// also of a package that was removed.
pub fn out_of_reach(package: &Package, app: &str, layout: &Layout) -> BTreeSet<String> {
    if !has_data(app) {
        return BTreeSet::new();
    }
    let kept = package.folders.iter().filter(|f| f.is_kept());
    let kept = kept.map(|f| f.default.as_str());
    let all = kept.chain(layout.hidden.iter().map(String::as_str));
    all.map(|f| format!("/data/{}", f.trim_end_matches('/')))
        .collect()
}

/// The folder of photos or files that only this app sees, outside its container.
pub fn own_folder(package: &Package, app: &str, layout: &Layout) -> Option<PathBuf> {
    let role = crate::adapters::own_folder(app)?;
    let f = package.folders.iter().find(|f| f.role == role)?;
    Some(layout.data_root.join(f.default.trim_end_matches('/')))
}

/// Where that folder is inside its container.
pub fn own_mount(app: &str) -> &'static str {
    match app {
        // Apart from its data, or Docker would make the folder above it as root.
        "opencloud" => "/files",
        "navidrome" => "/music",
        "audiobookshelf" => "/audiobooks",
        _ => "/data",
    }
}

/// The names that the apps must find by asking Caddy, wherever the router says they are.
fn names_inside(package: &Package, layout: &Layout) -> Vec<String> {
    let Some(domain) = &layout.domain else {
        return Vec::new();
    };
    let services = package.services.iter();
    let services = services.filter(|s| crate::adapters::needs_name(&s.app));
    services.map(|s| format!("{}.{domain}", s.name)).collect()
}

/// What a container says is kept in two files of 5 MB at most, or an app that repeats the same
/// error fills the disk. Another `logging` in compose.override.yaml wins over this one.
const LOGS: &str =
    "    logging: {driver: \"json-file\", options: {max-size: \"5m\", max-file: \"2\"}}\n";

/// One service's settings, without its label.
fn service_block(package: &Package, s: &Service, layout: &Layout) -> String {
    app_block(package, s, layout) + LOGS
}

fn app_block(package: &Package, s: &Service, layout: &Layout) -> String {
    if s.app.starts_with("immich") {
        return immich_block(package, s, layout);
    }
    if s.app == "opencloud" {
        return opencloud_block(package, s, layout);
    }
    let mut y = String::new();
    let ids = format!("{}:{}", layout.uid, layout.gid);
    y.push_str(&format!("    container_name: {}\n", q(&container(&s.name))));
    y.push_str(&format!("    image: {}\n", q(&s.image)));
    y.push_str("    restart: unless-stopped\n");
    // Downloads that are not open have no network of their own: that of the VPN, and they do
    // not start before it is closed.
    let wait = match s.app.as_str() {
        "qbittorrent" => protection::wait_for(layout.downloads),
        _ => None,
    };
    match &wait {
        Some(wait) => {
            y.push_str(&format!(
                "    network_mode: {}\n",
                q(&format!("service:{}", protection::SERVICE))
            ));
            y.push_str("    entrypoint: [\"/bin/sh\", \"-c\"]\n");
            y.push_str(&format!("    command: [{}]\n", q(wait)));
        }
        None => y.push_str("    networks: [apps]\n"),
    }
    y.push_str("    security_opt: [\"no-new-privileges:true\"]\n");
    let config_mount = config_mount(&s.app);
    // These images take no PUID/PGID: run them as the odiseus user directly.
    let as_user = matches!(s.app.as_str(), "seerr" | "navidrome" | "audiobookshelf");
    if as_user {
        y.push_str(&format!("    user: {}\n", q(&ids)));
    }
    if s.app == "seerr" {
        y.push_str("    init: true\n");
    }
    y.push_str("    environment:\n");
    if !as_user {
        y.push_str(&format!("      PUID: {}\n", q(&layout.uid.to_string())));
        y.push_str(&format!("      PGID: {}\n", q(&layout.gid.to_string())));
    }
    y.push_str(&format!("      TZ: {}\n", q(&layout.tz)));
    if s.app == "qbittorrent" {
        y.push_str("      WEBUI_PORT: \"8080\"\n");
    }
    match s.app.as_str() {
        // It sends nothing about this home to its authors.
        "navidrome" => y.push_str("      ND_ENABLEINSIGHTSCOLLECTOR: \"false\"\n"),
        // A port above 1024, where a user without privileges can listen. What it makes of
        // each book goes beside its settings, in the only folder of its own.
        "audiobookshelf" => {
            y.push_str("      PORT: \"13378\"\n");
            y.push_str("      METADATA_PATH: \"/config/metadata\"\n");
        }
        // Nobody makes an account by themselves (small-catalog, R6).
        "mealie" => y.push_str("      ALLOW_SIGNUP: \"false\"\n"),
        _ => {}
    }
    if uses_env_file(&s.app) {
        y.push_str(&format!(
            "    env_file: [{}]\n",
            q(&p(&layout.env_file(&s.name)))
        ));
    }
    y.push_str("    volumes:\n");
    y.push_str(&format!(
        "      - {}\n",
        q(&format!(
            "{}:{config_mount}",
            p(&layout.app_config(&s.name))
        ))
    ));
    if let Some(folder) = own_folder(package, &s.app, layout) {
        // The music is only read (R11); books and podcasts are also downloaded into.
        let mode = if s.app == "navidrome" { ":ro" } else { "" };
        let mount = own_mount(&s.app);
        y.push_str(&format!(
            "      - {}\n",
            q(&format!("{}:{mount}{mode}", p(&folder)))
        ));
    }
    if has_data(&s.app) {
        // One shared mount for downloads and media, so hard links work.
        y.push_str(&format!(
            "      - {}\n",
            q(&format!("{}:/data", p(&layout.data_root)))
        ));
        // An empty folder in the place of each.
        let hidden = out_of_reach(package, &s.app, layout);
        let hidden = hidden
            .iter()
            .map(|f| q(&format!("{f}:ro,size=4k,mode=0555")));
        let hidden: Vec<String> = hidden.collect();
        if !hidden.is_empty() {
            y.push_str(&format!("    tmpfs: [{}]\n", hidden.join(", ")));
        }
    }
    y
}

/// Immich and what it needs. All of them run as the odiseus user, without any privilege.
fn immich_block(package: &Package, s: &Service, layout: &Layout) -> String {
    let named = |app: &'static str| -> &str {
        let mut services = package.services.iter();
        services
            .find(|s| s.app == app)
            .map_or(app, |s| s.name.as_str())
    };
    let mut y = String::new();
    y.push_str(&format!("    container_name: {}\n", q(&container(&s.name))));
    y.push_str(&format!("    image: {}\n", q(&s.image)));
    // Its cache has no password, and whoever writes in it gives orders to Immich: the other
    // apps do not reach it, nor the database.
    let networks = match s.app.as_str() {
        "immich" => "apps, immich",
        _ => "immich",
    };
    y.push_str(&format!(
        "    restart: unless-stopped\n    networks: [{networks}]\n"
    ));
    y.push_str("    security_opt: [\"no-new-privileges:true\"]\n    cap_drop: [\"ALL\"]\n");
    y.push_str(&format!(
        "    user: {}\n",
        q(&format!("{}:{}", layout.uid, layout.gid))
    ));
    y.push_str("    environment:\n");
    y.push_str(&format!("      TZ: {}\n", q(&layout.tz)));
    let mut env = |name: &str, value: &str| y.push_str(&format!("      {name}: {}\n", q(value)));
    match s.app.as_str() {
        "immich" => {
            env("DB_HOSTNAME", named("immich-db"));
            env("DB_USERNAME", IMMICH_DB);
            env("DB_DATABASE_NAME", IMMICH_DB);
            env("REDIS_HOSTNAME", named("immich-cache"));
            let ml = format!("http://{}:3003", named("immich-ml"));
            env("IMMICH_MACHINE_LEARNING_URL", &ml);
        }
        "immich-db" => {
            env("POSTGRES_USER", IMMICH_DB);
            env("POSTGRES_DB", IMMICH_DB);
            // Says so when the disk damages the database, instead of giving wrong data.
            env("POSTGRES_INITDB_ARGS", "--data-checksums");
        }
        // Its user has no home of its own.
        "immich-ml" => env("HOME", "/cache"),
        _ => {}
    }
    if uses_env_file(&s.app) {
        y.push_str(&format!(
            "    env_file: [{}]\n",
            q(&p(&layout.env_file(&s.name)))
        ));
    }
    if s.app == "immich-db" {
        y.push_str("    shm_size: 128mb\n    stop_grace_period: 60s\n");
    }
    if s.app == "immich-cache" {
        y.push_str("    read_only: true\n");
    }
    y.push_str("    volumes:\n");
    let mut mount = |from: &Path, to: &str| {
        y.push_str(&format!("      - {}\n", q(&format!("{}:{to}", p(from)))));
    };
    mount(&layout.app_folder(s), config_mount(&s.app));
    if s.app == "immich"
        && let Some(photos) = own_folder(package, &s.app, layout)
    {
        mount(&photos, own_mount(&s.app));
    }
    y
}

/// OpenCloud: one container, as the odiseus user, without any privilege.
fn opencloud_block(package: &Package, s: &Service, layout: &Layout) -> String {
    let mount = config_mount(&s.app);
    let files = own_mount(&s.app);
    // It has to know the address by which it is opened. Without a name nobody can enter.
    let domain = layout.domain.as_deref().unwrap_or("invalid");
    let mut y = String::new();
    y.push_str(&format!("    container_name: {}\n", q(&container(&s.name))));
    y.push_str(&format!("    image: {}\n", q(&s.image)));
    y.push_str("    restart: unless-stopped\n    networks: [apps]\n");
    y.push_str("    security_opt: [\"no-new-privileges:true\"]\n    cap_drop: [\"ALL\"]\n");
    y.push_str(&format!(
        "    user: {}\n",
        q(&format!("{}:{}", layout.uid, layout.gid))
    ));
    // The first time it makes its own secrets. What it says then has a password that is not
    // the one used, so nobody gets to see it.
    y.push_str("    entrypoint: [\"/bin/sh\", \"-c\"]\n");
    y.push_str(&format!(
        "    command: [{}]\n",
        q("[ -s \"$$OC_CONFIG_DIR/opencloud.yaml\" ] || opencloud init --insecure false >/dev/null || exit 1; exec opencloud server")
    ));
    y.push_str("    stop_grace_period: 60s\n    environment:\n");
    for (name, value) in [
        ("TZ", layout.tz.as_str()),
        ("OC_URL", &format!("https://{}.{domain}", s.name)),
        ("OC_CONFIG_DIR", &format!("{mount}/config")),
        ("STORAGE_USERS_POSIX_ROOT", files),
        ("PROXY_HTTP_ADDR", "0.0.0.0:9200"),
        // HTTPS is Caddy's.
        ("PROXY_TLS", "false"),
        ("OC_LOG_LEVEL", "error"),
        // Its versions come with Odiseus.
        ("FRONTEND_CHECK_FOR_UPDATES", "false"),
        ("WEB_OPTION_DISABLE_FEEDBACK_LINK", "true"),
        // A folder that is downloaded as one file. It would find out that it is too large in the
        // middle, and what comes down would be broken without a word: so, with no real limit.
        ("FRONTEND_ARCHIVER_MAX_NUM_FILES", "10000000"),
        ("FRONTEND_ARCHIVER_MAX_SIZE", "1000000000000000"),
    ] {
        y.push_str(&format!("      {name}: {}\n", q(value)));
    }
    y.push_str(&format!(
        "    env_file: [{}]\n    volumes:\n",
        q(&p(&layout.env_file(&s.name)))
    ));
    let own = own_folder(package, &s.app, layout).map(|f| (f, files));
    for (from, to) in [(layout.app_folder(s), mount)].into_iter().chain(own) {
        y.push_str(&format!("      - {}\n", q(&format!("{}:{to}", p(&from)))));
    }
    y
}

/// The user of Immich's database, and the database itself.
pub const IMMICH_DB: &str = "immich";

/// The container that the downloads are in, when they are not open, and its settings.
fn gate_block(package: &Package, layout: &Layout) -> Option<String> {
    let downloads = package.services.iter().find(|s| s.app == "qbittorrent")?;
    let block = protection::block(
        layout.downloads,
        &downloads.name,
        &layout.secrets(),
        &layout.tz,
    );
    block.map(|b| b + LOGS)
}

/// Fingerprint of a service's settings, stored as the container label
/// `odiseus.config` so a check can tell a container made from other settings.
pub fn service_fingerprint(package: &Package, s: &Service, layout: &Layout) -> String {
    let mut block = service_block(package, s, layout);
    // Downloads in the VPN's network are made again when its container changes.
    if s.app == "qbittorrent"
        && let Some(gate) = gate_block(package, layout)
    {
        block.push_str(&gate);
    }
    fingerprint(&block)
}

/// Generates `compose.yaml`. The same package and layout always give the same text.
pub fn generate(package: &Package, layout: &Layout) -> String {
    let mut y = String::new();
    y.push_str("# Generated by Odiseus. Do not edit this file: Odiseus will stop if it changes.\n");
    y.push_str("# Put your own changes in compose.override.yaml, which Odiseus never writes.\n");
    y.push_str("name: odiseus\n\nnetworks:\n  apps: {}\n");
    if package.services.iter().any(|s| s.app == "immich") {
        y.push_str("  immich: {}\n");
    }
    if layout.outside {
        // Odiseus makes it, as a Caddy that already runs has to enter it.
        y.push_str(&format!(
            "  tunnel: {{name: {}, external: true}}\n",
            crate::tunnel::NETWORK
        ));
    }
    y.push_str("\nservices:\n");
    for s in &package.services {
        y.push_str(&format!("  {}:\n", s.name));
        y.push_str(&service_block(package, s, layout));
        y.push_str(&format!(
            "    labels: {{\"odiseus.config\": {}}}\n",
            q(&service_fingerprint(package, s, layout))
        ));
    }
    if let Some(block) = gate_block(package, layout) {
        y.push_str(&format!("  {}:\n", protection::SERVICE));
        y.push_str(&block);
        y.push_str(&format!(
            "    labels: {{\"odiseus.config\": {}}}\n",
            q(&fingerprint(&block))
        ));
    }
    // Always, also without apps: it is the way in to the panel.
    y.push_str(&format!("  {CADDY}:\n"));
    let block = caddy_block(package, layout);
    y.push_str(&block);
    let names = names_inside(package, layout);
    let names = match names.is_empty() {
        true => String::new(),
        false => format!(", {}: {}", q(NAMES_LABEL), q(&names.join(" "))),
    };
    y.push_str(&format!(
        "    labels: {{\"odiseus.config\": {}{names}}}\n",
        q(&fingerprint(&block))
    ));
    y
}

/// The reverse proxy, the only service with published ports (installer R11).
pub const CADDY: &str = "caddy";
/// Its other names in the network of the apps, for when it has to be put back in it.
pub const NAMES_LABEL: &str = "odiseus.names";
pub const CADDY_IMAGE: &str =
    "caddy:2.11.7@sha256:f2a1290d0463aad60660d4ec134943f183ee2a5f6c3eb7bf32dd984f2f020772";

/// Do these settings of Caddy tell the panel which device comes through the tunnel? Older ones do
/// not, until they are repaired.
pub fn tells_the_device(config: &str) -> bool {
    fn tells(v: &serde_json::Value) -> bool {
        match v {
            serde_json::Value::Object(o) => {
                v["headers"]["request"]["set"][crate::door::DEVICE].is_array()
                    // Who the door asks is told too, also in the older ones.
                    && v["upstreams"][0]["dial"]
                        .as_str()
                        .is_some_and(|d| d.ends_with("/panel.sock"))
                    || o.values().any(tells)
            }
            serde_json::Value::Array(a) => a.iter().any(tells),
            _ => false,
        }
    }
    serde_json::from_str(config).is_ok_and(|v| tells(&v))
}

impl Layout {
    pub fn caddy_dir(&self) -> PathBuf {
        self.apps().join(CADDY)
    }
    pub fn caddy_config(&self) -> PathBuf {
        self.caddy_dir().join("caddy.json")
    }
}

/// (service, port) for every service with a `web_port`, in package order.
pub fn web_ports(package: &Package) -> Vec<(String, u16)> {
    package
        .services
        .iter()
        .filter_map(|s| s.web_port.map(|p| (s.name.clone(), p)))
        .collect()
}

/// Every port Caddy publishes: one per app, and the ones of HTTPS if there is a name.
pub fn published_ports(package: &Package, domain: Option<&str>) -> Vec<u16> {
    let web = web_ports(package).into_iter().map(|(_, p)| p);
    let https = domain.map(|_| [80, 443]).into_iter().flatten();
    web.chain(https).collect()
}

/// Caddy's settings: IPv4 only.
pub fn caddy_block(package: &Package, layout: &Layout) -> String {
    let mut y = String::new();
    y.push_str(&format!("    container_name: {}\n", q(&container(CADDY))));
    y.push_str(&format!("    image: {}\n", q(CADDY_IMAGE)));
    y.push_str("    restart: unless-stopped\n");
    // An app asks its own address who a session belongs to, and not every router lets it.
    let names: Vec<String> = names_inside(package, layout).iter().map(|n| q(n)).collect();
    let names = match names.is_empty() {
        true => String::new(),
        false => format!("aliases: [{}]", names.join(", ")),
    };
    if layout.outside {
        let comma = if names.is_empty() { "" } else { ", " };
        y.push_str(&format!(
            "    networks:\n      apps: {{priority: 1000{comma}{names}}}\n      tunnel: {{aliases: [{}]}}\n",
            crate::tunnel::DOOR
        ));
    } else if !names.is_empty() {
        y.push_str(&format!("    networks:\n      apps: {{{names}}}\n"));
    } else {
        y.push_str("    networks: [apps]\n");
    }
    y.push_str(&format!(
        "    user: {}\n",
        q(&format!("{}:{}", layout.uid, layout.gid))
    ));
    // Caddy's binary carries the bind capability; without it the exec is refused.
    y.push_str(
        "    read_only: true\n    cap_drop: [\"ALL\"]\n    cap_add: [\"NET_BIND_SERVICE\"]\n",
    );
    y.push_str("    security_opt: [\"no-new-privileges:true\"]\n");
    y.push_str("    command: [\"caddy\", \"run\", \"--config\", \"/etc/caddy/caddy.json\"]\n");
    y.push_str(
        "    environment:\n      XDG_DATA_HOME: \"/data\"\n      XDG_CONFIG_HOME: \"/config\"\n",
    );
    y.push_str("    tmpfs: [\"/tmp\"]\n");
    let ports = published_ports(package, layout.domain.as_deref());
    y.push_str(if ports.is_empty() {
        "    ports: []\n"
    } else {
        "    ports:\n"
    });
    for port in ports {
        y.push_str(&format!(
            "      - {}\n",
            q(&format!("0.0.0.0:{port}:{port}"))
        ));
    }
    y.push_str("    volumes:\n");
    y.push_str(&format!(
        "      - {}\n",
        q(&format!(
            "{}:/etc/caddy/caddy.json:ro",
            p(&layout.caddy_config())
        ))
    ));
    y.push_str(&format!(
        "      - {}\n",
        q(&format!("{}:/data", p(&layout.caddy_dir().join("data"))))
    ));
    y.push_str(&format!(
        "      - {}\n",
        q(&format!(
            "{}:/config",
            p(&layout.caddy_dir().join("config"))
        ))
    ));
    if layout.domain.is_some() {
        // The folder, not the socket: the socket is another one after each restart.
        y.push_str(&format!(
            "      - {}\n",
            q(&format!("{0}:{0}:ro", crate::service::PANEL_DIR))
        ));
    }
    y.push_str(LOGS);
    y
}

/// If it answers well, the request goes on. If not, that is what the device gets.
fn ask_the_door(app: &str) -> serde_json::Value {
    use crate::door::{APP, DEVICE, SOCKET};
    serde_json::json!({
        "handler": "reverse_proxy",
        "upstreams": [{"dial": format!("unix/{}/{SOCKET}", crate::service::PANEL_DIR)}],
        "transport": {"protocol": "http", "response_header_timeout": "20s"},
        "rewrite": {"method": "GET", "uri": "/"},
        "headers": {"request": {
            "set": {DEVICE: ["{http.request.remote.host}"], APP: [app]},
            // It decides without them, so it does not get them.
            "delete": ["Cookie", "Authorization", "X-Api-Key"]
        }},
        "handle_response": [{
            "match": {"status_code": [2]},
            "routes": [{"handle": [{"handler": "vars"}]}]
        }]
    })
}

/// Caddy's JSON config: one HTTP server per app, proxying to it by service name. With a
/// name, also HTTPS for all of them, and HTTP only to go there. `outside`: also a door for the
/// tunnel, which says who comes.
/// The admin API listens on localhost inside the Caddy container only (decision 0013).
pub fn caddy_config(package: &Package, domain: Option<&str>, outside: bool) -> String {
    let mut servers: serde_json::Map<String, serde_json::Value> = web_ports(package)
        .into_iter()
        .map(|(svc, port)| {
            (
                svc.clone(),
                serde_json::json!({
                    "listen": [format!(":{port}")],
                    "automatic_https": {"disable": true},
                    "routes": [{"handle": [{
                        "handler": "reverse_proxy",
                        "upstreams": [{"dial": format!("{svc}:{}", internal_port(package, &svc).unwrap_or(port))}]
                    }]}]
                }),
            )
        })
        .collect();
    let mut apps = serde_json::Map::new();
    if let Some(domain) = domain {
        let mut routes: Vec<serde_json::Value> = web_ports(package)
            .into_iter()
            .map(|(svc, _)| {
                serde_json::json!({
                    "match": [{"host": [format!("{svc}.{domain}")]}],
                    "handle": servers[&svc]["routes"][0]["handle"],
                    "terminal": true
                })
            })
            .collect();
        for svc in needing_name(package) {
            // By IP and port its sign-in would fail: it goes to where it works. Only Odiseus asks
            // here by the name, to see if it answers, and it would send that to HTTPS too.
            let mut handle = servers[svc]["routes"][0]["handle"].clone();
            handle[0]["headers"] =
                serde_json::json!({"request": {"set": {"X-Forwarded-Proto": ["https"]}}});
            servers[svc]["routes"] = serde_json::json!([{
                "match": [{"host": [format!("{svc}.{domain}")]}],
                "handle": handle,
                "terminal": true
            }, {
                "handle": [{
                    "handler": "static_response",
                    "status_code": 302,
                    "headers": {"Location": [format!("https://{svc}.{domain}/")]}
                }]
            }]);
        }
        routes.push(serde_json::json!({
            "match": [{"host": [domain]}],
            "handle": [{
                "handler": "reverse_proxy",
                "upstreams": [{"dial": format!("unix/{}/panel.sock", crate::service::PANEL_DIR)}],
                // Only the door of the tunnel says which device it is.
                "headers": {"request": {"delete": [crate::door::DEVICE]}}
            }],
            "terminal": true
        }));
        // Caddy answers an empty 200 to what no route takes.
        routes.push(serde_json::json!({
            "handle": [{"handler": "static_response", "status_code": 404}]
        }));
        if outside {
            use crate::tunnel::{DOOR, DOOR_PORT, SUBNET};
            // Each request, first, to who knows what that device opens.
            let names = web_ports(package).into_iter().map(|(svc, _)| svc);
            let names = names.chain([crate::door::PANEL.to_owned()]);
            let mut routes = routes.clone();
            for (route, app) in routes.iter_mut().zip(names) {
                let handle = route["handle"].as_array_mut().expect("written above");
                // Or one that stays open would outlive a block.
                handle[0]["stream_timeout"] = "1h".into();
                if app == crate::door::PANEL {
                    let device =
                        serde_json::json!({crate::door::DEVICE: ["{http.request.remote.host}"]});
                    handle[0]["headers"] = serde_json::json!({"request": {"set": device}});
                }
                handle.insert(0, ask_the_door(&app));
            }
            servers.insert(
                "by_tunnel".into(),
                serde_json::json!({
                    // Only in the network of the tunnel: an app could say to be any device.
                    "listen": [format!("{DOOR}:{DOOR_PORT}")],
                    "protocols": ["h1", "h2"],
                    "listener_wrappers": [{
                        "wrapper": "proxy_protocol",
                        "allow": [SUBNET],
                        "fallback_policy": "reject"
                    }, {"wrapper": "tls"}],
                    "automatic_https": {"disable": true},
                    "tls_connection_policies": [{}],
                    "routes": routes
                }),
            );
        }
        servers.insert(
            // No app can have a name with `_`.
            "by_name".into(),
            serde_json::json!({
                "listen": [":443"],
                "automatic_https": {"disable": true},
                "tls_connection_policies": [{}],
                "routes": routes
            }),
        );
        servers.insert(
            "to_https".into(),
            serde_json::json!({
                "listen": [":80"],
                "automatic_https": {"disable": true},
                "routes": [{
                    "match": [{"host": [domain, format!("*.{domain}")]}],
                    "handle": [{
                        "handler": "static_response",
                        "status_code": 308,
                        "headers": {"Location": ["https://{http.request.host}{http.request.uri}"]}
                    }]
                }, {
                    "handle": [{"handler": "static_response", "status_code": 404}]
                }]
            }),
        );
        let files: Vec<_> = crate::names::caddy_files(domain)
            .into_iter()
            .map(|f| serde_json::json!({"certificate": f, "key": f}))
            .collect();
        apps.insert(
            "tls".into(),
            serde_json::json!({"certificates": {"load_files": files}}),
        );
    }
    if domain.is_none() {
        for svc in needing_name(package) {
            servers[svc]["routes"] = serde_json::json!([{
                "handle": [{
                    "handler": "static_response",
                    "status_code": 200,
                    "body": format!("{svc} opens only by a name with HTTPS. In the server: sudo odiseus name set <name>\n")
                }]
            }]);
        }
    }
    if domain.is_some() {
        for svc in web_ports(package).into_iter().map(|(svc, _)| svc) {
            let app = package.services.iter().find(|s| s.name == svc);
            if app.is_some_and(|s| s.app == "jellyfin") {
                add_player_routes(&mut servers, &svc);
            }
        }
    }
    apps.insert("http".into(), serde_json::json!({"servers": servers}));
    let cfg = serde_json::json!({
        "admin": {"listen": "localhost:2019"},
        "apps": apps
    });
    serde_json::to_string_pretty(&cfg).expect("json") + "\n"
}

fn needing_name(package: &Package) -> impl Iterator<Item = &str> {
    let services = package.services.iter();
    let services = services.filter(|s| crate::adapters::needs_name(&s.app));
    services.map(|s| s.name.as_str())
}

/// The settings file of Jellyfin's web client.
pub const PLAYER_SETTINGS: &str = "/web/config.json";
/// The same-origin sign-in page (first-entry, R8).
pub const PLAYER_ENTRY: &str = "/odiseus/entry";
/// Asked with it, the player answers for itself. So the panel reads what the image brings.
pub const PLAIN: &str = "Odiseus-Plain";

/// The button "Customize" of the player (spec: player-look, R1 and R3). Caddy asks the panel
/// for the settings file with the button added. When the panel does not
/// answer, Caddy asks the player, and it opens all the same, without the button.
fn add_player_routes(servers: &mut serde_json::Map<String, serde_json::Value>, svc: &str) {
    use crate::door::DEVICE;

    for (name, server) in servers {
        let Some(routes) = server["routes"].as_array_mut() else {
            continue;
        };
        for route in routes {
            let Some(handle) = route["handle"].as_array_mut() else {
                continue;
            };
            let dial = handle.last().map(|h| h["upstreams"][0]["dial"].clone());
            let Some(dial) = dial.filter(|d| {
                d.as_str()
                    .is_some_and(|d| d.starts_with(&format!("{svc}:")))
            }) else {
                continue;
            };
            let mut player = serde_json::json!({
                "handler": "subroute",
                "routes": [{
                    "match": [{"path": [PLAYER_SETTINGS], "not": [{"header": {PLAIN: ["*"]}}]}],
                    "handle": [{
                        "handler": "reverse_proxy",
                        "upstreams": [
                            {"dial": format!("unix/{}/panel.sock", crate::service::PANEL_DIR)},
                            {"dial": dial}
                        ],
                        "load_balancing": {"selection_policy": {"policy": "first"}, "retries": 1},
                        "health_checks": {"passive": {"fail_duration": "5s"}},
                        // A panel that hangs, or an older one that says no, does not stop it.
                        "transport": {"protocol": "http", "response_header_timeout": "3s"},
                        "handle_response": [{
                            "match": {"status_code": [4, 5]},
                            "routes": [{"handle": [{
                                "handler": "reverse_proxy",
                                "upstreams": [{"dial": dial}]
                            }]}]
                        }],
                        "headers": {"request": {"delete": [crate::door::DEVICE]}}
                    }],
                    "terminal": true
                }]
            });
            if matches!(name.as_str(), "by_name" | "by_tunnel") {
                let headers = if name == "by_tunnel" {
                    serde_json::json!({"set": {DEVICE: ["{http.request.remote.host}"]}})
                } else {
                    serde_json::json!({"delete": [DEVICE]})
                };
                player["routes"].as_array_mut().expect("written above").push(
                    serde_json::json!({
                        "match": [{"path": [PLAYER_ENTRY]}],
                        "handle": [{
                            "handler": "reverse_proxy",
                            "upstreams": [{"dial": format!("unix/{}/panel.sock", crate::service::PANEL_DIR)}],
                            "headers": {"request": headers}
                        }],
                        "terminal": true
                    }),
                );
            }
            // After who asks the door, which goes first from outside.
            handle.insert(handle.len() - 1, player);
        }
    }
}

/// The port the app listens on inside its container.
fn internal_port(package: &Package, service: &str) -> Option<u16> {
    let app = &package.services.iter().find(|s| s.name == service)?.app;
    crate::server::app_port(app)
}

/// FNV-1a 64-bit, as hex. Used to fingerprint files Odiseus writes; not for secrets.
pub fn fingerprint(text: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in text.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn multimedia() -> Package {
        crate::package::check(include_str!("../packages/multimedia/package.toml")).unwrap()
    }

    fn layout() -> Layout {
        Layout::standard(997, 997, "Europe/Madrid")
    }

    #[test]
    fn only_immich_reaches_the_photos_and_only_caddy_the_network() {
        let one = |name| {
            let text = crate::package::official(name).unwrap();
            (crate::package::check(text).unwrap(), text.to_owned())
        };
        let (films, photos, files) = (one("multimedia"), one("photos"), one("files"));
        let alone = generate(&films.0, &layout());
        assert!(
            !alone.contains("tmpfs: [\"/data"),
            "there is nothing to hide"
        );
        let both = crate::installed::together(&[films.clone(), photos, files]);
        let y = generate(&both, &layout());
        let mut with_data = 0;
        for s in &both.services {
            let block = service_block(&both, s, &layout());
            assert!(!block.contains("ports:"), "{}", s.name);
            assert!(!block.to_lowercase().contains("password:"), "{}", s.name);
            let sees = block.contains(&format!("{}:/data\"", layout().data_root.display()));
            with_data += usize::from(sees);
            let hides = block.contains("/data/photos:ro,size=4k")
                && block.contains("/data/files:ro,size=4k");
            assert_eq!(sees, hides, "{}", s.name);
            let photos = format!("{}/photos:/data\"", layout().data_root.display());
            assert_eq!(block.contains(&photos), s.app == "immich", "{}", s.name);
            let files = format!("{}/files:/files\"", layout().data_root.display());
            assert_eq!(block.contains(&files), s.app == "opencloud", "{}", s.name);
            // Nobody but Immich reaches its database and its cache.
            let helper = crate::adapters::is_helper(&s.app);
            let on_apps = block.contains("networks: [apps");
            assert_eq!(on_apps, !helper, "{}", s.name);
            let on_immich = block.contains("immich]\n");
            assert_eq!(on_immich, s.app.starts_with("immich"), "{}", s.name);
        }
        assert!(with_data >= 4);
        // Once Photos is removed, its photos are still there.
        let mut after = layout();
        after.hidden = vec!["photos".into(), "files".into()];
        let radarr = films
            .0
            .services
            .iter()
            .find(|s| s.name == "radarr")
            .unwrap();
        assert_eq!(
            service_block(&films.0, radarr, &after),
            service_block(&both, radarr, &layout())
        );
        assert_eq!(y.matches("    ports:").count(), 1, "only Caddy");
    }

    #[test]
    fn generated_compose_is_stable_and_complete() {
        let a = generate(&multimedia(), &layout());
        assert_eq!(a, generate(&multimedia(), &layout()));
        for s in multimedia().services {
            assert!(a.contains(&format!("  {}:\n", s.name)), "{}", s.name);
            assert!(
                a.contains(&format!("image: \"{}\"", s.image)),
                "image of {}",
                s.name
            );
            assert!(a.contains(&format!("container_name: \"odiseus-{}\"", s.name)));
        }
    }

    #[test]
    fn no_container_writes_logs_without_limit() {
        let all = [
            "multimedia",
            "photos",
            "files",
            "music",
            "audiobooks",
            "recipes",
        ]
        .map(|name| {
            let text = crate::package::official(name).unwrap();
            (crate::package::check(text).unwrap(), text.to_owned())
        });
        let all = crate::installed::together(&all);
        let mut l = layout();
        for downloads in [Gate::Open, Gate::Held] {
            l.downloads = downloads;
            let y = generate(&all, &l);
            let containers = y.matches("    container_name: ").count();
            assert!(containers > all.services.len());
            assert_eq!(y.matches(LOGS).count(), containers);
        }
    }

    #[test]
    fn no_published_ports_and_no_secrets() {
        let a = generate(&multimedia(), &layout());
        assert_eq!(a.matches("ports:").count(), 1, "only Caddy publishes ports");
        assert!(a.find("ports:") > a.find("  caddy:"));
        assert!(!a.contains("[::]"), "IPv4 only");
        assert!(a.contains("\"0.0.0.0:8096:8096\""));
        assert!(!a.to_lowercase().contains("apikey"), "keys go in env files");
        assert!(!a.contains("privileged"));
    }

    #[test]
    fn apps_run_as_the_odiseus_user() {
        let a = generate(&multimedia(), &layout());
        assert!(a.contains("PUID: \"997\""));
        assert!(a.contains("user: \"997:997\""), "Seerr runs as odiseus");
        assert!(!a.contains("\"1000\""));
    }

    #[test]
    fn servarr_apps_use_env_files_and_share_data() {
        let a = generate(&multimedia(), &layout());
        assert!(a.contains("env_file: [\"/srv/odiseus/secrets/sonarr.env\"]"));
        assert_eq!(a.matches("\"/srv/odiseus/data:/data\"").count(), 5);
    }

    #[test]
    fn quoting_escapes() {
        assert_eq!(q("a\"b\\c\n"), "\"a\\\"b\\\\c\\n\"");
    }

    #[test]
    fn fingerprint_changes_with_content() {
        assert_ne!(fingerprint("a"), fingerprint("b"));
        assert_eq!(fingerprint("a"), fingerprint("a"));
    }

    /// The official package, with the downloads behind `gate`.
    fn behind(gate: Gate) -> String {
        let text = include_str!("../packages/multimedia/package.toml");
        let package = crate::package::check(text).expect("official package");
        let mut l = layout();
        l.downloads = gate;
        generate(&package, &l)
    }

    #[test]
    fn open_downloads_are_as_they_were() {
        let open = behind(Gate::Open);
        assert!(!open.contains("network_mode") && !open.contains("odiseus-vpn"));
    }

    #[test]
    fn downloads_that_are_not_open_have_only_the_network_of_the_vpn() {
        for gate in [
            Gate::Held,
            Gate::Vpn {
                forwards: true,
                open_port: None,
                stamp: 1,
            },
        ] {
            let y = behind(gate);
            let service = |name: &str| {
                let from = y.split(&format!("\n  {name}:\n")).nth(1).expect(name);
                from.split("\n    labels:").next().unwrap().to_owned()
            };
            let qbit = service("qbittorrent");
            assert!(qbit.contains("network_mode: \"service:vpn\""), "{qbit}");
            assert!(!qbit.contains("networks:"), "{qbit}");
            assert!(qbit.contains("exec /init"), "{qbit}");
            let vpn = service("vpn");
            assert!(vpn.contains("aliases: [\"qbittorrent\"]"), "{vpn}");
            assert!(vpn.contains("cap_add: [\"NET_ADMIN\"]"), "{vpn}");
            assert!(vpn.contains("@sha256:"), "pinned");
            assert!(
                !vpn.contains("ports:") && !vpn.contains("network_mode"),
                "{vpn}"
            );
            assert!(!vpn.contains("PRIVATE_KEY"), "no key in compose.yaml");
            assert_eq!(y.matches("NET_ADMIN").count(), 1);
        }
        let held = behind(Gate::Held);
        assert!(held.contains("ip route del default") && !held.contains("/dev/net/tun"));
    }
}

#[cfg(test)]
mod caddy_tests {
    use super::*;

    #[test]
    fn caddy_config_proxies_every_app_and_keeps_admin_local() {
        let pkg =
            crate::package::check(include_str!("../packages/multimedia/package.toml")).unwrap();
        let cfg: serde_json::Value =
            serde_json::from_str(&caddy_config(&pkg, None, false)).unwrap();
        assert_eq!(cfg["admin"]["listen"], "localhost:2019");
        let servers = cfg["apps"]["http"]["servers"].as_object().unwrap();
        assert_eq!(servers.len(), 7);
        assert_eq!(servers["jellyfin"]["listen"][0], ":8096");
        assert_eq!(
            servers["jellyfin"]["routes"][0]["handle"][0]["upstreams"][0]["dial"],
            "jellyfin:8096"
        );
        assert_eq!(
            caddy_config(&pkg, None, false),
            caddy_config(&pkg, None, false)
        );
    }

    #[test]
    fn with_a_name_the_settings_of_the_player_go_through_the_panel() {
        let pkg =
            crate::package::check(include_str!("../packages/multimedia/package.toml")).unwrap();
        assert!(!caddy_config(&pkg, None, true).contains(PLAYER_SETTINGS));
        let cfg: serde_json::Value =
            serde_json::from_str(&caddy_config(&pkg, Some("h.duckdns.org"), true)).unwrap();
        let servers = &cfg["apps"]["http"]["servers"];
        for (server, route) in [("jellyfin", 0), ("by_name", 0), ("by_tunnel", 0)] {
            let handle = servers[server]["routes"][route]["handle"]
                .as_array()
                .unwrap();
            let [.., button, proxy] = handle.as_slice() else {
                panic!("{server}: {handle:?}")
            };
            assert_eq!(proxy["upstreams"][0]["dial"], "jellyfin:8096", "{server}");
            let proxy = &button["routes"][0]["handle"][0];
            assert_eq!(button["routes"][0]["match"][0]["path"][0], PLAYER_SETTINGS);
            // The panel first, and the player if it does not answer.
            assert_eq!(
                proxy["upstreams"][0]["dial"],
                "unix//run/odiseus-panel/panel.sock"
            );
            assert_eq!(proxy["upstreams"][1]["dial"], "jellyfin:8096");
        }
        // From outside, who knows what the device opens goes first.
        let outside = &servers["by_tunnel"]["routes"][0]["handle"];
        assert_eq!(outside.as_array().unwrap().len(), 3);
        // Only the player's.
        assert_eq!(cfg.to_string().matches("subroute").count(), 3);
    }

    #[test]
    fn player_entry_routes_only_on_its_https_name_and_marks_the_tunnel() {
        let pkg =
            crate::package::check(include_str!("../packages/multimedia/package.toml")).unwrap();
        let cfg: serde_json::Value =
            serde_json::from_str(&caddy_config(&pkg, Some("h.duckdns.org"), true)).unwrap();
        let servers = &cfg["apps"]["http"]["servers"];
        for (server, handler) in [("by_name", 0), ("by_tunnel", 1)] {
            let route = &servers[server]["routes"][0];
            assert_eq!(route["match"][0]["host"][0], "jellyfin.h.duckdns.org");
            let entry = &route["handle"][handler]["routes"][1];
            assert_eq!(entry["match"][0]["path"][0], PLAYER_ENTRY);
            let proxy = &entry["handle"][0];
            assert_eq!(
                proxy["upstreams"][0]["dial"],
                "unix//run/odiseus-panel/panel.sock"
            );
            let headers = &proxy["headers"]["request"];
            if server == "by_name" {
                assert_eq!(headers["delete"][0], crate::door::DEVICE);
            } else {
                assert_eq!(
                    headers["set"][crate::door::DEVICE][0],
                    "{http.request.remote.host}"
                );
                assert_eq!(
                    route["handle"][0]["upstreams"][0]["dial"],
                    "unix//run/odiseus-panel/door.sock"
                );
            }
        }
        assert_eq!(cfg.to_string().matches(PLAYER_ENTRY).count(), 2);
        assert!(!caddy_config(&pkg, None, true).contains(PLAYER_ENTRY));
    }

    #[test]
    fn opencloud_opens_only_by_its_name() {
        let pkg = crate::package::check(crate::package::official("files").unwrap()).unwrap();
        let mut l = Layout::standard(997, 997, "UTC");
        let y = generate(&pkg, &l);
        assert!(!y.contains("aliases") && !y.contains(NAMES_LABEL));
        l.domain = Some("h.duckdns.org".into());
        for outside in [false, true] {
            l.outside = outside;
            let y = generate(&pkg, &l);
            assert!(y.contains("OC_URL: \"https://opencloud.h.duckdns.org\""));
            // It finds itself through Caddy, without the router.
            assert!(y.contains("aliases: [\"opencloud.h.duckdns.org\"]"), "{y}");
            assert!(y.contains("\"odiseus.names\": \"opencloud.h.duckdns.org\""));
            assert!(y.contains("\"/srv/odiseus/data/files:/files\""));
            assert!(!y.contains("PASSWORD"), "{y}");
            // Said twice, Docker does not start any of them.
            assert_eq!(y.matches("FRONTEND_ARCHIVER_MAX_SIZE").count(), 1);
            assert_eq!(y.matches("    ports:").count(), 1, "only Caddy");
        }
        let read = |d| -> serde_json::Value {
            serde_json::from_str(&caddy_config(&pkg, d, true)).unwrap()
        };
        let with = read(l.domain.as_deref());
        let servers = &with["apps"]["http"]["servers"];
        let port = &servers["opencloud"]["routes"];
        assert_eq!(port[0]["match"][0]["host"][0], "opencloud.h.duckdns.org");
        let away = &port[1]["handle"][0]["headers"]["Location"][0];
        assert_eq!(away, "https://opencloud.h.duckdns.org/");
        let by_name = &servers["by_name"]["routes"][0]["handle"];
        assert_eq!(by_name[0]["upstreams"][0]["dial"], "opencloud:9200");
        assert_eq!(by_name.as_array().unwrap().len(), 1);
        assert!(by_name[0].get("headers").is_none());
        let without = read(None);
        let port = &without["apps"]["http"]["servers"]["opencloud"]["routes"];
        assert_eq!(port[0]["handle"][0]["handler"], "static_response");
    }

    /// A route, or each route of a server, without the player's button.
    fn without_button_in(route: &serde_json::Value) -> serde_json::Value {
        let mut route = route.clone();
        if let Some(handle) = route["handle"].as_array_mut() {
            handle.retain(|h| h["handler"] != "subroute");
        }
        route
    }

    fn without_button(server: &serde_json::Value) -> serde_json::Value {
        let mut server = server.clone();
        for route in server["routes"].as_array_mut().into_iter().flatten() {
            *route = without_button_in(route);
        }
        server
    }

    #[test]
    fn a_name_adds_https_and_keeps_the_rest() {
        let pkg =
            crate::package::check(include_str!("../packages/multimedia/package.toml")).unwrap();
        let read = |d| -> serde_json::Value {
            serde_json::from_str(&caddy_config(&pkg, d, false)).unwrap()
        };
        let (without, with) = (read(None), read(Some("h.duckdns.org")));
        let servers = &with["apps"]["http"]["servers"];
        for (name, server) in without["apps"]["http"]["servers"].as_object().unwrap() {
            assert_eq!(&without_button(&servers[name]), server);
        }
        let first = &servers["by_name"]["routes"][0];
        assert_eq!(first["match"][0]["host"][0], "jellyfin.h.duckdns.org");
        // Over HTTPS the player also has the way in without a password.
        assert_eq!(
            without_button_in(first)["handle"],
            without_button_in(&servers["jellyfin"]["routes"][0])["handle"]
        );
        assert_eq!(servers["to_https"]["listen"][0], ":80");
        assert!(without["apps"].get("tls").is_none());

        let mut l = Layout::standard(997, 997, "UTC");
        assert!(!caddy_block(&pkg, &l).contains(":443\""));
        l.domain = Some("h.duckdns.org".into());
        assert!(caddy_block(&pkg, &l).contains("\"0.0.0.0:443:443\""));
    }

    #[test]
    fn the_door_of_the_tunnel_is_only_in_its_network() {
        let pkg =
            crate::package::check(include_str!("../packages/multimedia/package.toml")).unwrap();
        let read = |outside| -> serde_json::Value {
            let text = caddy_config(&pkg, Some("h.duckdns.org"), outside);
            serde_json::from_str(&text).unwrap()
        };
        let (off, mut on) = (read(false), read(true));
        assert!(tells_the_device(&on.to_string()));
        assert!(!tells_the_device(&off.to_string()));
        // As it was before the panel knew who comes.
        let old = on.to_string().replace(
            r#""headers":{"request":{"set":{"X-Odiseus-Device":["{http.request.remote.host}"]}}},"#,
            "",
        );
        assert_ne!(old, on.to_string());
        assert!(!tells_the_device(&old));
        let servers = on["apps"]["http"]["servers"].as_object_mut().unwrap();
        let door = servers.remove("by_tunnel").unwrap();
        // A port alone would open it to the apps too, and one could say to be any device.
        assert_eq!(door["listen"], serde_json::json!(["tunnel-door:8443"]));
        let first = &door["listener_wrappers"][0];
        assert_eq!(first["wrapper"], "proxy_protocol");
        assert_eq!(first["fallback_policy"], "reject");
        assert_eq!(first["allow"], serde_json::json!([crate::tunnel::SUBNET]));
        // The same as at home, but asking first, with the name of the app. All but the last,
        // which is for the names that nobody has.
        let mut routes = door["routes"].as_array().unwrap().clone();
        let mut asked = Vec::new();
        for route in &mut routes {
            *route = without_button_in(route);
            let handle = route["handle"].as_array_mut().unwrap();
            if handle.len() == 2 {
                let ask = handle.remove(0);
                let app = handle[0].as_object_mut().unwrap();
                assert_eq!(app.remove("stream_timeout"), Some("1h".into()));
                let dial = &ask["upstreams"][0]["dial"];
                assert_eq!(dial, "unix//run/odiseus-panel/door.sock");
                let app = &ask["headers"]["request"]["set"]["X-Odiseus-App"][0];
                // The panel is told who comes, by the tunnel only. The apps are not.
                let headers = handle[0].as_object_mut().unwrap().get_mut("headers");
                assert_eq!(headers.is_some(), app == "_panel");
                if let Some(headers) = headers {
                    let set =
                        serde_json::json!({"X-Odiseus-Device": ["{http.request.remote.host}"]});
                    assert_eq!(headers["request"], serde_json::json!({ "set": set }));
                    *headers = serde_json::json!({"request": {"delete": ["X-Odiseus-Device"]}});
                }
                let host = route["match"][0]["host"][0].as_str().unwrap();
                asked.push((app.as_str().unwrap().to_owned(), host.to_owned()));
            }
        }
        assert_eq!(
            serde_json::json!(routes),
            without_button(&servers["by_name"])["routes"]
        );
        assert_eq!(asked.len(), routes.len() - 1);
        for (app, host) in asked {
            let own = format!("{app}.h.duckdns.org");
            assert_eq!(
                host,
                if app == "_panel" {
                    "h.duckdns.org"
                } else {
                    &own
                }
            );
        }
        assert_eq!(on, off, "at home nothing changes");
        // Nor without a name.
        assert!(!caddy_config(&pkg, None, true).contains("tunnel"));

        let mut l = Layout::standard(997, 997, "UTC");
        l.domain = Some("h.duckdns.org".into());
        let before = generate(&pkg, &l);
        assert!(!before.contains("tunnel"));
        l.outside = true;
        let after = generate(&pkg, &l);
        assert_eq!(after.matches("aliases: [tunnel-door]").count(), 1);
        assert_eq!(
            after.matches("tunnel: {").count(),
            2,
            "the network and Caddy"
        );
        let ports = published_ports(&pkg, l.domain.as_deref());
        assert!(!ports.contains(&crate::tunnel::DOOR_PORT));
        for s in &pkg.services {
            let same = service_fingerprint(&pkg, s, &l);
            assert!(before.contains(&same) && after.contains(&same));
        }
    }
}
