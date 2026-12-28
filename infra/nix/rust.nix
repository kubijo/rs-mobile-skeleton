# The Rust workspace: the core for any target,
# and for this machine the checks, the tools
# and the Kotlin bindings.
{
  lib,
  pkgs,
  crane,
  oxikt-src,
  app,
}:
let
  toolchain = pkgs.rust-bin.fromRustupToolchainFile ../../rust-toolchain.toml;
  craneLib = (crane.mkLib pkgs).overrideToolchain (_: toolchain);

  # Only what Cargo reads, so that no other edit rebuilds Rust.
  src = lib.fileset.toSource {
    root = ../../.;
    fileset = lib.fileset.unions [
      ../../Cargo.toml
      ../../Cargo.lock
      ../../app.toml
      ../../crates
      # Tests hold these to what the crates say.
      ../../assets/icon.svg
      ../../assets/tabs
      ../../firmware/flipper/lab_bridge/lab_ids.h
      ../../firmware/stella/lab_bridge/lab_ids.h
    ];
  };

  # crane links each crate into place. UniFFI's generator finds its templates
  # by walking up from its own sources, which a link breaks, so these are copies.
  vendor =
    src:
    let
      linked = craneLib.vendorCargoDeps { inherit src; };
    in
    pkgs.runCommand "vendor-cargo-deps-copied" { } ''
      cp -rL ${linked} $out
      chmod -R u+w $out
      substituteInPlace $out/config.toml --replace-fail ${linked} $out
    '';

  args = {
    inherit src;
    cargoVendorDir = vendor src;
    version = app.app.version;
    strictDeps = true;
    doCheck = false;
  };

  # The core for one Rust target, as `lib/libskeleton_core.EXTENSION`.
  coreFor =
    {
      target,
      crateType,
      extension,
      env ? { },
    }:
    let
      coreArgs = args // {
        inherit env;
        pname = "skeleton-core-${target}";
        buildPhaseCargoCommand = "cargoWithProfile rustc --locked --package skeleton-core --crate-type ${crateType} --target ${target}";
      };
    in
    craneLib.mkCargoDerivation (
      coreArgs
      // {
        cargoArtifacts = craneLib.buildDepsOnly coreArgs;
        doInstallCargoArtifacts = false;
        installPhaseCommand = ''
          mkdir -p $out/lib
          cp target/${target}/release/libskeleton_core.${extension} $out/lib/
        '';
      }
    );

  # Everything built for this machine shares
  # one set of compiled dependencies.
  hostArgs = args // {
    pname = "skeleton";
    # The release profile may trim the metadata
    # the binding generator reads.
    env.CARGO_PROFILE = "dev";
  };
  hostDeps = craneLib.buildDepsOnly (hostArgs // { doCheck = true; });
  withHostDeps = more: hostArgs // { cargoArtifacts = hostDeps; } // more;

  toolFrom =
    package: name:
    craneLib.buildPackage (withHostDeps {
      pname = name;
      cargoExtraArgs = "--locked --package ${package}";
      meta.mainProgram = name;
    });
  appConfig = lib.getExe (toolFrom "app-config" "app-config");

  # `app.toml`, validated, in the form each platform's build reads.
  config = pkgs.runCommand "skeleton-config" { } ''
    mkdir -p $out
    ${appConfig} --file ${../../app.toml} properties > $out/app.properties
    ${appConfig} --file ${../../app.toml} xcconfig > $out/App.xcconfig
  '';

  oxikt = craneLib.buildPackage {
    pname = "oxikt-bindgen";
    version = "1.5.0";
    src = oxikt-src;
    cargoVendorDir = vendor oxikt-src;
    cargoExtraArgs = "--locked --package uniffi_bindgen_kotlin_multiplatform";
    strictDeps = true;
    doCheck = false;
  };

  # Laid out as a Kotlin multiplatform module's
  # source sets, with the C headers iOS needs.
  #
  # `host/` holds the library they were read from,
  # which the desktop tests load.
  bindings = craneLib.mkCargoDerivation (withHostDeps {
    pname = "skeleton-bindings";
    buildPhaseCargoCommand = "cargoWithProfile build --locked --package skeleton-core";
    doInstallCargoArtifacts = false;
    installPhaseCommand = ''
      library=target/debug/libskeleton_core${pkgs.stdenv.hostPlatform.extensions.sharedLibrary}
      ${oxikt}/bin/uniffi-bindgen-kotlin-multiplatform \
        --library "$library" \
        --package-name skeleton.core \
        --out-dir "$out"
      mkdir -p $out/host
      cp "$library" $out/host/
    '';
  });
in
{
  inherit
    toolchain
    coreFor
    config
    bindings
    ;

  # The lab protocol's identifiers as `key=value` lines,
  # for the packaging that names them where no code runs.
  labIdentifiers = pkgs.runCommand "skeleton-lab-identifiers" { } ''
    ${lib.getExe (toolFrom "lab-protocol" "lab-identifiers")} > $out
  '';

  checks = {
    clippy = craneLib.cargoClippy (withHostDeps {
      cargoClippyExtraArgs = "--workspace --all-targets -- -D warnings";
    });
    tests = craneLib.cargoTest (withHostDeps {
      cargoTestExtraArgs = "--workspace";
      doCheck = true;
    });
  };

  packages = {
    inherit bindings config;
    lab-harness = toolFrom "lab-harness" "lab-harness";
  };
}
