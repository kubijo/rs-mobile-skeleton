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
- The example, a focus timer with a history of finished sessions. One that ends while the app is closed still counts.
- A menu on the app's icon that opens any screen, and links that do the same.
- On Android, a countdown among the notifications, and a notification when a session ends, even while the app is closed.
- On Android, a widget and a quick settings tile that start and stop a session without opening the app.
- On iOS, an App Group for what the app keeps, and a first widget that reads from it.
- A flake that provides every tool but Xcode, and builds the core and the bindings in its sandbox.
- Recipes to build, lint, run and view the app on a named device, emulator or simulator, and on a plugged-in iPhone.
- Desktop tests that draw every screen at five sizes, and one recorded walk through the app for both platforms, which CI
  posts to the pull request.
- Kotlin language server support for editors.
