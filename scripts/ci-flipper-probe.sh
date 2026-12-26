#!/usr/bin/env bash
# Temporary: prints what the firmware's build tool downloaded, so that Nix can be told to fetch
# the same files by their hashes. Removed once the flake does.
set -uo pipefail

home="$PWD/.tmp/ufbt"

echo "== state"
cat "$home/ufbt_state.json" 2>/dev/null || true
echo
echo "== directories"
ls -la "$home" "$home/download" "$home/toolchain" 2>/dev/null || true
ls -la "$home"/toolchain/* 2>/dev/null | head -n 40 || true
echo "== downloads"
for file in "$home"/download/*; do
    [ -f "$file" ] || continue
    echo "$(nix hash file --sri "$file")  $(stat -c %s "$file")  $file"
done
echo "== toolchain scripts"
ls -la "$home/current/scripts/toolchain" 2>/dev/null || true
grep -n -E 'URL|VERSION|flipper|curl|wget|sha|\.tar' "$home"/current/scripts/toolchain/*.sh 2>/dev/null | cut -c1-220 || true
echo "== toolchain version"
cat "$home"/toolchain/*/VERSION 2>/dev/null || true
echo "== sdk layout"
ls "$home/current" 2>/dev/null || true
cat "$home/current/sdk.opts" 2>/dev/null | head -n 20 || true
echo "== linked libraries the toolchain's programs want"
for program in "$home"/toolchain/*/bin/arm-none-eabi-gcc "$home"/toolchain/*/bin/python3 "$home"/toolchain/*/bin/scons; do
    [ -e "$program" ] || continue
    echo "-- $program"
    file -L "$program" | cut -c1-200
    ldd "$program" 2>/dev/null | head -n 30 || true
done
