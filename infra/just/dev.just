set working-directory := '../..'

import 'common.just'

# This machine, as Nix names it.
system := arch() + '-' + if os() == 'macos' { 'darwin' } else { os() }

# Reformat the whole repo.
format *args:
    @nix run .#format -- {{ args }}

# Lint the whole repo.
lint *args:
    @nix run .#lint -- {{ args }}

# Run everything the gate checks: formatting, lint, clippy and the tests.
validate:
    @nix run .#validate

# Lint the Rust code.
lint-rust:
    @nix build --no-link --print-build-logs .#checks.{{ system }}.clippy

# Run the Rust tests.
test-rust:
    @nix build --no-link --print-build-logs .#checks.{{ system }}.tests

# Test the shared screens without opening a window, and leave a picture of each in `apps/ui/build/screens`.
test-screens:
    @just {{ if os() == 'macos' { 'ios' } else { 'android' } }}::inputs
    @just in-shell gradle --project-dir apps --no-daemon :ui:jvmTest

# Report which tracked files no formatter, linter or test covers.
coverage *args:
    @nix run .#coverage -- {{ args }}

# Give an editor's Kotlin language server the flake's Gradle and the build's inputs.
editor:
    @just {{ if os() == 'macos' { 'ios' } else { 'android' } }}::inputs
    @nix build .#editor-gradle --out-link .tmp/editor-gradle
    @mkdir -p apps/gradle/wrapper
    @install -m 644 .tmp/editor-gradle/gradle-wrapper.properties apps/gradle/wrapper/

# Generate the core's Kotlin bindings into `.tmp/bindings`.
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

# Report newer versions of the Nix inputs, the Rust and Python dependencies and the CI actions.
outdated *args:
    @nix run .#outdated -- {{ args }}

# Upgrade the Nix inputs.
upgrade-nix *args:
    @nix flake update {{ args }}

# Upgrade the Rust dependencies within their declared requirements.
upgrade-cargo *args:
    @just in-shell cargo update {{ args }}

# Upgrade the Python dependencies within their declared requirements.
upgrade-python *args:
    @nix develop --command uv lock --upgrade {{ args }}

# Rewrite this system's Gradle lock, after changing a version in `apps/gradle/libs.versions.toml`.
lock:
    @just android::inputs {{ if os() == 'macos' { 'ios::inputs' } else { '' } }}
    @nix develop .#gradle-lock --command infra/scripts/gradle-lock.py
