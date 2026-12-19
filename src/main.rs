//! Command line entry point.

use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use odiseus::compose::Layout;
use odiseus::engine::{self, Choice, Drift, Outcome, Runner, Timing};
use odiseus::server::{self, ServerRunner};
use odiseus::state::{OpRecord, OpState};
use odiseus::{lock, package, plan, preflight, secrets::SecretStore, state::State};

const USAGE: &str = "usage:
  odiseus --version
  odiseus package check <dir>
  odiseus install <package-dir> [--yes] [--data-root <path>]
  odiseus status
  odiseus manual <operation-id> on|off
  odiseus password";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match Command::parse(&args) {
        Ok(Command::Version) => {
            println!("{}", odiseus::version_line());
            ExitCode::SUCCESS
        }
        Ok(Command::PackageCheck(dir)) => package_check(Path::new(dir)),
        Ok(Command::Install(dir, a)) => install(Path::new(dir), a),
        Ok(Command::Password) => password(),
        Ok(Command::Status) => state_command(None),
        Ok(Command::Manual(id, enabled)) => state_command(Some((id, enabled))),
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Command<'a> {
    Version,
    PackageCheck(&'a str),
    Install(&'a str, InstallArgs),
    Password,
    Status,
    Manual(&'a str, bool),
}

impl<'a> Command<'a> {
    fn parse(args: &[&'a str]) -> Result<Self, String> {
        match args {
            [] | ["--version"] | ["-V"] => Ok(Self::Version),
            ["package", "check", dir] => Ok(Self::PackageCheck(dir)),
            ["install", dir, rest @ ..] => Ok(Self::Install(dir, InstallArgs::parse(rest)?)),
            ["password"] => Ok(Self::Password),
            ["status"] => Ok(Self::Status),
            ["manual", id, "on"] if !id.is_empty() => Ok(Self::Manual(id, true)),
            ["manual", id, "off"] if !id.is_empty() => Ok(Self::Manual(id, false)),
            _ => Err("invalid command or arguments".into()),
        }
    }
}

fn package_check(dir: &Path) -> ExitCode {
    match package::check_dir(dir) {
        Ok(p) => {
            println!(
                "{} {}: ok ({} services, {} connections)",
                p.name,
                p.version,
                p.services.len(),
                p.connections.len()
            );
            ExitCode::SUCCESS
        }
        Err(problems) => {
            for p in &problems {
                eprintln!("{}: {p}", dir.display());
            }
            eprintln!("{} problem(s) found", problems.len());
            ExitCode::from(1)
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct InstallArgs {
    yes: bool,
    data_root: Option<PathBuf>,
}

impl InstallArgs {
    fn parse(rest: &[&str]) -> Result<Self, String> {
        let mut a = InstallArgs::default();
        let mut it = rest.iter();
        while let Some(x) = it.next() {
            match *x {
                "--yes" | "-y" => a.yes = true,
                "--data-root" => {
                    a.data_root = Some(PathBuf::from(it.next().ok_or("--data-root needs a path")?))
                }

                other => return Err(format!("unknown option {other}")),
            }
        }
        Ok(a)
    }
}

fn install(dir: &Path, args: InstallArgs) -> ExitCode {
    let pkg = match package::check_dir(dir) {
        Ok(p) => p,
        Err(problems) => {
            for p in &problems {
                eprintln!("{}: {p}", dir.display());
            }
            return ExitCode::from(1);
        }
    };
    let mut base = Layout::standard(0, 0, &timezone());
    let given = args.data_root.is_some();
    if let Some(d) = &args.data_root {
        base.data_root = d.clone();
    }

    // Preflight: reads only (installer R1, R2).
    let recorded = std::fs::read_to_string(base.state().join("data-root-device"))
        .ok()
        .and_then(|s| s.trim().parse().ok());
    let facts = preflight::gather(&base.data_root, given, recorded, &base.state().join("lock"));
    // Ports published by Odiseus's own Caddy, from an earlier run, are not a conflict.
    let caddy_running = odiseus::system::run(
        "docker",
        &["inspect", "-f", "{{.State.Running}}", "odiseus-caddy"],
        None,
        std::time::Duration::from_secs(15),
    )
    .is_ok_and(|o| o.stdout.trim() == "true");
    let ports: Vec<u16> = pkg
        .services
        .iter()
        .filter_map(|s| s.web_port)
        .filter(|p| {
            !(caddy_running
                && facts
                    .ports_in_use
                    .get(p)
                    .is_some_and(|prog| prog == "docker-proxy"))
        })
        .collect();
    let problems = preflight::decide(&facts, &ports);
    if !problems.is_empty() {
        eprintln!("Odiseus cannot install yet:");
        for p in &problems {
            eprintln!("  - {p}");
        }
        eprintln!("Nothing was changed.");
        return ExitCode::from(1);
    }

    // What will happen (installer R3).
    println!(
        "Odiseus will install {} {} on this server:",
        pkg.name, pkg.version
    );
    if !facts.docker_installed {
        println!("  - install Docker and its Compose plugin from Ubuntu");
    }
    println!(
        "  - create the system user `{}` and the folders under /srv/odiseus",
        server::USER
    );
    println!(
        "  - keep media and downloads in {}",
        base.data_root.display()
    );
    println!(
        "  - start {}",
        pkg.services
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    if !args.yes && !confirm() {
        println!("Nothing was changed.");
        return ExitCode::from(1);
    }

    // From here on, under the lock.
    if let Err(e) = make_state_dir(&base.state()) {
        eprintln!("{e}");
        return ExitCode::from(1);
    }
    let run_lock = match lock::acquire(&base.state().join("lock")) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    let mut state = match State::open(&base.state().join("odiseus.db"), &run_lock) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    let secrets = match SecretStore::open(&base.secrets(), 0) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    for s in &pkg.services {
        if let Err(e) = state.add_service_use(
            &pkg.name,
            &pkg.version.to_string(),
            &s.name,
            &s.app,
            &s.image,
        ) {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    }

    let ops = plan::plan(&pkg);
    let pkg = Arc::new(pkg);
    let runner: Arc<dyn Runner> = Arc::new(ServerRunner {
        package: Arc::clone(&pkg),
        base,
        secrets: Arc::clone(&secrets),
    });
    let redact = |s: &str| secrets.redact(s);
    let total = ops.len();
    println!(
        "Running {total} steps. This can take a while the first time (images are downloaded)."
    );
    let interactive = can_prompt_drift(
        args.yes,
        std::io::stdin().is_terminal(),
        std::io::stdout().is_terminal(),
    );
    let result = engine::run_with_choices(
        &ops,
        runner,
        &mut state,
        Timing::default(),
        &redact,
        &mut |drift| {
            drift_choice(
                drift,
                interactive,
                &mut std::io::stdin().lock(),
                &mut std::io::stdout().lock(),
            )
        },
    );
    // Print the manual list even when the run stops before reaching those operations.
    if let Ok(records) = state.operations() {
        for (id, r) in records {
            if r.state == OpState::Manual {
                println!("MANUAL: {id} (left to you)");
            }
        }
    }
    let mut partial = false;
    if let Ok(report) = &result {
        partial = !report.manual.is_empty() || !report.skipped.is_empty();
        for skip in &report.skipped {
            println!(
                "SKIPPED: {} (dependency {} is manual or skipped)",
                skip.operation, skip.dependency
            );
        }
    }
    match result.map(|r| r.outcome) {
        Ok(Outcome::Completed) => {
            if partial {
                println!(
                    "Finished with manual operations; skipped steps were not checked or applied."
                );
            } else {
                println!("Done: all {total} steps are in place.");
                finish_message(&pkg, &secrets);
            }
            ExitCode::SUCCESS
        }
        Ok(Outcome::Stopped { operation, reason }) => {
            eprintln!(
                "Stopped at `{operation}`: {}",
                redact(&format!("{reason:?}"))
            );
            eprintln!("Fix the cause and run the same command again; finished steps are kept.");
            ExitCode::from(1)
        }
        Ok(Outcome::Interrupted { operation }) => {
            eprintln!("Interrupted at `{operation}`. Run the same command again to carry on.");
            ExitCode::from(1)
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}

fn can_prompt_drift(yes: bool, input_terminal: bool, output_terminal: bool) -> bool {
    !yes && input_terminal && output_terminal
}

fn drift_choice(
    drift: &Drift,
    interactive: bool,
    input: &mut impl BufRead,
    output: &mut impl Write,
) -> Choice {
    if writeln!(
        output,
        "Changed: {}\n  Field: {:?}\n  Current: {:?}\n  Wanted: {:?}",
        drift.operation, drift.field, drift.current, drift.wanted
    )
    .is_err()
        || !interactive
    {
        return Choice::Stop;
    }
    loop {
        if write!(
            output,
            "[k]eep your version (manual), [o]verwrite with Odiseus's version, [s]top: "
        )
        .and_then(|()| output.flush())
        .is_err()
        {
            return Choice::Stop;
        }
        let mut line = String::new();
        match input.read_line(&mut line) {
            Ok(0) | Err(_) => return Choice::Stop,
            Ok(_) => {}
        }
        match line.trim().to_ascii_lowercase().as_str() {
            "k" => return Choice::Keep,
            "o" if drift.overwrite_supported => return Choice::Overwrite,
            "o" => {
                if writeln!(output, "{}", engine::OVERWRITE_UNSUPPORTED).is_err() {
                    return Choice::Stop;
                }
            }
            "s" | "" => return Choice::Stop,
            _ => {
                if writeln!(output, "Choose k, o or s.").is_err() {
                    return Choice::Stop;
                }
            }
        }
    }
}

/// Shows stored state only; opening an old DB can migrate it, so take the lock too.
fn state_command(manual: Option<(&str, bool)>) -> ExitCode {
    let base = Layout::standard(0, 0, "Etc/UTC");
    let result = (|| -> Result<(), String> {
        let path = base.state().join("odiseus.db");
        match std::fs::metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if manual.is_some() {
                    return Err("no operations recorded; install a package first".into());
                }
                println!("No operations recorded.");
                return Ok(());
            }
            Err(e) => return Err(format!("cannot read state: {e}; run as root")),
            Ok(_) => {}
        }
        let run_lock = lock::acquire(&base.state().join("lock")).map_err(|e| e.to_string())?;
        let mut state = State::open(&path, &run_lock).map_err(|e| e.to_string())?;
        if let Some((id, enabled)) = manual {
            state.set_manual(id, enabled).map_err(|e| e.to_string())?;
            if enabled {
                println!("{id}: manual (will not be checked or applied)");
            } else {
                println!(
                    "{id}: manual off (the next install checks again; drift still needs consent)"
                );
            }
        } else {
            println!("Recorded operations (last known state; no live checks):");
            for (id, r) in state.operations().map_err(|e| e.to_string())? {
                println!("{id:<42} {}", status_label(&r));
            }
        }
        Ok(())
    })();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}

fn status_label(record: &OpRecord) -> String {
    match record.state {
        OpState::Manual => "! MANUAL".into(),
        OpState::Changed => "! CHANGED".into(),
        OpState::Failed => "! FAILED".into(),
        other => match record.last_error.as_deref() {
            // Version 1 kept done/applying on failure to retain ownership evidence.
            Some(e) if e.starts_with("Changed") => "! CHANGED".into(),
            Some(e) if e.starts_with("PlannedUpdate") => {
                format!("{} (planned update)", other.as_str())
            }
            Some(_) => format!("! FAILED ({})", other.as_str()),
            None => other.as_str().into(),
        },
    }
}

/// Creates the state folder (mode 700) if missing. Refuses a link or a file; never
/// changes an existing folder.
fn make_state_dir(dir: &Path) -> Result<(), String> {
    use std::os::unix::fs::DirBuilderExt;
    match std::fs::symlink_metadata(dir) {
        Ok(m) if m.file_type().is_symlink() || !m.is_dir() => {
            Err(format!("{} must be a real folder", dir.display()))
        }
        Ok(_) => Ok(()),
        Err(_) => {
            let err = |e: std::io::Error| format!("cannot create {}: {e}", dir.display());
            if let Some(parent) = dir.parent() {
                std::fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o755)
                    .create(parent)
                    .map_err(err)?;
            }
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(dir)
                .map_err(err)
        }
    }
}

/// How to open each app and log in (installer R11, R12). The password is printed once,
/// on a terminal only.
fn finish_message(pkg: &package::Package, secrets: &SecretStore) {
    // The IPv4 address used to reach the network: the one other devices see.
    let ip = odiseus::system::run(
        "ip",
        &["-4", "route", "get", "1.1.1.1"],
        None,
        std::time::Duration::from_secs(5),
    )
    .ok()
    .and_then(|o| {
        let words: Vec<String> = o.stdout.split_whitespace().map(str::to_owned).collect();
        words
            .iter()
            .position(|w| w == "src")
            .and_then(|i| words.get(i + 1).cloned())
    })
    .unwrap_or_else(|| "<this server>".into());
    println!("\nOpen the apps from any device on your network:");
    for (svc, port) in odiseus::compose::web_ports(pkg) {
        println!("  {svc:<12} http://{ip}:{port}");
    }
    println!("\nOne login opens all of them. User: admin");
    let marker = Layout::standard(0, 0, "Etc/UTC")
        .state()
        .join("password-shown");
    if std::io::stdout().is_terminal() && !marker.exists() {
        if let Ok(p) = secrets.get("admin.password") {
            println!("Password: {p}");
            println!(
                "This is shown only once. Keep it safe; `sudo odiseus password` shows it again."
            );
            let _ = std::fs::write(&marker, "");
        }
    } else {
        println!("Password: run `sudo odiseus password` on a terminal to see it.");
    }
    println!(
        "\nNote: these ports are open to your whole local network. Docker's published ports are not\nfiltered by UFW. Do not forward them on your router."
    );
}

fn confirm() -> bool {
    print!("Go ahead? [y/N] ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).is_ok()
        && matches!(
            line.trim().to_ascii_lowercase().as_str(),
            "y" | "yes" | "s" | "si" | "sí"
        )
}

fn timezone() -> String {
    std::fs::read_to_string("/etc/timezone")
        .map(|s| s.trim().to_owned())
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Etc/UTC".to_owned())
}

/// Shows the admin password, on a terminal only (installer R12).
fn password() -> ExitCode {
    let base = Layout::standard(0, 0, "Etc/UTC");
    let store = match SecretStore::open(&base.secrets(), 0) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}\nRun it as root.");
            return ExitCode::from(1);
        }
    };
    if !std::io::stdout().is_terminal() {
        eprintln!("The password is only shown on a terminal, not in a redirected output.");
        return ExitCode::from(1);
    }
    match store.get("admin.password") {
        Ok(p) => {
            println!("User: admin\nPassword: {p}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_status_manual_and_existing_install_flags() {
        assert_eq!(Command::parse(&["status"]), Ok(Command::Status));
        assert_eq!(
            Command::parse(&["manual", "host.compose_file", "on"]),
            Ok(Command::Manual("host.compose_file", true))
        );
        assert_eq!(
            Command::parse(&["manual", "host.compose_file", "off"]),
            Ok(Command::Manual("host.compose_file", false))
        );
        assert_eq!(
            Command::parse(&[
                "install",
                "packages/multimedia",
                "--yes",
                "--data-root",
                "/data"
            ]),
            Ok(Command::Install(
                "packages/multimedia",
                InstallArgs {
                    yes: true,
                    data_root: Some(PathBuf::from("/data")),
                }
            ))
        );
        assert!(InstallArgs::parse(&["-y"]).unwrap().yes);
    }

    #[test]
    fn rejects_incomplete_and_extra_arguments() {
        for args in [
            vec!["status", "extra"],
            vec!["manual"],
            vec!["manual", "host.compose_file"],
            vec!["manual", "host.compose_file", "yes"],
            vec!["manual", "host.compose_file", "on", "extra"],
            vec!["manual", "", "off"],
            vec!["install", "pkg", "--data-root"],
            vec!["install", "pkg", "--overwrite"],
        ] {
            assert!(Command::parse(&args).is_err(), "{args:?}");
        }
    }

    fn drift() -> Drift {
        Drift {
            operation: "host.compose_file",
            field: "compose.yaml".into(),
            current: "current fingerprint".into(),
            wanted: "wanted fingerprint".into(),
            overwrite_supported: true,
        }
    }

    #[test]
    fn yes_or_redirected_io_never_reads_drift_consent() {
        for yes in [false, true] {
            for input_terminal in [false, true] {
                for output_terminal in [false, true] {
                    let allowed = can_prompt_drift(yes, input_terminal, output_terminal);
                    assert_eq!(allowed, !yes && input_terminal && output_terminal);
                    if !allowed {
                        let mut input = &b"o\n"[..];
                        let mut output = Vec::new();
                        assert_eq!(
                            drift_choice(&drift(), allowed, &mut input, &mut output),
                            Choice::Stop
                        );
                        assert_eq!(input, b"o\n");
                        let output = String::from_utf8(output).unwrap();
                        assert!(output.contains("host.compose_file"));
                        assert!(output.contains("current fingerprint"));
                        assert!(output.contains("wanted fingerprint"));
                        assert!(!output.contains("[o]"));
                    }
                }
            }
        }
    }

    #[test]
    fn terminal_choices_and_eof_are_safe() {
        for (text, expected) in [
            ("k\n", Choice::Keep),
            ("O\n", Choice::Overwrite),
            ("s\n", Choice::Stop),
            ("\n", Choice::Stop),
            ("", Choice::Stop),
            ("yes\nk\n", Choice::Keep),
        ] {
            assert_eq!(
                drift_choice(&drift(), true, &mut text.as_bytes(), &mut Vec::new()),
                expected
            );
        }
        let mut d = drift();
        d.overwrite_supported = false;
        let mut output = Vec::new();
        assert_eq!(
            drift_choice(&d, true, &mut &b"o\nk\n"[..], &mut output),
            Choice::Keep
        );
        assert!(
            String::from_utf8(output)
                .unwrap()
                .contains("not supported yet, keep or stop")
        );
    }

    #[test]
    fn status_highlights_attention_states_without_printing_errors() {
        for (state, expected) in [
            (OpState::Changed, "! CHANGED"),
            (OpState::Manual, "! MANUAL"),
            (OpState::Failed, "! FAILED"),
        ] {
            let record = OpRecord {
                state,
                resource_id: None,
                fingerprint: None,
                last_error: Some("not for display".into()),
            };
            assert_eq!(status_label(&record), expected);
        }
        let mut record = OpRecord {
            state: OpState::Done,
            resource_id: None,
            fingerprint: None,
            last_error: None,
        };
        assert_eq!(status_label(&record), "done");
        record.last_error = Some("CannotCheck(\"offline\")".into());
        assert_eq!(status_label(&record), "! FAILED (done)");
        record.last_error = Some("Changed { field: old }".into());
        assert_eq!(status_label(&record), "! CHANGED");
    }
}
