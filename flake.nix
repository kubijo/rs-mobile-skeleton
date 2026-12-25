{
  description = "A Rust core with native SwiftUI and Jetpack Compose shells, bound with UniFFI";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    nix-tools.url = "github:kubijo/nix-tools/v0.16.0";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      nix-tools,
      rust-overlay,
    }:
    let
      inherit (builtins) fromTOML readFile toString;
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
          android = pkgs.androidenv.composeAndroidPackages {
            platformVersions = [ (toString app.android.compile_sdk) ];
            buildToolsVersions = [ app.android.build_tools ];
            includeNDK = true;
          };
          androidSdk = "${android.androidsdk}/libexec/android-sdk";

          project = nix-tools.lib.configure {
            inherit system;
            src = self;
            # The SVG formatter runs on it; nothing else here does.
            nodejs = pkgs.nodejs_24;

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

            # `nix run .#outdated`: newer Nix inputs, Rust dependencies and CI actions.
            outdated = {
              cargo = true;
              githubActions = true;
            };
          };
        in
        {
          inherit (project) formatter checks apps;

          devShell = pkgs.mkShell (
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
                  pkgs.gradle_8
                ]
                # Generates the Xcode project. Xcode itself is the one tool Nix cannot provide.
                ++ lib.optional pkgs.stdenv.hostPlatform.isDarwin pkgs.xcodegen;
            }
            // lib.optionalAttrs hasAndroid {
              # `adb`, for installing and starting the app.
              shellHook = ''
                export PATH="${androidSdk}/platform-tools:$PATH"
              '';
              ANDROID_HOME = androidSdk;
              # Deprecated, but a host that still sets it to another SDK stops the build.
              ANDROID_SDK_ROOT = androidSdk;
              # cargo-ndk finds the cross-compilers here.
              ANDROID_NDK_HOME = "${androidSdk}/ndk-bundle";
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
        }
      );

      pick = attr: lib.mapAttrs (_: perSystem: perSystem.${attr}) each;
    in
    {
      formatter = pick "formatter";
      checks = pick "checks";
      apps = pick "apps";
      devShells = lib.mapAttrs (_: perSystem: { default = perSystem.devShell; }) each;
    };
}
