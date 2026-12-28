# The Arduino Stella bridge sketch.
#
# Its build tool would download the compiler, the board's core
# and the libraries. Here each is fetched by hash.
{
  lib,
  pkgs,
  python,
}:
let
  # The one kind of machine the compiler is fetched for.
  pinned = pkgs.stdenv.hostPlatform.system == "x86_64-linux";

  # The release the core names: the core and the ranging library
  # both ship compiled archives built with it.
  compiler = pkgs.stdenv.mkDerivation {
    pname = "arduino-arm-none-eabi-gcc";
    version = "7-2017q4";
    src = pkgs.fetchurl {
      url = "https://downloads.arduino.cc/tools/gcc-arm-none-eabi-7-2017-q4-major-linux64.tar.bz2";
      sha256 = "96a029e2ae130a1210eaa69e309ea40463028eab18ba19c1086e4c2dafe69a6a";
    };
    nativeBuildInputs = [ pkgs.autoPatchelfHook ];
    buildInputs = [
      pkgs.stdenv.cc.cc.lib
      pkgs.zlib
    ];
    # Its debugger, unused here, needs more libraries.
    autoPatchelfIgnoreMissingDeps = true;
    dontConfigure = true;
    dontBuild = true;
    dontStrip = true;
    installPhase = ''
      mkdir -p $out
      cp -r . $out/
    '';
  };
  mbedCore = pkgs.fetchFromGitHub {
    owner = "arduino";
    repo = "ArduinoCore-mbed";
    rev = "4.6.0";
    hash = "sha256-/V4Wg93SRX8da49Wg1oZnolcZ6jufQEU1/4lzck2NqE=";
  };
  # The part every board's core shares.
  # A release of the core carries a copy, its repository does not.
  coreApi = pkgs.fetchFromGitHub {
    owner = "arduino";
    repo = "ArduinoCore-API";
    rev = "0f4e57ea193a00163ae59f0f0ff478feae7eb5db";
    hash = "sha256-9WRUSM9+MHa+akNpNI4mQPkOOVQLxL8TJaoEpRVXPWY=";
  };
  bluetooth = pkgs.fetchFromGitHub {
    owner = "arduino-libraries";
    repo = "ArduinoBLE";
    rev = "2.1.1";
    hash = "sha256-juw2Y9Mb2cm9kfxAHNqJNEz0Xb5xVlX5RHFYjtuuQcg=";
  };
  # Version 1.0.3; its repository has no tags.
  ranging = pkgs.fetchFromGitHub {
    owner = "Truesense-it";
    repo = "StellaUWB";
    rev = "9e5792ad65391f0cab07f9ebd5e3f18507b1a4fc";
    hash = "sha256-1YZJ5SMKM1/5pSFGITSz7FMLIoHxkUW/CwcQC91D26g=";
  };
  # nixpkgs wraps the tool so that compilers it downloads can run,
  # and that wrapper cannot start in a sandbox.
  arduinoCli = pkgs.arduino-cli.pureGoPkg or pkgs.arduino-cli;
in
{
  # For putting the sketch on the board.
  shell = pkgs.mkShell {
    packages = [
      pkgs.just
      pkgs.coreutils
      python.environment
      (pkgs.bossa-arduino or pkgs.bossa)
    ];
  };

  packages = lib.optionalAttrs pinned {
    stella-bridge = pkgs.stdenv.mkDerivation {
      pname = "stella-bridge";
      version = "1.0.3";
      src = ../../firmware/stella/lab_bridge;
      nativeBuildInputs = [ arduinoCli ];
      dontConfigure = true;
      # The tool finds cores and libraries in a sketchbook,
      # so one is laid out for it.
      #
      # It also runs a tag generator over the sketch file.
      # Any will do, since that file is empty.
      buildPhase = ''
        export HOME=$TMPDIR
        export ARDUINO_DIRECTORIES_DATA=$TMPDIR/arduino/data
        export ARDUINO_DIRECTORIES_DOWNLOADS=$TMPDIR/arduino/staging
        export ARDUINO_DIRECTORIES_USER=$TMPDIR/arduino/book
        export ARDUINO_UPDATER_ENABLE_NOTIFICATION=false
        core=$ARDUINO_DIRECTORIES_USER/hardware/lab/mbed_stella
        mkdir -p $ARDUINO_DIRECTORIES_USER/hardware/lab $ARDUINO_DIRECTORIES_USER/libraries
        cp -rs ${mbedCore} $core
        chmod u+w $core/cores/arduino
        ln -s ${coreApi}/api $core/cores/arduino/api
        ln -s ${ranging} $ARDUINO_DIRECTORIES_USER/libraries/StellaUWB
        ln -s ${bluetooth} $ARDUINO_DIRECTORIES_USER/libraries/ArduinoBLE
        arduino-cli compile \
          --fqbn lab:mbed_stella:stella \
          --build-property build.compiler_path=${compiler}/bin/ \
          --build-property runtime.tools.ctags.path=${pkgs.ctags}/bin \
          --build-path $TMPDIR/build \
          --output-dir $TMPDIR/out \
          .
      '';
      installPhase = ''
        mkdir -p $out
        cp $TMPDIR/out/*.bin $TMPDIR/out/*.hex $out/
      '';
    };
  };
}
