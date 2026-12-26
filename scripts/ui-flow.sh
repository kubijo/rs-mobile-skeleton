#!/usr/bin/env bash
# Walks the installed app through `ui/flow.yaml` on the booted device and records it.
#
#   ui-flow.sh PLATFORM APP_ID
#
# PLATFORM is `android` or `ios`. The recording, a screenshot of each screen and Maestro's own
# report land in `.tmp/ui/PLATFORM`.
set -euo pipefail

platform="$1"
app_id="$2"

if [ "$platform" = ios ]; then
    # Maestro comes from the flake but drives the simulator through Xcode's own tools.
    # Those must come first on its path, and Nix's stand-in for the Apple SDK must be out of sight.
    unset DEVELOPER_DIR SDKROOT
    PATH="/usr/bin:/bin:/usr/sbin:/sbin:$PATH"
    # Maestro builds and starts its driver inside the simulator first. On a freshly booted
    # simulator that has taken longer than its default wait; this is five minutes, in milliseconds.
    export MAESTRO_DRIVER_STARTUP_TIMEOUT=300000
fi

root="$PWD"
out="$root/.tmp/ui/$platform"
rm -rf "$out"
mkdir -p "$out"

# Maestro leaves its own files where it runs, and refuses to record anywhere but its own folders.
cd "$out"
export MAESTRO_CLI_NO_ANALYTICS=1 MAESTRO_DISABLE_UPDATE_CHECK=true

walk() {
    rm -rf "$out/report"
    maestro --platform "$platform" test \
        --env APP_ID="$app_id" \
        --debug-output "$out/report" \
        --flatten-debug-output \
        "$root/ui/flow.yaml"
}

echo "Walking $app_id through ui/flow.yaml on $platform"
status=0
walk || status=$?

# A freshly booted emulator sometimes drops off `adb` once, just as the first app starts.
# That is the emulator, not the app, so that one failure and no other earns a second walk.
if [ "$status" -ne 0 ] && [ "$platform" = android ] \
    && grep -q 'device offline' "$out/report/maestro.log" 2>/dev/null; then
    echo "The emulator dropped off adb; waiting for it and walking once more"
    adb wait-for-device
    sleep 10
    status=0
    walk || status=$?
fi

# Wherever Maestro chose to put it, the recording ends up at one known path.
recorded="$(find "$out" "$root/ui" -name 'recording.mp4' -not -path "$out/recording.mp4" | head -n 1)"
if [ -n "$recorded" ]; then
    mv "$recorded" "$out/recording.mp4"
fi

# Its screenshots likewise: Maestro files them deep inside its report.
find "$out/report" "$root/ui" -name '*.png' -path '*takeScreenshot*' -exec mv {} "$out/" \; 2>/dev/null || true

find "$out" -type f -exec ls -l {} +
if [ "$status" -ne 0 ] && [ -f "$out/report/maestro.log" ]; then
    # Maestro prints only the step that failed; the reason is in its log.
    grep -v -E ' (DEBUG|TRACE) ' "$out/report/maestro.log" | tail -n 80
fi
if [ "$status" -eq 0 ] && [ ! -s "$out/recording.mp4" ]; then
    echo "the walk passed but left no recording at $out/recording.mp4" >&2
    exit 1
fi
exit "$status"
