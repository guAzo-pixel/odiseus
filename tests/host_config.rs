//! Exercise the real host adapter and engine without changing the host or running Docker.

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use odiseus::adapters::{self, Operation};
use odiseus::compose::{self, Layout};
use odiseus::engine::{Choice, Outcome, RunReport, Runner, Stop, Timing, run_with_choices};
use odiseus::package;
use odiseus::secrets::SecretStore;
use odiseus::server::ServerRunner;
use odiseus::state::State;

// The fixture supplies the layout and Docker, so omit those prerequisites.
const COMPOSE: Operation = Operation {
    id: "host.compose_file",
    depends_on: &[],
    after: &[],
    needs_stopped: false,
    owned_fields: &["file contents"],
    find_by: "compose.yaml",
};
const CADDY: Operation = Operation {
    id: "host.caddy_config",
    find_by: "caddy.json",
    ..COMPOSE
};
const ENV: Operation = Operation {
    id: "sonarr.env",
    ..COMPOSE
};
const QBIT: Operation = Operation {
    id: "qbittorrent.config",
    ..COMPOSE
};

#[test]
fn host_config() {
    // Isolate PATH in a child so other tests cannot run our stand-ins.
    let Some(fixture) = std::env::var_os("ODISEUS_HOST_FIXTURE") else {
        let dir = tempfile::tempdir().unwrap();
        let command = |name: &str, body: &str| {
            let path = dir.path().join(name);
            fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        };
        command("getent", "echo odiseus:x:1000:1000::/:/bin/false");
        command(
            "docker",
            r#"if [ -e docker-offline ]; then exit 1; fi
case "$*" in
    "ps --format {{.Names}}") echo odiseus-caddy ;;
    "exec odiseus-caddy wget -qO- http://127.0.0.1:2019/config/") /bin/cat active.json ;;
    "exec -i odiseus-caddy caddy reload --config - --address 127.0.0.1:2019") /bin/cat > active.json ;;
    *) exit 1 ;;
esac"#,
        );
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "host_config", "--nocapture"])
            .env("ODISEUS_HOST_FIXTURE", dir.path())
            .env("PATH", dir.path())
            .current_dir(dir.path())
            .status()
            .unwrap();
        assert!(status.success());
        assert!(dir.path().join("active.json").is_file());
        return;
    };

    let cwd = std::env::current_dir().unwrap();
    assert_eq!(cwd, fs::canonicalize(&fixture).unwrap());
    assert_eq!(std::env::var_os("PATH"), Some(fixture));
    exercise_host();
}

fn stop_reason(report: &RunReport) -> &Stop {
    let Outcome::Stopped { reason, .. } = &report.outcome else {
        panic!("expected a stop");
    };
    reason
}

fn exercise_host() {
    let dir = tempfile::tempdir().unwrap();
    let mut layout = Layout::standard(1000, 1000, "UTC");
    layout.root = dir.path().to_owned();
    layout.data_root = layout.root.join("data");
    fs::create_dir_all(layout.caddy_dir().join("data")).unwrap();
    fs::create_dir_all(layout.caddy_dir().join("config")).unwrap();
    let uid = fs::metadata(dir.path()).unwrap().uid();
    let secrets = SecretStore::open(&layout.secrets(), uid).unwrap();
    let package = package::check(include_str!("../packages/multimedia/package.toml")).unwrap();
    let compose = compose::generate(&package, &layout);
    let caddy = compose::caddy_config(&package, None, false);
    let runner: Arc<dyn Runner> = Arc::new(ServerRunner {
        package: Arc::new(package),
        base: layout.clone(),
        secrets: Arc::new(secrets),
        caddy_running: false.into(),
        steps: None,
        off: Default::default(),
    });
    let lock = odiseus::lock::acquire(&dir.path().join("lock")).unwrap();
    let mut state = State::open(&dir.path().join("db"), &lock).unwrap();
    let run = |state: &mut State, plan: &[&'static Operation], choice| {
        run_with_choices(
            plan,
            Arc::clone(&runner),
            state,
            Timing {
                retry_for: Duration::ZERO,
                settle: Duration::ZERO,
                ..Timing::default()
            },
            &str::to_owned,
            &mut |drift| {
                assert!(!drift.current.contains("secret"));
                choice
            },
        )
        .unwrap()
    };

    // Switching manual mode off returns these operations to pending.
    let qbit = layout.app_config("qbittorrent").join("qBittorrent");
    fs::create_dir_all(&qbit).unwrap();
    for (op, path) in [
        (&ENV, layout.env_file("sonarr")),
        (&QBIT, qbit.join("qBittorrent.conf")),
    ] {
        state.register_operations(&[op.id]).unwrap();
        state.set_manual(op.id, true).unwrap();
        fs::write(&path, [0xff]).unwrap();
        state.set_manual(op.id, false).unwrap();
        let report = run(&mut state, &[op], Choice::Stop);
        assert!(matches!(stop_reason(&report), Stop::CannotCheck(_)));
        assert_eq!(fs::read(path).unwrap(), [0xff]);
    }

    // A pending operation must check the base before looking for the override.
    let base = layout.compose_file();
    fs::write(&base, "custom-secret").unwrap();
    let report = run(&mut state, &[&COMPOSE], Choice::Stop);
    assert!(matches!(stop_reason(&report), Stop::Changed { .. }));
    assert_eq!(fs::read_to_string(&base).unwrap(), "custom-secret");
    assert!(!layout.override_file().exists());
    fs::write(&base, [0xff]).unwrap();
    let report = run(&mut state, &[&COMPOSE], Choice::Overwrite);
    assert!(matches!(stop_reason(&report), Stop::CannotCheck(_)));
    assert_eq!(fs::read(&base).unwrap(), [0xff]);
    assert!(!layout.override_file().exists());

    // A failed check must not erase the earlier evidence of drift.
    fs::remove_file(&base).unwrap();
    let report = run(&mut state, &[&COMPOSE], Choice::Stop);
    assert!(matches!(stop_reason(&report), Stop::Changed { .. }));
    assert!(!base.try_exists().unwrap());

    fs::write(&base, &compose).unwrap();
    let inode = fs::metadata(&base).unwrap().ino();
    let report = run(&mut state, &[&COMPOSE], Choice::Stop);
    assert_eq!(report.outcome, Outcome::Completed);
    assert_eq!(fs::metadata(&base).unwrap().ino(), inode);
    assert_eq!(fs::read_to_string(&base).unwrap(), compose);
    assert!(layout.override_file().is_file());

    // Manual Docker must not block creating or checking the file on a fresh host.
    let docker = adapters::host()
        .operations
        .iter()
        .find(|op| op.id == "host.docker")
        .unwrap();
    state.register_operations(&[docker.id]).unwrap();
    state.set_manual(docker.id, true).unwrap();
    let path = layout.caddy_config();
    fs::rename("docker", "docker-offline").unwrap();
    let report = run(&mut state, &[docker, &CADDY], Choice::Stop);
    assert_eq!(report.outcome, Outcome::Completed);
    assert_eq!(report.manual, [docker.id]);
    assert_eq!(fs::read_to_string(&path).unwrap(), caddy);
    fs::rename("docker-offline", "docker").unwrap();
    fs::write("docker-offline", "").unwrap();
    let report = run(&mut state, &[docker, &CADDY], Choice::Stop);
    assert_eq!(report.outcome, Outcome::Completed);
    fs::remove_file("docker-offline").unwrap();

    // Docker reports a running Caddy, but the admin query fails. Even after
    // that stop the real start and ready steps are blocked by manual Compose.
    state.set_manual(COMPOSE.id, true).unwrap();
    let mut plan = vec![&COMPOSE, &CADDY];
    plan.extend(
        adapters::host()
            .operations
            .iter()
            .filter(|op| matches!(op.id, "host.caddy_start" | "host.caddy_ready")),
    );
    let report = run(&mut state, &plan, Choice::Stop);
    assert!(matches!(stop_reason(&report), Stop::CannotCheck(_)));
    assert_eq!(report.manual, [COMPOSE.id]);
    assert_eq!(report.skipped.len(), 2);
    assert_eq!(report.skipped[0].operation, "host.caddy_start");
    assert_eq!(report.skipped[0].dependency, COMPOSE.id);
    assert_eq!(report.skipped[1].operation, "host.caddy_ready");
    assert_eq!(report.skipped[1].dependency, "host.caddy_start");

    // Losing contact with Docker does not erase the last positive observation.
    fs::write("docker-offline", "").unwrap();
    let report = run(&mut state, &[&CADDY], Choice::Stop);
    assert!(matches!(stop_reason(&report), Stop::CannotCheck(_)));
    fs::remove_file("docker-offline").unwrap();

    let custom = r#"{"custom":"external-secret"}"#;
    fs::write("active.json", custom).unwrap();
    fs::write(&path, [0xff]).unwrap();
    let report = run(&mut state, &[&CADDY], Choice::Overwrite);
    assert!(matches!(stop_reason(&report), Stop::CannotCheck(_)));
    assert_eq!(fs::read(&path).unwrap(), [0xff]);

    // Removing the file leaves live routes. They still require consent.
    fs::remove_file(&path).unwrap();
    let report = run(&mut state, &[&CADDY], Choice::Stop);
    assert!(matches!(stop_reason(&report), Stop::Changed { .. }));
    assert!(!path.try_exists().unwrap());
    assert_eq!(fs::read_to_string("active.json").unwrap(), custom);
    let report = run(&mut state, &[&CADDY], Choice::Overwrite);
    assert_eq!(report.outcome, Outcome::Completed);
    assert!(report.manual.is_empty());
    assert!(report.skipped.is_empty());
    assert_eq!(fs::read_to_string("active.json").unwrap(), caddy);
    assert_eq!(fs::read_to_string(&path).unwrap(), caddy);

    // Consent to overwrite Caddy never authorizes writing through another link.
    let settings = layout.override_file();
    fs::write(&settings, custom).unwrap();
    fs::remove_file(&path).unwrap();
    fs::hard_link(&settings, &path).unwrap();
    fs::write("active.json", custom).unwrap();
    let report = run(&mut state, &[&CADDY], Choice::Overwrite);
    assert!(matches!(stop_reason(&report), Stop::ApplyFailed(_)));
    assert_eq!(fs::read_to_string(&settings).unwrap(), custom);
    assert_eq!(fs::read_to_string(&path).unwrap(), custom);
    assert_eq!(fs::read_to_string("active.json").unwrap(), custom);
    fs::remove_file(&path).unwrap();
    fs::write(&path, custom).unwrap();
    let report = run(&mut state, &[&CADDY], Choice::Overwrite);
    assert_eq!(report.outcome, Outcome::Completed);
    assert_eq!(fs::read_to_string(settings).unwrap(), custom);
    assert_eq!(fs::read_to_string(&path).unwrap(), caddy);
    assert_eq!(fs::read_to_string("active.json").unwrap(), caddy);

    // When only live routes differ, reload without rewriting the correct file.
    let file = fs::File::open(&path).unwrap();
    file.set_modified(UNIX_EPOCH).unwrap();
    fs::write("active.json", custom).unwrap();
    let report = run(&mut state, &[&CADDY], Choice::Overwrite);
    assert_eq!(report.outcome, Outcome::Completed);
    assert_eq!(file.metadata().unwrap().modified().unwrap(), UNIX_EPOCH);
    assert_eq!(fs::read_to_string("active.json").unwrap(), caddy);
    assert_eq!(fs::read_to_string(path).unwrap(), caddy);
    let dump = state.dump().unwrap();
    assert!(!dump.contains("external-secret"));
    assert!(!dump.contains("custom-secret"));
}
