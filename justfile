# Run every recipe from the repo root
set working-directory := '.'

import 'just/common.just'

# Checks, formatting, tests and generated bindings: `just dev`.
mod dev 'just/dev.just'
