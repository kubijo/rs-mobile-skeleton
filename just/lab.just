# The wireless lab: the reader's side, which runs on this machine. Recipes run from the repo root.
set working-directory := '..'

import 'common.just'

# Run the reader against the radio bridge plugged into this machine. `--help` lists the options.
harness *args:
    @nix run .#lab-harness -- {{ args }}

# Run the reader with no hardware: a phone inside the program answers it.
simulate:
    @nix run .#lab-harness -- --simulate

# The repo's root, which recipes that change directory still need.
root := `pwd`

# The firmware's build tool, kept to this repo: its SDK and compiler land in `.tmp/ufbt`.
ufbt := 'nix develop ' + quote(root) + '#flipper --command env UFBT_HOME=' + quote(root / '.tmp/ufbt') + ' ufbt'

# The firmware whose SDK the bridge app is built against.
firmware := 'https://up.unleashedflip.com/directory.json'

# Fetch the firmware's SDK and cross-compiler. Needs the network; neither comes from Nix.
sdk:
    @{{ ufbt }} update --index-url={{ firmware }}

# Build the radio bridge app into `flipper/lab_bridge/dist`.
bridge: sdk
    @cd flipper/lab_bridge && {{ ufbt }}

# Build the bridge app, then install and start it on the device plugged into this machine.
bridge-install: sdk
    @cd flipper/lab_bridge && {{ ufbt }} launch
