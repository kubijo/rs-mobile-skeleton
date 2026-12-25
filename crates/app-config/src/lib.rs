//! Reads `app.toml`, the one source for what the platforms share.
//!
//! The core's build script and the generators for the platform projects all go through this crate,
//! so a value is validated once and means the same thing everywhere.

use std::{
    fmt, fs, io,
    path::{Path, PathBuf},
};

use serde::Deserialize;

/// The whole of `app.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppConfig {
    pub app: App,
}

/// What identifies the app on every platform.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct App {
    /// Shown under the icon and in the app's own UI.
    pub name: String,
    /// The iOS bundle identifier and the Android application ID.
    pub id: String,
    /// The version users see, as `major.minor.patch`.
    pub version: String,
    /// Counts up with every build handed to a device or a store.
    pub build: u32,
}

/// Why `app.toml` could not be used.
#[derive(Debug)]
pub enum Error {
    Read { path: PathBuf, source: io::Error },
    Parse(toml::de::Error),
    Invalid { field: &'static str, reason: String },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { path, source } => write!(f, "cannot read {}: {source}", path.display()),
            Self::Parse(source) => write!(f, "app.toml is not valid: {source}"),
            Self::Invalid { field, reason } => write!(f, "app.toml: `{field}` {reason}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Read { source, .. } => Some(source),
            Self::Parse(source) => Some(source),
            Self::Invalid { .. } => None,
        }
    }
}

impl AppConfig {
    /// Where `app.toml` sits, found from this crate's own place in the workspace.
    #[must_use]
    pub fn workspace_path() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app.toml")
    }

    /// Reads and validates the file at `path`.
    ///
    /// # Errors
    ///
    /// When the file cannot be read, is not the expected TOML, or holds a value no platform would accept.
    pub fn load(path: &Path) -> Result<Self, Error> {
        let text = fs::read_to_string(path).map_err(|source| Error::Read {
            path: path.to_owned(),
            source,
        })?;
        Self::parse(&text)
    }

    /// Parses and validates `text`.
    ///
    /// # Errors
    ///
    /// When it is not the expected TOML, or holds a value no platform would accept.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let config: Self = toml::from_str(text).map_err(Error::Parse)?;
        config.app.validate()?;
        Ok(config)
    }
}

impl App {
    fn validate(&self) -> Result<(), Error> {
        if self.name.trim().is_empty() {
            return Err(invalid("app.name", "must not be empty"));
        }
        if !is_identifier(&self.id) {
            return Err(invalid(
                "app.id",
                "must be at least two dot-separated segments of lowercase letters and digits, \
                 each starting with a letter: the form both iOS and Android accept",
            ));
        }
        if !is_version(&self.version) {
            return Err(invalid(
                "app.version",
                "must be three dot-separated numbers",
            ));
        }
        if self.build == 0 {
            return Err(invalid("app.build", "must be at least 1"));
        }
        Ok(())
    }
}

fn invalid(field: &'static str, reason: &str) -> Error {
    Error::Invalid {
        field,
        reason: reason.to_owned(),
    }
}

/// An Android application ID allows underscores and an iOS bundle identifier allows hyphens;
/// neither allows the other's, so only what both accept passes.
fn is_identifier(id: &str) -> bool {
    let mut segments = 0;
    for segment in id.split('.') {
        let mut chars = segment.chars();
        if !chars.next().is_some_and(|first| first.is_ascii_lowercase()) {
            return false;
        }
        if !chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()) {
            return false;
        }
        segments += 1;
    }
    segments >= 2
}

fn is_version(version: &str) -> bool {
    let mut parts = 0;
    for part in version.split('.') {
        if part.is_empty() || !part.chars().all(|c| c.is_ascii_digit()) {
            return false;
        }
        parts += 1;
    }
    parts == 3
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(name: &str, id: &str, version: &str, build: u32) -> Result<AppConfig, Error> {
        AppConfig::parse(&format!(
            "[app]\nname = {name:?}\nid = {id:?}\nversion = {version:?}\nbuild = {build}\n"
        ))
    }

    fn rejected_field(result: Result<AppConfig, Error>) -> &'static str {
        match result {
            Err(Error::Invalid { field, .. }) => field,
            other => panic!("expected a rejected field, got {other:?}"),
        }
    }

    #[test]
    fn the_repository_file_is_valid() {
        AppConfig::load(&AppConfig::workspace_path()).expect("app.toml loads");
    }

    #[test]
    fn a_complete_file_parses() {
        let config = with("Skeleton", "com.example.skeleton", "1.2.3", 7).expect("valid");
        assert_eq!(config.app.id, "com.example.skeleton");
        assert_eq!(config.app.build, 7);
    }

    #[test]
    fn an_identifier_must_suit_both_platforms() {
        for id in [
            "skeleton",
            "com.Example.app",
            "com.my-app.x",
            "com.my_app.x",
            "com.1app.x",
            "com..x",
        ] {
            assert_eq!(rejected_field(with("S", id, "1.0.0", 1)), "app.id", "{id}");
        }
    }

    #[test]
    fn a_version_is_three_numbers() {
        for version in ["1.0", "1.0.0.0", "1.0.x", "1..0", ""] {
            assert_eq!(
                rejected_field(with("S", "com.example.s", version, 1)),
                "app.version",
                "{version}"
            );
        }
    }

    #[test]
    fn a_name_and_a_build_number_are_required() {
        assert_eq!(
            rejected_field(with("  ", "com.example.s", "1.0.0", 1)),
            "app.name"
        );
        assert_eq!(
            rejected_field(with("S", "com.example.s", "1.0.0", 0)),
            "app.build"
        );
    }

    #[test]
    fn an_unknown_key_is_an_error_rather_than_ignored() {
        let result = AppConfig::parse(
            "[app]\nname = \"S\"\nid = \"a.b\"\nversion = \"1.0.0\"\nbuild = 1\nnmae = \"typo\"\n",
        );
        assert!(matches!(result, Err(Error::Parse(_))), "{result:?}");
    }
}
