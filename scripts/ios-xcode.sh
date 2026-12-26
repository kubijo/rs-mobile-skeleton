#!/usr/bin/env bash
# Stops unless the selected Xcode is the version `app.toml` names.
#
#   ios-xcode.sh WANTED
#
# WANTED is `major` or `major.minor`. Nix cannot install Xcode, so this is all the pinning there is:
# the build refuses another version rather than quietly producing something different.
# Runs with Xcode's own environment, outside the Nix shell: see `just/ios.just`.
set -euo pipefail

wanted="$1"

if ! found="$(xcodebuild -version 2>/dev/null | sed -n 's/^Xcode //p')" || [ -z "$found" ]; then
    echo "Xcode is not installed or not selected; app.toml asks for Xcode $wanted" >&2
    exit 1
fi

case "$found." in
"$wanted".*) ;;
*)
    echo "app.toml asks for Xcode $wanted, but the selected one is $found ($(xcode-select -p))" >&2
    echo "select the right one with 'sudo xcode-select -s', or change ios.xcode in app.toml" >&2
    exit 1
    ;;
esac
