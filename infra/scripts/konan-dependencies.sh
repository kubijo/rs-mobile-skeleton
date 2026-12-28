#!/usr/bin/env bash
# Hands Kotlin's compiler for iOS its LLVM and `libffi`,
# where the Nix shell has pinned copies.
#
# The compiler downloads whatever is missing from its directory
# or from the list there of what it has unpacked, so both are filled in.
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
