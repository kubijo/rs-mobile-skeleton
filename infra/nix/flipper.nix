# The Flipper Zero bridge app and the tool that builds it.
#
# Left to itself the tool downloads the SDK and a compiler.
# Here both are fetched by hash, for one firmware release.
{ lib, pkgs }:
let
  firmware = "unlshd-098";
  # The one kind of machine the compiler is fetched for.
  pinned = pkgs.stdenv.hostPlatform.system == "x86_64-linux";

  wheel =
    {
      pname,
      version,
      hash,
      dependencies ? [ ],
    }:
    pkgs.python3Packages.buildPythonPackage {
      inherit pname version dependencies;
      format = "wheel";
      src = pkgs.fetchPypi {
        inherit pname version hash;
        format = "wheel";
        dist = "py3";
        python = "py3";
      };
    };
  mslex = wheel {
    pname = "mslex";
    version = "1.3.0";
    hash = "sha256-xwdLNHIBs0ZvwHfFaS+86bX2KmOlH1N6U/u9Au/y7qQ=";
  };
  oslex = wheel {
    pname = "oslex";
    version = "2.0.0";
    hash = "sha256-8cKUQHKq/LBrbuimwBjZ67in9D188LZjC09de+RfauQ=";
    dependencies = [ mslex ];
  };
  ufbt = wheel {
    pname = "ufbt";
    version = "0.2.6";
    hash = "sha256-7jtXiLQDRpSupZT9RHd+q0BJlo2UxfOa2T34sF2MiEk=";
    dependencies = [ oslex ];
  };

  sdk = pkgs.fetchurl {
    url = "https://unleashedflip.com/fw/${firmware}/flipper-z-f7-sdk-${firmware}.zip";
    sha256 = "0bf7890db76aa8422816eb3efda02d4ce4b35b79f872831ec00137278e827033";
  };
  toolchain = pkgs.stdenv.mkDerivation {
    pname = "flipper-toolchain";
    version = "39";
    src = pkgs.fetchurl {
      url = "https://update.flipperzero.one/builds/toolchain/gcc-arm-none-eabi-12.3-x86_64-linux-flipper-39.tar.gz";
      sha256 = "c044c59233f66f6efcf854affe2d5e09dbad04d68709d513bc760b1d98895853";
    };
    nativeBuildInputs = [ pkgs.autoPatchelfHook ];
    buildInputs = [
      pkgs.stdenv.cc.cc.lib
      pkgs.zlib
      pkgs.ncurses
    ];
    # Its debugger and flashing tools, unused here, need more libraries.
    autoPatchelfIgnoreMissingDeps = true;
    dontConfigure = true;
    dontBuild = true;
    dontStrip = true;
    # Where the firmware's scripts look for it.
    installPhase = ''
      mkdir -p $out/toolchain
      cp -r . $out/toolchain/x86_64-linux
    '';
  };
in
{
  # Installing the app needs the USB port, so it happens
  # in this shell, with the same pinned SDK and compiler.
  shell = pkgs.mkShell (
    {
      packages = [
        pkgs.just
        ufbt
      ];
    }
    // lib.optionalAttrs pinned {
      FLIPPER_SDK = sdk;
      FBT_TOOLCHAIN_PATH = toolchain;
      FBT_NO_SYNC = 1;
    }
  );

  packages = lib.optionalAttrs pinned {
    lab-bridge = pkgs.stdenv.mkDerivation {
      pname = "lab-bridge";
      version = firmware;
      src = ../../firmware/flipper/lab_bridge;
      nativeBuildInputs = [ ufbt ];
      dontConfigure = true;
      buildPhase = ''
        export HOME=$TMPDIR
        export UFBT_HOME=$TMPDIR/ufbt
        export FBT_TOOLCHAIN_PATH=${toolchain}
        export FBT_NO_SYNC=1
        ufbt update --local ${sdk} --hw-target f7
        ufbt
      '';
      installPhase = ''
        mkdir -p $out
        cp dist/*.fap $out/
      '';
    };
  };
}
