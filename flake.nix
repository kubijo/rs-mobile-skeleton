{
  description = "A Rust core with native SwiftUI and Jetpack Compose shells, bound with UniFFI";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    nix-tools.url = "github:kubijo/nix-tools/v0.16.0";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    # Locks Gradle's libraries and plugins so that Nix fetches them, each by its hash.
    # It keeps its own nixpkgs: it is built with the Gradle its author tested it with.
    gradle2nix.url = "github:tadfisher/gradle2nix/v2";
  };

  outputs =
    {
      self,
      nixpkgs,
      nix-tools,
      rust-overlay,
      gradle2nix,
    }:
    let
      inherit (builtins)
        fromTOML
        pathExists
        readFile
        toString
        ;
      inherit (nixpkgs) lib;

      # The flake installs the Android SDK that `app.toml` names, so Gradle and Nix cannot disagree.
      app = fromTOML (readFile ./app.toml);

      # x86_64-darwin is absent because nixpkgs 26.11 dropped it.
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "aarch64-darwin"
      ];

      each = lib.genAttrs systems (
        system:
        let
          pkgs = import nixpkgs {
            inherit system;
            overlays = [ rust-overlay.overlays.default ];
            config = {
              # The Android SDK is the one unfree thing this flake asks for,
              # and Google's licence comes with it.
              allowUnfree = true;
              android_sdk.accept_license = true;
            };
          };
          toolPkgs = nix-tools.lib.toolPkgsFor system;

          # The one toolchain, with the phone targets `rust-toolchain.toml` lists.
          rustToolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;

          # Google ships no SDK build tools for Linux on ARM.
          hasAndroid = system != "aarch64-linux";
          androidPlatform = toString app.android.compile_sdk;
          # The emulator runs its host's own CPU.
          androidAbi = if pkgs.stdenv.hostPlatform.isAarch64 then "arm64-v8a" else "x86_64";
          # The plain Android image: smaller than Google's, and it draws its screen,
          # which the images made for automated tests do not.
          androidImage = "default";
          # The SDK for building, and with `emulator` also the pieces for running the app headless.
          androidSdkFor =
            { emulator }:
            let
              composition = pkgs.androidenv.composeAndroidPackages (
                {
                  platformVersions = [ androidPlatform ];
                  buildToolsVersions = [ app.android.build_tools ];
                  includeNDK = true;
                }
                // lib.optionalAttrs emulator {
                  includeEmulator = true;
                  includeSystemImages = true;
                  systemImageTypes = [ androidImage ];
                  abiVersions = [ androidAbi ];
                }
              );
            in
            composition.androidsdk;

          # Every library and plugin the Android build resolves, fetched by Nix from
          # `android/gradle.lock`. `just android lock` rewrites that file.
          gradleLock = ./android/gradle.lock;
          gradleLocked = pathExists gradleLock;
          gradleRepo = gradle2nix.builders.${system}.buildMavenRepo { lockFile = gradleLock; };
          # Gradle that sees that repository and nothing else: offline, with every repository
          # the build names pointed at the store.
          gradle =
            if gradleLocked then
              pkgs.writeShellScriptBin "gradle" ''
                exec ${lib.getExe pkgs.gradle_8} --offline --init-script ${gradleRepo.gradleInitScript} "$@"
              ''
            else
              pkgs.gradle_8;

          project = nix-tools.lib.configure {
            inherit system;
            src = self;
            # The SVG formatter runs on it; nothing else here does.
            nodejs = pkgs.nodejs_24;
            # nix-tools leaves manifests alone because `cargo add` writes them its own way;
            # these are written by hand, so they are formatted like every other TOML file.
            unexclude = [ "Cargo.toml" ];

            format = {
              # `onUnmatched = "fatal"`, so whatever no formatter claims has to be named here.
              exclude = [
                # Kept as received.
                "LICENSE-APACHE"
                "LICENSE-MIT"
                # Gradle's own format; no formatter here reads it.
                "gradle.properties"
              ];
              # nixpkgs' rustfmt would drag in a second toolchain beside the pinned one.
              rust = {
                exe = lib.getExe' rustToolchain "rustfmt";
                configFile = ./rustfmt.toml;
              };
              xml = true;
              svg = true;
              ignoreFile.patterns = [ "**/.gitignore" ];
              # nix-tools has no Kotlin or Swift entry.
              extraFormatters = {
                kotlin = {
                  command = lib.getExe toolPkgs.ktfmt;
                  options = [ "--kotlinlang-style" ];
                  includes = [
                    "*.kt"
                    "*.kts"
                  ];
                  cacheInputs = [ ];
                };
                swift = {
                  command = lib.getExe' toolPkgs.swiftformat "swiftformat";
                  includes = [ "*.swift" ];
                  cacheInputs = [ ];
                };
              };
            };

            lint = {
              xml = true;
              # Every relative link in the Markdown must lead to a file.
              links = true;
              extraCheckers.swift = {
                command = lib.getExe toolPkgs.swiftlint;
                options = [
                  "lint"
                  "--strict"
                  "--quiet"
                  # The cache would be written under a home directory a sandbox does not have.
                  "--no-cache"
                  "--config"
                  "${./ios/swiftlint.yml}"
                ];
                includes = [ "*.swift" ];
                batch = true;
              };
              # detekt reads a source tree rather than a list of files, so it runs once for the project.
              extraProjectCheckers.kotlin = {
                command = lib.getExe toolPkgs.detekt;
                options = [
                  "--input"
                  "android"
                  "--build-upon-default-config"
                  "--config"
                  "${./android/detekt.yml}"
                ];
              };
            };

            validate = {
              runtimeInputs = [ rustToolchain ];
              steps = [
                {
                  name = "clippy";
                  run = "cargo clippy --workspace --all-targets -- -D warnings";
                }
                {
                  name = "tests";
                  run = "cargo test --workspace";
                }
              ];
            };

            # `nix run .#coverage -- --check`: every tracked file is formatted and linted,
            # or is named below with the reason it is not.
            coverage = {
              required = [
                "format"
                "lint"
              ];
              checkerKinds.swift = "semantic";
              projectChecks = {
                "lint:kotlin" = {
                  includes = [
                    "*.kt"
                    "*.kts"
                  ];
                  kind = "semantic";
                  description = "detekt over the Android project";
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
                  includes = [
                    "LICENSE-APACHE"
                    "LICENSE-MIT"
                  ];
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
                  includes = [
                    ".editorconfig"
                    "gradle.properties"
                  ];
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
              ];
            };

            # `nix run .#outdated`: newer Nix inputs, Rust dependencies and CI actions.
            outdated = {
              cargo = true;
              githubActions = true;
            };
          };

          # The shell for building. With `ui` it also drives the apps: Maestro, and with
          # `emulator` the Android emulator and the image it boots, which are a large download
          # that building alone should not pay for.
          shellFor =
            {
              ui ? false,
              emulator ? false,
              lock ? false,
            }:
            let
              sdk = androidSdkFor { inherit emulator; };
              androidSdk = "${sdk}/libexec/android-sdk";
            in
            pkgs.mkShell (
              {
                packages =
                  project.packages
                  ++ [
                    pkgs.just
                    rustToolchain
                    # Renders the app icon for both platforms.
                    pkgs.resvg
                  ]
                  ++ lib.optionals hasAndroid [
                    pkgs.cargo-ndk
                    gradle
                  ]
                  # Rewrites `android/gradle.lock`, which is the one time Gradle goes online.
                  ++ lib.optional lock gradle2nix.packages.${system}.gradle2nix
                  # Generates the Xcode project. Xcode itself is the one tool Nix cannot provide.
                  ++ lib.optional pkgs.stdenv.hostPlatform.isDarwin pkgs.xcodegen
                  # Drives either app through `ui/flow.yaml` and records it.
                  ++ lib.optional ui pkgs.maestro;
              }
              // lib.optionalAttrs hasAndroid {
                # `adb`, and the SDK's own commands for creating and starting an emulator.
                shellHook = ''
                  export PATH="${androidSdk}/platform-tools:${sdk}/bin:$PATH"
                '';
                ANDROID_HOME = androidSdk;
                # Deprecated, but a host that still sets it to another SDK stops the build.
                ANDROID_SDK_ROOT = androidSdk;
                # cargo-ndk finds the cross-compilers here.
                ANDROID_NDK_HOME = "${androidSdk}/ndk-bundle";
                # What the emulator boots, in the SDK's own naming.
                ANDROID_SYSTEM_IMAGE = "system-images;android-${androidPlatform};${androidImage};${androidAbi}";
                # For `scripts/android-lock.sh`, which starts Gradle without the wrapper above.
                GRADLE_DIST = pkgs.gradle_8.unwrapped or pkgs.gradle_8;
                GRADLE_JDK = pkgs.jdk21;
                ANDROID_AAPT2 = "${androidSdk}/build-tools/${app.android.build_tools}/aapt2";
                GRADLE_OPTS = lib.concatStringsSep " " [
                  # nixpkgs starts Gradle 8 on a Java newer than it can compile build scripts on;
                  # this is the Java the build itself then runs on.
                  "-Dorg.gradle.java.home=${pkgs.jdk21}"
                  # The SDK is read-only and complete: the build must take aapt2 from it
                  # rather than download another.
                  "-Dorg.gradle.project.android.aapt2FromMavenOverride=${androidSdk}/build-tools/${app.android.build_tools}/aapt2"
                ];
              }
            );
        in
        {
          inherit (project) formatter checks apps;

          devShells = {
            default = shellFor { };
            android-ui = shellFor {
              ui = true;
              emulator = true;
            };
            ios-ui = shellFor { ui = true; };
            android-lock = shellFor { lock = true; };
          };
        }
      );

      pick = attr: lib.mapAttrs (_: perSystem: perSystem.${attr}) each;
    in
    {
      formatter = pick "formatter";
      checks = pick "checks";
      apps = pick "apps";
      devShells = pick "devShells";
    };
}
