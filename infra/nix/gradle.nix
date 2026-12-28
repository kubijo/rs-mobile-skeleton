# Gradle, offline against a repository Nix fetches from the lock.
{
  lib,
  pkgs,
  gradle2nix,
  android,
}:
let
  inherit (pkgs.stdenv.hostPlatform) system isDarwin;

  repository = gradle2nix.builders.${system}.buildMavenRepo {
    lockFile = if isDarwin then ../../apps/gradle.darwin.lock else ../../apps/gradle.linux.lock;
  };

  # gradle2nix's own, as of its commit 30cfe58,
  # makes two calls that Gradle 10 removes.
  initScript = pkgs.runCommand "init.gradle" { } ''
    substitute ${repository.gradleInitScript} $out \
      --replace-fail "repo.setArtifactUrls(new HashSet<URI>())" "" \
      --replace-fail "repo.url '" "repo.url = '"
  '';

  # The Java the Android plugin is tested on;
  # nixpkgs starts Gradle on its newest.
  jdk = pkgs.jdk21;

  # An editor's language server runs the build itself,
  # outside the development shell and without its settings.
  # So they are packed into Gradle's own archive,
  # which a wrapper file names as the project's Gradle.
  forEditor =
    let
      inherit (pkgs.gradle_9.unwrapped) src version;
      sdk = android.sdkFor { emulator = false; };
      properties = pkgs.writeText "gradle.properties" ''
        org.gradle.java.home=${jdk}
        android.aapt2FromMavenOverride=${sdk.aapt2}
        systemProp.android.home=${sdk.home}
      '';
      wrapper = pkgs.writeText "gradle-wrapper.properties" ''
        distributionBase=PROJECT
        distributionPath=../.tmp/gradle-wrapper
        distributionUrl=file://@out@/gradle-${version}-bin.zip
        zipStoreBase=PROJECT
        zipStorePath=../.tmp/gradle-wrapper
      '';
    in
    pkgs.runCommand "skeleton-editor-gradle" { nativeBuildInputs = [ pkgs.zip ]; } ''
      mkdir -p $out gradle-${version}/init.d
      cp --preserve=timestamps ${initScript} gradle-${version}/init.d/nix.gradle
      cp --preserve=timestamps ${properties} gradle-${version}/gradle.properties
      cp --no-preserve=mode ${src} $out/gradle-${version}-bin.zip
      # Uncompressed, so that Nix sees the store paths in them.
      zip -0 -X $out/gradle-${version}-bin.zip \
        gradle-${version}/init.d/nix.gradle gradle-${version}/gradle.properties
      substitute ${wrapper} $out/gradle-wrapper.properties --subst-var out
    '';

  # What Kotlin's compiler for iOS downloads on its first run.
  # That run names the new pair when Kotlin's version moves.
  konan = {
    "llvm-21-aarch64-macos-essentials-97" = pkgs.fetchurl {
      url = "https://download.jetbrains.com/kotlin/native/resources/llvm/21-aarch64-macos/llvm-21-aarch64-macos-essentials-97.tar.gz";
      hash = "sha256-Yv148JA1OqeyxmAa1vlb16CwVYsY+Gl4BDzIeDIbQIo=";
    };
    "libffi-3.3-1-macos-arm64" = pkgs.fetchurl {
      url = "https://download.jetbrains.com/kotlin/native/libffi-3.3-1-macos-arm64.tar.gz";
      hash = "sha256-jKAQKtW2JuixaZ8xGrCYNUqQFU6j5ElR8o690laGK6k=";
    };
  };
  konanPinned = system == "aarch64-darwin";
in
{
  inherit jdk;

  command = pkgs.writeShellScriptBin "gradle" ''
    exec ${lib.getExe pkgs.gradle_9} --offline --init-script ${initScript} "$@"
  '';

  # Rewrites the lock, which is the one time Gradle goes online.
  locker = gradle2nix.packages.${system}.gradle2nix;

  # Linked into place by `infra/scripts/konan-dependencies.sh`.
  konanEnv = lib.optionalAttrs konanPinned {
    KONAN_DEPENDENCIES = pkgs.runCommand "konan-dependencies" { } (
      ''
        mkdir -p $out
      ''
      + lib.concatStrings (
        lib.mapAttrsToList (name: archive: ''
          tar -xzf ${archive} -C $out
          test -d $out/${name}
        '') konan
      )
    );
  };

  packages =
    lib.optionalAttrs android.supported { editor-gradle = forEditor; }
    // lib.optionalAttrs konanPinned {
      konan-llvm = konan."llvm-21-aarch64-macos-essentials-97";
      konan-libffi = konan."libffi-3.3-1-macos-arm64";
    };
}
