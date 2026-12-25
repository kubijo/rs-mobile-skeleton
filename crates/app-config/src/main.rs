//! Prints `app.toml` in the form a platform's build reads.

use std::{env, process::ExitCode};

use app_config::AppConfig;

fn main() -> ExitCode {
    let format = env::args().nth(1);
    let render = match format.as_deref() {
        Some("properties") => AppConfig::to_properties,
        Some("xcconfig") => AppConfig::to_xcconfig,
        _ => {
            eprintln!("usage: app-config <properties|xcconfig>");
            return ExitCode::from(2);
        }
    };

    match AppConfig::load(&AppConfig::workspace_path()) {
        Ok(config) => {
            print!("{}", render(&config));
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
