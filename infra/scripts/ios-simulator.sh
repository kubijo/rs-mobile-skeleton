#!/usr/bin/env bash
# Prints the identifier of a booted iPhone simulator,
# booting one first if none is running.
set -euo pipefail

# `simctl` prints a device as `    iPhone 17 (IDENTIFIER) (Booted)`.
identifier_of_last_iphone() {
    grep -E '^ +iPhone ' | grep -oE '[0-9A-F]{8}(-[0-9A-F]{4}){3}-[0-9A-F]{12}' | tail -n 1
}

device="$(xcrun simctl list devices booted | identifier_of_last_iphone || true)"

if [ -z "$device" ]; then
    # The list runs from the oldest iOS to the newest.
    device="$(xcrun simctl list devices available | identifier_of_last_iphone || true)"
    if [ -z "$device" ]; then
        echo "no iPhone simulator is installed; add one in Xcode's settings" >&2
        exit 1
    fi
    xcrun simctl boot "$device"
    # Returns once the device has finished booting.
    xcrun simctl bootstatus "$device" >&2
fi

echo "$device"
