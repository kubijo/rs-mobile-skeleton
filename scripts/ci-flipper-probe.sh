#!/usr/bin/env bash
# Temporary: prints what the firmware's build tool downloaded, so that Nix can be told to fetch
# the same files by their hashes. Removed once the flake does.
set -uo pipefail

home="$PWD/.tmp/ufbt"
toolchain="https://update.flipperzero.one/builds/toolchain/gcc-arm-none-eabi-12.3-x86_64-linux-flipper-39.tar.gz"

echo "== state"
cat "$home/current/ufbt_state.json"
echo
echo "== index"
curl -sSL https://up.unleashedflip.com/directory.json | tr ',' '\n' | grep -n -i -E 'sdk|"version"|"id"' | head -n 40
echo "== sdk"
sha256sum "$home"/download/*
echo "== toolchain"
curl -sSL -o /tmp/toolchain.tar.gz "$toolchain"
ls -la /tmp/toolchain.tar.gz
sha256sum /tmp/toolchain.tar.gz
tar tzf /tmp/toolchain.tar.gz | head -n 5
echo "== toolchain programs"
ls "$home/toolchain/x86_64-linux/bin" | tr '\n' ' '
echo
echo "== what they link against"
for program in "$home"/toolchain/x86_64-linux/bin/*; do
    if file -L "$program" | grep -q 'dynamically linked'; then
        echo "-- $(basename "$program"): $(ldd "$program" 2>/dev/null | awk '{print $1}' | tr '\n' ' ')"
    fi
done | sort -u -t: -k2 | head -n 40
echo "== scripts with an interpreter line"
head -n 1 "$home"/toolchain/x86_64-linux/bin/scons "$home"/current/scripts/ufbt/SConstruct 2>/dev/null | head -n 8
grep -n 'python\|PYTHON' "$home/current/scripts/toolchain/fbtenv.sh" | cut -c1-200 | head -n 20
