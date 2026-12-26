#!/usr/bin/env bash
# Rewrites `android/gradle.lock`: every library and plugin the Android build resolves, with its hash.
#
# Runs inside the `android-lock` shell. This is the one time Gradle goes online; every other run
# is offline against the repository Nix builds from the lock. The build runs for real here,
# because Gradle only resolves some of what it needs once a task asks for it.
set -euo pipefail

: "${GRADLE_DIST:?run this through 'just android lock'}"
: "${GRADLE_JDK:?run this through 'just android lock'}"
: "${ANDROID_AAPT2:?run this through 'just android lock'}"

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
# `--gradle-jdk` says, and Gradle 8 cannot compile build scripts on the shell's newer one.
# The tasks go in one option, separated by commas: given twice, only the last one counts.
export JAVA_HOME="$GRADLE_JDK"
export PATH="$GRADLE_JDK/bin:$PATH"

gradle2nix \
    --gradle-home "$home" \
    --gradle-jdk "$GRADLE_JDK" \
    --project android \
    --out-dir android \
    --task :app:assembleDebug,:app:lintDebug,:ui:jvmJar \
    -- "-Pandroid.aapt2FromMavenOverride=$ANDROID_AAPT2"
