//! Command line entry point.

use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage:
  odiseus --version
  odiseus package check <dir>";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        [] | ["--version"] | ["-V"] => {
            println!("{}", odiseus::version_line());
            ExitCode::SUCCESS
        }
        ["package", "check", dir] => package_check(Path::new(dir)),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn package_check(dir: &Path) -> ExitCode {
    let file = dir.join("package.toml");
    let text = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{}: error: cannot read: {e}", file.display());
            return ExitCode::from(1);
        }
    };
    match odiseus::package::check(&text) {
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
