//! Tests for `package::check`, one per rule in docs/specs/package-format.md.

use odiseus::package::{Problem, check};

const JELLYFIN: &str = "lscr.io/linuxserver/jellyfin:12.2ubu2604-ls53@sha256:1bb4f88d822a0510bb3604b68aacb80d77c1d2a30181e500090c65111b98723b";
const SEERR: &str = "ghcr.io/seerr-team/seerr:v3.5.0@sha256:27602401178d54f1964442287b9f23f67a3fa2252645ee8065839ea1c3f69e45";

/// The smallest valid package: Jellyfin and its two folders.
fn minimal() -> String {
    format!(
        r#"[package]
name = "mini"
version = "0.1.0"
description = "Just Jellyfin."
min_odiseus = "0.1.0"

[[folder]]
role = "media.movies"
default = "media/movies"

[[folder]]
role = "media.tv"
default = "media/tv"

[[service]]
name = "jellyfin"
app = "jellyfin"
image = "{JELLYFIN}"
web_port = 8096
"#
    )
}

fn problems(text: &str) -> Vec<Problem> {
    check(text).expect_err("expected problems")
}

fn has(text: &str, needle: &str) -> Problem {
    let ps = problems(text);
    ps.iter()
        .find(|p| p.message.contains(needle))
        .cloned()
        .unwrap_or_else(|| panic!("no problem containing {needle:?} in {ps:#?}"))
}

// ---- R1, R2: structure

#[test]
fn minimal_package_is_valid() {
    let p = check(&minimal()).expect("valid");
    assert_eq!(p.name, "mini");
    assert_eq!(p.services.len(), 1);
    assert_eq!(p.services[0].web_port, Some(8096));
}

#[test]
fn official_multimedia_package_is_valid() {
    let text = include_str!("../packages/multimedia/package.toml");
    let p = check(text).unwrap_or_else(|e| panic!("{e:#?}"));
    assert_eq!(p.services.len(), 7);
    assert_eq!(p.connections.len(), 9);
}

#[test]
fn missing_package_table() {
    let text = minimal().replace("[package]\n", "[ignored]\n");
    has(&text, "missing [package]");
}

#[test]
fn each_missing_package_key_is_reported() {
    for key in ["name", "version", "description", "min_odiseus"] {
        let text: String = minimal()
            .lines()
            .filter(|l| !l.starts_with(&format!("{key} =")))
            .map(|l| format!("{l}\n"))
            .collect();
        has(&text, &format!("missing `{key}`"));
    }
}

#[test]
fn missing_service_keys_are_reported() {
    let text = minimal().replace("app = \"jellyfin\"\n", "");
    let p = has(&text, "missing `app`");
    assert_eq!(p.line, Some(15), "points at the [[service]] table");
}

#[test]
fn version_must_be_semver() {
    let text = minimal().replace("version = \"0.1.0\"", "version = \"one\"");
    has(&text, "not a semver version");
}

// ---- R3: no secrets

#[test]
fn literal_secret_is_rejected() {
    for key in ["password", "api_key", "TOKEN"] {
        let text = minimal().replace(
            "web_port = 8096",
            &format!("web_port = 8096\n{key} = \"hunter2\""),
        );
        let p = has(&text, "secrets must never be written");
        assert_eq!(p.line, Some(20));
    }
}

// ---- R4: forbidden settings

#[test]
fn each_forbidden_setting_is_rejected() {
    let cases = [
        ("privileged = true", "privileged mode"),
        ("network_mode = \"host\"", "host networking"),
        ("devices = [\"/dev/dri\"]", "host devices"),
        ("cap_add = [\"NET_ADMIN\"]", "capabilities"),
        ("volumes = [\"/:/host\"]", "mounts"),
        ("ports = [\"8096:8096\"]", "only Caddy publishes"),
        ("docker_socket = true", "Docker socket"),
        ("user = \"root\"", "user apps run as"),
    ];
    for (line, needle) in cases {
        let text = minimal().replace("web_port = 8096", &format!("web_port = 8096\n{line}"));
        has(&text, needle);
    }
}

// ---- R5: only built-in adapters

#[test]
fn unknown_app_is_rejected() {
    let text = minimal().replace("app = \"jellyfin\"", "app = \"plex\"");
    has(&text, "no built-in adapter for app `plex`");
}

#[test]
fn connection_without_adapter_is_rejected() {
    // Jellyfin has no connection to Seerr (it is the other way round).
    let text = format!(
        "{}\n[[service]]\nname = \"seerr\"\napp = \"seerr\"\nimage = \"{SEERR}\"\n\n[[connection]]\nfrom = \"jellyfin\"\nto = \"seerr\"\n",
        minimal()
    );
    has(&text, "does not know how to connect `jellyfin` to `seerr`");
}

// ---- R6: tested images only

#[test]
fn image_without_digest_is_rejected() {
    let text = minimal().replace(JELLYFIN, "lscr.io/linuxserver/jellyfin:12.2ubu2604-ls53");
    let p = has(&text, "has no digest");
    assert_eq!(p.line, Some(18));
}

#[test]
fn untested_tag_is_rejected() {
    let text = minimal().replace(JELLYFIN, "lscr.io/linuxserver/jellyfin:latest@sha256:abc");
    has(&text, "was not tested");
}

#[test]
fn tested_tag_with_other_digest_is_rejected() {
    let other = JELLYFIN.replace("1bb4f88d", "00000000");
    let text = minimal().replace(JELLYFIN, &other);
    has(&text, "digest that was not tested");
}

// ---- R7: strictness

#[test]
fn unknown_key_is_rejected_with_its_line() {
    let text = minimal().replace("web_port = 8096", "web_port = 8096\nwebport = 1");
    let p = has(&text, "unknown key `webport`");
    assert_eq!(p.line, Some(20));
}

#[test]
fn unknown_top_level_table_is_rejected() {
    let text = format!("{}\n[extras]\nfoo = 1\n", minimal());
    has(&text, "unknown key `extras`");
}

#[test]
fn duplicate_service_is_rejected() {
    let text = format!(
        "{}\n[[service]]\nname = \"jellyfin\"\napp = \"jellyfin\"\nimage = \"{JELLYFIN}\"\n",
        minimal()
    );
    has(&text, "declared twice");
}

#[test]
fn duplicate_folder_role_is_rejected() {
    let text = minimal().replace("role = \"media.tv\"", "role = \"media.movies\"");
    has(&text, "folder role `media.movies` is declared twice");
}

#[test]
fn unknown_folder_role_is_rejected() {
    let text = minimal().replace("role = \"media.tv\"", "role = \"media.music\"");
    has(&text, "unknown folder role");
}

#[test]
fn required_folder_role_missing() {
    let text = minimal().replace(
        "role = \"media.tv\"\ndefault = \"media/tv\"",
        "role = \"downloads\"\ndefault = \"dl\"",
    );
    has(&text, "folder role `media.tv` is needed by `jellyfin`");
}

#[test]
fn connection_to_undeclared_service() {
    let text = format!(
        "{}\n[[connection]]\nfrom = \"seerr\"\nto = \"jellyfin\"\n",
        minimal()
    );
    has(&text, "service `seerr`, which is not declared");
}

#[test]
fn connection_to_itself() {
    let text = format!(
        "{}\n[[connection]]\nfrom = \"jellyfin\"\nto = \"jellyfin\"\n",
        minimal()
    );
    has(&text, "cannot connect to itself");
}

#[test]
fn connection_listed_twice() {
    let base = format!(
        "{}\n[[service]]\nname = \"seerr\"\napp = \"seerr\"\nimage = \"{SEERR}\"\n",
        minimal()
    );
    let c = "\n[[connection]]\nfrom = \"seerr\"\nto = \"jellyfin\"\n";
    let text = format!("{base}{c}{c}");
    has(&text, "listed twice");
}

#[test]
fn web_port_out_of_range() {
    for bad in ["0", "70000", "-1"] {
        let text = minimal().replace("web_port = 8096", &format!("web_port = {bad}"));
        has(&text, "between 1 and 65535");
    }
}

#[test]
fn folder_paths_must_be_relative_and_contained() {
    for bad in ["/srv/media", "../media", "media/../../etc", "C:/media", ""] {
        let text = minimal().replace("default = \"media/tv\"", &format!("default = \"{bad}\""));
        has(&text, "relative to the data root");
    }
}

#[test]
fn min_odiseus_newer_than_running() {
    let text = minimal().replace("min_odiseus = \"0.1.0\"", "min_odiseus = \"99.0.0\"");
    has(&text, "needs Odiseus 99.0.0");
}

// ---- R8: reporting

#[test]
fn every_problem_is_reported_sorted_by_line() {
    let text = minimal()
        .replace("version = \"0.1.0\"", "version = \"x\"")
        .replace("web_port = 8096", "web_port = 0\nfoo = 1");
    let ps = problems(&text);
    assert!(ps.len() >= 3, "{ps:#?}");
    let lines: Vec<_> = ps.iter().filter_map(|p| p.line).collect();
    let mut sorted = lines.clone();
    sorted.sort();
    assert_eq!(lines, sorted);
}

#[test]
fn toml_syntax_error_is_reported_alone() {
    let text = minimal().replace("name = \"mini\"", "name = mini\"");
    let ps = problems(&text);
    assert_eq!(ps.len(), 1);
    assert!(ps[0].message.starts_with("not valid TOML"));
    assert_eq!(ps[0].line, Some(2));
}

#[test]
fn display_has_file_and_line() {
    let text = minimal().replace("web_port = 8096", "web_port = 0");
    let p = has(&text, "web_port");
    assert!(p.to_string().starts_with("package.toml:19: error:"), "{p}");
}

// ---- Adapter contract

#[test]
fn connection_needing_missing_operation_is_rejected() {
    // Seerr -> Jellyfin is fine, but Seerr -> Sonarr needs Sonarr's root folder.
    let sonarr = "lscr.io/linuxserver/sonarr:4.0.20.3014-ls326@sha256:f247545d23ba8b233d6604575347e48a623fe6ad75dda02348bf81917f3b5c06";
    let text = format!(
        "{}\n[[folder]]\nrole = \"downloads\"\ndefault = \"dl\"\n\n[[service]]\nname = \"seerr\"\napp = \"seerr\"\nimage = \"{SEERR}\"\n\n[[service]]\nname = \"sonarr\"\napp = \"sonarr\"\nimage = \"{sonarr}\"\n\n[[connection]]\nfrom = \"seerr\"\nto = \"sonarr\"\n",
        minimal()
    );
    // Seerr's Sonarr connection depends on seerr.connect.jellyfin, which is not listed.
    has(&text, "needs `seerr.connect.jellyfin`");
}

// ---- Added after Codex's review

#[test]
fn missing_folder_and_connection_keys_are_reported() {
    let text = minimal().replace("default = \"media/tv\"\n", "");
    has(&text, "missing `default` in [[folder]]");
    let base = format!(
        "{}\n[[service]]\nname = \"seerr\"\napp = \"seerr\"\nimage = \"{SEERR}\"\n",
        minimal()
    );
    has(
        &format!("{base}\n[[connection]]\nfrom = \"seerr\"\n"),
        "missing `to`",
    );
    has(
        &format!("{base}\n[[connection]]\nto = \"jellyfin\"\n"),
        "missing `from`",
    );
}

#[test]
fn wrong_types_are_reported_without_hiding_other_problems() {
    let text = minimal()
        .replace("name = \"mini\"", "name = 3")
        .replace("web_port = 8096", "web_port = \"abc\"\nfoo = 1");
    let ps = problems(&text);
    let all: Vec<_> = ps.iter().map(|p| p.message.as_str()).collect();
    assert!(
        all.iter()
            .any(|m| m.contains("`name` in [package] must be text")),
        "{all:?}"
    );
    assert!(
        all.iter().any(|m| m.contains("between 1 and 65535")),
        "{all:?}"
    );
    assert!(
        all.iter().any(|m| m.contains("unknown key `foo`")),
        "{all:?}"
    );
}

#[test]
fn two_services_with_the_same_app_are_rejected() {
    let text = format!(
        "{}\n[[service]]\nname = \"jellyfin2\"\napp = \"jellyfin\"\nimage = \"{JELLYFIN}\"\n",
        minimal()
    );
    has(&text, "app `jellyfin` is used by two services");
}

#[test]
fn unknown_table_at_the_end_points_at_its_header() {
    let text = format!("{}\n[extras]\nfoo = 1\n", minimal());
    let p = has(&text, "unknown key `extras`");
    assert_eq!(p.line, Some(21));
}

#[test]
fn service_names_must_be_safe() {
    for bad in ["../etc", "/abs", "Jelly", "a b", "x\\ny", "9lives", ""] {
        let text = minimal().replace("name = \"jellyfin\"", &format!("name = {bad:?}"));
        has(&text, "must start with a lowercase letter");
    }
}

#[test]
fn a_package_cannot_be_named_as_a_path() {
    let text = odiseus::package::official("multimedia").unwrap();
    let named = |n: &str| {
        let name = format!("name = \"{n}\"");
        odiseus::package::check(&text.replace("name = \"multimedia\"", &name))
    };
    for bad in [
        "../x", "/etc/x", "a/b", ".x", "", "--yes", "package", "base", "a b",
    ] {
        assert!(named(bad).is_err(), "{bad}");
    }
    assert!(named("My_films-2").is_ok());
}
