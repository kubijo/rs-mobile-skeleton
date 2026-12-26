#!/usr/bin/env bash
# Temporary: prints a regenerated Gradle lock into the job's log, packed, so that it can be read
# back where a job's files cannot be fetched.
#
#   ci-print-lock.sh FILE
set -euo pipefail

gzip -9 -c "$1" | base64 | tr -d '\n' | fold -w 76
echo
