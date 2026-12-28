set working-directory := '../..'

import 'common.just'

# Where this session's log is kept, named for when it started,
# since the harness never overwrites a file.
#
# A `--log PATH` among a recipe's arguments comes later and wins.
session := '.tmp/lab/' + datetime('%Y-%m-%d-%H%M%S')

# Run the reader through a Flipper: one phone, and NFC. `--help` lists the options.
run-flipper *args:
    @nix run .#lab-harness -- --log {{ session }}-flipper.log {{ args }}

# Run the reader against two simulated phones, one with a forged key.
run-simulated *args:
    @nix run .#lab-harness -- --simulate --log {{ session }}-simulated.log {{ args }}

# Run the reader through this Linux machine's own Bluetooth: several phones, no NFC.
run-bluetooth *args:
    @nix run .#lab-harness -- --bluez --log {{ session }}-bluetooth.log {{ args }}

# Run the reader through this Linux machine's own Bluetooth, with a Flipper beside it for NFC.
run-bench *args:
    @nix run .#lab-harness -- --bluez --cards --log {{ session }}-bench.log {{ args }}

# Run the reader through a Stella on serial port `port`: one phone, and its distance. `--cards` adds a Flipper for NFC.
run-stella port *args:
    @nix run .#lab-harness -- --stella {{ port }} --log {{ session }}-stella.log {{ args }}

# Build the Flipper's bridge app into `.tmp/lab-bridge`, on x86_64 Linux.
build-flipper:
    @mkdir -p .tmp
    @nix build .#lab-bridge --out-link .tmp/lab-bridge

# Build the Stella's bridge sketch into `.tmp/stella-bridge`, on x86_64 Linux.
build-stella:
    @mkdir -p .tmp
    @nix build .#stella-bridge --out-link .tmp/stella-bridge

# Build the sketch and put it on the Stella on serial port `port`.
install-stella port: build-stella
    @nix develop .#stella --command infra/scripts/stella-flash.py {{ port }} .tmp/stella-bridge/lab_bridge.ino.bin

# For the recipe that changes directory.
root := `pwd`

# The firmware's build tool, which unpacks and builds under UFBT_HOME.
ufbt-shell := 'nix develop ' + quote(root) + '#flipper --command env UFBT_HOME=' + quote(root / '.tmp/ufbt')

# Where the tool finds an SDK on machines the flake pins none for.
firmware := 'https://up.unleashedflip.com/directory.json'

# Build the bridge app and install it on the plugged-in Flipper, whose serial port must be free and no app open.
install-flipper:
    @{{ ufbt-shell }} {{ quote(root / 'infra/scripts/flipper-sdk.sh') }} {{ firmware }}
    @cd firmware/flipper/lab_bridge && {{ ufbt-shell }} ufbt launch
