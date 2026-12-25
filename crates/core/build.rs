//! Turns `app.toml` into constants, so the core names the app the way the platforms do.

use std::{env, error::Error, fs, path::PathBuf};

use app_config::AppConfig;

fn main() -> Result<(), Box<dyn Error>> {
    let path = AppConfig::workspace_path();
    println!("cargo::rerun-if-changed={}", path.display());

    let app = AppConfig::load(&path)?.app;
    let source = format!(
        "pub const NAME: &str = {:?};\npub const ID: &str = {:?};\npub const VERSION: &str = {:?};\npub const BUILD: u32 = {};\n",
        app.name, app.id, app.version, app.build,
    );

    let out = PathBuf::from(env::var("OUT_DIR")?).join("app.rs");
    fs::write(out, source)?;
    Ok(())
}
