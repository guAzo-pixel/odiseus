//! The real runner: carries out operations on this server (spec: installer, R4 to R9).
//!
//! PR A covers the host adapter, folders, env files, qBittorrent's config, starting the
//! containers and waiting until each app answers. Connections come in PR B.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt, chown};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::adapters::Operation;
use crate::compose::{self, Layout};
use crate::engine::{Apply, Check, Known, Runner, Timing};
use crate::media;
use crate::package::Package;
use crate::qbit;
use crate::secrets::SecretStore;
use crate::servarr;
use crate::system;
use serde_json::Value;
use serde_json::json;

pub const USER: &str = "odiseus";
const ADMIN_SECRET: &str = "admin.password";

/// Port each app listens on inside its container.
pub fn app_port(app: &str) -> Option<u16> {
    Some(match app {
        "jellyfin" => 8096,
        "seerr" => 5055,
        "sonarr" => 8989,
        "radarr" => 7878,
        "prowlarr" => 9696,
        "bazarr" => 6767,
        "qbittorrent" => 8080,
        _ => return None,
    })
}

/// The uid and gid of the `odiseus` user, if it exists.
pub fn odiseus_ids() -> Option<(u32, u32)> {
    let o = system::run("getent", &["passwd", USER], None, Duration::from_secs(5)).ok()?;
    let f: Vec<&str> = o.stdout.trim().split(':').collect();
    Some((f.get(2)?.parse().ok()?, f.get(3)?.parse().ok()?))
}

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

pub struct ServerRunner {
    pub package: Arc<Package>,
    /// Layout without ids; ids are read from the `odiseus` user when needed.
    pub base: Layout,
    pub secrets: Arc<SecretStore>,
}

/// Creates `dir` if missing, with `mode` and owner. Never touches an existing folder.
fn make_dir(dir: &Path, mode: u32, owner: Option<(u32, u32)>) -> Result<bool, String> {
    if fs::symlink_metadata(dir).is_ok() {
        return Ok(false);
    }
    // Create each missing level ourselves, so parents get the same owner and mode.
    let mut missing: Vec<&Path> = dir
        .ancestors()
        .take_while(|p| fs::symlink_metadata(p).is_err())
        .collect();
    missing.reverse();
    for d in missing {
        fs::create_dir(d).map_err(|e| format!("cannot create {}: {e}", d.display()))?;
        fs::set_permissions(d, fs::Permissions::from_mode(mode)).map_err(|e| e.to_string())?;
        if let Some((u, g)) = owner {
            chown(d, Some(u), Some(g)).map_err(|e| e.to_string())?;
        }
    }
    Ok(true)
}

/// Is `path` a real folder? `Ok(false)` if missing; an error if it is a link or a file.
fn real_dir(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Err(_) => Ok(false),
        Ok(m) if m.file_type().is_symlink() => {
            Err(format!("{} is a symbolic link", path.display()))
        }
        Ok(m) if !m.is_dir() => Err(format!("{} is not a folder", path.display())),
        Ok(_) => Ok(true),
    }
}

fn unsafe_path(why: String) -> Check {
    Check::Changed {
        field: "(path)".into(),
        current: why,
        wanted: "a real folder created by Odiseus".into(),
        secret: false,
    }
}

/// Writes a file atomically with `mode`.
fn write_file(path: &Path, text: &str, mode: u32, owner: Option<(u32, u32)>) -> Result<(), String> {
    let tmp = path.with_extension("odiseus-tmp");
    let _ = fs::remove_file(&tmp);
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&tmp)
        .map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    f.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    f.sync_all().map_err(|e| e.to_string())?;
    drop(f);
    if let Some((u, g)) = owner {
        chown(&tmp, Some(u), Some(g)).map_err(|e| e.to_string())?;
    }
    fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(())
}

impl ServerRunner {
    fn layout(&self) -> Option<Layout> {
        let (uid, gid) = odiseus_ids()?;
        Some(Layout {
            uid,
            gid,
            ..self.base.clone()
        })
    }

    fn service_of(&self, op: &Operation) -> Option<(String, String)> {
        let app = op.id.split('.').next()?;
        self.package
            .services
            .iter()
            .find(|s| s.app == app)
            .map(|s| (s.name.clone(), s.app.clone()))
    }

    /// Runs `docker compose` on Odiseus's project with extra arguments.
    fn compose(
        &self,
        l: &Layout,
        extra: &[&str],
        limit: Duration,
    ) -> Result<system::Output, String> {
        let file = l.compose_file().to_string_lossy().into_owned();
        let over = l.override_file().to_string_lossy().into_owned();
        let mut a = vec!["compose", "-p", "odiseus", "-f", &file, "-f", &over];
        a.extend_from_slice(extra);
        system::run("docker", &a, None, limit).map_err(|e| e.to_string())
    }

    fn data_dirs(&self, l: &Layout) -> Vec<PathBuf> {
        let mut v = vec![l.data_root.clone()];
        for f in &self.package.folders {
            v.push(l.data_root.join(&f.default));
            if f.role == "downloads" {
                v.push(l.data_root.join(&f.default).join("incomplete"));
            }
        }
        v
    }

    fn container_ip(&self, service: &str) -> Option<String> {
        let o = system::run(
            "docker",
            &[
                "inspect",
                "-f",
                "{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}",
                &compose::container(service),
            ],
            None,
            secs(15),
        )
        .ok()?;
        let ip = o.stdout.trim().to_owned();
        (o.ok() && !ip.is_empty()).then_some(ip)
    }

    /// Reads a secret. Only applies may create one (`create`); checks never do, so a
    /// lost secret is reported instead of silently replaced (state-and-steps R15).
    fn secret(&self, name: &str, create: bool) -> Result<String, String> {
        let r = if create {
            self.secrets.get_or_create(name)
        } else {
            self.secrets.get(name)
        };
        r.map_err(|e| e.to_string())
    }

    fn admin_password(&self, create: bool) -> Result<String, String> {
        self.secret(ADMIN_SECRET, create)
    }

    fn env_text(&self, service: &str, app: &str, create: bool) -> Result<String, String> {
        let key = self.secret(&format!("{service}.api_key"), create)?;
        let p = app.to_ascii_uppercase();
        Ok(format!(
            "{p}__AUTH__APIKEY={key}\n{p}__AUTH__METHOD=Forms\n{p}__AUTH__REQUIRED=Enabled\n"
        ))
    }

    fn qbit_conf_path(&self, l: &Layout, service: &str) -> PathBuf {
        l.app_config(service)
            .join("qBittorrent")
            .join("qBittorrent.conf")
    }

    /// Published ports (Docker's PortBindings) and network mode of a container.
    fn published(&self, service: &str) -> Result<(Value, String), String> {
        let o = system::run(
            "docker",
            &[
                "inspect",
                "-f",
                "{{json .HostConfig.PortBindings}} {{.HostConfig.NetworkMode}}",
                &compose::container(service),
            ],
            None,
            secs(15),
        )
        .map_err(|e| e.to_string())?;
        let out = o.stdout.trim();
        let (ports, net) = out.rsplit_once(' ').unwrap_or((out, ""));
        Ok((
            serde_json::from_str(ports).unwrap_or(Value::Null),
            net.to_owned(),
        ))
    }

    /// The config Caddy is running, from its admin API, if Caddy runs.
    fn caddy_active_config(&self) -> Option<Value> {
        self.running(compose::CADDY)?;
        let o = system::run(
            "docker",
            &[
                "exec",
                &compose::container(compose::CADDY),
                "wget",
                "-qO-",
                "http://127.0.0.1:2019/config/",
            ],
            None,
            secs(20),
        )
        .ok()?;
        serde_json::from_str(o.stdout.trim()).ok()
    }

    /// Image and config label of the running container, if it runs.
    fn running(&self, service: &str) -> Option<(String, String)> {
        let o = system::run(
            "docker",
            &[
                "inspect",
                "-f",
                "{{.State.Running}} {{.Config.Image}} {{index .Config.Labels \"odiseus.config\"}}",
                &compose::container(service),
            ],
            None,
            secs(15),
        )
        .ok()?;
        if !o.ok() {
            return None;
        }
        let mut it = o.stdout.split_whitespace();
        if it.next() != Some("true") {
            return None;
        }
        let image = it.next()?.to_owned();
        Some((image, it.next().unwrap_or_default().to_owned()))
    }

    fn agent() -> ureq::Agent {
        ureq::AgentBuilder::new()
            .timeout_connect(secs(3))
            .timeout(secs(10))
            .build()
    }

    fn is_ready(&self, service: &str, app: &str) -> Result<bool, String> {
        let Some(ip) = self.container_ip(service) else {
            return Ok(false);
        };
        let port = app_port(app).ok_or("unknown app")?;
        let base = format!("http://{ip}:{port}");
        let agent = Self::agent();
        let ok = match app {
            "sonarr" | "radarr" | "prowlarr" => {
                let v = if app == "prowlarr" { "v1" } else { "v3" };
                let key = self
                    .secrets
                    .get(&format!("{service}.api_key"))
                    .map_err(|e| e.to_string())?;
                agent
                    .get(&format!("{base}/api/{v}/system/status"))
                    .set("X-Api-Key", &key)
                    .call()
                    .is_ok()
            }
            "qbittorrent" => {
                let pw = self.admin_password(false)?;
                agent
                    .post(&format!("{base}/api/v2/auth/login"))
                    .send_form(&[("username", "admin"), ("password", &pw)])
                    .ok()
                    // qBittorrent 5 answers 204 on success; older versions 200 "Ok.".
                    .is_some_and(|r| {
                        r.status() == 204 || r.into_string().is_ok_and(|b| b.trim() == "Ok.")
                    })
            }
            "seerr" => agent.get(&format!("{base}/api/v1/status")).call().is_ok(),
            _ => agent.get(&format!("{base}/")).call().is_ok(),
        };
        Ok(ok)
    }

    fn check_inner(&self, op: &'static Operation, known: &Known) -> Result<Check, String> {
        let correct = |fp: String| Check::Correct {
            resource_id: None,
            fingerprint: fp,
        };
        match op.id {
            "host.docker" => {
                // The daemon must answer too, not only the client be installed.
                let daemon = system::run(
                    "docker",
                    &["info", "--format", "{{.ServerVersion}}"],
                    None,
                    secs(20),
                )
                .is_ok_and(|o| o.ok());
                let compose = system::run("docker", &["compose", "version"], None, secs(20))
                    .is_ok_and(|o| o.ok());
                Ok(if daemon && compose {
                    correct("docker".into())
                } else {
                    Check::Missing
                })
            }
            "host.user" => Ok(match odiseus_ids() {
                Some((u, g)) => correct(format!("{u}:{g}")),
                None => Check::Missing,
            }),
            "host.layout" => {
                let l = &self.base;
                let mut all = vec![l.root.clone(), l.apps(), l.state(), l.secrets()];
                all.extend(self.data_dirs(l));
                for d in &all {
                    match real_dir(d) {
                        Err(e) => return Ok(unsafe_path(e)),
                        Ok(false) => return Ok(Check::Missing),
                        Ok(true) => {}
                    }
                }
                // The disk check (installer R5) needs the recorded device.
                if !l.state().join("data-root-device").is_file() {
                    return Ok(Check::Missing);
                }
                Ok(correct("layout".into()))
            }
            "host.compose_file" => {
                let l = self.layout().ok_or("the odiseus user does not exist")?;
                let wanted = compose::generate(&self.package, &l);
                let path = l.compose_file();
                let Ok(current) = fs::read_to_string(&path) else {
                    return Ok(Check::Missing);
                };
                if !l.override_file().is_file() {
                    return Ok(Check::Missing);
                }
                let fp = compose::fingerprint(&current);
                Ok(if current == wanted {
                    correct(fp)
                } else if known.fingerprint.as_deref() == Some(fp.as_str()) {
                    Check::PlannedUpdate {
                        field: "compose.yaml".into(),
                    }
                } else {
                    Check::Changed {
                        field: path.display().to_string(),
                        current: format!("contents with fingerprint {fp}"),
                        wanted: format!(
                            "contents with fingerprint {}",
                            compose::fingerprint(&wanted)
                        ),
                        secret: false,
                    }
                })
            }
            "host.caddy_config" => {
                let wanted = compose::caddy_config(&self.package);
                let path = self.base.caddy_config();
                let Ok(current) = fs::read_to_string(&path) else {
                    return Ok(Check::Missing);
                };
                let fp = compose::fingerprint(&current);
                // The config Caddy is running, read through its admin API, must be the
                // same as the file: a change made through the API is drift too.
                if current == wanted
                    && let Some(active) = self.caddy_active_config()
                {
                    let want: Value = serde_json::from_str(&wanted).map_err(|e| e.to_string())?;
                    if active != want {
                        return Ok(Check::Changed {
                            field: "Caddy's running config".into(),
                            current: format!(
                                "fingerprint {}",
                                compose::fingerprint(&active.to_string())
                            ),
                            wanted: format!(
                                "fingerprint {}",
                                compose::fingerprint(&want.to_string())
                            ),
                            secret: false,
                        });
                    }
                }
                Ok(if current == wanted {
                    correct(fp)
                } else if known.fingerprint.as_deref() == Some(fp.as_str()) {
                    Check::PlannedUpdate {
                        field: "caddy.json".into(),
                    }
                } else {
                    Check::Changed {
                        field: path.display().to_string(),
                        current: format!("contents with fingerprint {fp}"),
                        wanted: format!(
                            "contents with fingerprint {}",
                            compose::fingerprint(&wanted)
                        ),
                        secret: false,
                    }
                })
            }
            "host.caddy_start" => {
                let l = self.layout().ok_or("the odiseus user does not exist")?;
                let label = compose::fingerprint(&compose::caddy_block(&self.package, &l));
                Ok(match self.running(compose::CADDY) {
                    None => Check::Missing,
                    Some((img, lab)) if img == compose::CADDY_IMAGE && lab == label => {
                        // The override file could change ports or network and keep the label:
                        // compare what Docker actually publishes.
                        let mut want = serde_json::Map::new();
                        for (_, p) in compose::web_ports(&self.package) {
                            want.insert(
                                format!("{p}/tcp"),
                                json!([{"HostIp": "0.0.0.0", "HostPort": p.to_string()}]),
                            );
                        }
                        let (ports, net) = self.published(compose::CADDY)?;
                        if ports != Value::Object(want) || net != "odiseus_apps" {
                            Check::Changed {
                                field: "Caddy's published ports or network".into(),
                                current: format!("{ports} on {net}"),
                                wanted: "one IPv4 port per app on odiseus_apps".into(),
                                secret: false,
                            }
                        } else {
                            correct(label)
                        }
                    }
                    Some((img, lab)) => Check::Changed {
                        field: "Caddy container".into(),
                        current: format!("{img} {lab}"),
                        wanted: format!("{} {label}", compose::CADDY_IMAGE),
                        secret: false,
                    },
                })
            }
            "host.caddy_ready" => {
                let agent = ureq::AgentBuilder::new()
                    .timeout_connect(secs(3))
                    .timeout(secs(10))
                    .redirects(0)
                    .build();
                for (svc, port) in compose::web_ports(&self.package) {
                    let app = self
                        .package
                        .services
                        .iter()
                        .find(|s| s.name == svc)
                        .map(|s| s.app.clone())
                        .unwrap_or_default();
                    let resp = match agent.get(&format!("http://127.0.0.1:{port}/")).call() {
                        Ok(r) => r,
                        Err(ureq::Error::Status(_, r)) => r,
                        Err(_) => return Ok(Check::Missing),
                    };
                    let status = resp.status();
                    let location = resp.header("Location").unwrap_or_default().to_owned();
                    // Through Caddy, an anonymous visit must land on the app's login
                    // (or on Jellyfin's web client, which asks for it).
                    let ok = match app.as_str() {
                        "sonarr" | "radarr" | "prowlarr" | "seerr" => {
                            (300..400).contains(&status) && location.contains("/login")
                        }
                        "jellyfin" => (300..400).contains(&status) && location.contains("web"),
                        _ => status == 200,
                    };
                    if !ok {
                        return Ok(if status == 502 || status == 503 {
                            Check::Missing
                        } else {
                            Check::Changed {
                                field: format!("{svc} through Caddy"),
                                current: format!("HTTP {status} {location}"),
                                wanted: "the app's login page".into(),
                                secret: false,
                            }
                        });
                    }
                }
                Ok(correct("caddy answers".into()))
            }
            id => {
                let (service, app) = self
                    .service_of(op)
                    .ok_or("operation of an unknown service")?;
                if let Some(r) = self.arr_check(op, known, &service, &app) {
                    return r;
                }
                if let Some(r) = self.media_check(op, &service, &app) {
                    return r;
                }
                let what = id.rsplit('.').next().unwrap_or_default();
                match what {
                    "folders" => {
                        let dir = self.base.app_config(&service);
                        match real_dir(&dir) {
                            Err(e) => Ok(unsafe_path(e)),
                            Ok(false) => Ok(Check::Missing),
                            Ok(true) => {
                                use std::os::unix::fs::MetadataExt;
                                let m = fs::metadata(&dir).map_err(|e| e.to_string())?;
                                let ids = odiseus_ids();
                                if m.mode() & 0o077 != 0 {
                                    Ok(Check::Changed {
                                        field: format!("mode of {}", dir.display()),
                                        current: format!("{:o}", m.mode() & 0o777),
                                        wanted: "700".into(),
                                        secret: false,
                                    })
                                } else if ids.is_some_and(|(u, _)| u != m.uid()) {
                                    Ok(Check::Changed {
                                        field: format!("owner of {}", dir.display()),
                                        current: m.uid().to_string(),
                                        wanted: USER.into(),
                                        secret: false,
                                    })
                                } else {
                                    Ok(correct("folder".into()))
                                }
                            }
                        }
                    }
                    "env" => {
                        let path = self.base.env_file(&service);
                        let Ok(cur) = fs::read_to_string(&path) else {
                            return Ok(Check::Missing);
                        };
                        let wanted = match self.env_text(&service, &app, false) {
                            Ok(w) => w,
                            Err(e) => return Ok(Check::CannotCheck(e)),
                        };
                        Ok(if cur == wanted {
                            correct(compose::fingerprint(&self.secrets.redact(&cur)))
                        } else {
                            Check::Changed {
                                field: path.display().to_string(),
                                current: "<secret>".into(),
                                wanted: "<secret>".into(),
                                secret: true,
                            }
                        })
                    }
                    "config" if app == "qbittorrent" => {
                        let l = &self.base;
                        let Ok(conf) = fs::read_to_string(self.qbit_conf_path(l, &service)) else {
                            return Ok(Check::Missing);
                        };
                        let pw = match self.admin_password(false) {
                            Ok(p) => p,
                            Err(e) => return Ok(Check::CannotCheck(e)),
                        };
                        Ok(match qbit::first_difference(&conf, &pw) {
                            None => correct("qbittorrent config".into()),
                            Some((field, current, wanted)) => Check::Changed {
                                secret: field.contains("Password"),
                                field,
                                current,
                                wanted,
                            },
                        })
                    }
                    "start" => {
                        let l = self.layout().ok_or("the odiseus user does not exist")?;
                        let svc = self
                            .package
                            .services
                            .iter()
                            .find(|s| s.name == service)
                            .ok_or("unknown service")?;
                        let label = compose::service_fingerprint(svc, &l);
                        Ok(match self.running(&service) {
                            None => Check::Missing,
                            Some((img, lab)) if img == svc.image && lab == label => {
                                let (ports, _) = self.published(&service)?;
                                let none = ports.is_null()
                                    || ports.as_object().is_some_and(|m| m.is_empty());
                                if none {
                                    correct(label)
                                } else {
                                    Check::Changed {
                                        field: format!("published ports of {service}"),
                                        current: ports.to_string(),
                                        wanted: "none (only Caddy publishes ports)".into(),
                                        secret: false,
                                    }
                                }
                            }
                            Some((img, _)) if img != svc.image => Check::Changed {
                                field: "image".into(),
                                current: img,
                                wanted: svc.image.clone(),
                                secret: false,
                            },
                            Some((_, lab)) => Check::Changed {
                                field: "container settings (odiseus.config label)".into(),
                                current: lab,
                                wanted: label,
                                secret: false,
                            },
                        })
                    }
                    "ready" => Ok(if self.is_ready(&service, &app)? {
                        correct("ready".into())
                    } else {
                        Check::Missing
                    }),
                    _ => Ok(Check::CannotCheck(format!(
                        "`{id}` is not implemented yet (next installer PR)"
                    ))),
                }
            }
        }
    }

    fn apply_inner(&self, op: &'static Operation) -> Result<Apply, String> {
        match op.id {
            "host.docker" => {
                let env_ok = |o: system::Output, what: &str| {
                    if o.ok() {
                        Ok(())
                    } else {
                        Err(format!(
                            "{what} failed: {}",
                            o.stderr.lines().last().unwrap_or("")
                        ))
                    }
                };
                // A server installed from an ISO often keeps a `cdrom:` package source that no
                // longer works, which makes `apt-get update` fail as a whole. The other
                // sources are still refreshed, so carry on and only fail if Docker cannot be
                // installed; then explain the likely cause.
                let update = system::run("apt-get", &["update", "-q"], None, secs(300))
                    .map_err(|e| e.to_string())?;
                let update_note = if update.ok() {
                    String::new()
                } else {
                    let last = update.stderr.lines().last().unwrap_or("").to_owned();
                    let hint = if update.stderr.contains("cdrom") {
                        " (an old installation-disc source; remove its line from /etc/apt/sources.list or /etc/apt/sources.list.d/)"
                    } else {
                        ""
                    };
                    format!("; earlier, apt-get update said: {last}{hint}")
                };
                let install = system::run(
                    "apt-get",
                    &["install", "-y", "-q", "docker.io", "docker-compose-v2"],
                    None,
                    secs(900),
                )
                .map_err(|e| e.to_string())?;
                if !install.ok() {
                    return Ok(Apply::Failed(format!(
                        "installing Docker failed: {}{update_note}",
                        install.stderr.lines().last().unwrap_or("")
                    )));
                }
                env_ok(
                    system::run("systemctl", &["enable", "--now", "docker"], None, secs(120))
                        .map_err(|e| e.to_string())?,
                    "starting Docker",
                )?;
                Ok(Apply::Ok)
            }
            "host.user" => {
                let o = system::run(
                    "useradd",
                    &[
                        "--system",
                        "--user-group",
                        "--no-create-home",
                        "--shell",
                        "/usr/sbin/nologin",
                        USER,
                    ],
                    None,
                    secs(30),
                )
                .map_err(|e| e.to_string())?;
                if o.ok() {
                    Ok(Apply::Ok)
                } else {
                    Ok(Apply::Failed(o.stderr.trim().to_owned()))
                }
            }
            "host.layout" => {
                let l = self.layout().ok_or("the odiseus user does not exist")?;
                let ids = Some((l.uid, l.gid));
                make_dir(&l.root, 0o755, None)?;
                make_dir(&l.apps(), 0o755, None)?;
                make_dir(&l.state(), 0o700, None)?;
                make_dir(&l.secrets(), 0o700, None)?;
                for d in self.data_dirs(&l) {
                    make_dir(&d, 0o775, ids)?;
                }
                // Remember which disk holds the data (installer R5).
                let dev_file = l.state().join("data-root-device");
                if !dev_file.exists() {
                    use std::os::unix::fs::MetadataExt;
                    let dev = fs::metadata(&l.data_root).map_err(|e| e.to_string())?.dev();
                    write_file(&dev_file, &dev.to_string(), 0o600, None)?;
                }
                Ok(Apply::Ok)
            }
            "host.compose_file" => {
                let l = self.layout().ok_or("the odiseus user does not exist")?;
                write_file(
                    &l.compose_file(),
                    &compose::generate(&self.package, &l),
                    0o644,
                    None,
                )?;
                if !l.override_file().exists() {
                    write_file(
                        &l.override_file(),
                        "# Your own changes to the Odiseus services go here.\n# Odiseus never writes this file.\nservices: {}\n",
                        0o644,
                        None,
                    )?;
                }
                Ok(Apply::Ok)
            }
            "host.caddy_config" => {
                let l = self.layout().ok_or("the odiseus user does not exist")?;
                let ids = Some((l.uid, l.gid));
                make_dir(&l.caddy_dir(), 0o755, None)?;
                make_dir(&l.caddy_dir().join("data"), 0o700, ids)?;
                make_dir(&l.caddy_dir().join("config"), 0o700, ids)?;
                write_file(
                    &l.caddy_config(),
                    &compose::caddy_config(&self.package),
                    0o644,
                    None,
                )?;
                // A running Caddy loads it through its admin API (localhost inside the container).
                if self.running(compose::CADDY).is_some() {
                    let o = system::run(
                        "docker",
                        &[
                            "exec",
                            &compose::container(compose::CADDY),
                            "caddy",
                            "reload",
                            "--config",
                            "/etc/caddy/caddy.json",
                            "--address",
                            "127.0.0.1:2019",
                        ],
                        None,
                        secs(60),
                    )
                    .map_err(|e| e.to_string())?;
                    if !o.ok() {
                        return Ok(Apply::Failed(format!(
                            "Caddy refused the config: {}",
                            o.stderr.trim()
                        )));
                    }
                }
                Ok(Apply::Ok)
            }
            "host.caddy_start" => {
                let l = self.layout().ok_or("the odiseus user does not exist")?;
                let o = self.compose(
                    &l,
                    &["up", "-d", "--no-deps", "--quiet-pull", compose::CADDY],
                    secs(900),
                )?;
                Ok(if o.ok() {
                    Apply::Ok
                } else {
                    Apply::Failed(format!("Caddy did not start: {}", o.stderr.trim()))
                })
            }
            "host.caddy_ready" => Ok(Apply::Ok),
            id => {
                let (service, app) = self
                    .service_of(op)
                    .ok_or("operation of an unknown service")?;
                if let Some(r) = self.arr_apply(op, &service, &app) {
                    return r;
                }
                if let Some(r) = self.media_apply(op, &service, &app) {
                    return r;
                }
                let l = self.layout().ok_or("the odiseus user does not exist")?;
                let ids = Some((l.uid, l.gid));
                match id.rsplit('.').next().unwrap_or_default() {
                    "folders" => {
                        make_dir(&l.app_config(&service), 0o700, ids)?;
                        Ok(Apply::Ok)
                    }
                    "env" => {
                        write_file(
                            &l.env_file(&service),
                            &self.env_text(&service, &app, true)?,
                            0o600,
                            None,
                        )?;
                        Ok(Apply::Ok)
                    }
                    "config" if app == "qbittorrent" => {
                        let was_running = self.running(&service).is_some();
                        if was_running {
                            self.compose(&l, &["stop", &service], secs(120))?;
                        }
                        let path = self.qbit_conf_path(&l, &service);
                        let dir = path.parent().expect("has a parent");
                        make_dir(dir, 0o700, ids)?;
                        let mut salt = [0u8; 16];
                        fs::File::open("/dev/urandom")
                            .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut salt))
                            .map_err(|e| e.to_string())?;
                        let hash = qbit::hash_password(&self.admin_password(true)?, &salt);
                        write_file(&path, &qbit::initial_config(&hash), 0o600, ids)?;
                        if was_running {
                            let o = self.compose(&l, &["start", &service], secs(120));
                            if !o.is_ok_and(|o| o.ok()) {
                                return Ok(Apply::RestartFailed(format!(
                                    "{service} did not start"
                                )));
                            }
                        }
                        Ok(Apply::Ok)
                    }
                    "start" => {
                        let o = self.compose(
                            &l,
                            &["up", "-d", "--no-deps", "--quiet-pull", &service],
                            secs(900),
                        )?;
                        if o.ok() {
                            Ok(Apply::Ok)
                        } else {
                            let logs = system::run(
                                "docker",
                                &["logs", "--tail", "15", &compose::container(&service)],
                                None,
                                secs(20),
                            )
                            .map(|l| l.stdout + &l.stderr)
                            .unwrap_or_default();
                            Ok(Apply::Failed(self.secrets.redact(&format!(
                                "{} did not start: {}\n{logs}",
                                service,
                                o.stderr.trim()
                            ))))
                        }
                    }
                    // Waiting is all there is to do: the engine's settle window checks again.
                    "ready" => Ok(Apply::Ok),
                    _ => Ok(Apply::Failed(format!("`{id}` is not implemented yet"))),
                }
            }
        }
    }
}

/// The Servarr operations of installer part B1.
impl ServerRunner {
    fn arr(&self, service: &str, app: &str) -> Result<servarr::Arr, String> {
        let ip = self
            .container_ip(service)
            .ok_or_else(|| format!("{service} is not running"))?;
        let port = app_port(app).ok_or("unknown app")?;
        let key = self.secret(&format!("{service}.api_key"), false)?;
        Ok(servarr::Arr::new(&ip, port, app, key))
    }

    fn service_for_app(&self, app: &str) -> Option<String> {
        self.package
            .services
            .iter()
            .find(|s| s.app == app)
            .map(|s| s.name.clone())
    }

    /// Path inside the containers of a package folder role (the data root is /data).
    fn container_path(&self, role: &str) -> Option<String> {
        self.package
            .folders
            .iter()
            .find(|f| f.role == role)
            .map(|f| format!("/data/{}", f.default.trim_end_matches('/')))
    }

    fn root_role(app: &str) -> &'static str {
        if app == "sonarr" {
            "media.tv"
        } else {
            "media.movies"
        }
    }

    fn dl_wanted(&self, app: &str) -> Result<Vec<(&'static str, serde_json::Value)>, String> {
        let host = self
            .service_for_app("qbittorrent")
            .ok_or("no qbittorrent service")?;
        let (cat_field, cat) = if app == "sonarr" {
            ("tvCategory", "tv")
        } else {
            ("movieCategory", "movies")
        };
        Ok(vec![
            ("host", json!(host)),
            ("port", json!(8080)),
            ("username", json!("admin")),
            (cat_field, json!(cat)),
            ("enable", json!(true)),
        ])
    }

    fn app_wanted(
        &self,
        target_app: &str,
    ) -> Result<Vec<(&'static str, serde_json::Value)>, String> {
        let target = self
            .service_for_app(target_app)
            .ok_or("target service missing")?;
        let prowlarr = self
            .service_for_app("prowlarr")
            .ok_or("no prowlarr service")?;
        let port = app_port(target_app).ok_or("unknown app")?;
        Ok(vec![
            ("baseUrl", json!(format!("http://{target}:{port}"))),
            ("prowlarrUrl", json!(format!("http://{prowlarr}:9696"))),
            ("syncLevel", json!("fullSync")),
        ])
    }

    fn arr_check(
        &self,
        op: &'static Operation,
        known: &Known,
        service: &str,
        app: &str,
    ) -> Option<Result<Check, String>> {
        if !matches!(app, "sonarr" | "radarr" | "prowlarr") {
            return None;
        }
        let kind = op.id.split('.').nth(1)?;
        if !matches!(
            kind,
            "login" | "root_folder" | "download_client" | "application"
        ) {
            return None;
        }
        Some((|| {
            let arr = match self.arr(service, app) {
                Ok(a) => a,
                Err(e) => return Ok(Check::CannotCheck(e)),
            };
            let correct = |id: Option<String>, fp: String| Check::Correct {
                resource_id: id,
                fingerprint: fp,
            };
            match kind {
                "login" => {
                    let pw = self.admin_password(false)?;
                    Ok(if arr.login_enforced(&pw)? {
                        correct(None, "admin".into())
                    } else {
                        Check::Missing
                    })
                }
                "root_folder" => {
                    let path = self
                        .container_path(Self::root_role(app))
                        .ok_or("no media folder in the package")?;
                    let list = arr.list("rootfolder")?;
                    Ok(
                        match list.iter().find(|r| {
                            r["path"].as_str().map(|p| p.trim_end_matches('/'))
                                == Some(path.as_str())
                        }) {
                            Some(r) => correct(Some(r["id"].to_string()), path),
                            None => Check::Missing,
                        },
                    )
                }
                "download_client" => {
                    let wanted = self.dl_wanted(app)?;
                    let list = arr.list("downloadclient")?;
                    let item = match servarr::find(
                        &list,
                        known.resource_id.as_deref(),
                        servarr::DL_CLIENT_NAME,
                        "QBittorrent",
                    ) {
                        Err(e) => return Ok(Check::CannotCheck(e)),
                        Ok(None) => return Ok(Check::Missing),
                        Ok(Some(i)) => i,
                    };
                    if let Some(changed) = servarr::compare(item, &wanted) {
                        return Ok(changed);
                    }
                    // The password is masked in the API: let the app test it.
                    Ok(match arr.test_saved("downloadclient", item)? {
                        None => {
                            correct(Some(item["id"].to_string()), servarr::fingerprint(&wanted))
                        }
                        Some(why) => Check::Changed {
                            field: "connection test (password or address)".into(),
                            current: why,
                            wanted: "the app reaches qBittorrent".into(),
                            secret: false,
                        },
                    })
                }
                _ => {
                    let target_app = op.id.rsplit('.').next().unwrap_or_default();
                    let wanted = self.app_wanted(target_app)?;
                    let list = arr.list("applications")?;
                    let item = match servarr::find(
                        &list,
                        known.resource_id.as_deref(),
                        &servarr::application_name(target_app),
                        servarr::app_name(target_app),
                    ) {
                        Err(e) => return Ok(Check::CannotCheck(e)),
                        Ok(None) => return Ok(Check::Missing),
                        Ok(Some(i)) => i,
                    };
                    if let Some(changed) = servarr::compare(item, &wanted) {
                        return Ok(changed);
                    }
                    // The API key is masked: let Prowlarr test the connection.
                    Ok(match arr.test_saved("applications", item)? {
                        None => {
                            correct(Some(item["id"].to_string()), servarr::fingerprint(&wanted))
                        }
                        Some(why) => Check::Changed {
                            field: "connection test (API key or address)".into(),
                            current: why,
                            wanted: format!("Prowlarr reaches {target_app}"),
                            secret: false,
                        },
                    })
                }
            }
        })())
    }

    fn arr_apply(
        &self,
        op: &'static Operation,
        service: &str,
        app: &str,
    ) -> Option<Result<Apply, String>> {
        if !matches!(app, "sonarr" | "radarr" | "prowlarr") {
            return None;
        }
        let kind = op.id.split('.').nth(1)?;
        if !matches!(
            kind,
            "login" | "root_folder" | "download_client" | "application"
        ) {
            return None;
        }
        Some((|| {
            let arr = self.arr(service, app)?;
            match kind {
                "login" => arr.set_login(&self.admin_password(true)?)?,
                "root_folder" => {
                    let path = self
                        .container_path(Self::root_role(app))
                        .ok_or("no media folder in the package")?;
                    arr.send("POST", "rootfolder", &json!({ "path": path }))?;
                }
                "download_client" => {
                    let mut item = arr.schema_item("downloadclient", "QBittorrent")?;
                    servarr::configure_download_client(
                        &mut item,
                        &self.dl_wanted(app)?,
                        &self.admin_password(false)?,
                    )?;
                    item["name"] = json!(servarr::DL_CLIENT_NAME);
                    arr.send("POST", "downloadclient", &item)?;
                }
                _ => {
                    let target_app = op.id.rsplit('.').next().unwrap_or_default();
                    let target = self
                        .service_for_app(target_app)
                        .ok_or("target service missing")?;
                    let mut item =
                        arr.schema_item("applications", servarr::app_name(target_app))?;
                    for (k, v) in self.app_wanted(target_app)? {
                        if k == "syncLevel" {
                            item["syncLevel"] = v;
                        } else {
                            servarr::set_field(&mut item, k, v)?;
                        }
                    }
                    let key = self.secret(&format!("{target}.api_key"), false)?;
                    servarr::set_field(&mut item, "apiKey", json!(key))?;
                    item["name"] = json!(servarr::application_name(target_app));
                    arr.send("POST", "applications", &item)?;
                }
            }
            Ok(Apply::Ok)
        })())
    }
}

/// Bazarr, Jellyfin and Seerr: installer part B2.
impl ServerRunner {
    fn ip(&self, service: &str) -> Result<String, String> {
        self.container_ip(service)
            .ok_or_else(|| format!("{service} is not running"))
    }

    fn bazarr(&self, service: &str) -> Result<media::Bazarr, String> {
        let yaml = fs::read_to_string(
            self.base
                .app_config(service)
                .join("config")
                .join("config.yaml"),
        )
        .map_err(|e| format!("cannot read Bazarr's config: {e}"))?;
        let key = media::bazarr_key(&yaml).ok_or("Bazarr has not made its API key yet")?;
        Ok(media::Bazarr::new(&self.ip(service)?, key))
    }

    fn seerr(&self, service: &str) -> Result<media::Seerr, String> {
        Ok(media::Seerr::new(&self.ip(service)?))
    }

    fn jellyfin_service(&self) -> Result<String, String> {
        self.service_for_app("jellyfin")
            .ok_or_else(|| "no jellyfin service".into())
    }

    /// Library name, Jellyfin kind and path inside the container for each media role.
    fn jf_libraries(&self) -> Vec<(&'static str, &'static str, String)> {
        let mut v = Vec::new();
        if let Some(p) = self.container_path("media.movies") {
            v.push(("Movies", "movies", p));
        }
        if let Some(p) = self.container_path("media.tv") {
            v.push(("Shows", "tvshows", p));
        }
        v
    }

    fn media_check(
        &self,
        op: &'static Operation,
        service: &str,
        app: &str,
    ) -> Option<Result<Check, String>> {
        if !matches!(app, "bazarr" | "jellyfin" | "seerr") {
            return None;
        }
        let rest: Vec<&str> = op.id.split('.').skip(1).collect();
        let correct = |fp: String| Check::Correct {
            resource_id: None,
            fingerprint: fp,
        };
        let unavailable = |e: String| Ok(Check::CannotCheck(e));
        let r = match (app, rest.as_slice()) {
            ("bazarr", ["login"]) => (|| {
                let b = match self.bazarr(service) {
                    Ok(b) => b,
                    Err(e) => return unavailable(e),
                };
                let s = b.settings()?;
                let pw = self.admin_password(false)?;
                Ok(
                    if s["auth"]["type"] == "form"
                        && b.refuses_anonymous()?
                        && b.login_works(&pw)?
                    {
                        correct("form".into())
                    } else {
                        Check::Missing
                    },
                )
            })(),
            ("bazarr", ["connect", target]) => (|| {
                let b = match self.bazarr(service) {
                    Ok(b) => b,
                    Err(e) => return unavailable(e),
                };
                let tsvc = self.service_for_app(target).ok_or("target missing")?;
                let s = b.settings()?;
                let use_key = format!("use_{target}");
                if s["general"][&use_key] != json!(true) {
                    return Ok(Check::Missing);
                }
                let key = self.secret(&format!("{tsvc}.api_key"), false)?;
                let port = app_port(target).ok_or("unknown app")?;
                let t = &s[*target];
                for (field, want) in [
                    ("ip", json!(tsvc)),
                    ("port", json!(port)),
                    ("apikey", json!(key)),
                ] {
                    if t[field] != want {
                        return Ok(Check::Changed {
                            field: format!("{target}.{field}"),
                            current: t[field].to_string(),
                            wanted: want.to_string(),
                            secret: field == "apikey",
                        });
                    }
                }
                let st = b.status()?;
                Ok(
                    if st["data"][format!("{target}_version")]
                        .as_str()
                        .is_some_and(|v| !v.is_empty())
                    {
                        correct(format!("{target}={tsvc}:{port}"))
                    } else {
                        Check::Changed {
                            field: format!("{target} connection"),
                            current: "Bazarr cannot reach it".into(),
                            wanted: format!("Bazarr sees {target}'s version"),
                            secret: false,
                        }
                    },
                )
            })(),
            ("jellyfin", ["first_run"]) => (|| {
                let j = match self.ip(service) {
                    Ok(ip) => media::Jellyfin::new(&ip),
                    Err(e) => return unavailable(e),
                };
                Ok(if j.wizard_done()? {
                    correct("wizard".into())
                } else {
                    Check::Missing
                })
            })(),
            ("jellyfin", ["ready"]) => (|| {
                let Ok(ip) = self.ip(service) else {
                    return Ok(Check::Missing);
                };
                let pw = self.admin_password(false)?;
                let j = media::Jellyfin::new(&ip);
                Ok(match j.token(&pw) {
                    // Ready means: admin logs in, is an administrator, anonymous is refused.
                    Ok(Some(t)) if j.admin_only(&t).unwrap_or(false) => correct("ready".into()),
                    _ => Check::Missing,
                })
            })(),
            ("jellyfin", ["library", which]) => (|| {
                let j = media::Jellyfin::new(&self.ip(service)?);
                let pw = self.admin_password(false)?;
                let Some(token) = j.token(&pw)? else {
                    return unavailable("the Jellyfin admin password is refused".into());
                };
                let want = self
                    .jf_libraries()
                    .into_iter()
                    .find(|(_, kind, _)| (*which == "movies") == (*kind == "movies"))
                    .ok_or("no such media folder")?;
                let libs = j.libraries(&token)?;
                let named: Vec<&Value> = libs.iter().filter(|l| l["Name"] == want.0).collect();
                let lib = match named.as_slice() {
                    [] => return Ok(Check::Missing),
                    [l] => *l,
                    _ => {
                        return Ok(Check::CannotCheck(format!(
                            "there are {} Jellyfin libraries named {}",
                            named.len(),
                            want.0
                        )));
                    }
                };
                if lib["CollectionType"] != json!(want.1) {
                    return Ok(Check::Changed {
                        field: format!("type of library {}", want.0),
                        current: lib["CollectionType"].to_string(),
                        wanted: want.1.to_string(),
                        secret: false,
                    });
                }
                let paths: Vec<&str> = lib["Locations"]
                    .as_array()
                    .map(|a| a.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                Ok(if paths.iter().any(|p| p.trim_end_matches('/') == want.2) {
                    correct(format!("{}={}", want.0, want.2))
                } else {
                    Check::Changed {
                        field: format!("path of library {}", want.0),
                        current: paths.join(", "),
                        wanted: want.2,
                        secret: false,
                    }
                })
            })(),
            ("seerr", rest)
                if !rest.is_empty()
                    && rest[0] != "folders"
                    && rest[0] != "start"
                    && rest[0] != "ready" =>
            {
                (|| {
                    let s = match self.seerr(service) {
                        Ok(s) => s,
                        Err(e) => return unavailable(e),
                    };
                    let pw = self.admin_password(false)?;
                    match rest {
                        ["initialize"] => Ok(if s.public()?["initialized"] == json!(true) {
                            correct("initialized".into())
                        } else {
                            Check::Missing
                        }),
                        ["connect", "jellyfin"] => {
                            if !s.login(&pw, None)? {
                                return Ok(Check::Missing);
                            }
                            let jf = self.jellyfin_service()?;
                            let st = s.get("settings/jellyfin")?;
                            Ok(if st["ip"] == json!(jf) && st["port"] == json!(8096) {
                                correct(format!("{jf}:8096"))
                            } else {
                                Check::Changed {
                                    field: "Jellyfin server in Seerr".into(),
                                    current: format!("{}:{}", st["ip"], st["port"]),
                                    wanted: format!("{jf}:8096"),
                                    secret: false,
                                }
                            })
                        }
                        ["libraries"] => {
                            if !s.login(&pw, None)? {
                                return unavailable("Seerr refuses the Jellyfin admin".into());
                            }
                            let libs = s.get("settings/jellyfin/library")?;
                            let libs = libs.as_array().cloned().unwrap_or_default();
                            // Every library Odiseus made in Jellyfin must be there and enabled.
                            let wanted: Vec<&str> =
                                self.jf_libraries().iter().map(|(n, _, _)| *n).collect();
                            let all = wanted.iter().all(|n| {
                                libs.iter()
                                    .any(|l| l["name"] == json!(n) && l["enabled"] == json!(true))
                            });
                            Ok(if all {
                                correct(wanted.join(","))
                            } else {
                                Check::Missing
                            })
                        }
                        ["connect", target] => {
                            if !s.login(&pw, None)? {
                                return unavailable("Seerr refuses the Jellyfin admin".into());
                            }
                            let tsvc = self.service_for_app(target).ok_or("target missing")?;
                            let list = s.get(&format!("settings/{target}"))?;
                            let list = list.as_array().cloned().unwrap_or_default();
                            let Some(item) = list.iter().find(|x| x["name"] == json!(tsvc)) else {
                                return Ok(Check::Missing);
                            };
                            let key = self.secret(&format!("{tsvc}.api_key"), false)?;
                            let port = app_port(target).ok_or("unknown app")?;
                            let dir = self
                                .container_path(Self::root_role(target))
                                .ok_or("no media folder")?;
                            for (field, want) in [
                                ("hostname", json!(tsvc)),
                                ("port", json!(port)),
                                ("apiKey", json!(key)),
                                ("activeDirectory", json!(dir)),
                                ("useSsl", json!(false)),
                                ("isDefault", json!(true)),
                                ("is4k", json!(false)),
                            ] {
                                if item[field] != want {
                                    return Ok(Check::Changed {
                                        field: format!("{target} in Seerr: {field}"),
                                        current: item[field].to_string(),
                                        wanted: want.to_string(),
                                        secret: field == "apiKey",
                                    });
                                }
                            }
                            // Ask Seerr to test the connection; it answers with the profiles,
                            // so the chosen profile must be among them.
                            let test = s.send(
                                "POST",
                                &format!("settings/{target}/test"),
                                Some(json!({"hostname": tsvc, "port": port, "apiKey": key,
                                            "useSsl": false, "baseUrl": ""})),
                            );
                            let profiles = match test {
                                Ok(v) => v["profiles"].as_array().cloned().unwrap_or_default(),
                                Err(e) => {
                                    return Ok(Check::Changed {
                                        field: format!("{target} connection test in Seerr"),
                                        current: e,
                                        wanted: format!("Seerr reaches {target}"),
                                        secret: false,
                                    });
                                }
                            };
                            if !profiles.iter().any(|p| p["id"] == item["activeProfileId"]) {
                                return Ok(Check::Changed {
                                    field: format!("{target} in Seerr: activeProfileId"),
                                    current: item["activeProfileId"].to_string(),
                                    wanted: "a quality profile that exists".into(),
                                    secret: false,
                                });
                            }
                            Ok(correct(format!("{tsvc}:{port}")))
                        }
                        _ => Ok(Check::CannotCheck(format!("unknown operation {}", op.id))),
                    }
                })()
            }
            _ => return None,
        };
        Some(r)
    }

    fn media_apply(
        &self,
        op: &'static Operation,
        service: &str,
        app: &str,
    ) -> Option<Result<Apply, String>> {
        if !matches!(app, "bazarr" | "jellyfin" | "seerr") {
            return None;
        }
        let rest: Vec<&str> = op.id.split('.').skip(1).collect();
        let r = match (app, rest.as_slice()) {
            ("bazarr", ["login"]) => (|| {
                let b = self.bazarr(service)?;
                // Bazarr generated its own key: keep a copy like every other secret.
                let yaml = fs::read_to_string(
                    self.base
                        .app_config(service)
                        .join("config")
                        .join("config.yaml"),
                )
                .map_err(|e| e.to_string())?;
                if let Some(k) = media::bazarr_key(&yaml) {
                    self.secrets
                        .record_generated(&format!("{service}.api_key"), &k)
                        .map_err(|e| e.to_string())?;
                }
                let pw = self.admin_password(true)?;
                b.save(&[
                    ("settings-auth-type", "form"),
                    ("settings-auth-username", "admin"),
                    ("settings-auth-password", &pw),
                ])?;
                Ok(Apply::Ok)
            })(),
            ("bazarr", ["connect", target]) => (|| {
                let b = self.bazarr(service)?;
                let tsvc = self.service_for_app(target).ok_or("target missing")?;
                let key = self.secret(&format!("{tsvc}.api_key"), false)?;
                let port = app_port(target).ok_or("unknown app")?.to_string();
                let use_key = format!("settings-general-use_{target}");
                let ip_key = format!("settings-{target}-ip");
                let port_key = format!("settings-{target}-port");
                let api_key = format!("settings-{target}-apikey");
                b.save(&[
                    (use_key.as_str(), "true"),
                    (ip_key.as_str(), tsvc.as_str()),
                    (port_key.as_str(), port.as_str()),
                    (api_key.as_str(), key.as_str()),
                ])?;
                Ok(Apply::Ok)
            })(),
            ("jellyfin", ["first_run"]) => (|| {
                media::Jellyfin::new(&self.ip(service)?).run_wizard(&self.admin_password(true)?)?;
                Ok(Apply::Ok)
            })(),
            ("jellyfin", ["ready"]) => Ok(Apply::Ok),
            ("jellyfin", ["library", which]) => (|| {
                let j = media::Jellyfin::new(&self.ip(service)?);
                let token = j
                    .token(&self.admin_password(false)?)?
                    .ok_or("the Jellyfin admin password is refused")?;
                let (name, kind, path) = self
                    .jf_libraries()
                    .into_iter()
                    .find(|(_, kind, _)| (*which == "movies") == (*kind == "movies"))
                    .ok_or("no such media folder")?;
                j.add_library(&token, name, kind, &path)?;
                Ok(Apply::Ok)
            })(),
            ("seerr", ["connect", "jellyfin"]) => (|| {
                let s = self.seerr(service)?;
                let pw = self.admin_password(false)?;
                let jf = self.jellyfin_service()?;
                if !s.login(&pw, Some((&jf, 8096)))? && !s.login(&pw, None)? {
                    return Ok(Apply::Failed(
                        "Seerr refused the Jellyfin admin login".into(),
                    ));
                }
                Ok(Apply::Ok)
            })(),
            ("seerr", ["libraries"]) => (|| {
                let s = self.seerr(service)?;
                if !s.login(&self.admin_password(false)?, None)? {
                    return Ok(Apply::Failed(
                        "Seerr refused the Jellyfin admin login".into(),
                    ));
                }
                let libs = s.send("POST", "settings/jellyfin/library/sync", None)?;
                for l in libs.as_array().cloned().unwrap_or_default() {
                    if l["enabled"] != json!(true)
                        && let Some(id) = l["id"].as_str()
                    {
                        s.send(
                            "PUT",
                            &format!("settings/jellyfin/library/{id}"),
                            Some(json!({"enabled": true})),
                        )?;
                    }
                }
                Ok(Apply::Ok)
            })(),
            ("seerr", ["connect", target]) => (|| {
                let s = self.seerr(service)?;
                if !s.login(&self.admin_password(false)?, None)? {
                    return Ok(Apply::Failed(
                        "Seerr refused the Jellyfin admin login".into(),
                    ));
                }
                let tsvc = self.service_for_app(target).ok_or("target missing")?;
                let port = app_port(target).ok_or("unknown app")?;
                let key = self.secret(&format!("{tsvc}.api_key"), false)?;
                let dir = self
                    .container_path(Self::root_role(target))
                    .ok_or("no media folder")?;
                let arr = self.arr(&tsvc, target)?;
                let profile = arr
                    .list("qualityprofile")?
                    .into_iter()
                    .next()
                    .ok_or("no quality profile")?;
                let body = json!({
                    "name": tsvc, "hostname": tsvc, "port": port, "apiKey": key,
                    "useSsl": false, "baseUrl": "",
                    "activeProfileId": profile["id"], "activeProfileName": profile["name"],
                    "activeDirectory": dir, "is4k": false, "isDefault": true,
                    "syncEnabled": true, "preventSearch": false,
                    "minimumAvailability": "released", "enableSeasonFolders": true,
                    "seriesType": "standard", "animeSeriesType": "anime"
                });
                s.send("POST", &format!("settings/{target}"), Some(body))?;
                Ok(Apply::Ok)
            })(),
            ("seerr", ["initialize"]) => (|| {
                let s = self.seerr(service)?;
                if !s.login(&self.admin_password(false)?, None)? {
                    return Ok(Apply::Failed(
                        "Seerr refused the Jellyfin admin login".into(),
                    ));
                }
                s.send("POST", "settings/initialize", None)?;
                Ok(Apply::Ok)
            })(),
            _ => return None,
        };
        Some(r)
    }
}

impl Runner for ServerRunner {
    fn check(&self, op: &'static Operation, known: &Known) -> Check {
        let start = std::time::Instant::now();
        let c = self
            .check_inner(op, known)
            .unwrap_or_else(|e| Check::CannotCheck(self.secrets.redact(&e)));
        if std::env::var_os("ODISEUS_TRACE").is_some() {
            let what = match &c {
                Check::Correct { .. } => "correct",
                Check::Missing => "missing",
                Check::Changed { .. } => "changed",
                Check::PlannedUpdate { .. } => "planned update",
                Check::CannotCheck(_) => "cannot check",
            };
            eprintln!("check {:<40} {what:<14} {:?}", op.id, start.elapsed());
        }
        c
    }

    fn apply(&self, op: &'static Operation) -> Apply {
        self.apply_inner(op)
            .unwrap_or_else(|e| Apply::Failed(self.secrets.redact(&e)))
    }

    fn supports_overwrite(&self, op: &'static Operation) -> bool {
        matches!(
            op.id,
            "host.compose_file"
                | "host.caddy_config"
                | "sonarr.download_client.qbittorrent"
                | "radarr.download_client.qbittorrent"
        )
    }

    fn overwrite(&self, op: &'static Operation, known: &Known) -> Apply {
        let result = (|| {
            match op.id {
                "host.compose_file" => {
                    let l = self.layout().ok_or("the odiseus user does not exist")?;
                    // This path must never create or change the user's override file.
                    write_file(
                        &l.compose_file(),
                        &compose::generate(&self.package, &l),
                        0o644,
                        None,
                    )?;
                }
                "host.caddy_config" => return self.apply_inner(op),
                "sonarr.download_client.qbittorrent" | "radarr.download_client.qbittorrent" => {
                    let (service, app) = self.service_of(op).ok_or("unknown service")?;
                    self.arr(&service, &app)?.overwrite_download_client(
                        known.resource_id.as_deref(),
                        &self.dl_wanted(&app)?,
                        &self.admin_password(false)?,
                    )?;
                }
                _ => return Err(crate::engine::OVERWRITE_UNSUPPORTED.into()),
            }
            Ok(Apply::Ok)
        })();
        result.unwrap_or_else(|e: String| Apply::Failed(self.secrets.redact(&e)))
    }

    fn timing(&self, op: &'static Operation) -> Option<Timing> {
        let base = Timing::default();
        if op.id == "host.docker" {
            Some(Timing {
                apply: secs(1200),
                ..base
            })
        } else if op.id == "jellyfin.first_run" {
            // Jellyfin answers 503 for minutes on its first start, and again after the wizard.
            Some(Timing {
                apply: secs(960),
                settle: secs(600),
                pause: secs(3),
                ..base
            })
        } else if op.id.ends_with(".start") || op.id == "host.caddy_start" {
            Some(Timing {
                apply: secs(960),
                ..base
            })
        } else if op.id.ends_with(".ready") || op.id == "host.caddy_ready" {
            // Bazarr's first start in the lab took several minutes.
            Some(Timing {
                settle: secs(900),
                pause: secs(3),
                ..base
            })
        } else {
            None
        }
    }
}
