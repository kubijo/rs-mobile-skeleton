# rs-mobile-skeleton

An experiment: one Rust core holding an app's state and logic, with a native SwiftUI shell for iOS and a native Jetpack
Compose shell for Android on top of it, bound with [UniFFI](https://mozilla.github.io/uniffi-rs/).

It is an example to structure a real app on, not something to publish. Its identifier is `com.example.skeleton`.

## Status

| Part                                | State                                         |
| ----------------------------------- | --------------------------------------------- |
| `app.toml`, read and validated      | Works, tested                                 |
| Core state machine                  | Works, tested                                 |
| Swift and Kotlin binding generation | Works                                         |
| Android shell                       | Builds in CI; never run on a device           |
| iOS shell                           | Builds in CI for the simulator; never run     |
| Signed iOS build                    | Settings in place, never tried                |
| Shared app icon                     | Not started; both apps use the system default |

## How it fits together

- **`app.toml`** is the one source for the name, identifier, version, build number and platform levels. The core reads
  it at build time, the flake installs the Android SDK it names, and the platform projects derive their settings from
  it. Nothing in it is restated elsewhere.
- **`crates/core`** holds all state and logic and does no I/O. A shell sends it an event, draws the view state it gets
  back and performs the effects it asks for, then reports their results as further events. The example is a lock that
  opens on request and closes again on its own: closing later needs a timer, timers belong to the platform, so the core
  asks for one and waits to be told it fired.
- **`crates/app-config`** parses and validates `app.toml`, and prints it in the form each platform's build reads.
- **`crates/uniffi-bindgen`** generates the Swift and Kotlin bindings at the same UniFFI version the core is built with.
- **`android/`** is a Gradle project. Gradle itself builds the Rust core for each Android CPU and generates the Kotlin
  bindings, so one command builds everything.
- **`ios/`** holds `project.yml` and the Swift sources. [XcodeGen](https://github.com/yonaskolb/XcodeGen) generates the
  Xcode project from them, and it is never committed. A setting changed in Xcode's own UI is lost at the next
  generation, so it belongs in `project.yml`.

## Working on it

Every tool comes from the flake, with one exception: Xcode, which only Apple provides. With
[nix-direnv](https://github.com/nix-community/nix-direnv), entering the directory loads the shell; without it, the
`just` recipes enter the shell themselves.

```sh
# List every recipe.
just

# Run the core's tests; no device or emulator needed.
just dev test

# Formatting, lint, clippy and tests.
just dev validate

# Build the Android debug app.
just android build

# On macOS: generate the Xcode project, then build for the simulator.
just ios project
just ios build
```

To sign an iOS build for a device, set `development_team` in `app.toml` to an Apple developer team ID.

## Licence

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.
