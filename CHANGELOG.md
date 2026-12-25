# Changelog

Notable changes, newest first, following [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added

- `app.toml` as the one source for the app's name, identifier, version and build number, validated by `app-config`.
- The core: a state machine that takes events and returns effects, with its view state and tests.
- Swift and Kotlin binding generation through a `UniFFI` generator kept in the workspace.
- The flake, `nix-tools` formatting and linting, `just` recipes and CI for the checks, the tests and the bindings.
