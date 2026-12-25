//! Prints `app.toml` in the form a platform's build reads, or one value from it.

use std::{env, process::ExitCode};

use app_config::AppConfig;

const USAGE: &str = "usage: app-config <properties | xcconfig | get SECTION.KEY>";

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();

    let config = match AppConfig::load(&AppConfig::workspace_path()) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };

    match arguments.as_slice() {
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
