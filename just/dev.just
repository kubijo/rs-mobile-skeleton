# Development: checks, formatting, tests and generated bindings. Recipes run from the repo root.
set working-directory := '..'

import 'common.just'

# Reformat the whole repo.
format *args:
    @nix run .#format -- {{ args }}

# Lint the whole repo.
lint *args:
    @nix run .#lint -- {{ args }}

# Everything the gate checks: formatting, repo lint, clippy and the tests.
validate:
    @nix run .#validate

# Lint the Rust code.
clippy *args:
    @just in-shell cargo clippy --workspace --all-targets {{ args }} -- -D warnings

# Run the core's tests. They need no device, simulator or emulator.
test *args:
    @just in-shell cargo test --workspace {{ args }}

# Build the core for the host; the binding generator reads its metadata from this library.
[private]
host-library:
    @just in-shell cargo build --package skeleton-core

# Generate the bindings for LANGUAGE (swift or kotlin) into OUT.
bindings LANGUAGE OUT: host-library
    @just in-shell cargo run --quiet --package uniffi-bindgen -- generate \
        --library "{{ if os() == 'macos' { '.tmp/target/debug/libskeleton_core.dylib' } else { '.tmp/target/debug/libskeleton_core.so' } }}" \
        --language {{ LANGUAGE }} \
        --no-format \
        --out-dir {{ OUT }}

# Print one value from `app.toml`, by its `section.key` name.
config KEY:
    @just in-shell cargo run --quiet --package app-config -- get {{ KEY }}

# Render the app icon that `app.toml` names as a square PNG of SIZE pixels at OUT.
icon SIZE OUT:
    @mkdir -p "$(dirname {{ OUT }})"
    @just in-shell resvg --width {{ SIZE }} --height {{ SIZE }} "$(just dev config icon.source)" {{ OUT }}

# Report which tracked files no formatter, linter or test covers.
coverage *args:
    @nix run .#coverage -- {{ args }}

# Report newer versions of the Nix inputs, the Rust dependencies and the CI actions. Needs the network.
outdated *args:
    @nix run .#outdated -- {{ args }}

# Upgrade the Nix inputs.
upgrade-nix *args:
    @nix flake update {{ args }}

# Upgrade the Rust dependencies within their declared requirements.
upgrade-cargo *args:
    @just in-shell cargo update {{ args }}
