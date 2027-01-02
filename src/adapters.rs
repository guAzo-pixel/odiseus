//! Built-in adapters: what Odiseus knows about each app it can install.
//!
//! Spec: docs/specs/package-format.md, "Adapter contract". This step only declares
//! each adapter's needs and operations; the code that runs them arrives with the
//! installer (#7). Facts here come from docs/research/multimedia-wiring.md.

/// Folder roles a package may declare.
pub const FOLDER_ROLES: &[&str] = &[
    "media.movies",
    "media.tv",
    "media.music",
    "media.audiobooks",
    "downloads",
    "photos",
    "files",
];
/// Of them, what cannot be downloaded again, so it always has a second copy.
pub const KEPT_ROLES: &[&str] = &["photos", "files", "media.music", "media.audiobooks"];

/// How a secret reaches its app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretDelivery {
    /// Set as an environment variable when the container starts.
    EnvVar(&'static str),
    /// Written to a file in the app's config folder.
    File,
    /// Set through the app's API after it starts.
    ApiAfterStart,
    /// Created by the app itself; Odiseus reads it from the app's config.
    GeneratedByApp,
}

/// A secret an app needs. Odiseus generates or reads it; packages never contain it.
#[derive(Debug, Clone, Copy)]
pub struct Secret {
    /// Stable name, `<app>.<what>`.
    pub name: &'static str,
    pub delivery: SecretDelivery,
}

/// One step Odiseus performs on an app and later checks.
#[derive(Debug, Clone, Copy)]
pub struct Operation {
    /// Stable id: `<app>.<what>` or `<app>.<what>.<target>`.
    pub id: &'static str,
    /// Operations that must be done first. The package must include them.
    pub depends_on: &'static [&'static str],
    /// Operations that, when the package includes them, must be done first.
    pub after: &'static [&'static str],
    /// The app's container must be stopped while this runs.
    pub needs_stopped: bool,
    /// Fields of the created resource that Odiseus owns (decision 0012).
    pub owned_fields: &'static [&'static str],
    /// How the check finds the resource, so a rerun adopts one created just before
    /// an interruption instead of making a duplicate.
    pub find_by: &'static str,
}

/// A connection this app can make to another app, and the operation that makes it.
#[derive(Debug, Clone, Copy)]
pub struct Connection {
    pub to_app: &'static str,
    pub operation: Operation,
}

/// What a check finds when it looks at an operation's resource. Every operation
/// has a check that answers one of these (spec: "Adapter contract").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckState {
    /// Not there: the operation runs.
    Missing,
    /// There, and every owned field matches.
    Correct,
    /// There, but an owned field differs: ask the user before touching it.
    Changed,
    /// The app could not be reached or refused the credentials.
    CannotCheck,
}

/// Everything Odiseus knows about one app.
#[derive(Debug)]
pub struct Adapter {
    pub app: &'static str,
    /// Exact images (repository:tag@digest) this adapter was tested with.
    pub tested_images: &'static [&'static str],
    /// Folder roles the app needs.
    pub folders: &'static [&'static str],
    pub secrets: &'static [Secret],
    /// Copies of secrets (its own or other apps') this app keeps in its own config.
    pub stores_copies_of: &'static [&'static str],
    /// Operations that are not connections, in order.
    pub operations: &'static [Operation],
    pub connections: &'static [Connection],
}

const fn op(
    id: &'static str,
    depends_on: &'static [&'static str],
    owned_fields: &'static [&'static str],
    find_by: &'static str,
) -> Operation {
    Operation {
        id,
        depends_on,
        after: &[],
        needs_stopped: false,
        owned_fields,
        find_by,
    }
}

const fn conn(to_app: &'static str, operation: Operation) -> Connection {
    Connection { to_app, operation }
}

const FOLDERS: &str = "the config folder exists, owned by the app user, mode 700";
const READY: &str = "the app's API answers and accepts Odiseus's credentials";
const START: &str = "the container `odiseus-<service>` is running the package's image";
const ENV: &str = "the app's env file in the secrets folder, mode 600";
const LOGIN: &str = "the Forms login accepts the admin user and password";

/// The server itself. Not named in packages: every plan includes it first.
pub const HOST: &str = "host";

/// No app is reachable through Caddy before its login is set (installer R10).
pub const LOGINS: &[&str] = &[
    "qbittorrent.ready",
    "sonarr.login",
    "radarr.login",
    "prowlarr.login",
    "bazarr.login",
    "jellyfin.ready",
    "seerr.initialize",
    "immich.ready",
    "opencloud.ready",
    "navidrome.ready",
    "audiobookshelf.ready",
    "mealie.ready",
];

/// Its sign-in only works by a name with HTTPS, so it is not installed without one.
pub fn needs_name(app: &str) -> bool {
    app == "opencloud"
}

/// The role of the folder that only this app sees.
pub fn own_folder(app: &str) -> Option<&'static str> {
    match app {
        "immich" => Some("photos"),
        "opencloud" => Some("files"),
        "navidrome" => Some("media.music"),
        "audiobookshelf" => Some("media.audiobooks"),
        _ => None,
    }
}

/// Apps that only serve another one. They are turned off and on with it, and nobody opens them.
pub fn helpers(app: &str) -> &'static [&'static str] {
    match app {
        // In the order in which they start.
        "immich" => &["immich-db", "immich-cache", "immich-ml"],
        _ => &[],
    }
}

/// The app that has the data of `app`, which an update copies first.
pub fn keeper(app: &str) -> &str {
    match app {
        "immich" => "immich-db",
        _ => app,
    }
}

/// Memory that an app needs working, in MB: what it had in the lab, and room for its hardest
/// work, such as converting a film or looking for faces.
fn memory_of(app: &str) -> u64 {
    match app {
        "jellyfin" => 900,
        "immich" => 1300,
        "immich-db" => 700,
        "immich-ml" => 800,
        "immich-cache" => 50,
        "opencloud" | "mealie" => 500,
        "navidrome" => 200,
        "seerr" | "prowlarr" | "bazarr" => 300,
        _ => 250,
    }
}

/// What these apps need by themselves, in MB, without the part of the system.
pub fn memory_alone<'a>(apps: impl Iterator<Item = &'a str>) -> u64 {
    apps.map(memory_of).sum()
}

/// The memory a machine needs for these apps, in MB. The system has its own part.
pub fn memory<'a>(apps: impl Iterator<Item = &'a str>) -> u64 {
    let apps: std::collections::BTreeSet<&str> = apps.collect();
    match apps.is_empty() {
        true => 0,
        false => 600 + apps.into_iter().map(memory_of).sum::<u64>(),
    }
}

/// The apps of films and of photos do not fit complete in a machine of 6 GB, and do without the one
/// that finds faces and things in the photos (what-fits, R6). This is what they may then need.
const MOST_WITHOUT_FACES: u64 = 5200;
const FINDS_FACES: &str = "immich-ml";

/// Do these apps fit in `memory` only without finding faces? Never when they fit complete.
pub fn leaves_out_faces(memory: u64, apps: &[&str]) -> bool {
    let without = apps.iter().copied().filter(|a| *a != FINDS_FACES);
    apps.contains(&FINDS_FACES)
        && !crate::preflight::fits(memory, self::memory(apps.iter().copied()))
        && crate::preflight::sold_as(memory) == 6
        && self::memory(without) <= MOST_WITHOUT_FACES
}

/// Can a machine of this memory have these apps, complete or without finding faces?
pub fn fits(memory: u64, apps: &[&str]) -> bool {
    crate::preflight::fits(memory, self::memory(apps.iter().copied()))
        || leaves_out_faces(memory, apps)
}

/// Takes out of the apps of a server what its memory leaves out. The saved package keeps all of
/// them, so that they come back when there is more memory.
pub fn trim(package: &mut crate::package::Package, memory: u64) {
    let apps: Vec<&str> = package.services.iter().map(|s| s.app.as_str()).collect();
    if leaves_out_faces(memory, &apps) {
        package.services.retain(|s| s.app != FINDS_FACES);
    }
}

/// Are these the apps of a server that does without finding faces?
pub fn without_faces(package: &crate::package::Package) -> bool {
    let has = |app| package.services.iter().any(|s| s.app == app);
    has("immich") && !has(FINDS_FACES)
}

pub fn is_helper(app: &str) -> bool {
    ADAPTERS.iter().any(|a| helpers(a.app).contains(&app))
}

pub static ADAPTERS: &[Adapter] = &[
    Adapter {
        app: HOST,
        tested_images: &[],
        folders: &[],
        secrets: &[Secret {
            name: "admin.password",
            delivery: SecretDelivery::ApiAfterStart,
        }],
        stores_copies_of: &[],
        operations: &[
            op(
                "host.docker",
                &[],
                &["docker compose version"],
                "`docker compose version` answers",
            ),
            op(
                "host.user",
                &[],
                &["uid", "gid"],
                "the `odiseus` system user",
            ),
            op(
                "host.layout",
                &["host.user"],
                &["paths", "owners", "modes"],
                "the folders of decision 0016 and the package's data folders",
            ),
            op(
                "host.compose_file",
                &["host.layout", "host.docker"],
                &["file contents"],
                "/srv/odiseus/apps/compose.yaml and its fingerprint",
            ),
            // A running Caddy takes its settings at once, so these wait for the logins too.
            Operation {
                id: "host.caddy_config",
                depends_on: &["host.layout"],
                after: LOGINS,
                needs_stopped: false,
                owned_fields: &["file contents"],
                find_by: "/srv/odiseus/apps/caddy/caddy.json",
            },
            Operation {
                id: "host.caddy_start",
                depends_on: &["host.caddy_config", "host.compose_file"],
                after: LOGINS,
                needs_stopped: false,
                owned_fields: &["image", "ports"],
                find_by: "the container `odiseus-caddy`",
            },
            op(
                "host.caddy_ready",
                &["host.caddy_start"],
                &[],
                "every app answers on its port through Caddy",
            ),
        ],
        connections: &[],
    },
    Adapter {
        app: "qbittorrent",
        tested_images: &[
            "lscr.io/linuxserver/qbittorrent:5.2.4_v2.0.15-ls479@sha256:b522f9f4b769f8f36d49d22d5eb6a92e9aa18904c6a1830b1439df511ec21983",
        ],
        folders: &["downloads"],
        secrets: &[Secret {
            name: "qbittorrent.password",
            delivery: SecretDelivery::File,
        }],
        stores_copies_of: &["qbittorrent.password (as a hash)"],
        operations: &[
            op("qbittorrent.folders", &["host.layout"], &[], FOLDERS),
            Operation {
                id: "qbittorrent.config",
                depends_on: &["qbittorrent.folders"],
                after: &[],
                needs_stopped: true,
                owned_fields: &[
                    "WebUI\\Username",
                    "WebUI\\Password_PBKDF2",
                    "Session\\DefaultSavePath",
                    "Session\\TempPath",
                    "Downloads\\SavePath",
                    "Downloads\\TempPath",
                ],
                find_by: "keys in qBittorrent.conf",
            },
            // The password is in the config before the first start (installer R8).
            op(
                "qbittorrent.start",
                &["qbittorrent.config", "host.compose_file"],
                &["image"],
                START,
            ),
            op("qbittorrent.ready", &["qbittorrent.start"], &[], READY),
        ],
        connections: &[],
    },
    Adapter {
        app: "prowlarr",
        tested_images: &[
            "lscr.io/linuxserver/prowlarr:2.6.5.5623-ls163@sha256:f9151e5bc1025c6d0a630d503210cdcb6bb55a7cc098562609d96a408d838902",
        ],
        folders: &[],
        secrets: &[Secret {
            name: "prowlarr.api_key",
            delivery: SecretDelivery::EnvVar("PROWLARR__AUTH__APIKEY"),
        }],
        stores_copies_of: &["sonarr.api_key", "radarr.api_key"],
        operations: &[
            op("prowlarr.folders", &["host.layout"], &[], FOLDERS),
            op("prowlarr.env", &["prowlarr.folders"], &["env file"], ENV),
            op(
                "prowlarr.start",
                &["prowlarr.env", "host.compose_file"],
                &["image"],
                START,
            ),
            op("prowlarr.ready", &["prowlarr.start"], &[], READY),
            op(
                "prowlarr.login",
                &["prowlarr.ready"],
                &["admin login required for every address"],
                LOGIN,
            ),
        ],
        connections: &[
            conn(
                "sonarr",
                op(
                    "prowlarr.application.sonarr",
                    &["prowlarr.ready", "sonarr.ready"],
                    &["baseUrl", "prowlarrUrl", "apiKey", "syncLevel"],
                    "application named `Sonarr (Odiseus)`",
                ),
            ),
            conn(
                "radarr",
                op(
                    "prowlarr.application.radarr",
                    &["prowlarr.ready", "radarr.ready"],
                    &["baseUrl", "prowlarrUrl", "apiKey", "syncLevel"],
                    "application named `Radarr (Odiseus)`",
                ),
            ),
        ],
    },
    Adapter {
        app: "sonarr",
        tested_images: &[
            "lscr.io/linuxserver/sonarr:4.0.19.2979-ls324@sha256:82172b363f9eddc02aca544f880a044f2ceb9aaf190bc87e4454e2f705eb91d0",
            "lscr.io/linuxserver/sonarr:4.0.20.3014-ls326@sha256:f247545d23ba8b233d6604575347e48a623fe6ad75dda02348bf81917f3b5c06",
        ],
        folders: &["media.tv", "downloads"],
        secrets: &[Secret {
            name: "sonarr.api_key",
            delivery: SecretDelivery::EnvVar("SONARR__AUTH__APIKEY"),
        }],
        stores_copies_of: &["qbittorrent.password"],
        operations: &[
            op("sonarr.folders", &["host.layout"], &[], FOLDERS),
            op("sonarr.env", &["sonarr.folders"], &["env file"], ENV),
            op(
                "sonarr.start",
                &["sonarr.env", "host.compose_file"],
                &["image"],
                START,
            ),
            op("sonarr.ready", &["sonarr.start"], &[], READY),
            op(
                "sonarr.login",
                &["sonarr.ready"],
                &["admin login required for every address"],
                LOGIN,
            ),
            op(
                "sonarr.root_folder",
                &["sonarr.ready"],
                &["path"],
                "root folder with the media.tv path",
            ),
        ],
        connections: &[conn(
            "qbittorrent",
            op(
                "sonarr.download_client.qbittorrent",
                &["sonarr.ready", "qbittorrent.ready"],
                &[
                    "host",
                    "port",
                    "username",
                    "password",
                    "tvCategory",
                    "enable",
                ],
                "download client named `qBittorrent (Odiseus)`",
            ),
        )],
    },
    Adapter {
        app: "radarr",
        tested_images: &[
            "lscr.io/linuxserver/radarr:6.4.4.10685-ls319@sha256:7dfd049e79c00b16fbc29c3f5d96a9e7b9e73a23930b4c5b3c4541d60b366814",
            "lscr.io/linuxserver/radarr:7.0.3.10918-ls331@sha256:07d984c203ea7f124d7382cf8155b3a84737f2d7877447259c9d20b69702d994",
        ],
        folders: &["media.movies", "downloads"],
        secrets: &[Secret {
            name: "radarr.api_key",
            delivery: SecretDelivery::EnvVar("RADARR__AUTH__APIKEY"),
        }],
        stores_copies_of: &["qbittorrent.password"],
        operations: &[
            op("radarr.folders", &["host.layout"], &[], FOLDERS),
            op("radarr.env", &["radarr.folders"], &["env file"], ENV),
            op(
                "radarr.start",
                &["radarr.env", "host.compose_file"],
                &["image"],
                START,
            ),
            op("radarr.ready", &["radarr.start"], &[], READY),
            op(
                "radarr.login",
                &["radarr.ready"],
                &["admin login required for every address"],
                LOGIN,
            ),
            op(
                "radarr.root_folder",
                &["radarr.ready"],
                &["path"],
                "root folder with the media.movies path",
            ),
        ],
        connections: &[conn(
            "qbittorrent",
            op(
                "radarr.download_client.qbittorrent",
                &["radarr.ready", "qbittorrent.ready"],
                &[
                    "host",
                    "port",
                    "username",
                    "password",
                    "movieCategory",
                    "enable",
                ],
                "download client named `qBittorrent (Odiseus)`",
            ),
        )],
    },
    Adapter {
        app: "bazarr",
        tested_images: &[
            "lscr.io/linuxserver/bazarr:v1.6.2-ls367@sha256:c1673816321156b904af9b7e6415ea547ae9622e4acc375358f1e1eb9ed1e904",
        ],
        folders: &["media.tv", "media.movies"],
        secrets: &[Secret {
            name: "bazarr.api_key",
            delivery: SecretDelivery::GeneratedByApp,
        }],
        stores_copies_of: &["bazarr.api_key", "sonarr.api_key", "radarr.api_key"],
        operations: &[
            op("bazarr.folders", &["host.layout"], &[], FOLDERS),
            op(
                "bazarr.start",
                &["bazarr.folders", "host.compose_file"],
                &["image"],
                START,
            ),
            op("bazarr.ready", &["bazarr.start"], &[], READY),
            op(
                "bazarr.login",
                &["bazarr.ready"],
                &["auth.type", "auth.username", "auth.password"],
                LOGIN,
            ),
        ],
        connections: &[
            conn(
                "sonarr",
                op(
                    "bazarr.connect.sonarr",
                    &["bazarr.ready", "sonarr.ready"],
                    &["use_sonarr", "sonarr.ip", "sonarr.port", "sonarr.apikey"],
                    "the sonarr section of Bazarr's settings",
                ),
            ),
            conn(
                "radarr",
                op(
                    "bazarr.connect.radarr",
                    &["bazarr.ready", "radarr.ready"],
                    &["use_radarr", "radarr.ip", "radarr.port", "radarr.apikey"],
                    "the radarr section of Bazarr's settings",
                ),
            ),
        ],
    },
    Adapter {
        app: "jellyfin",
        tested_images: &[
            "lscr.io/linuxserver/jellyfin:12.2ubu2604-ls53@sha256:1bb4f88d822a0510bb3604b68aacb80d77c1d2a30181e500090c65111b98723b",
        ],
        folders: &["media.movies", "media.tv"],
        secrets: &[Secret {
            name: "jellyfin.admin_password",
            delivery: SecretDelivery::ApiAfterStart,
        }],
        stores_copies_of: &[],
        operations: &[
            op("jellyfin.folders", &["host.layout"], &[], FOLDERS),
            op(
                "jellyfin.start",
                &["jellyfin.folders", "host.compose_file"],
                &["image"],
                START,
            ),
            op(
                "jellyfin.first_run",
                &["jellyfin.start"],
                &["admin user name"],
                "`StartupWizardCompleted` in the public system info",
            ),
            op("jellyfin.ready", &["jellyfin.first_run"], &[], READY),
            op(
                "jellyfin.library.movies",
                &["jellyfin.ready"],
                &["name", "collectionType", "path"],
                "library named `Movies`",
            ),
            op(
                "jellyfin.library.tv",
                &["jellyfin.ready"],
                &["name", "collectionType", "path"],
                "library named `Shows`",
            ),
        ],
        connections: &[],
    },
    Adapter {
        app: "seerr",
        tested_images: &[
            "ghcr.io/seerr-team/seerr:v3.5.0@sha256:27602401178d54f1964442287b9f23f67a3fa2252645ee8065839ea1c3f69e45",
        ],
        folders: &[],
        secrets: &[],
        // Seerr keeps its own Jellyfin API key and the Sonarr and Radarr keys in settings.json.
        stores_copies_of: &["a Jellyfin API key", "sonarr.api_key", "radarr.api_key"],
        operations: &[
            op("seerr.folders", &["host.layout"], &[], FOLDERS),
            op(
                "seerr.start",
                &["seerr.folders", "host.compose_file"],
                &["image"],
                START,
            ),
            op("seerr.ready", &["seerr.start"], &[], READY),
            op(
                "seerr.libraries",
                &["seerr.connect.jellyfin"],
                &["libraries.enabled"],
                "the enabled flag of each library in Seerr's Jellyfin settings",
            ),
            Operation {
                id: "seerr.initialize",
                depends_on: &["seerr.libraries"],
                // Finish setup only after every selected connection is made.
                after: &["seerr.connect.sonarr", "seerr.connect.radarr"],
                needs_stopped: false,
                owned_fields: &["initialized"],
                find_by: "`initialized` in the public settings",
            },
        ],
        connections: &[
            conn(
                "jellyfin",
                op(
                    "seerr.connect.jellyfin",
                    &[
                        "seerr.ready",
                        "jellyfin.library.movies",
                        "jellyfin.library.tv",
                    ],
                    &["ip", "port"],
                    "the Jellyfin server in Seerr's settings",
                ),
            ),
            conn(
                "sonarr",
                op(
                    "seerr.connect.sonarr",
                    &["seerr.connect.jellyfin", "sonarr.root_folder"],
                    &[
                        "hostname",
                        "port",
                        "apiKey",
                        "activeDirectory",
                        "activeProfileId",
                    ],
                    "Sonarr server named `sonarr`",
                ),
            ),
            conn(
                "radarr",
                op(
                    "seerr.connect.radarr",
                    &["seerr.connect.jellyfin", "radarr.root_folder"],
                    &[
                        "hostname",
                        "port",
                        "apiKey",
                        "activeDirectory",
                        "activeProfileId",
                    ],
                    "Radarr server named `radarr`",
                ),
            ),
        ],
    },
    Adapter {
        app: "immich-db",
        tested_images: &[
            "ghcr.io/immich-app/postgres:19-vectorchord1.5.0@sha256:a1c18549fff597b92a7b7dbe25aac3f0a284195b2ca49d89a5fb15a1a226e0c3",
        ],
        folders: &[],
        secrets: &[Secret {
            name: "immich-db.password",
            delivery: SecretDelivery::EnvVar("POSTGRES_PASSWORD"),
        }],
        stores_copies_of: &[],
        operations: &[
            op("immich-db.folders", &["host.layout"], &[], FOLDERS),
            op("immich-db.env", &["host.layout"], &["password"], ENV),
            op(
                "immich-db.start",
                &["immich-db.folders", "immich-db.env", "host.compose_file"],
                &["image"],
                START,
            ),
            op("immich-db.ready", &["immich-db.start"], &[], READY),
        ],
        connections: &[],
    },
    Adapter {
        app: "immich-cache",
        tested_images: &[
            "docker.io/valkey/valkey:9@sha256:3add1a336a920ea54770a001ab6feb3da5fceea96a40373a3a2cd469b815f0b7",
        ],
        folders: &[],
        secrets: &[],
        stores_copies_of: &[],
        operations: &[
            op("immich-cache.folders", &["host.layout"], &[], FOLDERS),
            op(
                "immich-cache.start",
                &["immich-cache.folders", "host.compose_file"],
                &["image"],
                START,
            ),
            op("immich-cache.ready", &["immich-cache.start"], &[], READY),
        ],
        connections: &[],
    },
    Adapter {
        app: "immich-ml",
        tested_images: &[
            "ghcr.io/immich-app/immich-machine-learning:v4.0.1@sha256:0d8d2f2fcb6da353f4b1ed033300f96748b4a22153bea0d7c47f95053637ccc5",
            "ghcr.io/immich-app/immich-machine-learning:v3.2.0@sha256:f8b2869891c861a58dde969d86e7ea8a186e6059a55886632ee3249e51fb574a",
        ],
        folders: &[],
        secrets: &[],
        stores_copies_of: &[],
        operations: &[
            op("immich-ml.folders", &["host.layout"], &[], FOLDERS),
            op(
                "immich-ml.start",
                &["immich-ml.folders", "host.compose_file"],
                &["image"],
                START,
            ),
            op("immich-ml.ready", &["immich-ml.start"], &[], READY),
        ],
        connections: &[],
    },
    Adapter {
        app: "immich",
        tested_images: &[
            "ghcr.io/immich-app/immich-server:v4.0.1@sha256:f77527b0defb6cb2a031913d654664096258383d80888cae77c15661b9593907",
            "ghcr.io/immich-app/immich-server:v3.2.0@sha256:ae13784ffcfcce8f4178113eb6661602a1fd1912f3d539880b8ac0dd95fc8ac2",
        ],
        folders: &["photos"],
        secrets: &[Secret {
            name: "immich.admin_password",
            delivery: SecretDelivery::ApiAfterStart,
        }],
        stores_copies_of: &["immich-db.password"],
        operations: &[
            op("immich.folders", &["host.layout"], &[], FOLDERS),
            op("immich.env", &["host.layout"], &["password"], ENV),
            Operation {
                id: "immich.start",
                depends_on: &[
                    "immich.folders",
                    "immich.env",
                    "host.compose_file",
                    // It makes its tables when it starts.
                    "immich-db.ready",
                    "immich-cache.ready",
                ],
                after: &["immich-ml.ready"],
                needs_stopped: false,
                owned_fields: &["image"],
                find_by: START,
            },
            op(
                "immich.first_run",
                &["immich.start"],
                &["admin account"],
                "`isInitialized` in the public settings",
            ),
            op("immich.ready", &["immich.first_run"], &[], READY),
        ],
        connections: &[],
    },
    Adapter {
        app: "opencloud",
        tested_images: &[
            "docker.io/opencloudeu/opencloud:9.1.2@sha256:f0ca354de614f4196ce67e9a2bd896baf3b08e77fe5794ba3c7905b056cf0d66",
            "docker.io/opencloudeu/opencloud:9.1.1@sha256:d7d5b547f9e41db24f030d6a6857c4184752b2c875c936952ee0601b6531cd51",
        ],
        folders: &["files"],
        // It makes its administrator with it, the first time that it starts.
        secrets: &[Secret {
            name: "opencloud.admin_password",
            delivery: SecretDelivery::EnvVar("IDM_ADMIN_PASSWORD"),
        }],
        stores_copies_of: &[],
        operations: &[
            op("opencloud.folders", &["host.layout"], &[], FOLDERS),
            op("opencloud.env", &["host.layout"], &["password"], ENV),
            op(
                "opencloud.start",
                &["opencloud.folders", "opencloud.env", "host.compose_file"],
                &["image"],
                START,
            ),
            op("opencloud.ready", &["opencloud.start"], &[], READY),
        ],
        connections: &[],
    },
    Adapter {
        app: "navidrome",
        tested_images: &[
            "docker.io/deluan/navidrome:0.66.0@sha256:3df0fca81d2b81d3ccff31ab654dff091f87925aaf88ff1724fc4a6baed2e04f",
        ],
        folders: &["media.music"],
        secrets: &[Secret {
            name: "navidrome.encryption_key",
            delivery: SecretDelivery::EnvVar("ND_PASSWORDENCRYPTIONKEY"),
        }],
        stores_copies_of: &[],
        operations: &[
            op("navidrome.folders", &["host.layout"], &[], FOLDERS),
            op("navidrome.env", &["host.layout"], &["password"], ENV),
            op(
                "navidrome.start",
                &["navidrome.folders", "navidrome.env", "host.compose_file"],
                &["image"],
                START,
            ),
            op(
                "navidrome.first_run",
                &["navidrome.start"],
                &["admin account"],
                "the app says it has an administrator",
            ),
            op("navidrome.ready", &["navidrome.first_run"], &[], READY),
        ],
        connections: &[],
    },
    Adapter {
        app: "audiobookshelf",
        tested_images: &[
            "docker.io/advplyr/audiobookshelf:2.39.0@sha256:2a75a62a6f03133ec03a9464f925269fb97c9ccc2d044a469641d79297cf10ed",
        ],
        folders: &["media.audiobooks"],
        secrets: &[],
        stores_copies_of: &[],
        operations: &[
            op("audiobookshelf.folders", &["host.layout"], &[], FOLDERS),
            op(
                "audiobookshelf.start",
                &["audiobookshelf.folders", "host.compose_file"],
                &["image"],
                START,
            ),
            op(
                "audiobookshelf.first_run",
                &["audiobookshelf.start"],
                &["admin account"],
                "the app says it has an administrator",
            ),
            op(
                "audiobookshelf.library.books",
                &["audiobookshelf.first_run"],
                &["folder"],
                "the library of `/audiobooks/books`",
            ),
            op(
                "audiobookshelf.library.podcasts",
                &["audiobookshelf.library.books"],
                &["folder"],
                "the library of `/audiobooks/podcasts`",
            ),
            op(
                "audiobookshelf.ready",
                &["audiobookshelf.library.podcasts"],
                &[],
                READY,
            ),
        ],
        connections: &[],
    },
    Adapter {
        app: "mealie",
        tested_images: &[
            "ghcr.io/mealie-recipes/mealie:v3.33.0@sha256:43e341f29ce3929e90ba3492e6f72046793bb18833d81138b0b0149903882392",
        ],
        folders: &[],
        secrets: &[],
        stores_copies_of: &[],
        operations: &[
            op("mealie.folders", &["host.layout"], &[], FOLDERS),
            op(
                "mealie.start",
                &["mealie.folders", "host.compose_file"],
                &["image"],
                START,
            ),
            op(
                "mealie.first_run",
                &["mealie.start"],
                &["admin account"],
                "the app says it has an administrator",
            ),
            op("mealie.ready", &["mealie.first_run"], &[], READY),
        ],
        connections: &[],
    },
];

/// Finds the adapter for an app a package can name (never `host`).
pub fn find(app: &str) -> Option<&'static Adapter> {
    ADAPTERS.iter().find(|a| a.app == app && a.app != HOST)
}

/// The adapter for the server itself, part of every plan.
pub fn host() -> &'static Adapter {
    ADAPTERS
        .iter()
        .find(|a| a.app == HOST)
        .expect("the host adapter is built in")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn all_ops(a: &Adapter) -> impl Iterator<Item = &Operation> {
        a.operations
            .iter()
            .chain(a.connections.iter().map(|c| &c.operation))
    }

    #[test]
    fn operation_ids_are_unique_and_prefixed_by_app() {
        let mut seen = HashSet::new();
        for a in ADAPTERS {
            for o in all_ops(a) {
                assert!(seen.insert(o.id), "duplicate operation id {}", o.id);
                assert!(
                    o.id.starts_with(&format!("{}.", a.app)),
                    "{} does not start with {}.",
                    o.id,
                    a.app
                );
            }
        }
    }

    #[test]
    fn every_operation_says_how_to_find_its_resource() {
        for a in ADAPTERS {
            for o in all_ops(a) {
                assert!(!o.find_by.is_empty(), "{} has no find_by", o.id);
            }
        }
    }

    #[test]
    fn tested_images_are_pinned_by_digest() {
        for a in ADAPTERS.iter().filter(|a| a.app != HOST) {
            assert!(!a.tested_images.is_empty(), "{} has no tested image", a.app);
            for i in a.tested_images {
                assert!(i.contains("@sha256:"), "{i} has no digest");
            }
        }
    }

    #[test]
    fn folder_roles_are_known() {
        for a in ADAPTERS {
            for f in a.folders {
                assert!(FOLDER_ROLES.contains(f), "{} uses unknown role {f}", a.app);
            }
        }
    }

    #[test]
    fn connections_point_to_known_adapters() {
        for a in ADAPTERS {
            for c in a.connections {
                assert!(find(c.to_app).is_some(), "{} -> {}", a.app, c.to_app);
            }
        }
    }
}
