# Development: checks, formatting, tests, generated bindings and the Gradle lock. Recipes run from the repo root.
set working-directory := '..'

import 'common.just'

# This machine, as Nix names it.
system := arch() + '-' + if os() == 'macos' { 'darwin' } else { os() }

# Reformat the whole repo.
format *args:
    @nix run .#format -- {{ args }}

# Lint the whole repo.
lint *args:
    @nix run .#lint -- {{ args }}

# Everything the gate checks: formatting, repo lint, clippy and the tests.
validate:
    @nix run .#validate

# Lint the Rust code. A derivation of the flake, so it runs in the Nix sandbox.
clippy:
    @nix build --no-link --print-build-logs .#checks.{{ system }}.clippy

# Run the workspace's tests, the same way. They need no device, simulator or emulator.
test:
    @nix build --no-link --print-build-logs .#checks.{{ system }}.tests

# Generate the Kotlin bindings to the Rust core into `.tmp/bindings`.
bindings:
    @mkdir -p .tmp
    @nix build .#bindings --out-link .tmp/bindings

# Validate `app.toml` and write it out for each platform's build, into `.tmp/config`.
derived:
    @mkdir -p .tmp
    @nix build .#config --out-link .tmp/config

# Print one value from `app.toml`, by its `section.key` name.
config KEY: derived
    @awk -F= -v key={{ quote(KEY) }} '$1 == key { print substr($0, length(key) + 2); found = 1 } END { exit !found }' .tmp/config/app.properties

# Report which tracked files no formatter, linter or test covers.
coverage *args:
    @nix run .#coverage -- {{ args }}

# Report newer versions of the Nix inputs, the Rust dependencies and the CI actions. Needs the network.
outdated *args:
    @nix run .#outdated -- {{ args }}

# Upgrade the Nix inputs.
upgrade-nix *args:
    @nix flake update {{ args }}

# Run the shared view's desktop tests, which call the Rust core through the generated bindings.
desktop:
    @just {{ if os() == 'macos' { 'ios' } else { 'android' } }} inputs
    @just in-shell gradle --project-dir kotlin --no-daemon :ui:jvmTest

# Rewrite this operating system's Gradle lock, after changing a library or plugin version. Linux
# resolves the Android app and the desktop into one file, a Mac the iOS framework into another, so
# a change to what both use wants this run on both. Needs the network.
lock:
    @just {{ if os() == 'macos' { 'ios' } else { 'android' } }} inputs
    @nix develop .#gradle-lock --command scripts/gradle-lock.sh

# Upgrade the Rust dependencies within their declared requirements. Rewrites `Cargo.lock`, so it needs the network.
upgrade-cargo *args:
    @just in-shell cargo update {{ args }}
