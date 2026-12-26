#!/usr/bin/env bash
# Builds the shared view as the one framework Xcode links.
#
#   ios-framework.sh SLICES OUTPUT
#
# SLICES is `simulator`, or `all` for the simulator and the phone. Each is a link of the whole
# view, and the slowest step of an iOS build, so a build for the simulator does not make both.
#
# Runs inside the default Nix shell, for Gradle and its locked libraries. Kotlin's compiler for iOS
# is the exception to what that shell provides: it finds the SDK and the linker through Xcode's
# own tools, so those come first on its path and Nix's stand-in for the Apple SDK is out of sight.
set -euo pipefail

slices="$1"
output="$2"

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
    # Gradle names the directory as the task names the target, but for its first letter.
    directory="$(printf '%s' "${target:0:1}" | tr '[:upper:]' '[:lower:]')${target:1}"
    frameworks+=(-framework "kotlin/ui/build/bin/$directory/debugFramework/SkeletonUI.framework")
done

scripts/konan-dependencies.sh
gradle --project-dir kotlin --no-daemon "${tasks[@]}"

rm -rf "$output"
mkdir -p "$(dirname "$output")"
xcodebuild -create-xcframework "${frameworks[@]}" -output "$output"
