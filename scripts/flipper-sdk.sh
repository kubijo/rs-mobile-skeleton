#!/usr/bin/env bash
# Gives the firmware's build tool an SDK to build the bridge app against.
#
# Runs inside the `flipper` shell. On the kind of machine the flake fetches the SDK and the
# cross-compiler for, that shell names both and this installs exactly those, offline. Anywhere
# else the tool downloads them itself from the firmware's servers: FIRMWARE is that firmware's
# release index, and what it serves is whatever is newest, pinned by nothing.
set -euo pipefail

firmware="$1"

if [ -n "${FLIPPER_SDK:-}" ]; then
    exec ufbt update --local "$FLIPPER_SDK" --hw-target f7
fi

echo "No pinned SDK for this kind of machine; downloading the firmware's newest instead." >&2
exec ufbt update --index-url="$firmware"
