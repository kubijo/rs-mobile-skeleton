# The wireless lab: the reader's side, which runs on this machine. Recipes run from the repo root.
set working-directory := '..'

import 'common.just'

# Run the reader against the radio bridge plugged into this machine. `--help` lists the options.
harness *args:
    @nix run .#lab-harness -- {{ args }}

# Run the reader with no hardware: a phone inside the program answers it.
simulate:
    @nix run .#lab-harness -- --simulate
