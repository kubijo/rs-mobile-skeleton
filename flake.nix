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
      inherit (nixpkgs) lib;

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
          };
          # The one toolchain, with the phone targets `rust-toolchain.toml` lists.
          rustToolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;

          project = nix-tools.lib.configure {
            inherit system;
            src = self;

            format = {
              # `onUnmatched = "fatal"`, so whatever no formatter claims has to be named here.
              exclude = [
                # Kept as received.
                "LICENSE-APACHE"
                "LICENSE-MIT"
              ];
              # nixpkgs' rustfmt would drag in a second toolchain beside the pinned one.
              rust = {
                exe = lib.getExe' rustToolchain "rustfmt";
                configFile = ./rustfmt.toml;
              };
            };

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

          devShell = pkgs.mkShell {
            packages = project.packages ++ [
              pkgs.just
              rustToolchain
            ];
          };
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
