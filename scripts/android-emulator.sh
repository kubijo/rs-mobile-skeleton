#!/usr/bin/env bash
# Starts a headless emulator unless a device is already connected, and returns once it has booted.
#
# Runs inside the `android-ui` shell, which provides the emulator and the image named in
# ANDROID_SYSTEM_IMAGE. The virtual device lives under `.tmp/`, not in the home directory.
set -euo pipefail

: "${ANDROID_HOME:?run this through 'just android ui'}"
: "${ANDROID_SYSTEM_IMAGE:?run this through 'just android ui'}"

name=skeleton
state="$PWD/.tmp/android"

if adb devices | grep -qE "device$"; then
    exit 0
fi

export ANDROID_USER_HOME="$state/home"
export ANDROID_AVD_HOME="$ANDROID_USER_HOME/avd"
mkdir -p "$ANDROID_AVD_HOME"

if ! avdmanager list avd | grep -q "Name: $name"; then
    # The answer declines a custom hardware profile.
    echo no | avdmanager create avd --force --name "$name" --package "$ANDROID_SYSTEM_IMAGE"
fi

nohup "$ANDROID_HOME/emulator/emulator" -avd "$name" \
    -no-window -no-audio -no-boot-anim -no-snapshot \
    -gpu swiftshader_indirect \
    >"$state/emulator.log" 2>&1 &

adb wait-for-device

# Booted is not yet usable: for a while afterwards the device still drops off `adb` and
# refuses to start apps. It counts as ready once it has answered as booted, with its boot
# animation over and its package manager up, ten times running.
ready() {
    [ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ] &&
        [ "$(adb shell getprop init.svc.bootanim 2>/dev/null | tr -d '\r')" = stopped ] &&
        adb shell pm path android >/dev/null 2>&1
}

# Five minutes: a cold boot without a graphics card is slow, but not that slow.
steady=0
for _ in $(seq 150); do
    if ready; then
        steady=$((steady + 1))
        if [ "$steady" -ge 10 ]; then
            exit 0
        fi
    else
        steady=0
    fi
    sleep 2
done

echo "the emulator did not finish booting; see $state/emulator.log" >&2
exit 1
