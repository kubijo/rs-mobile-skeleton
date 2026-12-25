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

          # Packaged for fewer systems than the rest; where it is missing, Swift goes unformatted
          # rather than the whole formatter failing to evaluate.
          hasSwiftFormat = lib.meta.availableOn pkgs.stdenv.hostPlatform toolPkgs.swiftformat;

          project = nix-tools.lib.configure {
            inherit system;
            src = self;

            format = {
              # `onUnmatched = "fatal"`, so whatever no formatter claims has to be named here.
              exclude = [
                # Kept as received.
                "LICENSE-APACHE"
                "LICENSE-MIT"
                # Gradle's own format; no formatter here reads it.
                "gradle.properties"
              ]
              ++ lib.optional (!hasSwiftFormat) "*.swift";
              # nixpkgs' rustfmt would drag in a second toolchain beside the pinned one.
              rust = {
                exe = lib.getExe' rustToolchain "rustfmt";
                configFile = ./rustfmt.toml;
              };
              xml = true;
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
              }
              // lib.optionalAttrs hasSwiftFormat {
                swift = {
                  command = lib.getExe' toolPkgs.swiftformat "swiftformat";
                  includes = [ "*.swift" ];
                  cacheInputs = [ ];
                };
              };
            };

            lint.xml = true;

            validate = {
              runtimeInputs = [ rustToolchain ];
              steps = [
                "cargo clippy --workspace --all-targets -- -D warnings"
                "cargo test --workspace"
              ];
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
                ]
                ++ lib.optionals hasAndroid [
                  pkgs.cargo-ndk
                  pkgs.gradle_8
                ]
                # Generates the Xcode project. Xcode itself is the one tool Nix cannot provide.
                ++ lib.optional pkgs.stdenv.hostPlatform.isDarwin pkgs.xcodegen;
            }
            // lib.optionalAttrs hasAndroid {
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
