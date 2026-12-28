#!/usr/bin/env bash
# Puts a sketch on the Stella.
#
#   stella-flash.sh PORT IMAGE
#
# Opening the port at 1200 baud asks the running sketch to restart
# into the bootloader, which appears as a serial port of its own.
# If the sketch is stuck, press the reset button twice quickly
# and pass the bootloader's port instead.
set -euo pipefail

port="$1"
image="$2"

if [ ! -e "$port" ]; then
    echo "$port is not there; is the board plugged in?" >&2
    exit 1
fi

before=" $(echo /dev/ttyACM*) "
stty -F "$port" 1200 || true

# Up to ten seconds for the bootloader's port:
# a new name, or the old one back after going away.
gone=false
target=""
for _ in $(seq 1 50); do
    sleep 0.2
    for candidate in /dev/ttyACM*; do
        [ -e "$candidate" ] || continue
        case "$before" in
        *" $candidate "*) ;;
        *) target="$candidate" ;;
        esac
    done
    if [ -n "$target" ]; then
        break
    fi
    if [ ! -e "$port" ]; then
        gone=true
    elif [ "$gone" = true ]; then
        target="$port"
        break
    fi
done

if [ -z "$target" ]; then
    echo "The board did not restart into its bootloader; trying $port as it is." >&2
    target="$port"
fi

# As the board's own build tool calls it.
exec bossac --port="$target" -U -i -e -w "$image" -R
