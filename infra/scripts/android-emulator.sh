#!/usr/bin/env bash
# Starts this repo's emulator unless it is running,
# waits until it has booted, and prints its serial.
set -euo pipefail

: "${ANDROID_HOME:?run this through 'just android test-ui'}"
: "${ANDROID_SYSTEM_IMAGE:?run this through 'just android test-ui'}"

name=skeleton
# The SDK's generic phone. With no profile named,
# it makes a screen of 320 by 640 pixels.
profile=medium_phone
# `adb` names an emulator after its port,
# so a fixed port is what makes the serial known.
port=5580
serial="emulator-$port"
state="$PWD/.tmp/android"
log="$state/emulator.log"

export ANDROID_USER_HOME="$state/home"
export ANDROID_AVD_HOME="$ANDROID_USER_HOME/avd"
mkdir -p "$ANDROID_AVD_HOME"

emulator=""
if ! adb devices | grep -q "^${serial}[[:space:]]"; then
    # A virtual device made from anything else is replaced,
    # along with what was installed on it.
    wanted="$profile $ANDROID_SYSTEM_IMAGE"
    made_from="$ANDROID_AVD_HOME/$name.avd/made-from"
    if [ "$(cat "$made_from" 2>/dev/null)" != "$wanted" ]; then
        avdmanager create avd --force --name "$name" --device "$profile" \
            --package "$ANDROID_SYSTEM_IMAGE" </dev/null >&2
        echo "$wanted" >"$made_from"
    fi

    window=(-no-window)
    if [ "$(uname -s)" = Darwin ] || [ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]; then
        window=()
    fi

    echo "Starting the emulator, which takes about a minute; its log is $log" >&2
    # The emulator outlives this script, so it
    # must not hold on to anything it was handed.
    #
    # Determinate Nix 3.26.0 leaves `nix develop`'s command
    # a socket to its crash handler, which until that closes
    # keeps open the pipe the serial is read from.
    (
        for each in /dev/fd/*; do
            number="${each##*/}"
            if [ "$number" -gt 2 ]; then
                eval "exec $number>&-"
            fi
        done
        exec nohup "$ANDROID_HOME/emulator/emulator" -avd "$name" -port "$port" \
            ${window[@]+"${window[@]}"} -no-audio -no-boot-anim -no-snapshot \
            -gpu swiftshader_indirect
    ) >"$log" 2>&1 &
    emulator=$!
fi

# For a while after booting the device still drops
# off `adb` and refuses to start apps, so it counts
# as ready once it has answered ten times running.
ready() {
    [ "$(adb -s "$serial" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ] \
        && adb -s "$serial" shell pm path android >/dev/null 2>&1
}

# Five minutes: a cold boot without a GPU is slow, but not that slow.
steady=0
for _ in $(seq 150); do
    if ready; then
        steady=$((steady + 1))
        if [ "$steady" -ge 10 ]; then
            running="$(adb -s "$serial" shell getprop ro.boot.qemu.avd_name | tr -d '\r')"
            if [ "$running" != "$name" ]; then
                echo "port $port is taken by another emulator, \`$running\`; close it first" >&2
                exit 1
            fi
            echo "$serial"
            exit 0
        fi
    else
        steady=0
        if [ -n "$emulator" ] && ! kill -0 "$emulator" 2>/dev/null; then
            echo "the emulator stopped before it had booted; the end of $log:" >&2
            tail -n 20 "$log" >&2
            exit 1
        fi
    fi
    sleep 2
done

echo "the emulator did not finish booting; see $log" >&2
exit 1
