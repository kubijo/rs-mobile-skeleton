#!/usr/bin/env bash
# Rewrites this system's Gradle lock.
#
# This is the one time Gradle goes online. It runs the build
# for real, because it resolves some of what it needs
# only once a task asks for it.
set -euo pipefail

: "${GRADLE_DIST:?run this through 'just dev lock'}"
: "${GRADLE_JDK:?run this through 'just dev lock'}"

# nixpkgs has kept Gradle's home in both places.
home=""
for candidate in "$GRADLE_DIST/libexec/gradle" "$GRADLE_DIST/lib/gradle"; do
    if [ -d "$candidate/lib" ]; then
        home="$candidate"
    fi
done
if [ -z "$home" ]; then
    echo "no Gradle home under $GRADLE_DIST" >&2
    exit 1
fi

# gradle2nix first starts Gradle on its own Java,
# whatever `--gradle-jdk` says.
export JAVA_HOME="$GRADLE_JDK"
export PATH="$GRADLE_JDK/bin:$PATH"

: "${ANDROID_AAPT2:?run this through 'just dev lock'}"

# Both systems build the Android app and run the desktop tests.
tasks=":android:assembleDebug,:android:lintDebug,:ui:jvmTest"
arguments=("-Pandroid.aapt2FromMavenOverride=$ANDROID_AAPT2")
if [ "$(uname -s)" = Darwin ]; then
    # Kotlin's compiler for iOS works through Xcode's own tools,
    # not through Nix's stand-in for the Apple SDK.
    unset DEVELOPER_DIR SDKROOT
    PATH="/usr/bin:/bin:/usr/sbin:/sbin:$PATH"
    lock=apps/gradle.darwin.lock
    tasks="$tasks,:ui:linkDebugFrameworkIosSimulatorArm64,:ui:linkDebugFrameworkIosArm64"
    infra/scripts/konan-dependencies.sh
else
    lock=apps/gradle.linux.lock
fi

resolved="$PWD/.tmp/gradle-lock"
rm -rf "$resolved"
mkdir -p "$resolved"

# Of several `--task` options only the last one counts.
#
# macOS's old bash calls an empty array unset,
# which is why its expansion has a guard.
gradle2nix \
    --gradle-home "$home" \
    --gradle-jdk "$GRADLE_JDK" \
    --project apps \
    --out-dir "$resolved" \
    --task "$tasks" \
    -- ${arguments[@]+"${arguments[@]}"}

mv "$resolved/gradle.lock" "$lock"
