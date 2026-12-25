# Run every recipe from the repo root
set working-directory := '.'

import 'just/common.just'

# Checks, formatting, tests and generated bindings: `just dev`.
mod dev 'just/dev.just'

# The Compose shell: `just android`.
mod android 'just/android.just'

# The SwiftUI shell, on macOS only: `just ios`.
mod ios 'just/ios.just'

# The wireless lab's reader and its radio bridge: `just lab`.
mod lab 'just/lab.just'
