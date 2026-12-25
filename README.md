# rs-mobile-skeleton

An experiment: one Rust core holding an app's state and logic, with a native SwiftUI shell for iOS and a native Jetpack
Compose shell for Android on top of it, bound with [UniFFI](https://mozilla.github.io/uniffi-rs/).

It is an example to structure a real app on, not something to publish. Its identifier is `com.example.skeleton`.

## Status

| Part                                 | State                 |
| ------------------------------------ | --------------------- |
| `app.toml`, read and validated       | Works, tested         |
| Core state machine                   | Works, tested         |
| Swift and Kotlin binding generation  | Works                 |
| Android shell                        | Not started           |
| iOS shell                            | Not started           |

## How it fits together

- **`app.toml`** is the one source for the name, identifier, version and build number. The core reads it at build time,
  and the platform projects derive their settings from it. Nothing in it is restated elsewhere.
- **`crates/core`** holds all state and logic and does no I/O. A shell sends it an event, draws the view model it gets
  back and performs the effects it asks for, then reports their results as further events. The example is a lock that
  opens on request and closes again on its own: closing later needs a timer, timers belong to the platform, so the
  core asks for one and waits to be told it fired.
- **`crates/app-config`** parses and validates `app.toml` for everything that needs it.
- **`crates/uniffi-bindgen`** generates the Swift and Kotlin bindings at the same UniFFI version the core is built with.

## Working on it

Every tool comes from the flake. With [nix-direnv](https://github.com/nix-community/nix-direnv), entering the directory
loads the shell; without it, the `just` recipes enter the shell themselves.

```sh
just                 # list the modules
just dev             # list the development recipes
just dev test        # run the core's tests; no device or emulator needed
just dev validate    # formatting, lint, clippy and tests
just dev bindings swift .tmp/bindings/swift
```

## Licence

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.
