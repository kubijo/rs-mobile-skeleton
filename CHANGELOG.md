# Changelog

Notable changes, newest first, following [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added

- One Rust core with the app's state and logic, and its Kotlin bindings for Android, iOS and the desktop.
- One Compose Multiplatform view for every platform. It is laid out by its width, from a small phone to a television,
  and rings whatever has the focus.
- `app.toml`, the one source for the app's name, identifier, version, icon and platform levels.
- Settings, kept as versioned text only the core reads. The first is the appearance: auto, light or dark.
- `Colour`, the app's own colour type in OKLCH, and `Theme`, every colour by its purpose, mixed from one small `Swatch`.
- The wireless lab: Bluetooth, NFC and ultra-wideband exchanges between a phone and a reader. A terminal harness plays
  the reader through a Flipper Zero, a Linux machine's Bluetooth adapter or an Arduino Stella. With the Stella it can
  record the signal strength on both sides, and the distance, to a file.
- A flake that provides every tool but Xcode, and builds the core, the bindings and both bridges in its sandbox.
- Recipes to build, lint, run and view the app on a named device, emulator or simulator, and on a plugged-in iPhone.
- Desktop tests that draw every screen at five sizes, and one recorded walk through the app for both platforms, which CI
  posts to the pull request.
- Kotlin language server support for editors.
