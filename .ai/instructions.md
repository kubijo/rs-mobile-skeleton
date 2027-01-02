# Agent instructions

## Layout

- Keep agent entry points (`AGENTS.md`, `CLAUDE.md`) as relative symlinks to this file.
- `app.toml` is the one source for the app's name, identifier, version and platform levels. Never restate one of its
  values; add it there and derive it.
- `crates/core` holds all state and logic and does no I/O. It takes events and returns the effects it wants performed.
- `apps/ui` holds every screen. A platform adds only what cannot be shared, behind an interface that module declares.
- Generated files (bindings, native libraries, Xcode projects, derived config) are never committed. Put disposable
  output under `.tmp/`.

## Types

- A value with a meaning of its own gets a type of its own: a length, an angle, a signal strength, an identifier, a key,
  a colour. The test: if another value of the same raw type could stand in its place by mistake, the compiler has to
  refuse it. A plain count, or text that is only shown, may stay raw.
- Use a type that exists, such as `Duration`, before writing one.
- Name the unit in the type's constructors and accessors, and give it only the operations that make sense for it.
- Convert to and from raw values only at the edge: a platform's API, a file, a wire format.
- Keep the type across the bindings with `uniffi::custom_type!` and `crates/core/uniffi.toml`, as the platform's own
  where it has one. `Colour`, which is Compose's `Color` in Kotlin, is the pattern.
- Only `Swatch` holds literal colours. `Theme` takes or mixes each from it and names it by purpose, and views use
  `LocalTheme`. If a colour is missing, add a purpose.

## Interaction

- Drive an app or a device by what it calls things: a text, a label, a role or an identifier from its accessibility
  tree. Never tap a position read off a picture. If something has no name, give it one.

## Tooling

- Every tool comes from the flake. Do not assume one is installed on the host.
- Formatting and linting go through `nix-tools`. Every file type is claimed in `infra/nix/project.nix`, or excluded
  there with a reason.
- Pin the Rust toolchain to a version in `rust-toolchain.toml`, never to `stable`.
- In each Nix module, inherit builtin names once at the top with `inherit (builtins)` and use them throughout.

## Shell commands and scripts

- Unless explicitly instructed to, never force-push, and never propose, offer or ask about it, in any form: `--force`,
  `--force-with-lease`, a `+` refspec, or through `gh`. Force-pushing is always the user's own to do. If a branch has
  diverged from its remote, state that as an observation and stop.
- Never create or modify files, tests included, with heredocs, multiline `python -c` or `bash -c`, or piped inline
  scripts.
- Prefer existing commands and `just` recipes.
- Always join a `just` module and its recipe with `::`, as in `just dev::validate`, never with a space. This holds
  everywhere: commands, recipes, scripts, CI, docs, comments and messages.
- Give each `just` recipe exactly one comment line, because `just --list` shows only the last one.
- Write a script with real logic in typed Python, with `tyro` for its options. Its dependencies go in `pyproject.toml`.
- Before a long-running or heavy command, show it and wait for the user to choose who runs it. Silence is not approval.
- Run a heavy command, such as a build, an emulator or a decompiler, in a unit of its own with caps on memory and CPU,
  so that if it runs out of memory only it dies, not the session that started it. With systemd that is
  `systemd-run --user --scope --collect` with `-p MemoryMax=8G`, `-p MemorySwapMax=0`, `-p CPUQuota=800%` (eight cores)
  and `-p OOMPolicy=kill`. Fit the numbers to the job and to what is free. A tool's own limit, such as `-Xmx`, covers
  only part of what it uses, so rely on it alone only where the system offers nothing better, as on macOS.
- A daemon that is already running works outside the unit. Turn it off, as with Gradle's `--no-daemon`, or limit it on
  its own side, as with Nix's `--max-jobs` and `--cores`.
- Do not commit or push unless explicitly requested.
- Keep CI YAML declarative. Put orchestration and branching in `just` recipes; pass parameters from the workflow.

## Documentation

- Markdown tables must fit within 120 source columns, including padding and pipe characters.
