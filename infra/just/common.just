# Imported by every justfile here, since modules inherit nothing.
# A recipe has one comment line, because `just` lists only one.

# List the recipes of the justfile this is imported by, and of its modules.
[default]
[private]
default:
    @just --justfile {{ quote(module_file()) }} --list --list-submodules

# Run a tool in the Nix dev shell, or directly when it is already on PATH.
[private]
in-shell +cmd:
    #!/usr/bin/env bash
    set -euo pipefail
    set -- {{ cmd }}
    if command -v "$1" >/dev/null 2>&1; then exec "$@"; fi
    exec nix develop --command "$@"
