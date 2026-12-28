# The Android SDK, at the levels `app.toml` names.
{
  lib,
  pkgs,
  app,
}:
let
  inherit (builtins) toString;
  inherit (pkgs.stdenv) hostPlatform;
  inherit (app.android) compile_sdk compile_sdk_minor;

  # In the SDK's own naming: `37`, or `37.1` for a minor release.
  platform =
    toString compile_sdk + lib.optionalString (compile_sdk_minor != 0) ".${toString compile_sdk_minor}";
  # Without the minor release: of 37.1 there are
  # only images with 16 KB memory pages.
  emulatorPlatform = "${toString compile_sdk}.0";
  # The emulator runs its host's own CPU.
  abi = if hostPlatform.isAarch64 then "arm64-v8a" else "x86_64";
  # With Google's launcher and apps, as on a real phone.
  # `default` is less than half the download, but bare.
  image = "google_apis";
in
{
  # Google ships no SDK build tools for Linux on ARM.
  supported = hostPlatform.system != "aarch64-linux";

  systemImage = "system-images;android-${emulatorPlatform};${image};${abi}";

  # The emulator and its image are a large download.
  sdkFor =
    { emulator }:
    let
      package =
        (pkgs.androidenv.composeAndroidPackages (
          {
            platformVersions = [ platform ];
            buildToolsVersions = [ app.android.build_tools ];
            includeNDK = true;
            ndkVersions = [ app.android.ndk ];
          }
          // lib.optionalAttrs emulator {
            platformVersions = lib.unique [
              platform
              emulatorPlatform
            ];
            includeEmulator = true;
            includeSystemImages = true;
            systemImageTypes = [ image ];
            abiVersions = [ abi ];
          }
        )).androidsdk;
      home = "${package}/libexec/android-sdk";
    in
    {
      inherit package home;
      aapt2 = "${home}/build-tools/${app.android.build_tools}/aapt2";
    };
}
