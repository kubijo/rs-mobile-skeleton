#!/usr/bin/env bash
# Builds the shared view as the one framework Xcode links.
#
#   ios-framework.sh simulator|all OUTPUT
#
# `all` adds the phone. Each is the slowest step of an iOS build.
set -euo pipefail

slices="$1"
output="$2"

# Kotlin's compiler for iOS works through Xcode's own tools,
# not through Nix's stand-in for the Apple SDK.
unset DEVELOPER_DIR SDKROOT
PATH="/usr/bin:/bin:/usr/sbin:/sbin:$PATH"

case "$slices" in
simulator) targets=(IosSimulatorArm64) ;;
all) targets=(IosSimulatorArm64 IosArm64) ;;
*)
    echo "unknown slices '$slices': expected 'simulator' or 'all'" >&2
    exit 1
    ;;
esac

tasks=()
frameworks=()
for target in "${targets[@]}"; do
    tasks+=(":ui:linkDebugFramework$target")
    # The directory is the target with a small first letter.
    directory="$(printf '%s' "${target:0:1}" | tr '[:upper:]' '[:lower:]')${target:1}"
    frameworks+=(-framework "apps/ui/build/bin/$directory/debugFramework/SkeletonUI.framework")
done

infra/scripts/konan-dependencies.sh
gradle --project-dir apps --no-daemon "${tasks[@]}"

rm -rf "$output"
mkdir -p "$(dirname "$output")"
xcodebuild -create-xcframework "${frameworks[@]}" -output "$output"
