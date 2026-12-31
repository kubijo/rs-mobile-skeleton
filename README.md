# rs-mobile-skeleton

A template for mobile apps: one Rust core with the state and logic, and one view written once in Kotlin with
[Compose Multiplatform](https://www.jetbrains.com/compose-multiplatform/), shown by Android and iOS. Each platform adds
only what cannot be shared, its radios and sensors.

Its larger example is a [wireless lab](docs/wireless-lab.md), for trying Bluetooth, NFC and ultra-wideband between a
phone and a door reader.

CI builds both apps, walks each on an emulator or a simulator, and draws every screen on the desktop. The Android app
has also run on a television, a tablet and a phone, and the iOS app on an iPad, but not on an iPhone. The lab's
Bluetooth works on the phone and both tablets, and its NFC on the phone. Its ultra-wideband has never been tried.

## How it fits together

- **`app.toml`** names the app, its version and its platform levels. The core, the flake and both platforms read it.
- **`crates/core`** does no I/O. Whoever shows it sends it events, draws the state it returns, performs the effects it
  asks for and reports their results as events. The example is a lock that closes again on its own: that needs a timer,
  so the core asks for one and waits to be told it fired.
  - **Settings** are typed and versioned here. A platform's `SettingsStore` only keeps their text.
  - **Colours** start in `Swatch`, the only place that writes one as a number. `Theme` names each by its purpose, in
    light and in dark, and the view takes them from `LocalTheme`.
- **`apps/ui`** is every screen, for Android, iOS and the desktop JVM. `LabPlatform` is the one interface a platform
  implements. The layout goes by the view's width alone (`AppLayout.kt`), and every control shows the focus
  (`Focus.kt`), so a television and its remote control work too.
- **`apps/android`** and **`apps/ios`** show that view and implement `LabPlatform`. The iOS half is in Swift, because
  Apple's card emulation has no form Kotlin can call. Its Xcode project is generated from `apps/ios/project.yml`, and a
  setting changed in Xcode is lost.
- **`firmware/`** is what the lab's boards run.
- **`flake.nix`** wires together `infra/nix/`, one file per concern. It builds the core for each platform with
  [crane](https://crane.dev) and its Kotlin bindings with [OxiKT](https://oxikt.dev), and hands Gradle and Xcode the
  results.
- **`infra/`** also has the `just` recipes, the scripts they run, and the walk through the app that CI records.

## Working on it

Every tool but Xcode comes from the flake. With [nix-direnv](https://github.com/nix-community/nix-direnv), entering the
directory loads the shell; without it, the recipes enter it themselves.

`just` lists every recipe. `just android::run emulator` is the quickest way to see the app.

For completion and errors in an editor, run `just dev::editor` and restart its Kotlin language server. Do so again after
`just dev::lock` or a change to the core's interface. Zed is told where the build is by `.zed/settings.json`. Elsewhere,
give the server the same `projects` option or open `apps/` by itself.

`just android::view` shows a device's screen here. On a television the arrows and Enter are its remote control, left
Alt+H is Home and left Alt+B is Back.

## What Nix does not pin

Everything else is fetched by hash, from `flake.lock`, `rust-toolchain.toml`, `Cargo.lock` and the two Gradle locks.

- **Xcode**, and with it the iOS SDK. The build refuses any version but the one `app.toml` names.
- **Simulators, signing identities and macOS** are whatever the Mac has.
- **Gradle** runs in the development shell, not in the sandbox. It is offline, but nothing stops it reading the host.

## Licence

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.
