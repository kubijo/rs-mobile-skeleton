set working-directory := '../..'

import 'common.just'

cargo := 'nix develop .#gallery --command cargo'
manifest := '--manifest-path gallery/Cargo.toml'

[private]
inputs:
    @mkdir -p .tmp/shared
    @nix build .#shared-inputs --out-link .tmp/shared/inputs

# Browse the shared screens and their parts in a window.
run *args: inputs
    @{{ cargo }} run {{ manifest }} -- {{ args }}

# The same, reloading scenes and composables as they are edited.
hot *args: (run '--hot' args)

# Draw every scene and run every play without a window. `args` filter, as in `play::`.
test *args: inputs
    @{{ cargo }} test {{ manifest }} --test scenes -- {{ args }}
