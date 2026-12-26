//! Prints `app.toml` in the form a platform's build reads, or one value from it.

use std::{env, path::PathBuf, process::ExitCode};

use app_config::AppConfig;

const USAGE: &str = "usage: app-config [--file PATH] <properties | xcconfig | get SECTION.KEY>";

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();

    // Built by Nix, this program outlives the workspace it was compiled in, so it is told where the file is.
    let (path, arguments) = match arguments.as_slice() {
        ["--file", path, rest @ ..] => (PathBuf::from(path), rest),
        rest => (AppConfig::workspace_path(), rest),
    };

    let config = match AppConfig::load(&path) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };

    match arguments {
        ["properties"] => print!("{}", config.to_properties()),
        ["xcconfig"] => print!("{}", config.to_xcconfig()),
        ["get", key] => {
            let Some(value) = config.get(key) else {
                eprintln!("app.toml has no `{key}`");
                return ExitCode::FAILURE;
            };
            println!("{value}");
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    }
    ExitCode::SUCCESS
}
