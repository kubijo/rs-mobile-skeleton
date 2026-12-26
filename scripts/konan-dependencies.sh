#!/usr/bin/env bash
# Hands Kotlin's compiler for iOS what it would otherwise download for itself the first time it
# runs: its own LLVM and `libffi`.
#
# The compiler keeps both under `~/.konan/dependencies`, with a list beside them of what it has
# unpacked, and downloads whatever is missing from either. Where the Nix shell names pinned copies
# (`KONAN_DEPENDENCIES`, on an Apple Silicon Mac), this links them into place and lists them, so
# the compiler finds them there and fetches nothing. Anywhere else it does nothing.
set -euo pipefail

if [ -z "${KONAN_DEPENDENCIES:-}" ]; then
    exit 0
fi

dependencies="${KONAN_DATA_DIR:-$HOME/.konan}/dependencies"
mkdir -p "$dependencies"
touch "$dependencies/.extracted"

for pinned in "$KONAN_DEPENDENCIES"/*/; do
    name="$(basename "$pinned")"
    if [ ! -e "$dependencies/$name" ]; then
        ln -s "${pinned%/}" "$dependencies/$name"
    fi
    if ! grep -qxF "$name" "$dependencies/.extracted"; then
        echo "$name" >>"$dependencies/.extracted"
    fi
done
