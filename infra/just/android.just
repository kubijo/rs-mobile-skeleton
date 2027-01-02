set working-directory := '../..'

import 'common.just'

gradle := 'just in-shell gradle --project-dir apps --no-daemon'
ui-shell := 'nix develop .#android-ui --command'
apk := 'apps/android/build/outputs/apk/debug/android-debug.apk'

# Link what Nix builds for Gradle: the core, its bindings, the glyphs and the icon.
inputs:
    @mkdir -p .tmp/android .tmp/shared
    @nix build .#shared-inputs --out-link .tmp/shared/inputs
    @nix build .#android-inputs --out-link .tmp/android/inputs

# Build the debug app.
build *args: inputs
    @{{ gradle }} assembleDebug {{ args }}

# Build, install and start the app on `target`: `emulator`, or a device's serial. With none it asks.
run target='':
    #!/usr/bin/env bash
    set -euo pipefail
    serial="$(nix develop --command infra/scripts/android-target.py {{ quote(target) }})"
    if [ -z "$serial" ]; then exit; fi # It was asked for its help.
    just android::build
    id="$(just dev::config app.id)"
    nix develop --command adb -s "$serial" install -r {{ apk }}
    nix develop --command adb -s "$serial" shell am start -n "$id/skeleton.shell.MainActivity"

# Show and control a device's screen in a window here. `target` is as for `run`; `args` go to scrcpy.
view target='' *args:
    #!/usr/bin/env bash
    set -euo pipefail
    serial="$(nix develop --command infra/scripts/android-target.py {{ quote(target) }})"
    if [ -z "$serial" ]; then exit; fi # It was asked for its help.
    # Decoding in hardware goes through the host's drivers, which a program from Nix cannot load.
    nix develop .#android-view --command \
        scrcpy --serial "$serial" --no-audio --hwdec=disabled {{ args }}

# Run Android's own lint and print what it finds.
lint *args: inputs
    #!/usr/bin/env bash
    set -euo pipefail
    report=apps/android/build/reports/lint-results-debug.txt
    rm -f "$report" # Or a build that fails before lint would show the last one.
    status=0
    {{ gradle }} lintDebug {{ args }} || status=$?
    if [ -f "$report" ]; then cat "$report"; fi
    exit "$status"

# Walk the app through `infra/maestro/flow.yaml` on this repo's emulator and record it into `.tmp/ui/android`.
test-ui:
    #!/usr/bin/env bash
    set -euo pipefail
    {{ ui-shell }} just android::build
    serial="$({{ ui-shell }} infra/scripts/android-emulator.py)"
    {{ ui-shell }} adb -s "$serial" install -r {{ apk }}
    id="$(just dev::config app.id)"
    name="$(just dev::config app.name)"
    {{ ui-shell }} adb -s "$serial" shell cmd statusbar add-tile "$id/skeleton.shell.TimerTile"
    {{ ui-shell }} infra/scripts/ui-flow.py android "$id" "$name" --serial "$serial"

# Remove what the build produced.
clean:
    @{{ gradle }} clean
