# What the Gradle and Xcode builds
# are handed rather than make.
{
  lib,
  pkgs,
  app,
  android,
  rust,
}:
let
  inherit (builtins)
    attrNames
    map
    readDir
    replaceStrings
    toJSON
    toString
    ;
  inherit (lib)
    concatStrings
    escapeShellArg
    mapAttrsToList
    removeSuffix
    ;

  icon = ../../. + "/${app.icon.source}";
  # The launcher icon's one layer
  # at each screen density, in pixels.
  androidIconSizes = {
    mdpi = 108;
    hdpi = 162;
    xhdpi = 216;
    xxhdpi = 324;
    xxxhdpi = 432;
  };

  # Android's name for each CPU, and Rust's.
  androidTargets = {
    "arm64-v8a" = "aarch64-linux-android";
    "x86_64" = "x86_64-linux-android";
  };
  androidLinker =
    target:
    let
      host = if pkgs.stdenv.hostPlatform.isDarwin then "darwin-x86_64" else "linux-x86_64";
      sdk = android.sdkFor { emulator = false; };
      clang = "${sdk.home}/ndk-bundle/toolchains/llvm/prebuilt/${host}/bin/clang";
    in
    pkgs.writeShellScript "android-linker-${target}" ''
      exec ${clang} --target=${target}${toString app.android.min_sdk} -Wl,-z,max-page-size=16384 "$@"
    '';
  androidCoreFor =
    target:
    rust.coreFor {
      inherit target;
      crateType = "cdylib";
      extension = "so";
      env."CARGO_TARGET_${lib.toUpper (replaceStrings [ "-" ] [ "_" ] target)}_LINKER" =
        androidLinker target;
    };

  # Kotlin's name for each iOS target, and Rust's.
  iosTargets = {
    iosArm64 = "aarch64-apple-ios";
    iosSimulatorArm64 = "aarch64-apple-ios-sim";
  };
  iosCoreFor =
    target:
    rust.coreFor {
      inherit target;
      crateType = "staticlib";
      extension = "a";
    };

  # The side of a glyph in the menu on the app's icon, in points.
  iosGlyphPoints = 35;
  iosGlyphScales = [
    2
    3
  ];
  # An asset catalogue with the tab glyphs as `glyph_NAME`.
  # As templates, iOS goes by their opacity alone and puts in a colour of its own.
  iosGlyphs = pkgs.runCommand "skeleton-ios-glyphs" { nativeBuildInputs = [ pkgs.resvg ]; } (
    let
      info = {
        author = "xcode";
        version = 1;
      };
      catalogue = toJSON { inherit info; };
      fileOf = name: scale: "${name}@${toString scale}x.png";
      imageSet =
        name:
        toJSON {
          inherit info;
          images = map (scale: {
            idiom = "universal";
            scale = "${toString scale}x";
            filename = fileOf name scale;
          }) iosGlyphScales;
          properties.template-rendering-intent = "template";
        };
      draw =
        svg:
        let
          name = "glyph_${removeSuffix ".svg" svg}";
        in
        ''
          mkdir $out/${name}.imageset
          echo ${escapeShellArg (imageSet name)} > $out/${name}.imageset/Contents.json
        ''
        + concatStrings (
          map (
            scale:
            let
              pixels = toString (iosGlyphPoints * scale);
            in
            ''
              resvg --width ${pixels} --height ${pixels} \
                ${../../assets/tabs}/${svg} $out/${name}.imageset/${fileOf name scale}
            ''
          ) iosGlyphScales
        );
    in
    ''
      mkdir $out
      echo ${escapeShellArg catalogue} > $out/Contents.json
    ''
    + concatStrings (map draw (attrNames (readDir ../../assets/tabs)))
  );

  tabGlyphs = pkgs.runCommand "skeleton-tab-glyphs" { nativeBuildInputs = [ pkgs.python3 ]; } ''
    mkdir -p $out/commonMain/kotlin/skeleton/ui
    python3 ${../scripts/glyphs.py} kotlin ${../../assets/tabs} \
      > $out/commonMain/kotlin/skeleton/ui/TabGlyphData.kt
  '';

  # `bindings/`, the tab `glyphs/` as Kotlin, `app.properties`,
  # and in `host/` the core as this machine's own library.
  shared = pkgs.runCommand "skeleton-shared-inputs" { } ''
    mkdir -p $out
    cp -r ${rust.bindings} $out/bindings
    chmod -R u+w $out/bindings
    mv $out/bindings/host $out/host
    cp -r ${tabGlyphs} $out/glyphs
    cp ${rust.config}/app.properties $out/
  '';

  # `jniLibs/CPU/libskeleton_core.so`,
  # and the icon and the tab glyphs in `res/`.
  forAndroid =
    pkgs.runCommand "skeleton-android-inputs"
      {
        nativeBuildInputs = [
          pkgs.python3
          pkgs.resvg
        ];
      }
      (
        ''
          mkdir -p $out/res/drawable
          python3 ${../scripts/glyphs.py} drawables ${../../assets/tabs} $out/res/drawable
        ''
        + concatStrings (
          mapAttrsToList (abi: target: ''
            mkdir -p $out/jniLibs/${abi}
            cp ${androidCoreFor target}/lib/libskeleton_core.so $out/jniLibs/${abi}/
          '') androidTargets
          ++ mapAttrsToList (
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
      );

  # The core as a static library per target, `kotlin/`
  # with how to call and link each, `icon.png` at
  # the one size Xcode scales from, `Glyphs.xcassets`
  # and `App.xcconfig`.
  #
  # A static library is not linked, so this needs
  # nothing of Apple's and builds on Linux too.
  forIos = pkgs.runCommand "skeleton-ios-inputs" { nativeBuildInputs = [ pkgs.resvg ]; } (
    ''
      mkdir -p $out/kotlin
      cp -r ${rust.bindings}/nativeInterop/cinterop/headers $out/kotlin/headers
    ''
    + concatStrings (
      mapAttrsToList (kotlinTarget: target: ''
        mkdir -p $out/${target}
        cp ${iosCoreFor target}/lib/libskeleton_core.a $out/${target}/
        {
          echo "staticLibraries = libskeleton_core.a"
          echo "libraryPaths = $out/${target}"
          echo "headers = $out/kotlin/headers/skeleton_core/skeleton_core.h $out/kotlin/headers/common/common.h"
          echo "compilerOpts = -I$out/kotlin/headers"
        } > $out/kotlin/${kotlinTarget}.def
      '') iosTargets
    )
    + ''
      cp ${rust.config}/App.xcconfig $out/
      cp -r ${iosGlyphs} $out/Glyphs.xcassets
      resvg --width 1024 --height 1024 ${icon} $out/icon.png
    ''
  );
in
{
  packages = {
    shared-inputs = shared;
    ios-inputs = forIos;
  }
  // lib.optionalAttrs android.supported { android-inputs = forAndroid; };
}
