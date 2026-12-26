# Android: the Compose shell. Recipes run from the repo root.
set working-directory := '..'

import 'common.just'

gradle := 'just in-shell gradle --project-dir android --no-daemon'

# The shell that also has the emulator, the image it boots, and Maestro.
ui-shell := 'nix develop .#android-ui --command'

# What Gradle is handed rather than makes, built by Nix and linked where Gradle reads it.
# For the shared view: the core's Kotlin bindings, the tab glyphs and `app.toml` as properties.
# For Android alone: the Rust core for each Android CPU, and the icon.
inputs:
    @mkdir -p .tmp/android .tmp/shared
    @nix build .#shared-inputs --out-link .tmp/shared/inputs
    @nix build .#android-inputs --out-link .tmp/android/inputs

# Build the debug app around the Rust core.
build *args: inputs
    @{{ gradle }} assembleDebug {{ args }}

# Build, then install and start the app on the connected device or running emulator.
run: build
    @{{ gradle }} installDebug
    @just in-shell adb shell am start -n "$(just dev config app.id)/skeleton.shell.MainActivity"

# Rewrite `android/gradle.lock` after changing a library or plugin version. Needs the network.
lock: inputs
    @nix develop .#android-lock --command scripts/android-lock.sh

# Android's own lint, which knows the platform's rules as no general Kotlin linter does.
lint *args: inputs
    @{{ gradle }} lintDebug {{ args }}

# Walk the app through `ui/flow.yaml` on a headless emulator and record it into `.tmp/ui/android`.
ui:
    @{{ ui-shell }} just android build
    @{{ ui-shell }} scripts/android-emulator.sh
    @{{ ui-shell }} gradle --project-dir android --no-daemon installDebug
    @{{ ui-shell }} scripts/ui-flow.sh android "$(just dev config app.id)"

# Remove what the Android build produced.
clean:
    @{{ gradle }} clean
