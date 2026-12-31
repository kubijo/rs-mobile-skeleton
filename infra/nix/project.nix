# Formatting, linting, and the audit that no file escapes them.
{
  self,
  lib,
  pkgs,
  nix-tools,
  python,
  rustToolchain,
}:
let
  inherit (builtins) map;
  inherit (pkgs.stdenv.hostPlatform) system;
  toolPkgs = nix-tools.lib.toolPkgsFor system;
  # swiftlint parses through Xcode's SourceKit, which
  # Nix's stand-in for the Apple SDK, as a dev shell sets it, hides.
  swiftlint = pkgs.writeShellScriptBin "swiftlint" ''
    unset DEVELOPER_DIR SDKROOT
    exec ${lib.getExe toolPkgs.swiftlint} "$@"
  '';

  licences = [
    "LICENSE-APACHE"
    "LICENSE-MIT"
  ];
  # Gradle's settings, Apple's property lists,
  # the Flipper app's manifest, and the Stella's
  # sketch file, which holds only a comment.
  unreadable = [
    "gradle.properties"
    "*.entitlements"
    "*.fam"
    "*.ino"
  ];
  c = [
    "*.c"
    "*.cpp"
    "*.h"
  ];
  kotlin = [
    "*.kt"
    "*.kts"
  ];
  swift = [ "*.swift" ];
in
nix-tools.lib.configure {
  inherit system;
  src = self;
  # For the SVG formatter.
  nodejs = pkgs.nodejs_24;
  # nix-tools leaves manifests to `cargo add`;
  # these are written by hand.
  unexclude = [ "Cargo.toml" ];

  format = {
    exclude = licences ++ unreadable;
    # nixpkgs' rustfmt would bring a second toolchain.
    rust = {
      exe = lib.getExe' rustToolchain "rustfmt";
      configFile = ../../rustfmt.toml;
    };
    xml = true;
    # svgo optimises as it formats, and puts all on one line unless told not to.
    svg.extraOptions = [
      "--multipass"
      "--pretty"
      "--indent=4"
    ];
    python = true;
    ignoreFile.patterns = [ "**/.gitignore" ];
    extraFormatters = {
      c = {
        # The wrapped one needs tools a sandbox does not have.
        command = lib.getExe' pkgs.llvmPackages.clang-unwrapped "clang-format";
        options = [
          "-i"
          "--style={BasedOnStyle: LLVM, IndentWidth: 4, ColumnLimit: 100}"
        ];
        includes = c;
        cacheInputs = [ ];
      };
      kotlin = {
        command = lib.getExe toolPkgs.ktfmt;
        options = [ "--kotlinlang-style" ];
        includes = kotlin;
        cacheInputs = [ ];
      };
      swift = {
        command = lib.getExe' toolPkgs.swiftformat "swiftformat";
        includes = swift;
        cacheInputs = [ ];
      };
    };
  };

  lint = {
    xml = true;
    python = true;
    basedpyright.projects.scripts = {
      configFile = "pyproject.toml";
      python = python.environment;
    };
    links = true;
    extraCheckers.swift = {
      command = lib.getExe swiftlint;
      options = [
        "lint"
        "--strict"
        "--quiet"
        # A sandbox has no home directory to keep it in.
        "--no-cache"
        "--config"
        "${../../apps/ios/swiftlint.yml}"
      ];
      includes = swift;
      batch = true;
    };
    # detekt reads a source tree, not a list of files.
    extraProjectCheckers.kotlin = {
      command = lib.getExe toolPkgs.detekt;
      options = [
        "--input"
        "apps"
        "--build-upon-default-config"
        "--config"
        "${../../apps/detekt.yml}"
      ];
    };
  };

  validate.steps =
    map
      (name: {
        inherit name;
        run = "nix build --no-link --print-build-logs .#checks.${system}.${name}";
      })
      [
        "clippy"
        "tests"
      ];

  coverage = {
    required = [
      "format"
      "lint"
    ];
    checkerKinds.swift = "semantic";
    projectChecks = {
      "lint:kotlin" = {
        includes = kotlin;
        kind = "semantic";
        description = "detekt over the Kotlin project";
      };
      "lint:basedpyright-scripts" = {
        includes = [ "infra/scripts/*.py" ];
        kind = "semantic";
        description = "basedpyright at its strictest";
      };
      "validate:clippy" = {
        includes = [ "*.rs" ];
        kind = "semantic";
        description = "Clippy with its pedantic lints";
      };
      "validate:tests" = {
        includes = [ "*.rs" ];
        kind = "test";
        description = "The workspace's unit tests";
      };
    };
    exceptions = [
      {
        includes = licences;
        reason = "Licence texts, kept as received";
      }
      {
        includes = [ "*.lock" ];
        reason = "Generated locks, validated by Nix and Cargo";
      }
      {
        includes = [
          "AGENTS.md"
          "CLAUDE.md"
        ];
        reason = "Symlinks to .ai/instructions.md, which is covered";
      }
      {
        includes = [ ".editorconfig" ] ++ unreadable;
        reason = "No formatter or linter here reads these formats";
      }
      {
        includes = [
          "*.toml"
          "*.json"
          "*.svg"
          "*.just"
          "justfile"
          ".gitignore"
        ];
        stages = [ "lint" ];
        reason = "Formatted; no linter is configured, and the tool that reads each one parses it";
      }
      {
        includes = c;
        stages = [ "lint" ];
        reason = "Formatted; no linter is configured, and each bridge's own build compiles them";
      }
    ];
  };

  outdated = {
    cargo = true;
    uv = true;
    githubActions = true;
  };
}
