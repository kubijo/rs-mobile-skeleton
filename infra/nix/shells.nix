# The development shells, split so that a large download
# is paid for only where it is used.
{
  lib,
  pkgs,
  android,
  gradle,
  project,
  python,
  rustToolchain,
}:
let
  inherit (pkgs.stdenv.hostPlatform) isDarwin isLinux;

  shellFor =
    {
      ui ? false,
      emulator ? false,
      view ? false,
      lock ? false,
      catalog ? false,
      # Gradle, and with it every Android library.
      build ? true,
    }:
    let
      sdk = android.sdkFor { inherit emulator; };
      builds = android.supported && build;
      views = android.supported && view;
    in
    pkgs.mkShell (
      {
        packages =
          project.packages
          ++ [
            pkgs.just
            python.environment
            rustToolchain
            # The Nix language server, which editors find on the shell's PATH.
            pkgs.nil
          ]
          ++ lib.optionals builds [
            gradle.command
            pkgs.uv
          ]
          ++ lib.optional lock gradle.locker
          ++ lib.optional isDarwin pkgs.xcodegen
          ++ lib.optional ui pkgs.maestro
          ++ lib.optional view pkgs.scrcpy;
      }
      // lib.optionalAttrs builds (
        {
          shellHook = ''
            export PATH="${sdk.home}/platform-tools:${sdk.package}/bin:$PATH"
            # Where editors look for it.
            if [ -e pyproject.toml ]; then
              ln -sfT ${python.environment} .venv
            fi
          ''
          + lib.optionalString (catalog && isLinux) ''
            # NVIDIA's driver has to match the host's kernel module, so it is the host's.
            # Only its own files are linked, as the rest beside them would replace Nix's.
            nvidia=$(/sbin/ldconfig -p 2>/dev/null | sed -n 's/.*libGLX_nvidia\.so\.0 (libc6,[^ )]*64.*) => //p' | head -n 1)
            if [ -n "$nvidia" ] && [ -e pyproject.toml ]; then
              mkdir -p .tmp/nvidia
              ln -sf "$(dirname "$nvidia")"/lib*nvidia*.so* .tmp/nvidia/
              export LD_LIBRARY_PATH="$LD_LIBRARY_PATH:$PWD/.tmp/nvidia"
            fi
          '';
          ANDROID_HOME = sdk.home;
          # Deprecated, but a host that sets it
          # to another SDK stops the build.
          ANDROID_SDK_ROOT = sdk.home;
          ANDROID_SYSTEM_IMAGE = android.systemImage;
          # For `infra/scripts/gradle-lock.py`,
          # which cannot use the offline Gradle.
          GRADLE_DIST = pkgs.gradle_9.unwrapped or pkgs.gradle_9;
          GRADLE_JDK = gradle.jdk;
          ANDROID_AAPT2 = sdk.aapt2;
          GRADLE_OPTS = lib.concatStringsSep " " [
            "-Dorg.gradle.java.home=${gradle.jdk}"
            # The Android plugin would download another.
            "-Dorg.gradle.project.android.aapt2FromMavenOverride=${sdk.aapt2}"
          ];
        }
        // gradle.konanEnv
        // python.uvEnv
      )
      // lib.optionalAttrs views {
        # scrcpy brings an `adb` of its own.
        # Two versions restart each other's server,
        # and devices on the network drop off with it.
        ADB = "${sdk.home}/platform-tools/adb";
      }
      // lib.optionalAttrs (views && isLinux) {
        # Outside NixOS a program from Nix cannot find
        # the host's graphics driver. This one draws on the CPU.
        __EGL_VENDOR_LIBRARY_FILENAMES = "${pkgs.mesa}/share/glvnd/egl_vendor.d/50_mesa.json";
        LIBGL_ALWAYS_SOFTWARE = 1;
      }
      // lib.optionalAttrs (builds && isLinux) {
        # The desktop tests draw the screens:
        # what Skia links to, and the typeface Android has.
        DESKTOP_LIBRARIES = lib.makeLibraryPath [
          pkgs.libGL
          pkgs.libx11
          pkgs.fontconfig
          pkgs.stdenv.cc.cc
        ];
        DESKTOP_FONTS = pkgs.makeFontsConf { fontDirectories = [ pkgs.roboto ]; };
      }
      // lib.optionalAttrs catalog {
        # The runtimes `gallery/gallery.toml` names.
        JAVA_HOME = gradle.jdk.home;
        GRADLE = lib.getExe gradle.command;
      }
      // lib.optionalAttrs (catalog && isLinux) {
        # What gallery's window, Skia and the NVIDIA driver open as they run.
        # Under X11 that driver crashes without libxcb's `libxcb-glx.so.0`.
        LD_LIBRARY_PATH = lib.makeLibraryPath [
          pkgs.libGL
          pkgs.libxkbcommon
          pkgs.wayland
          pkgs.vulkan-loader
          pkgs.libx11
          pkgs.libxcb
          pkgs.libxcursor
          pkgs.libxext
          pkgs.libxi
          pkgs.libxrandr
          pkgs.libdrm
          pkgs.fontconfig
          pkgs.stdenv.cc.cc
        ];
        # Outside NixOS the host's own drivers are not found.
        # The last of Mesa's draws on the CPU, for a machine without a GPU.
        VK_ADD_DRIVER_FILES =
          lib.concatMapStringsSep ":"
            (
              driver:
              "${pkgs.mesa}/share/vulkan/icd.d/${driver}_icd.${pkgs.stdenv.hostPlatform.parsed.cpu.name}.json"
            )
            [
              "radeon"
              "intel"
              "intel_hasvk"
              "nouveau"
              "lvp"
            ];
      }
    );
in
{
  default = shellFor { };
  lean = shellFor { build = false; };
  gradle-lock = shellFor { lock = true; };
  gallery = shellFor { catalog = true; };
  android-view = shellFor { view = true; };
  android-ui = shellFor {
    ui = true;
    emulator = true;
  };
  ios-ui = shellFor {
    ui = true;
    build = false;
  };
}
