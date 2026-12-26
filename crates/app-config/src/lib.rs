//! Reads `app.toml`, the one source for what the platforms share.
//!
//! The core's build script and the generators for the platform projects all go through this crate,
//! so a value is validated once and means the same thing everywhere.

use std::{
    fmt::{self, Write as _},
    fs, io,
    path::{Path, PathBuf},
};

use serde::Deserialize;

/// The oldest Android the generated Kotlin bindings run on: they use `java.time`, new in API 26.
pub const MIN_ANDROID_SDK: u32 = 26;

/// The whole of `app.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppConfig {
    pub app: App,
    pub android: Android,
    pub ios: Ios,
    pub icon: Icon,
}

/// The app icon. Each platform's build renders it at the sizes it needs.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Icon {
    /// The SVG to render, as a path from the repository root. Square, and opaque edge to edge:
    /// each platform cuts its own shape out of it.
    pub source: String,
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

/// The Android levels. The flake installs exactly this SDK, and Gradle builds against it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Android {
    /// The oldest Android the app installs on.
    pub min_sdk: u32,
    /// The Android whose behaviour the app is written for.
    pub target_sdk: u32,
    /// The Android whose APIs the app is compiled against.
    pub compile_sdk: u32,
    /// The minor release of that Android, for the SDKs Google publishes between two numbers.
    pub compile_sdk_minor: u32,
    /// The SDK build tools, as `major.minor.patch`.
    pub build_tools: String,
}

/// The iOS levels and signing identity.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ios {
    /// The oldest iOS the app installs on, as `major.minor`.
    pub deployment_target: String,
    /// The Apple developer team that signs device builds. Empty builds unsigned, for the simulator.
    pub development_team: String,
    /// Whether to sign in the card emulation entitlement, which Apple grants on application.
    pub card_emulation: bool,
    /// The Xcode the app is built with, as `major` or `major.minor`.
    pub xcode: String,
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
        config.android.validate()?;
        config.ios.validate()?;
        config.icon.validate()?;
        Ok(config)
    }

    /// Every value under its `section.key` name, in the file's order.
    #[must_use]
    pub fn entries(&self) -> Vec<(&'static str, String)> {
        vec![
            ("app.name", self.app.name.clone()),
            ("app.id", self.app.id.clone()),
            ("app.version", self.app.version.clone()),
            ("app.build", self.app.build.to_string()),
            ("android.min_sdk", self.android.min_sdk.to_string()),
            ("android.target_sdk", self.android.target_sdk.to_string()),
            ("android.compile_sdk", self.android.compile_sdk.to_string()),
            (
                "android.compile_sdk_minor",
                self.android.compile_sdk_minor.to_string(),
            ),
            ("android.build_tools", self.android.build_tools.clone()),
            ("ios.deployment_target", self.ios.deployment_target.clone()),
            ("ios.development_team", self.ios.development_team.clone()),
            ("ios.card_emulation", self.ios.card_emulation.to_string()),
            ("ios.xcode", self.ios.xcode.clone()),
            ("icon.source", self.icon.source.clone()),
        ]
    }

    /// The value under one `section.key` name.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<String> {
        self.entries()
            .into_iter()
            .find_map(|(name, value)| (name == key).then_some(value))
    }

    /// `section.key=value` lines, which Gradle reads.
    #[must_use]
    pub fn to_properties(&self) -> String {
        let mut out = String::new();
        for (key, value) in self.entries() {
            // Writing to a `String` cannot fail.
            let _ = writeln!(out, "{key}={value}");
        }
        out
    }

    /// `SECTION_KEY = value` lines, an Xcode build configuration file.
    #[must_use]
    pub fn to_xcconfig(&self) -> String {
        let mut out = String::from("// Generated from app.toml. Do not edit.\n");
        for (key, value) in self.entries() {
            let setting = key.replace('.', "_").to_ascii_uppercase();
            let _ = writeln!(out, "{setting} = {value}");
        }
        out
    }
}

impl App {
    fn validate(&self) -> Result<(), Error> {
        if !is_single_line(&self.name) {
            return Err(invalid("app.name", "must be one non-empty line"));
        }
        if !is_identifier(&self.id) {
            return Err(invalid(
                "app.id",
                "must be at least two dot-separated segments of lowercase letters and digits, \
                 each starting with a letter: the form both iOS and Android accept",
            ));
        }
        if !is_dotted_numbers(&self.version, 3) {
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

impl Android {
    fn validate(&self) -> Result<(), Error> {
        if self.min_sdk < MIN_ANDROID_SDK {
            return Err(invalid(
                "android.min_sdk",
                "must be at least 26: the generated Kotlin bindings use java.time",
            ));
        }
        if self.target_sdk < self.min_sdk {
            return Err(invalid(
                "android.target_sdk",
                "must not be below android.min_sdk",
            ));
        }
        if self.compile_sdk < self.target_sdk {
            return Err(invalid(
                "android.compile_sdk",
                "must not be below android.target_sdk",
            ));
        }
        if !is_dotted_numbers(&self.build_tools, 3) {
            return Err(invalid(
                "android.build_tools",
                "must be three dot-separated numbers",
            ));
        }
        Ok(())
    }
}

impl Icon {
    fn validate(&self) -> Result<(), Error> {
        let path = Path::new(&self.source);
        let inside = path.is_relative()
            && path
                .components()
                .all(|part| matches!(part, std::path::Component::Normal(_)));
        if !inside || !is_single_line(&self.source) {
            return Err(invalid(
                "icon.source",
                "must be a path inside the repository, from its root",
            ));
        }
        if path.extension().is_none_or(|extension| extension != "svg") {
            return Err(invalid("icon.source", "must be an SVG file"));
        }
        Ok(())
    }
}

impl Ios {
    fn validate(&self) -> Result<(), Error> {
        if !is_dotted_numbers(&self.deployment_target, 2) {
            return Err(invalid(
                "ios.deployment_target",
                "must be two dot-separated numbers",
            ));
        }
        let team = &self.development_team;
        if !team.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(invalid(
                "ios.development_team",
                "must be a team ID of letters and digits, or empty",
            ));
        }
        if !is_dotted_numbers(&self.xcode, 1) && !is_dotted_numbers(&self.xcode, 2) {
            return Err(invalid(
                "ios.xcode",
                "must be a version as `major` or `major.minor`",
            ));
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

/// Both generated formats are line-based, so a value spanning lines would corrupt them.
fn is_single_line(text: &str) -> bool {
    !text.trim().is_empty() && !text.contains(['\n', '\r'])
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

fn is_dotted_numbers(text: &str, count: usize) -> bool {
    let mut parts = 0;
    for part in text.split('.') {
        if part.is_empty() || !part.chars().all(|c| c.is_ascii_digit()) {
            return false;
        }
        parts += 1;
    }
    parts == count
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = r#"
[app]
name = "Skeleton"
id = "com.example.skeleton"
version = "1.2.3"
build = 7

[android]
min_sdk = 26
target_sdk = 36
compile_sdk = 36
compile_sdk_minor = 0
build_tools = "36.0.0"

[ios]
deployment_target = "17.0"
development_team = ""
card_emulation = false
xcode = "26"

[icon]
source = "assets/icon.svg"
"#;

    /// The valid file with one line replaced.
    fn with(from: &str, to: &str) -> Result<AppConfig, Error> {
        assert!(VALID.contains(from), "{from} is not in the valid file");
        AppConfig::parse(&VALID.replace(from, to))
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
        let config = AppConfig::parse(VALID).expect("valid");
        assert_eq!(config.app.id, "com.example.skeleton");
        assert_eq!(config.app.build, 7);
        assert_eq!(config.android.compile_sdk, 36);
        assert_eq!(config.ios.deployment_target, "17.0");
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
            let result = with(r#"id = "com.example.skeleton""#, &format!("id = {id:?}"));
            assert_eq!(rejected_field(result), "app.id", "{id}");
        }
    }

    #[test]
    fn a_version_is_three_numbers() {
        for version in ["1.0", "1.0.0.0", "1.0.x", "1..0", ""] {
            let result = with(r#"version = "1.2.3""#, &format!("version = {version:?}"));
            assert_eq!(rejected_field(result), "app.version", "{version}");
        }
    }

    #[test]
    fn a_name_and_a_build_number_are_required() {
        let result = with(r#"name = "Skeleton""#, r#"name = "  ""#);
        assert_eq!(rejected_field(result), "app.name");
        let result = with(r#"name = "Skeleton""#, r#"name = "two\nlines""#);
        assert_eq!(rejected_field(result), "app.name");
        assert_eq!(rejected_field(with("build = 7", "build = 0")), "app.build");
    }

    #[test]
    fn the_android_levels_must_be_ordered_and_new_enough() {
        let result = with("min_sdk = 26", "min_sdk = 24");
        assert_eq!(rejected_field(result), "android.min_sdk");
        let result = with("target_sdk = 36", "target_sdk = 25");
        assert_eq!(rejected_field(result), "android.target_sdk");
        let result = with("compile_sdk = 36", "compile_sdk = 35");
        assert_eq!(rejected_field(result), "android.compile_sdk");
        let result = with(r#"build_tools = "36.0.0""#, r#"build_tools = "36""#);
        assert_eq!(rejected_field(result), "android.build_tools");
    }

    #[test]
    fn the_ios_values_must_be_well_formed() {
        let result = with(
            r#"deployment_target = "17.0""#,
            r#"deployment_target = "17""#,
        );
        assert_eq!(rejected_field(result), "ios.deployment_target");
        let result = with(r#"development_team = """#, r#"development_team = "AB-12""#);
        assert_eq!(rejected_field(result), "ios.development_team");
        let result = with(r#"xcode = "26""#, r#"xcode = "26.6.1""#);
        assert_eq!(rejected_field(result), "ios.xcode");
        assert!(with(r#"xcode = "26""#, r#"xcode = "26.6""#).is_ok());
    }

    #[test]
    fn an_unknown_key_is_an_error_rather_than_ignored() {
        let result = with("build = 7", "build = 7\nnmae = \"typo\"");
        assert!(matches!(result, Err(Error::Parse(_))), "{result:?}");
    }

    #[test]
    fn properties_are_one_dotted_key_per_line() {
        let properties = AppConfig::parse(VALID).expect("valid").to_properties();
        assert!(
            properties.starts_with("app.name=Skeleton\napp.id=com.example.skeleton\n"),
            "{properties}"
        );
        assert!(
            properties.contains("\nandroid.build_tools=36.0.0\n"),
            "{properties}"
        );
        assert_eq!(properties.lines().count(), 14);
    }

    #[test]
    fn an_xcconfig_names_settings_in_upper_case() {
        let xcconfig = AppConfig::parse(VALID).expect("valid").to_xcconfig();
        assert!(
            xcconfig.contains("\nAPP_ID = com.example.skeleton\n"),
            "{xcconfig}"
        );
        assert!(
            xcconfig.contains("\nIOS_DEPLOYMENT_TARGET = 17.0\n"),
            "{xcconfig}"
        );
        assert!(
            xcconfig.contains("\nIOS_DEVELOPMENT_TEAM = \n"),
            "{xcconfig}"
        );
    }

    #[test]
    fn one_value_can_be_asked_for_by_name() {
        let config = AppConfig::parse(VALID).expect("valid");
        assert_eq!(
            config.get("app.id").as_deref(),
            Some("com.example.skeleton")
        );
        assert_eq!(
            config.get("icon.source").as_deref(),
            Some("assets/icon.svg")
        );
        assert_eq!(config.get("app.nope"), None);
    }

    #[test]
    fn the_icon_must_be_an_svg_inside_the_repository() {
        for source in ["/etc/icon.svg", "../icon.svg", "assets/../../icon.svg", ""] {
            let result = with(
                r#"source = "assets/icon.svg""#,
                &format!("source = {source:?}"),
            );
            assert_eq!(rejected_field(result), "icon.source", "{source}");
        }
        let result = with(
            r#"source = "assets/icon.svg""#,
            r#"source = "assets/icon.png""#,
        );
        assert_eq!(rejected_field(result), "icon.source");
    }
}
