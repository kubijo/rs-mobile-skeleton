set working-directory := '.'

import 'infra/just/common.just'

# Checks, tests, dependencies and editor support.
mod dev 'infra/just/dev.just'

# The Android app.
mod android 'infra/just/android.just'

# The iOS app, on macOS with Xcode.
mod ios 'infra/just/ios.just'

# The shared screens and their parts, one state at a time.
mod gallery 'infra/just/gallery.just'

# The wireless lab's reader and its radio bridges.
mod lab 'infra/just/lab.just'
