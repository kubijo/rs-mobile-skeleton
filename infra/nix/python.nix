# The one Python environment, from `uv.lock`.
{
  lib,
  pkgs,
  pyproject-nix,
  uv2nix,
  pyproject-build-systems,
}:
let
  interpreter = pkgs.python314;
  workspace = uv2nix.lib.workspace.loadWorkspace { workspaceRoot = ../../.; };
  pythonSet =
    (pkgs.callPackage pyproject-nix.build.packages { python = interpreter; }).overrideScope
      (
        lib.composeManyExtensions [
          pyproject-build-systems.overlays.wheel
          (workspace.mkPyprojectOverlay { sourcePreference = "wheel"; })
        ]
      );
in
{
  environment = pythonSet.mkVirtualEnv "skeleton-scripts" workspace.deps.default;

  # `uv` only edits the project and its lock.
  # The environment itself is built here.
  uvEnv = {
    UV_NO_SYNC = "1";
    UV_PYTHON = lib.getExe interpreter;
    UV_PYTHON_DOWNLOADS = "never";
  };
}
