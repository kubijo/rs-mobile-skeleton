# Android: the Compose shell. Recipes run from the repo root.
set working-directory := '..'

import 'common.just'

# Build the debug app. Gradle builds the Rust core and generates its Kotlin bindings on the way.
build *args:
    @just in-shell gradle --project-dir android --no-daemon assembleDebug {{ args }}

# Remove what the Android build produced.
clean:
    @just in-shell gradle --project-dir android --no-daemon clean
