#!/usr/bin/env bash
# Builds the shared view as the one framework Xcode links, for the phone and for the simulator.
#
#   ios-framework.sh OUTPUT
#
# Runs inside the default Nix shell, for Gradle and its locked libraries. Kotlin's compiler for iOS
# is the exception to what that shell provides: it finds the SDK and the linker through Xcode's
# own tools, so those come first on its path and Nix's stand-in for the Apple SDK is out of sight.
set -euo pipefail

output="$1"

unset DEVELOPER_DIR SDKROOT
PATH="/usr/bin:/bin:/usr/sbin:/sbin:$PATH"

gradle --project-dir android --no-daemon :ui:assembleSkeletonUIDebugXCFramework

built=android/ui/build/XCFrameworks/debug/SkeletonUI.xcframework
if [ ! -d "$built" ]; then
    echo "Gradle left no framework at $built" >&2
    exit 1
fi
rm -rf "$output"
mkdir -p "$(dirname "$output")"
cp -R "$built" "$output"
