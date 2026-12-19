//! Built-in adapters: what Odiseus knows about each app it can install.
//!
//! Spec: docs/specs/package-format.md, "Adapter contract". This step only declares
//! each adapter's needs and operations; the code that runs them arrives with the
//! installer (#7). Facts here come from docs/research/multimedia-wiring.md.

/// Folder roles a package may declare.
pub const FOLDER_ROLES: &[&str] = &["media.movies", "media.tv", "downloads"];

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
    /// Operation ids that must be done first.
    pub depends_on: &'static [&'static str],
    /// The app's container must be stopped while this runs.
    pub needs_stopped: bool,
    /// Fields of the created resource that Odiseus owns (decision 0012).
    pub owned_fields: &'static [&'static str],
}

/// A connection this app can make to another app, and the operation that makes it.
#[derive(Debug, Clone, Copy)]
pub struct Connection {
    pub to_app: &'static str,
    pub operation: Operation,
}

/// What a check finds when it looks at an operation's resource.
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
    /// Copies of other apps' secrets this app stores in its own config.
    pub stores_copies_of: &'static [&'static str],
    /// Operations that are not connections, in order.
    pub operations: &'static [Operation],
    pub connections: &'static [Connection],
}

const fn op(
    id: &'static str,
    depends_on: &'static [&'static str],
    owned_fields: &'static [&'static str],
) -> Operation {
    Operation {
        id,
        depends_on,
        needs_stopped: false,
        owned_fields,
    }
}

const fn conn(to_app: &'static str, operation: Operation) -> Connection {
    Connection { to_app, operation }
}

pub static ADAPTERS: &[Adapter] = &[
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
        stores_copies_of: &[],
        operations: &[
            op("qbittorrent.folders", &[], &[]),
            Operation {
                id: "qbittorrent.config",
                depends_on: &["qbittorrent.folders"],
                needs_stopped: true,
                owned_fields: &[
                    "WebUI\\Username",
                    "WebUI\\Password_PBKDF2",
                    "Downloads\\SavePath",
                ],
            },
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
        operations: &[op("prowlarr.folders", &[], &[])],
        connections: &[
            conn(
                "sonarr",
                op(
                    "prowlarr.application.sonarr",
                    &["prowlarr.folders", "sonarr.folders"],
                    &["baseUrl", "prowlarrUrl", "apiKey", "syncLevel"],
                ),
            ),
            conn(
                "radarr",
                op(
                    "prowlarr.application.radarr",
                    &["prowlarr.folders", "radarr.folders"],
                    &["baseUrl", "prowlarrUrl", "apiKey", "syncLevel"],
                ),
            ),
        ],
    },
    Adapter {
        app: "sonarr",
        tested_images: &[
            "lscr.io/linuxserver/sonarr:4.0.20.3014-ls326@sha256:f247545d23ba8b233d6604575347e48a623fe6ad75dda02348bf81917f3b5c06",
        ],
        folders: &["media.tv", "downloads"],
        secrets: &[Secret {
            name: "sonarr.api_key",
            delivery: SecretDelivery::EnvVar("SONARR__AUTH__APIKEY"),
        }],
        stores_copies_of: &["qbittorrent.password"],
        operations: &[
            op("sonarr.folders", &[], &[]),
            op("sonarr.root_folder", &["sonarr.folders"], &["path"]),
        ],
        connections: &[conn(
            "qbittorrent",
            op(
                "sonarr.download_client.qbittorrent",
                &["sonarr.folders", "qbittorrent.config"],
                &[
                    "host",
                    "port",
                    "username",
                    "password",
                    "tvCategory",
                    "enable",
                ],
            ),
        )],
    },
    Adapter {
        app: "radarr",
        tested_images: &[
            "lscr.io/linuxserver/radarr:6.4.4.10685-ls319@sha256:7dfd049e79c00b16fbc29c3f5d96a9e7b9e73a23930b4c5b3c4541d60b366814",
        ],
        folders: &["media.movies", "downloads"],
        secrets: &[Secret {
            name: "radarr.api_key",
            delivery: SecretDelivery::EnvVar("RADARR__AUTH__APIKEY"),
        }],
        stores_copies_of: &["qbittorrent.password"],
        operations: &[
            op("radarr.folders", &[], &[]),
            op("radarr.root_folder", &["radarr.folders"], &["path"]),
        ],
        connections: &[conn(
            "qbittorrent",
            op(
                "radarr.download_client.qbittorrent",
                &["radarr.folders", "qbittorrent.config"],
                &[
                    "host",
                    "port",
                    "username",
                    "password",
                    "movieCategory",
                    "enable",
                ],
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
        stores_copies_of: &["sonarr.api_key", "radarr.api_key"],
        operations: &[op("bazarr.folders", &[], &[])],
        connections: &[
            conn(
                "sonarr",
                op(
                    "bazarr.connect.sonarr",
                    &["bazarr.folders", "sonarr.folders"],
                    &["use_sonarr", "sonarr.ip", "sonarr.port", "sonarr.apikey"],
                ),
            ),
            conn(
                "radarr",
                op(
                    "bazarr.connect.radarr",
                    &["bazarr.folders", "radarr.folders"],
                    &["use_radarr", "radarr.ip", "radarr.port", "radarr.apikey"],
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
            op("jellyfin.folders", &[], &[]),
            op("jellyfin.first_run", &["jellyfin.folders"], &["admin user"]),
            op(
                "jellyfin.library.movies",
                &["jellyfin.first_run"],
                &["name", "collectionType", "path"],
            ),
            op(
                "jellyfin.library.tv",
                &["jellyfin.first_run"],
                &["name", "collectionType", "path"],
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
        stores_copies_of: &[
            "jellyfin.admin_password",
            "sonarr.api_key",
            "radarr.api_key",
        ],
        operations: &[
            op("seerr.folders", &[], &[]),
            op(
                "seerr.initialize",
                &["seerr.connect.jellyfin"],
                &["initialized"],
            ),
        ],
        connections: &[
            conn(
                "jellyfin",
                op(
                    "seerr.connect.jellyfin",
                    &[
                        "seerr.folders",
                        "jellyfin.library.movies",
                        "jellyfin.library.tv",
                    ],
                    &["ip", "port", "libraries.enabled"],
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
                ),
            ),
        ],
    },
];

/// Finds the adapter for an app name.
pub fn find(app: &str) -> Option<&'static Adapter> {
    ADAPTERS.iter().find(|a| a.app == app)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn operation_ids_are_unique_and_prefixed_by_app() {
        let mut seen = HashSet::new();
        for a in ADAPTERS {
            let ops = a
                .operations
                .iter()
                .chain(a.connections.iter().map(|c| &c.operation));
            for o in ops {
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
    fn tested_images_are_pinned_by_digest() {
        for a in ADAPTERS {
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
