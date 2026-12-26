# The wireless lab: the reader's side, which runs on this machine. Recipes run from the repo root.
set working-directory := '..'

import 'common.just'

# Run the reader against the radio bridge plugged into this machine. `--help` lists the options.
harness *args:
    @nix run .#lab-harness -- {{ args }}

# Run the reader with no hardware: two phones inside the program answer it, one with a forged key.
simulate:
    @nix run .#lab-harness -- --simulate

# Run the reader with this Linux machine's own Bluetooth adapter: several phones at once, no NFC.
bluez *args:
    @nix run .#lab-harness -- --bluez {{ args }}

# The same, with the ultra-wideband board on serial port `port` measuring the distance to a phone.
ranging port *args:
    @nix run .#lab-harness -- --bluez --uwb {{ port }} {{ args }}

# Build the radio bridge app into `.tmp/lab-bridge`, in the Nix sandbox, from the SDK and the
# cross-compiler the flake pins. Those are fetched for x86_64 Linux only.
bridge:
    @mkdir -p .tmp
    @nix build .#lab-bridge --out-link .tmp/lab-bridge

# The repo's root, which recipes that change directory still need.
root := `pwd`

# The firmware's build tool, kept to this repo: what it unpacks and builds lands in `.tmp/ufbt`.
ufbt-shell := 'nix develop ' + quote(root) + '#flipper --command env UFBT_HOME=' + quote(root / '.tmp/ufbt')

# The firmware whose SDK the tool downloads where the flake pins none.
firmware := 'https://up.unleashedflip.com/directory.json'

# Build the bridge app with the build tool itself, then install and start it on the device plugged
# into this machine. Reaching the device means working outside the sandbox; on x86_64 Linux the
# SDK and the compiler are still the pinned ones, and elsewhere the tool downloads its own.
bridge-install:
    @{{ ufbt-shell }} {{ quote(root / 'scripts/flipper-sdk.sh') }} {{ firmware }}
    @cd flipper/lab_bridge && {{ ufbt-shell }} ufbt launch
