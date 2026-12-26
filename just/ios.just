# iOS: the shared view in a Swift wrapper. Recipes run from the repo root, and only on macOS with Xcode installed.
set working-directory := '..'

import 'common.just'

# Everything generated for Xcode. Never committed.
generated := 'ios/Generated'
inputs := '.tmp/ios/inputs'
products := '.tmp/ios/build'
app := products / 'Build/Products/Debug-iphonesimulator/App.app'

# Xcode is the one tool the flake cannot provide, and its tools must not see the Nix shell:
# the compiler and linker settings there are for building on macOS, not for a phone.
xcode := 'env -i HOME="$HOME" PATH=/usr/bin:/bin:/usr/sbin:/sbin'

# Refuse an Xcode other than the one `app.toml` names.
[private]
toolchain:
    @{{ xcode }} scripts/ios-xcode.sh "$(just dev config ios.xcode)"

# `app.toml` as Xcode build settings.
[private]
config: toolchain inputs
    @mkdir -p {{ generated }}
    @cp {{ inputs }}/App.xcconfig {{ generated }}/App.xcconfig
    @chmod u+w {{ generated }}/App.xcconfig

# The app icon, at the one size Xcode derives every other from.
[private]
icon: inputs
    @cp {{ inputs }}/icon.png ios/Assets.xcassets/AppIcon.appiconset/icon.png
    @chmod u+w ios/Assets.xcassets/AppIcon.appiconset/icon.png

# What the iOS build is handed rather than makes. For the shared view: the core's Kotlin bindings,
# the tab glyphs and `app.toml` as properties. For iOS alone: the Rust core as a static library for
# devices and for the simulator, the icon, and `app.toml` as build settings.
# Nix builds them, in its sandbox, and needs nothing of Apple's to do it.
inputs:
    @mkdir -p .tmp/ios .tmp/shared
    @nix build .#shared-inputs --out-link .tmp/shared/inputs
    @nix build .#ios-inputs --out-link {{ inputs }}

# The shared view, with the Rust core inside it, as the one framework Xcode links.
# Kotlin's compiler for iOS works through Xcode's own tools, so this step is outside Nix.
# `slices` is `simulator`, or `all` to link it for the phone as well, which takes as long again.
[private]
framework slices='simulator': toolchain inputs
    @nix develop --command scripts/ios-framework.sh {{ slices }} {{ generated }}/SkeletonUI.xcframework

# Generate the Xcode project from `ios/project.yml` and `app.toml`.
project slices='simulator': config icon (framework slices)
    @just in-shell xcodegen generate --spec ios/project.yml

# Build the app for the simulator, unsigned.
build: project
    {{ xcode }} xcodebuild build \
        -project ios/App.xcodeproj \
        -scheme App \
        -configuration Debug \
        -destination 'generic/platform=iOS Simulator' \
        -derivedDataPath {{ products }} \
        ARCHS=arm64 \
        CODE_SIGNING_ALLOWED=NO

# Build, then install and start the app on a simulator, booting one if none is running.
run: build
    #!/usr/bin/env bash
    set -euo pipefail
    id="$(just dev config app.id)"
    device="$({{ xcode }} scripts/ios-simulator.sh)"
    {{ xcode }} xcrun simctl install "$device" {{ app }}
    {{ xcode }} xcrun simctl launch "$device" "$id"
    {{ xcode }} open -a Simulator

# Sign the app and put it on the iPhone plugged into this Mac. Each thing that can be in the way
# (no signing team, no paired phone, Developer Mode, an untrusted developer) stops it with what
# to do next. Never run against a real phone: see `scripts/ios-device.sh`.
device: (project 'all')
    #!/usr/bin/env bash
    set -euo pipefail
    id="$(just dev config app.id)"
    team="$(just dev config ios.development_team)"
    jq="$(nix develop .#lean --command sh -c 'command -v jq')"
    {{ xcode }} JQ="$jq" DEVICE="${DEVICE:-}" scripts/ios-device.sh "$id" "$team" ios/App.xcodeproj .tmp/ios/device

# Walk the app through `ui/flow.yaml` on a headless simulator and record it into `.tmp/ui/ios`.
ui: build
    #!/usr/bin/env bash
    set -euo pipefail
    id="$(just dev config app.id)"
    device="$({{ xcode }} scripts/ios-simulator.sh)"
    {{ xcode }} xcrun simctl install "$device" {{ app }}
    nix develop .#ios-ui --command scripts/ui-flow.sh ios "$id"

# Remove what the iOS build produced.
clean:
    @rm -rf {{ generated }} {{ inputs }} {{ products }} ios/App.xcodeproj ios/Assets.xcassets/AppIcon.appiconset/icon.png
