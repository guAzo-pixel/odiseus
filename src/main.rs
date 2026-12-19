//! Command line entry point.

use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use odiseus::compose::Layout;
use odiseus::engine::{self, Outcome, Runner, Timing};
use odiseus::server::{self, ServerRunner};
use odiseus::{lock, package, plan, preflight, secrets::SecretStore, state::State};

const USAGE: &str = "usage:
  odiseus --version
  odiseus package check <dir>
  odiseus install <package-dir> [--yes] [--data-root <path>]
  odiseus password";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        [] | ["--version"] | ["-V"] => {
            println!("{}", odiseus::version_line());
            ExitCode::SUCCESS
        }
        ["package", "check", dir] => package_check(Path::new(dir)),
        ["install", dir, rest @ ..] => match InstallArgs::parse(rest) {
            Ok(a) => install(Path::new(dir), a),
            Err(e) => {
                eprintln!("{e}\n{USAGE}");
                ExitCode::from(2)
            }
        },
        ["password"] => password(),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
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

#[derive(Default)]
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
    match engine::run(&ops, runner, &mut state, Timing::default(), &redact) {
        Ok(Outcome::Completed) => {
            println!("Done: all {total} steps are in place.");
            finish_message(&pkg, &secrets);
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
