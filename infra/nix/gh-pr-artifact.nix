# GitHub's tool for attaching a report to a pull request.
{ buildGoModule, fetchFromGitHub }:
buildGoModule {
  pname = "gh-pr-artifact";
  version = "0-unstable-2026-12-11";
  src = fetchFromGitHub {
    owner = "github";
    repo = "gh-pr-artifact";
    rev = "4d2c0cffbbb75bebfdbffcadb982317dca84adf9";
    hash = "sha256-Q82dtd5HJ91DDiJRHvBVLgOONXr10aR15zk7t8WFCX8=";
  };
  vendorHash = "sha256-LBa/sMpbPbgMGct6BkKrjWm6QEHM/9PDikChx+ZNSKs=";
  # Its tests need the network.
  doCheck = false;
  meta.mainProgram = "gh-pr-artifact";
}
