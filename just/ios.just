# iOS: the SwiftUI shell. Recipes run from the repo root, and only on macOS with Xcode installed.
set working-directory := '..'

import 'common.just'

# Everything generated for Xcode. Never committed.
generated := 'ios/Generated'
core := '.tmp/ios/core'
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
config: toolchain
    @mkdir -p {{ generated }}
    @just in-shell cargo run --quiet --package app-config -- xcconfig > {{ generated }}/App.xcconfig

# The app icon, at the one size Xcode derives every other from.
[private]
icon:
    @just dev icon 1024 ios/Assets.xcassets/AppIcon.appiconset/icon.png

# The Rust core as static libraries for devices and for the simulator, with its Swift bindings.
# Nix builds them, in its sandbox, and needs nothing of Apple's to do it.
core:
    @mkdir -p .tmp/ios
    @nix build .#ios-core --out-link {{ core }}

# The core as the one framework Xcode links, with the C header Swift calls it through.
# Packing it is Xcode's own tool's work, so this step is outside Nix.
[private]
framework: core
    @rm -rf {{ generated }}/SkeletonCore.xcframework {{ generated }}/headers {{ generated }}/Sources
    @mkdir -p {{ generated }}/headers {{ generated }}/Sources
    @cp {{ core }}/swift/skeleton_core.swift {{ generated }}/Sources/
    @cp {{ core }}/swift/skeleton_coreFFI.h {{ generated }}/headers/
    @cp {{ core }}/swift/skeleton_coreFFI.modulemap {{ generated }}/headers/module.modulemap
    @chmod -R u+w {{ generated }}
    {{ xcode }} xcodebuild -create-xcframework \
        -library {{ core }}/aarch64-apple-ios/libskeleton_core.a -headers {{ generated }}/headers \
        -library {{ core }}/aarch64-apple-ios-sim/libskeleton_core.a -headers {{ generated }}/headers \
        -output {{ generated }}/SkeletonCore.xcframework

# Generate the Xcode project from `ios/project.yml` and `app.toml`.
project: config icon framework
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
    @rm -rf {{ generated }} {{ core }} {{ products }} ios/App.xcodeproj ios/Assets.xcassets/AppIcon.appiconset/icon.png
