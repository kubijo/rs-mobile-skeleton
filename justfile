# Run every recipe from the repo root
set working-directory := '.'

import 'just/common.just'

# Checks, formatting, tests, generated bindings and the Gradle lock: `just dev`.
mod dev 'just/dev.just'

# The Android app around the shared view: `just android`.
mod android 'just/android.just'

# The iOS app around the shared view, on macOS only: `just ios`.
mod ios 'just/ios.just'

# The wireless lab's reader and its radio bridge: `just lab`.
mod lab 'just/lab.just'
