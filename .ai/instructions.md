# Agent instructions

## Layout

- Keep agent entry points (`AGENTS.md`, `CLAUDE.md`) as relative symlinks to this file.
- `app.toml` is the one source for the app's name, identifier, version and platform levels. Never restate one of its
  values in a platform project; add it to `app.toml` and derive it.
- `crates/core` holds all state and logic and does no I/O. It takes events and returns the effects it wants performed.
  Whoever shows it performs the effects and sends the results back as events.
- `kotlin/ui` holds every screen, once, for every platform. A platform adds only what cannot be shared, behind an
  interface that module declares. Do not put a screen in a platform's own code.
- Generated files (bindings, native libraries, Xcode projects, derived config) are never committed. Put disposable
  output under `.tmp/`.

## Tooling

- Every tool comes from the flake. Do not add a tool by any other route, and do not assume one is installed on the host.
- Formatting and linting go through `nix-tools`. A file type no formatter claims is an error: claim it or exclude it in
  `flake.nix` with a reason.
- Pin the Rust toolchain to a version in `rust-toolchain.toml`, never to `stable`.

## Nix style

- In each Nix module, inherit builtin names once at the top with `inherit (builtins)` and use them throughout.

## Shell commands and scripts

- Never use heredocs to create or modify code, including for Python, shell scripts, file creation, or tests.
- Prefer existing commands and `just` recipes.
- Do not evade this rule with multiline `python -c`, `bash -c`, or piped inline scripts.
- Before running a long-running or heavy command, show the exact command and wait for the user to choose whether you run
  it or they do. Silence is not approval.
- Do not commit or push unless explicitly requested.

## CI

- Keep CI YAML declarative. Put orchestration and branching in `just` recipes; pass parameters from the workflow.

## Documentation

- Markdown tables must fit within 120 source columns, including padding and pipe characters.
