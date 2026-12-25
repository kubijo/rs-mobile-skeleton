#!/usr/bin/env bash
# Walks the installed app through `ui/flow.yaml` on the booted device and records it.
#
#   ui-flow.sh PLATFORM APP_ID
#
# PLATFORM is `android` or `ios`. The recording and Maestro's own report land in `.tmp/ui/PLATFORM`.
set -euo pipefail

platform="$1"
app_id="$2"

if [ "$platform" = ios ]; then
    # Maestro comes from the flake but drives the simulator through Xcode's own tools.
    # Those must come first on its path, and Nix's stand-in for the Apple SDK must be out of sight.
    unset DEVELOPER_DIR SDKROOT
    PATH="/usr/bin:/bin:/usr/sbin:/sbin:$PATH"
fi

root="$PWD"
out="$root/.tmp/ui/$platform"
rm -rf "$out"
mkdir -p "$out"

# Maestro writes a recording beside where it runs.
cd "$out"
export MAESTRO_CLI_NO_ANALYTICS=1 MAESTRO_DISABLE_UPDATE_CHECK=true

echo "Walking $app_id through ui/flow.yaml on $platform"
status=0
maestro --platform "$platform" test \
    --env APP_ID="$app_id" \
    --debug-output "$out/report" \
    --flatten-debug-output \
    "$root/ui/flow.yaml" || status=$?

ls -l "$out" "$out/report" || true
if [ "$status" -ne 0 ] && [ -f "$out/report/maestro.log" ]; then
    # Maestro prints only the step that failed; the reason is in its log.
    grep -v -E ' (DEBUG|TRACE) ' "$out/report/maestro.log" | tail -n 80
fi
exit "$status"
