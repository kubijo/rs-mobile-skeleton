# Android: the Compose shell. Recipes run from the repo root.
set working-directory := '..'

import 'common.just'

gradle := 'just in-shell gradle --project-dir android --no-daemon'

# The shell that also has the emulator, the image it boots, and Maestro.
ui-shell := 'nix develop .#android-ui --command'

# The Rust core for each Android CPU and its Kotlin bindings, built by Nix and linked where Gradle reads them.
core:
    @mkdir -p .tmp/android
    @nix build .#android-core --out-link .tmp/android/core

# Build the debug app around the Rust core.
build *args: core
    @{{ gradle }} assembleDebug {{ args }}

# Build, then install and start the app on the connected device or running emulator.
run: build
    @{{ gradle }} installDebug
    @just in-shell adb shell am start -n "$(just dev config app.id)/skeleton.shell.MainActivity"

# Rewrite `android/gradle.lock` after changing a library or plugin version. Needs the network.
lock: core
    @nix develop .#android-lock --command scripts/android-lock.sh

# Android's own lint, which knows the platform's rules as no general Kotlin linter does.
lint *args: core
    @{{ gradle }} lintDebug {{ args }}

# Walk the app through `ui/flow.yaml` on a headless emulator and record it into `.tmp/ui/android`.
ui:
    @{{ ui-shell }} just android build
    @{{ ui-shell }} scripts/android-emulator.sh
    @{{ ui-shell }} gradle --project-dir android --no-daemon installDebug
    @{{ ui-shell }} scripts/ui-flow.sh android "$(just dev config app.id)"

# The launcher icon's one layer at each screen density, as Android resources under RES. Gradle calls this.
[private]
icons RES:
    @just dev icon 108 {{ RES }}/mipmap-mdpi/ic_launcher_foreground.png
    @just dev icon 162 {{ RES }}/mipmap-hdpi/ic_launcher_foreground.png
    @just dev icon 216 {{ RES }}/mipmap-xhdpi/ic_launcher_foreground.png
    @just dev icon 324 {{ RES }}/mipmap-xxhdpi/ic_launcher_foreground.png
    @just dev icon 432 {{ RES }}/mipmap-xxxhdpi/ic_launcher_foreground.png

# Remove what the Android build produced.
clean:
    @{{ gradle }} clean
