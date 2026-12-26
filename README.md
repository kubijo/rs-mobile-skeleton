# rs-mobile-skeleton

An experiment: one Rust core holding an app's state and logic, with a native SwiftUI shell for iOS and a native Jetpack
Compose shell for Android on top of it, bound with [UniFFI](https://mozilla.github.io/uniffi-rs/).

It is an example to structure a real app on, not something to publish. Its identifier is `com.example.skeleton`.

## Status

| Part                                | State                                        |
| ----------------------------------- | -------------------------------------------- |
| `app.toml`, read and validated      | Works, tested                                |
| Core state machine                  | Works, tested                                |
| Swift and Kotlin binding generation | Works                                        |
| Android shell                       | Builds in CI; walked on an emulator there    |
| iOS shell                           | Builds in CI; started on a simulator there   |
| Recorded UI walk, Android           | Passes in CI and uploads a video             |
| Recorded UI walk, iOS               | Starts the app in CI; not yet seen to finish |
| Either app on a real device         | Never tried                                  |
| Signed iOS build                    | Settings in place, never tried               |
| Shared app icon                     | Built into both apps; never looked at        |
| Wireless lab: protocol and harness  | Tested; the harness runs against a simulator |
| Wireless lab: radios on any device  | Compiles; never run                          |

The app also carries a [wireless lab](docs/wireless-lab.md): a screen for trying Bluetooth and NFC exchanges with a door
reader on real phones, with a terminal harness and a Flipper Zero app that play the reader.

## How it fits together

- **`app.toml`** is the one source for the name, identifier, version, build number and platform levels. The core reads
  it at build time, the flake installs the Android SDK it names, and the platform projects derive their settings from
  it. Nothing in it is restated elsewhere.
- **`crates/core`** holds all state and logic and does no I/O. A shell sends it an event, draws the view state it gets
  back and performs the effects it asks for, then reports their results as further events. The example is a lock that
  opens on request and closes again on its own: closing later needs a timer, timers belong to the platform, so the core
  asks for one and waits to be told it fired.
- **The bar of tabs** is the example of shared looks. Each shell builds it from its own views (Compose's rows, SwiftUI's
  stacks), and takes from the core which tabs there are, which is selected, and one set of measurements and colours. Its
  glyphs are drawn once, in `assets/tabs`, and rendered for each platform by the flake. Only the typeface differs: each
  platform sets the titles in its own.
- **`crates/app-config`** parses and validates `app.toml`, and prints it in the form each platform's build reads.
- **`crates/uniffi-bindgen`** generates the Swift and Kotlin bindings at the same UniFFI version the core is built with.
- **The flake** builds the Rust core for each platform and generates its bindings, as Nix derivations made with
  [crane](https://crane.dev): `android-inputs` and `ios-inputs`. A change to the core recompiles the core; its
  dependencies are a derivation of their own and stay cached.
- **`android/`** is a Gradle project around that core. `just android build` has Nix build the core, then runs Gradle.
- **`ios/`** holds `project.yml` and the Swift sources. [XcodeGen](https://github.com/yonaskolb/XcodeGen) generates the
  Xcode project from them, and it is never committed. A setting changed in Xcode's own UI is lost at the next
  generation, so it belongs in `project.yml`.

## Working on it

Every tool comes from the flake, except what Apple keeps to itself: see
[What Nix pins](#what-nix-pins-and-what-it-cannot). With [nix-direnv](https://github.com/nix-community/nix-direnv),
entering the directory loads the shell; without it, the `just` recipes enter the shell themselves.

```sh
# List every recipe.
just

# Run the core's tests; no device or emulator needed.
just dev test

# Formatting, lint, clippy and tests.
just dev validate

# Build the Android debug app; `run` also installs and starts it on a connected device or emulator.
just android build
just android run

# On macOS: build for the simulator; `run` also installs and starts it on one.
just ios build
just ios run

# On macOS: sign the app and put it on the iPhone plugged in. It stops at each thing in the way
# (no signing team, no paired phone, Developer Mode off) and says what to do about it.
just ios device

# Start the app on a headless emulator or simulator, walk it through `ui/flow.yaml`,
# and leave a video (`recording.mp4`) and a screenshot of each screen in `.tmp/ui/<platform>/`.
just android ui
just ios ui
```

To sign an iOS build for a device, set `development_team` in `app.toml` to an Apple developer team ID.

After changing a library or plugin version in `android/gradle/libs.versions.toml`, run `just android lock`. Until then
the build fails, because the new version is not in the repository Nix built.

## What Nix pins, and what it cannot

Pinned by `flake.lock`, `rust-toolchain.toml`, `Cargo.lock` and `android/gradle.lock`, and fetched by hash:

- every command-line tool, including Gradle, the JDK, XcodeGen, Maestro and the formatters and linters;
- the Rust toolchain and its phone targets;
- the Android SDK, NDK, build tools, emulator and system image;
- every Gradle plugin and library. Gradle runs offline against a repository Nix builds from `android/gradle.lock`, so it
  cannot fetch anything the lock does not name;
- every crate the shipped core is built from. Nix fetches them from `Cargo.lock` and builds the core in its sandbox, for
  Android and for iOS alike: the iOS static libraries need nothing of Apple's and build on Linux too;
- on x86_64 Linux, the Flipper firmware's SDK and cross-compiler the wireless lab's bridge app is built with.

Best effort, because Apple distributes none of it in a form Nix may fetch:

| Not pinned                           | What stands in for a pin                                              |
| ------------------------------------ | --------------------------------------------------------------------- |
| Xcode: compiler, linker, `simctl`    | `ios.xcode` in `app.toml`; the build stops on another version         |
| The iOS SDK and Swift standard lib   | Come with that Xcode, so held to its `major` or `major.minor` only    |
| Simulator runtimes and device models | None. `scripts/ios-simulator.sh` boots the newest iPhone the host has |
| Signing identities and profiles      | None. They live in the keychain; `app.toml` holds only the team ID    |
| macOS itself                         | None                                                                  |

Two iOS builds from the same commit are therefore only as alike as the two Macs' Xcode installs. The Xcode tools run
with the Nix shell's environment stripped (`env -i`), so nothing from Nix leaks into them, and nothing of theirs is
described by Nix.

Clippy, the tests, the bindings, the icons and the reading of `app.toml` are derivations too; the `just` recipes only
ask Nix for them. The one command that calls Cargo directly is `just dev upgrade-cargo`, which rewrites `Cargo.lock`.

One gap is not Apple's doing: Gradle runs in the dev shell rather than in the Nix sandbox. Everything it reads is pinned
and it is offline, but nothing stops it reading the host.

## Licence

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.
