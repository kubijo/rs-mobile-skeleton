#!/usr/bin/env bash
# Walks the installed app through `infra/maestro/flow.yaml`
# on a booted device.
#
#   ui-flow.sh android APP_ID SERIAL
#   ui-flow.sh ios APP_ID
#
# The recording, the screenshots and Maestro's report
# land in `.tmp/ui/PLATFORM`.
set -euo pipefail

platform="$1"
app_id="$2"
serial="${3:-}"

if [ "$platform" = android ] && [ -z "$serial" ]; then
    echo "which Android device? ui-flow.sh android APP_ID SERIAL" >&2
    exit 1
fi

if [ "$platform" = ios ]; then
    # Maestro works through Xcode's own tools,
    # not through Nix's stand-in for the Apple SDK.
    unset DEVELOPER_DIR SDKROOT
    PATH="/usr/bin:/bin:/usr/sbin:/sbin:$PATH"
    # Five minutes. On a freshly booted simulator Maestro's driver
    # has taken longer to start than the default wait.
    export MAESTRO_DRIVER_STARTUP_TIMEOUT=300000
fi

flows="$PWD/infra/maestro"
out="$PWD/.tmp/ui/$platform"
rm -rf "$out"
mkdir -p "$out"

# Maestro leaves its files where it runs.
cd "$out"
export MAESTRO_CLI_NO_ANALYTICS=1 MAESTRO_DISABLE_UPDATE_CHECK=true

walk() {
    rm -rf "$out/report"
    maestro --platform "$platform" ${serial:+--device "$serial"} test \
        --env APP_ID="$app_id" \
        --debug-output "$out/report" \
        --flatten-debug-output \
        "$flows/flow.yaml"
}

echo "Walking $app_id through $flows/flow.yaml on $platform"
status=0
walk || status=$?

# A freshly booted emulator can drop off `adb` once, as the first app
# starts. That failure and no other earns a second walk.
if [ "$status" -ne 0 ] && [ "$platform" = android ] \
    && grep -q 'device offline' "$out/report/maestro.log" 2>/dev/null; then
    echo "The emulator dropped off adb; waiting for it and walking once more"
    adb -s "$serial" wait-for-device
    sleep 10
    status=0
    walk || status=$?
fi

# Maestro chooses where it puts the recording and the screenshots.
recorded="$(find "$out" "$flows" -name 'recording.mp4' -not -path "$out/recording.mp4" | head -n 1)"
if [ -n "$recorded" ]; then
    mv "$recorded" "$out/recording.mp4"
fi
find "$out/report" "$flows" -name '*.png' -path '*takeScreenshot*' -exec mv {} "$out/" \; 2>/dev/null || true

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
