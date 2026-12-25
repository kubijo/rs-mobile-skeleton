# Android: the Compose shell. Recipes run from the repo root.
set working-directory := '..'

import 'common.just'

gradle := 'just in-shell gradle --project-dir android --no-daemon'

# Build the debug app. Gradle builds the Rust core and generates its Kotlin bindings on the way.
build *args:
    @{{ gradle }} assembleDebug {{ args }}

# Build, then install and start the app on the connected device or running emulator.
run: build
    @{{ gradle }} installDebug
    @just in-shell adb shell am start -n "$(just dev config app.id)/skeleton.shell.MainActivity"

# Android's own lint, which knows the platform's rules as no general Kotlin linter does.
lint *args:
    @{{ gradle }} lintDebug {{ args }}

# The launcher icon at each screen density, as Android resources under RES. Gradle calls this.
[private]
icons RES:
    @just dev icon 48 {{ RES }}/mipmap-mdpi/ic_launcher.png
    @just dev icon 72 {{ RES }}/mipmap-hdpi/ic_launcher.png
    @just dev icon 96 {{ RES }}/mipmap-xhdpi/ic_launcher.png
    @just dev icon 144 {{ RES }}/mipmap-xxhdpi/ic_launcher.png
    @just dev icon 192 {{ RES }}/mipmap-xxxhdpi/ic_launcher.png

# Remove what the Android build produced.
clean:
    @{{ gradle }} clean
