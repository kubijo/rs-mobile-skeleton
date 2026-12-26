#!/usr/bin/env bash
# Temporary: prints a platform's walk screenshots into the job's log, packed, so that they can be
# read back where a job's files cannot be fetched.
#
#   ci-print-screens.sh PLATFORM
set -euo pipefail

out="$PWD/.tmp/ui/$1"
cd "$out"
tar -cz -- *.png | base64 | tr -d '\n' | fold -w 76
echo
