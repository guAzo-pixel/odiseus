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
  odiseus install <package-dir> [--yes] [--data-root <path>] [--stage start]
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
    /// Development: stop after the containers are started (installer PR A).
    stage_start: bool,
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
                "--stage" => match it.next() {
                    Some(&"start") => a.stage_start = true,
                    _ => return Err("--stage takes: start".into()),
                },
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
    let facts = preflight::gather(&base.data_root, given, recorded);
    // Ports already used by Odiseus's own Caddy are not a conflict.
    let ports: Vec<u16> = pkg
        .services
        .iter()
        .filter_map(|s| s.web_port)
        .filter(|p| {
            facts
                .ports_in_use
                .get(p)
                .is_none_or(|prog| prog != "docker-proxy" || recorded.is_none())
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
    if let Err(e) = std::fs::create_dir_all(base.state()).and_then(|()| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(base.state(), std::fs::Permissions::from_mode(0o700))
    }) {
        eprintln!("cannot create {}: {e}", base.state().display());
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

    let mut ops = plan::plan(&pkg);
    if args.stage_start {
        ops.retain(|o| {
            o.id.starts_with("host.")
                || [".folders", ".env", ".start"]
                    .iter()
                    .any(|s| o.id.ends_with(s))
                || (o.id.ends_with(".ready") && o.id != "jellyfin.ready")
                || o.id == "qbittorrent.config"
        });
    }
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
