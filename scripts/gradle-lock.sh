#!/usr/bin/env bash
# Rewrites this operating system's Gradle lock: every library and plugin the build resolves here,
# each with its hash.
#
# Runs inside the `gradle-lock` shell. This is the one time Gradle goes online; every other run
# is offline against the repository Nix builds from the lock. The build runs for real here,
# because Gradle only resolves some of what it needs once a task asks for it.
#
# Linux resolves the Android app and the desktop tests into `kotlin/gradle.linux.lock`; a Mac
# resolves the iOS framework, whose compiler exists only for a Mac, into `kotlin/gradle.darwin.lock`.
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

# gradle2nix starts Gradle on the Java it runs on itself for its first question, whatever
# `--gradle-jdk` says.
export JAVA_HOME="$GRADLE_JDK"
export PATH="$GRADLE_JDK/bin:$PATH"

arguments=()
if [ "$(uname -s)" = Darwin ]; then
    # Kotlin's compiler for iOS finds the SDK through Xcode's own tools. Those must come first on
    # its path, and Nix's stand-in for the Apple SDK must be out of sight.
    unset DEVELOPER_DIR SDKROOT
    PATH="/usr/bin:/bin:/usr/sbin:/sbin:$PATH"
    lock=kotlin/gradle.darwin.lock
    tasks=":ui:linkDebugFrameworkIosSimulatorArm64,:ui:linkDebugFrameworkIosArm64"
    scripts/konan-dependencies.sh
else
    : "${ANDROID_AAPT2:?run this through 'just dev lock'}"
    lock=kotlin/gradle.linux.lock
    tasks=":android:assembleDebug,:android:lintDebug,:ui:jvmTest"
    arguments=("-Pandroid.aapt2FromMavenOverride=$ANDROID_AAPT2")
fi

resolved="$PWD/.tmp/gradle-lock"
rm -rf "$resolved"
mkdir -p "$resolved"

# The tasks go in one option, separated by commas: given twice, only the last one counts.
# The last expansion is spelt for macOS's old bash, which calls an empty array unset.
gradle2nix \
    --gradle-home "$home" \
    --gradle-jdk "$GRADLE_JDK" \
    --project kotlin \
    --out-dir "$resolved" \
    --task "$tasks" \
    -- ${arguments[@]+"${arguments[@]}"}

mv "$resolved/gradle.lock" "$lock"
