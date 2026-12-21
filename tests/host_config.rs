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
            r#"case "$*" in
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
    let caddy = compose::caddy_config(&package);
    let runner: Arc<dyn Runner> = Arc::new(ServerRunner {
        package: Arc::new(package),
        base: layout.clone(),
        secrets: Arc::new(secrets),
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
    let path = layout.caddy_config();
    fs::write(&path, &caddy).unwrap();
    let report = run(&mut state, &plan, Choice::Stop);
    assert!(matches!(stop_reason(&report), Stop::CannotCheck(_)));
    assert_eq!(report.manual, [COMPOSE.id]);
    assert_eq!(report.skipped.len(), 2);
    assert_eq!(report.skipped[0].operation, "host.caddy_start");
    assert_eq!(report.skipped[0].dependency, COMPOSE.id);
    assert_eq!(report.skipped[1].operation, "host.caddy_ready");
    assert_eq!(report.skipped[1].dependency, "host.caddy_start");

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

    // An existing mount must see the same bytes as the reload command.
    fs::write(&path, custom).unwrap();
    fs::write("active.json", custom).unwrap();
    let mounted = dir.path().join("mounted");
    fs::hard_link(&path, &mounted).unwrap();
    let report = run(&mut state, &[&CADDY], Choice::Overwrite);
    assert_eq!(report.outcome, Outcome::Completed);
    assert_eq!(fs::read_to_string(mounted).unwrap(), caddy);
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
    assert!(!state.dump().unwrap().contains("secret"));
}
