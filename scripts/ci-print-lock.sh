#!/usr/bin/env bash
# Temporary: prints the regenerated `android/gradle.lock` into the job's log, packed, so that it
# can be read back where a job's files cannot be fetched.
set -euo pipefail

gzip -9 -c android/gradle.lock | base64 | tr -d '\n' | fold -w 76
echo
