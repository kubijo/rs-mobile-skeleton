{
  description = "A Rust core under one Compose Multiplatform view, shown by Android and iOS, bound with UniFFI";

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
    # Builds the Rust core in the Nix sandbox, with its dependencies cached apart from it.
    crane.url = "github:ipetkov/crane/v0.24.0";
    # Generates the Kotlin Multiplatform half of the Rust core's bindings: one Kotlin interface
    # for Android, iOS and the desktop. Only its generator is built from here; the library its
    # output calls into is a Gradle dependency, and the two must carry the same version.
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
      rust-overlay,
      gradle2nix,
      crane,
      oxikt-src,
    }:
    let
      inherit (builtins)
        fromTOML
        readFile
        replaceStrings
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
          # The platform the app is compiled against, in the SDK's own naming: `37`, or `37.1`
          # for a minor release.
          androidPlatform =
            toString app.android.compile_sdk
            + lib.optionalString (
              app.android.compile_sdk_minor != 0
            ) ".${toString app.android.compile_sdk_minor}";
          # The Android the emulator boots: the one the app is written for.
          emulatorPlatform = toString app.android.target_sdk;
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
                  platformVersions = lib.unique [
                    androidPlatform
                    emulatorPlatform
                  ];
                  includeEmulator = true;
                  includeSystemImages = true;
                  systemImageTypes = [ androidImage ];
                  abiVersions = [ androidAbi ];
                }
              );
            in
            composition.androidsdk;

          craneLib = (crane.mkLib pkgs).overrideToolchain (_: rustToolchain);
          # Only what Cargo reads, so that editing a shell or a recipe rebuilds no Rust.
          rustSrc = lib.fileset.toSource {
            root = ./.;
            fileset = lib.fileset.unions [
              ./Cargo.toml
              ./Cargo.lock
              ./app.toml
              ./crates
              # A test holds the bridge app's copy of the protocol's identifiers to the original.
              ./flipper/lab_bridge/lab_ids.h
              # Another holds the tab bar's screens to the glyphs drawn for them.
              ./assets/tabs
            ];
          };
          # Every crate in `Cargo.lock`, fetched by Nix. crane links each crate into place;
          # UniFFI's generator finds its templates by walking up from its own sources, which
          # leads out of a link and into nowhere, so here the crates are copied instead.
          cratesFor =
            src:
            let
              linked = craneLib.vendorCargoDeps { inherit src; };
            in
            pkgs.runCommand "vendor-cargo-deps-copied" { } ''
              cp -rL ${linked} $out
              chmod -R u+w $out
              substituteInPlace $out/config.toml --replace-fail ${linked} $out
            '';
          rustCrates = cratesFor rustSrc;
          rustArgs = {
            src = rustSrc;
            cargoVendorDir = rustCrates;
            version = app.app.version;
            strictDeps = true;
            # The tests run once, in `validate`; these derivations only build.
            doCheck = false;
          };

          # One form of the core for one Rust target, as `lib/libskeleton_core.EXTENSION`.
          # Crates are fetched by Nix from `Cargo.lock` and compiled in a derivation of their own,
          # so a change to the core recompiles the core and nothing else.
          coreFor =
            {
              target,
              crateType,
              extension,
              env ? { },
            }:
            let
              args = rustArgs // {
                inherit env;
                pname = "skeleton-core-${target}";
                buildPhaseCargoCommand = "cargoWithProfile rustc --locked --package skeleton-core --crate-type ${crateType} --target ${target}";
              };
            in
            craneLib.mkCargoDerivation (
              args
              // {
                cargoArtifacts = craneLib.buildDepsOnly args;
                doInstallCargoArtifacts = false;
                installPhaseCommand = ''
                  mkdir -p $out/lib
                  cp target/${target}/release/libskeleton_core.${extension} $out/lib/
                '';
              }
            );

          # Everything below is the workspace built for the machine doing the work: the checks,
          # the tool that reads `app.toml`, and the bindings. One set of compiled dependencies serves them all.
          hostArgs = rustArgs // {
            pname = "skeleton";
            # Quicker to build, and the binding generator reads metadata the release profile is free to trim.
            env.CARGO_PROFILE = "dev";
          };
          hostDeps = craneLib.buildDepsOnly (hostArgs // { doCheck = true; });

          # `just dev clippy` and `just dev test`, and part of `nix flake check`.
          clippy = craneLib.cargoClippy (
            hostArgs
            // {
              cargoArtifacts = hostDeps;
              cargoClippyExtraArgs = "--workspace --all-targets -- -D warnings";
            }
          );
          tests = craneLib.cargoTest (
            hostArgs
            // {
              cargoArtifacts = hostDeps;
              cargoTestExtraArgs = "--workspace";
              doCheck = true;
            }
          );

          # `app.toml`, validated and written out in the form each platform's build reads.
          # A value no platform would accept fails here, before any build starts.
          appConfigTool = craneLib.buildPackage (
            hostArgs
            // {
              pname = "app-config";
              cargoArtifacts = hostDeps;
              cargoExtraArgs = "--locked --package app-config";
            }
          );
          appConfig = pkgs.runCommand "skeleton-config" { } ''
            mkdir -p $out
            ${appConfigTool}/bin/app-config --file ${./app.toml} properties > $out/app.properties
            ${appConfigTool}/bin/app-config --file ${./app.toml} xcconfig > $out/App.xcconfig
          '';

          # The lab protocol's identifiers as `key=value` lines, for the packaging that has to
          # name them where no code runs. They are written down once, in the protocol crate.
          labIdentifiersTool = craneLib.buildPackage (
            hostArgs
            // {
              pname = "lab-identifiers";
              cargoArtifacts = hostDeps;
              cargoExtraArgs = "--locked --package lab-protocol";
            }
          );
          labIdentifiers = pkgs.runCommand "skeleton-lab-identifiers" { } ''
            ${labIdentifiersTool}/bin/lab-identifiers > $out
          '';

          # The wireless lab's reader, for a terminal: `just lab harness`.
          labHarness = craneLib.buildPackage (
            hostArgs
            // {
              pname = "lab-harness";
              cargoArtifacts = hostDeps;
              cargoExtraArgs = "--locked --package lab-harness";
              meta.mainProgram = "lab-harness";
            }
          );

          # OxiKT's generator, built from its own workspace and lock file.
          oxiktBindgen = craneLib.buildPackage {
            pname = "oxikt-bindgen";
            version = "1.5.0";
            src = oxikt-src;
            cargoVendorDir = cratesFor oxikt-src;
            cargoExtraArgs = "--locked --package uniffi_bindgen_kotlin_multiplatform";
            strictDeps = true;
            doCheck = false;
          };

          # The Kotlin bindings, generated from the core's own library: one interface for Android,
          # iOS and the desktop. They are laid out as Gradle lays out a multiplatform module's
          # source sets, with the C headers Kotlin reads on iOS beside them.
          bindings = craneLib.mkCargoDerivation (
            hostArgs
            // {
              pname = "skeleton-bindings";
              cargoArtifacts = hostDeps;
              buildPhaseCargoCommand = "cargoWithProfile build --locked --package skeleton-core";
              doInstallCargoArtifacts = false;
              installPhaseCommand = ''
                library=target/debug/libskeleton_core${pkgs.stdenv.hostPlatform.extensions.sharedLibrary}
                ${oxiktBindgen}/bin/uniffi-bindgen-kotlin-multiplatform \
                  --library "$library" \
                  --package-name skeleton.core \
                  --out-dir "$out"
                # The library the bindings were read from, for this machine: what the desktop
                # tests load.
                mkdir -p $out/host
                cp "$library" $out/host/
              '';
            }
          );

          # Android's name for each CPU, and Rust's. Gradle reads the CPUs from the directories this makes.
          androidTargets = {
            "arm64-v8a" = "aarch64-linux-android";
            "x86_64" = "x86_64-linux-android";
          };
          # The NDK's compiler does the linking, told which CPU and which Android it links for.
          androidLinker =
            target:
            let
              host = if pkgs.stdenv.hostPlatform.isDarwin then "darwin-x86_64" else "linux-x86_64";
              sdk = androidSdkFor { emulator = false; };
              clang = "${sdk}/libexec/android-sdk/ndk-bundle/toolchains/llvm/prebuilt/${host}/bin/clang";
            in
            pkgs.writeShellScript "android-linker-${target}" ''
              exec ${clang} --target=${target}${toString app.android.min_sdk} -Wl,-z,max-page-size=16384 "$@"
            '';
          androidCoreFor =
            target:
            coreFor {
              inherit target;
              crateType = "cdylib";
              extension = "so";
              env."CARGO_TARGET_${lib.toUpper (replaceStrings [ "-" ] [ "_" ] target)}_LINKER" =
                androidLinker target;
            };
          # The one drawing both apps take their icon from.
          icon = ./. + "/${app.icon.source}";
          # The launcher icon's one layer at each Android screen density, in pixels.
          androidIconSizes = {
            mdpi = 108;
            hdpi = 162;
            xhdpi = 216;
            xxhdpi = 324;
            xxxhdpi = 432;
          };
          # The tab bar's glyphs: the drawings in `assets/tabs`, written out as Kotlin for the
          # shared view. It draws them as shapes, at any size, with no resource system between a
          # platform and its glyphs.
          tabGlyphsKotlin = pkgs.runCommand "skeleton-tab-glyphs" { nativeBuildInputs = [ pkgs.python3 ]; } ''
            mkdir -p $out/commonMain/kotlin/skeleton/ui
            python3 ${./scripts/glyphs-to-kotlin.py} ${./assets/tabs} \
              > $out/commonMain/kotlin/skeleton/ui/TabGlyphData.kt
          '';

          # What the shared view's build is handed on every platform: the core's `bindings/` and
          # the `glyphs/` as Kotlin, `app.toml` as `app.properties`, and in `host/` the core as a
          # library for the machine doing the build, which the desktop tests load.
          sharedInputs = pkgs.runCommand "skeleton-shared-inputs" { } ''
            mkdir -p $out
            cp -r ${bindings} $out/bindings
            chmod -R u+w $out/bindings
            mv $out/bindings/host $out/host
            cp -r ${tabGlyphsKotlin} $out/glyphs
            cp ${appConfig}/app.properties $out/
          '';

          # What the Android app is handed on top of that: `jniLibs/CPU/libskeleton_core.so`, and
          # `res/` with the icon and the card service's description.
          androidInputs = pkgs.runCommand "skeleton-android-inputs" { nativeBuildInputs = [ pkgs.resvg ]; } (
            lib.concatStrings (
              lib.mapAttrsToList (abi: target: ''
                mkdir -p $out/jniLibs/${abi}
                cp ${androidCoreFor target}/lib/libskeleton_core.so $out/jniLibs/${abi}/
              '') androidTargets
              ++ lib.mapAttrsToList (
                density: size:
                let
                  pixels = toString size;
                in
                ''
                  mkdir -p $out/res/mipmap-${density}
                  resvg --width ${pixels} --height ${pixels} ${icon} $out/res/mipmap-${density}/ic_launcher_foreground.png
                ''
              ) androidIconSizes
            )
            + ''
              # Which NFC application the phone answers for when it plays a card.
              application=$(sed -n 's/^application=//p' ${labIdentifiers})
              mkdir -p $out/res/xml
              sed "s/@APPLICATION@/$application/" ${./kotlin/android/lab-card.xml} > $out/res/xml/lab_card.xml
            ''
          );

          # What the iOS build is handed: the core as a static library per target, with `kotlin/`
          # telling Kotlin how to call and link each one; `icon.png` at the one size Xcode derives
          # every other from; and `App.xcconfig`.
          # A static library is not linked, so no Apple tool or SDK takes part and Linux can build it too.
          # Kotlin's name for each iOS target, and Rust's.
          iosTargets = {
            iosArm64 = "aarch64-apple-ios";
            iosSimulatorArm64 = "aarch64-apple-ios-sim";
          };
          iosCoreFor =
            target:
            coreFor {
              inherit target;
              crateType = "staticlib";
              extension = "a";
            };
          iosInputs = pkgs.runCommand "skeleton-ios-inputs" { nativeBuildInputs = [ pkgs.resvg ]; } (
            ''
              mkdir -p $out/kotlin
              cp -r ${bindings}/nativeInterop/cinterop/headers $out/kotlin/headers
            ''
            + lib.concatStrings (
              lib.mapAttrsToList (kotlinTarget: target: ''
                mkdir -p $out/${target}
                cp ${iosCoreFor target}/lib/libskeleton_core.a $out/${target}/
                # The C declarations Kotlin calls the core through, and the library they are in.
                {
                  echo "staticLibraries = libskeleton_core.a"
                  echo "libraryPaths = $out/${target}"
                  echo "headers = $out/kotlin/headers/skeleton_core/skeleton_core.h $out/kotlin/headers/common/common.h"
                  echo "compilerOpts = -I$out/kotlin/headers"
                } > $out/kotlin/${kotlinTarget}.def
              '') iosTargets
            )
            + ''
              cp ${appConfig}/App.xcconfig $out/
              chmod u+w $out/App.xcconfig
              # The NFC application the entitlements name, should card emulation be switched on.
              echo "LAB_APPLICATION = $(sed -n 's/^application=//p' ${labIdentifiers})" >> $out/App.xcconfig
              resvg --width 1024 --height 1024 ${icon} $out/icon.png
            ''
          );

          # The firmware maker's tool for building one app against a firmware's SDK. Left to
          # itself it downloads that SDK and a cross-compiler; below, Nix fetches both instead.
          pythonWheel =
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
          mslex = pythonWheel {
            pname = "mslex";
            version = "1.3.0";
            hash = "sha256-xwdLNHIBs0ZvwHfFaS+86bX2KmOlH1N6U/u9Au/y7qQ=";
          };
          oslex = pythonWheel {
            pname = "oslex";
            version = "2.0.0";
            hash = "sha256-8cKUQHKq/LBrbuimwBjZ67in9D188LZjC09de+RfauQ=";
            dependencies = [ mslex ];
          };
          ufbt =
            (pythonWheel {
              pname = "ufbt";
              version = "0.2.6";
              hash = "sha256-7jtXiLQDRpSupZT9RHd+q0BJlo2UxfOa2T34sF2MiEk=";
              dependencies = [ oslex ];
            }).overrideAttrs
              (previous: {
                meta = (previous.meta or { }) // {
                  mainProgram = "ufbt";
                };
              });

          # What that tool would otherwise download, fetched by Nix by its hash instead: the
          # firmware's SDK for apps, and the cross-compiler the firmware's maker builds it with.
          # Both are for one firmware release, named here; a newer firmware means new hashes.
          flipperFirmware = "unlshd-098";
          flipperSdk = pkgs.fetchurl {
            url = "https://unleashedflip.com/fw/${flipperFirmware}/flipper-z-f7-sdk-${flipperFirmware}.zip";
            sha256 = "0bf7890db76aa8422816eb3efda02d4ce4b35b79f872831ec00137278e827033";
          };
          # The compiler comes as programs built for an ordinary Linux, so they are pointed at
          # Nix's libraries before they can run here. Its debugger and flashing tools want
          # libraries nothing in this repo uses them for; those are left unresolved.
          flipperToolchain = pkgs.stdenv.mkDerivation {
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
            autoPatchelfIgnoreMissingDeps = true;
            dontConfigure = true;
            dontBuild = true;
            dontStrip = true;
            # The firmware's scripts look for it under `toolchain/` and the machine's kind.
            installPhase = ''
              mkdir -p $out/toolchain
              cp -r . $out/toolchain/x86_64-linux
            '';
          };
          # Where those two exist, which is on the one kind of machine the compiler is fetched for.
          flipperPinned = system == "x86_64-linux";
          # The radio bridge app, built in the sandbox from those and nothing else.
          labBridge = pkgs.stdenv.mkDerivation {
            pname = "lab-bridge";
            version = flipperFirmware;
            src = ./flipper/lab_bridge;
            nativeBuildInputs = [ ufbt ];
            dontConfigure = true;
            buildPhase = ''
              export HOME=$TMPDIR
              export UFBT_HOME=$TMPDIR/ufbt
              export FBT_TOOLCHAIN_PATH=${flipperToolchain}
              export FBT_NO_SYNC=1
              ufbt update --local ${flipperSdk} --hw-target f7
              ufbt
            '';
            installPhase = ''
              mkdir -p $out
              cp dist/*.fap $out/
            '';
          };

          # GitHub's own tool for attaching a report to a pull request; CI posts the recorded walk with it.
          ghPrArtifact = pkgs.buildGoModule {
            pname = "gh-pr-artifact";
            version = "0-unstable-2026-12-11";
            src = pkgs.fetchFromGitHub {
              owner = "github";
              repo = "gh-pr-artifact";
              rev = "4d2c0cffbbb75bebfdbffcadb982317dca84adf9";
              hash = "sha256-Q82dtd5HJ91DDiJRHvBVLgOONXr10aR15zk7t8WFCX8=";
            };
            vendorHash = "sha256-LBa/sMpbPbgMGct6BkKrjWm6QEHM/9PDikChx+ZNSKs=";
            # Its tests reach for the network.
            doCheck = false;
            meta.mainProgram = "gh-pr-artifact";
          };

          # Every library and plugin the Gradle build resolves, fetched by Nix from a lock.
          # There is one per operating system, because each resolves what the other cannot:
          # Linux the Android app and the desktop, a Mac the iOS framework and its compiler.
          # `just dev lock` rewrites the one for the machine it runs on.
          gradleRepo = gradle2nix.builders.${system}.buildMavenRepo {
            lockFile =
              if pkgs.stdenv.hostPlatform.isDarwin then
                ./kotlin/gradle.darwin.lock
              else
                ./kotlin/gradle.linux.lock;
          };

          # What Kotlin's compiler for iOS downloads for itself the first time it runs, fetched
          # here by hash instead. Both belong to the compiler's version: when Kotlin moves in
          # `kotlin/gradle/libs.versions.toml`, its first run names the new pair.
          konanDependencies = {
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
          # Both unpacked side by side, each under its own name, as the compiler keeps them.
          # `scripts/konan-dependencies.sh` links them into the compiler's own directory.
          konanDependencyTrees = pkgs.runCommand "konan-dependencies" { } (
            ''
              mkdir -p $out
            ''
            + lib.concatStrings (
              lib.mapAttrsToList (name: archive: ''
                tar -xzf ${archive} -C $out
                test -d $out/${name}
              '') konanDependencies
            )
          );
          # Gradle that sees that repository and nothing else: offline, with every repository
          # the build names pointed at the store.
          gradle = pkgs.writeShellScriptBin "gradle" ''
            exec ${lib.getExe pkgs.gradle_9} --offline --init-script ${gradleRepo.gradleInitScript} "$@"
          '';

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
                # Apple's property list, which Xcode reads as it is.
                "*.entitlements"
                # The bridge app's manifest, in the firmware build tool's own Python dialect.
                "*.fam"
              ];
              # nixpkgs' rustfmt would drag in a second toolchain beside the pinned one.
              rust = {
                exe = lib.getExe' rustToolchain "rustfmt";
                configFile = ./rustfmt.toml;
              };
              xml = true;
              svg = true;
              # The script that writes the tab glyphs out as Kotlin.
              python = true;
              ignoreFile.patterns = [ "**/.gitignore" ];
              # nix-tools has no Kotlin or Swift entry.
              extraFormatters = {
                # The radio bridge app's C.
                c = {
                  # The wrapped one leans on tools a sandbox does not have.
                  command = lib.getExe' pkgs.llvmPackages.clang-unwrapped "clang-format";
                  options = [
                    "-i"
                    "--style={BasedOnStyle: LLVM, IndentWidth: 4, ColumnLimit: 100}"
                  ];
                  includes = [
                    "*.c"
                    "*.h"
                  ];
                  cacheInputs = [ ];
                };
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
              python = true;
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
                  "kotlin"
                  "--build-upon-default-config"
                  "--config"
                  "${./kotlin/detekt.yml}"
                ];
              };
            };

            # Both steps are derivations of this flake: built in the sandbox, and not built twice.
            validate.steps = [
              {
                name = "clippy";
                run = "nix build --no-link --print-build-logs .#checks.${system}.clippy";
              }
              {
                name = "tests";
                run = "nix build --no-link --print-build-logs .#checks.${system}.tests";
              }
            ];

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
                    "*.entitlements"
                    "*.fam"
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
                {
                  includes = [
                    "*.c"
                    "*.h"
                  ];
                  stages = [ "lint" ];
                  reason = "Formatted; the firmware's own build compiles them with its warnings as errors";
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
              # Without it the shell has no Gradle, and so does not fetch the Android libraries.
              android ? true,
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
                  ]
                  ++ lib.optional (hasAndroid && android) gradle
                  # Rewrites this operating system's Gradle lock, which is the one time Gradle goes online.
                  ++ lib.optional lock gradle2nix.packages.${system}.gradle2nix
                  # Generates the Xcode project, and reads the list of connected iPhones for
                  # `just ios device`. Xcode itself is the one tool Nix cannot provide.
                  ++ lib.optionals pkgs.stdenv.hostPlatform.isDarwin [
                    pkgs.xcodegen
                    pkgs.jq
                  ]
                  # Drives either app through `ui/flow.yaml` and records it.
                  ++ lib.optional ui pkgs.maestro;
              }
              // lib.optionalAttrs (hasAndroid && android) {
                # `adb`, and the SDK's own commands for creating and starting an emulator.
                shellHook = ''
                  export PATH="${androidSdk}/platform-tools:${sdk}/bin:$PATH"
                '';
                ANDROID_HOME = androidSdk;
                # Deprecated, but a host that still sets it to another SDK stops the build.
                ANDROID_SDK_ROOT = androidSdk;
                # What the emulator boots, in the SDK's own naming.
                ANDROID_SYSTEM_IMAGE = "system-images;android-${emulatorPlatform};${androidImage};${androidAbi}";
                # For `scripts/gradle-lock.sh`, which starts Gradle without the wrapper above.
                GRADLE_DIST = pkgs.gradle_9.unwrapped or pkgs.gradle_9;
                GRADLE_JDK = pkgs.jdk21;
                ANDROID_AAPT2 = "${androidSdk}/build-tools/${app.android.build_tools}/aapt2";
                GRADLE_OPTS = lib.concatStringsSep " " [
                  # nixpkgs starts Gradle on its newest Java; the Android plugin is tested on this one,
                  # so this is the Java the build itself runs on.
                  "-Dorg.gradle.java.home=${pkgs.jdk21}"
                  # The SDK is read-only and complete: the build must take aapt2 from it
                  # rather than download another.
                  "-Dorg.gradle.project.android.aapt2FromMavenOverride=${androidSdk}/build-tools/${app.android.build_tools}/aapt2"
                ];
              }
              // lib.optionalAttrs (hasAndroid && android && konanPinned) {
                # What Kotlin's compiler for iOS would otherwise download for itself.
                KONAN_DEPENDENCIES = konanDependencyTrees;
              }
            );
        in
        {
          inherit (project) formatter apps;

          checks = project.checks // {
            inherit clippy tests;
          };

          packages = {
            inherit bindings;
            config = appConfig;
            lab-harness = labHarness;
            ios-inputs = iosInputs;
            shared-inputs = sharedInputs;
            gh-pr-artifact = ghPrArtifact;
          }
          // lib.optionalAttrs hasAndroid { android-inputs = androidInputs; }
          // lib.optionalAttrs flipperPinned { lab-bridge = labBridge; }
          // lib.optionalAttrs konanPinned {
            konan-llvm = konanDependencies."llvm-21-aarch64-macos-essentials-97";
            konan-libffi = konanDependencies."libffi-3.3-1-macos-arm64";
          };

          devShells = {
            default = shellFor { };
            android-ui = shellFor {
              ui = true;
              emulator = true;
            };
            ios-ui = shellFor {
              ui = true;
              android = false;
            };
            # For work that touches neither Gradle nor the Android SDK.
            lean = shellFor { android = false; };
            gradle-lock = shellFor { lock = true; };
            # For building the radio bridge app: `just lab bridge`.
            flipper = pkgs.mkShell (
              {
                packages = [
                  pkgs.just
                  ufbt
                ];
              }
              # Installing the app on a device has to happen outside the sandbox, where the USB
              # port is. These make the build tool use the same pinned SDK and compiler there.
              // lib.optionalAttrs flipperPinned {
                FLIPPER_SDK = flipperSdk;
                FBT_TOOLCHAIN_PATH = flipperToolchain;
                FBT_NO_SYNC = 1;
              }
            );
          };
        }
      );

      pick = attr: lib.mapAttrs (_: perSystem: perSystem.${attr}) each;
    in
    {
      formatter = pick "formatter";
      checks = pick "checks";
      apps = pick "apps";
      packages = pick "packages";
      devShells = pick "devShells";
    };
}
