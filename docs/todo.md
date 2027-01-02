# To do

Things only the repository's owner can do.

## Watch CI's binary cache

- **Its size.** `.github/actions/nix/action.yml` filters out archives, sources and the Android SDK by name, but one can
  still arrive in another path's closure.
- **The Android job's emulator.** It dropped off `adb` under the previous cache, which ran a background process. If that
  returns, give that job no `cachix-name`.

## Run the iOS job after changing iOS code

It takes half an hour or more, so a pull request gets it only with the label `ios`. After a change to `apps/ios/` or to
the shared module's iOS side, add the label for one run.
