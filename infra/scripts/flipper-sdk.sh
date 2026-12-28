#!/usr/bin/env bash
# Gives the firmware's build tool its SDK: the one the flake pins,
# or where it pins none the newest in the release index INDEX_URL.
#
#   flipper-sdk.sh INDEX_URL
set -euo pipefail

firmware="$1"

if [ -n "${FLIPPER_SDK:-}" ]; then
    exec ufbt update --local "$FLIPPER_SDK" --hw-target f7
fi

echo "No pinned SDK for this kind of machine; downloading the firmware's newest instead." >&2
exec ufbt update --index-url="$firmware"
