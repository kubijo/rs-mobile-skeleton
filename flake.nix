{
  description = "A Rust core under one Compose Multiplatform view, shown by Android and iOS, bound with UniFFI";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    nix-tools.url = "github:kubijo/nix-tools/v0.16.0";
    pyproject-nix.follows = "nix-tools/pyproject-nix";
    uv2nix.follows = "nix-tools/uv2nix";
    pyproject-build-systems.follows = "nix-tools/pyproject-build-systems";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    # Keeps its own nixpkgs, for the Gradle its author tested it with.
    gradle2nix.url = "github:tadfisher/gradle2nix/v2";
    crane.url = "github:ipetkov/crane/v0.24.0";
    # The bindings' generator. The library its output calls
    # is a Gradle dependency, and must be of the same version.
    oxikt-src = {
      url = "github:UbiqueInnovation/oxikt/v1.5.0";
      flake = false;
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      nix-tools,
      pyproject-nix,
      uv2nix,
      pyproject-build-systems,
      rust-overlay,
      gradle2nix,
      crane,
      oxikt-src,
    }:
    let
      inherit (builtins) fromTOML readFile;
      inherit (nixpkgs) lib;

      app = fromTOML (readFile ./app.toml);

      # nixpkgs 26.11 dropped x86_64-darwin.
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "aarch64-darwin"
      ];

      perSystem = lib.genAttrs systems (
        system:
        let
          pkgs = import nixpkgs {
            inherit system;
            overlays = [ rust-overlay.overlays.default ];
            # Both for the Android SDK.
            config = {
              allowUnfree = true;
              android_sdk.accept_license = true;
            };
          };

          python = import ./infra/nix/python.nix {
            inherit
              lib
              pkgs
              pyproject-nix
              uv2nix
              pyproject-build-systems
              ;
          };
          android = import ./infra/nix/android-sdk.nix { inherit lib pkgs app; };
          rust = import ./infra/nix/rust.nix {
            inherit
              lib
              pkgs
              crane
              oxikt-src
              app
              ;
          };
          platformInputs = import ./infra/nix/platform-inputs.nix {
            inherit
              lib
              pkgs
              app
              android
              rust
              ;
          };
          gradle = import ./infra/nix/gradle.nix {
            inherit
              lib
              pkgs
              gradle2nix
              android
              ;
          };
          flipper = import ./infra/nix/flipper.nix { inherit lib pkgs; };
          stella = import ./infra/nix/stella.nix { inherit lib pkgs python; };
          project = import ./infra/nix/project.nix {
            inherit
              self
              lib
              pkgs
              nix-tools
              python
              ;
            rustToolchain = rust.toolchain;
          };
          shells = import ./infra/nix/shells.nix {
            inherit
              lib
              pkgs
              android
              gradle
              project
              python
              ;
            rustToolchain = rust.toolchain;
          };
        in
        {
          inherit (project) formatter apps;
          checks = project.checks // rust.checks;
          packages =
            rust.packages
            // platformInputs.packages
            // gradle.packages
            // flipper.packages
            // stella.packages
            // {
              gh-pr-artifact = pkgs.callPackage ./infra/nix/gh-pr-artifact.nix { };
            };
          devShells = shells // {
            flipper = flipper.shell;
            stella = stella.shell;
          };
        }
      );
      pick = output: lib.mapAttrs (_: outputs: outputs.${output}) perSystem;
    in
    {
      formatter = pick "formatter";
      checks = pick "checks";
      apps = pick "apps";
      packages = pick "packages";
      devShells = pick "devShells";
    };
}
