set working-directory := '../..'

import 'common.just'

generated := 'apps/ios/Generated'
inputs := '.tmp/ios/inputs'
products := '.tmp/ios/build'
app := products / 'Build/Products/Debug-iphonesimulator/App.app'

# Xcode's tools must not see the Nix shell, whose compiler settings are for macOS, not for a phone.
xcode := 'env -i HOME="$HOME" PATH=/usr/bin:/bin:/usr/sbin:/sbin'

# Refuse an Xcode other than the one `app.toml` names.
[private]
toolchain:
    @{{ xcode }} infra/scripts/ios-xcode.sh "$(just dev config ios.xcode)"

[private]
config: toolchain inputs
    @mkdir -p {{ generated }}
    @cp {{ inputs }}/App.xcconfig {{ generated }}/App.xcconfig
    @chmod u+w {{ generated }}/App.xcconfig

[private]
icon: inputs
    @cp {{ inputs }}/icon.png apps/ios/Assets.xcassets/AppIcon.appiconset/icon.png
    @chmod u+w apps/ios/Assets.xcassets/AppIcon.appiconset/icon.png

# Link what Nix builds for Xcode: the core, its bindings, the glyphs, the icon and the settings.
inputs:
    @mkdir -p .tmp/ios .tmp/shared
    @nix build .#shared-inputs --out-link .tmp/shared/inputs
    @nix build .#ios-inputs --out-link {{ inputs }}

# Link the shared view for the simulator, or for the phone too when `slices` is `all`.
[private]
framework slices='simulator': toolchain inputs
    @nix develop --command infra/scripts/ios-framework.sh {{ slices }} {{ generated }}/SkeletonUI.xcframework

# Generate the Xcode project from `apps/ios/project.yml` and `app.toml`.
project slices='simulator': config icon (framework slices)
    @just in-shell xcodegen generate --spec apps/ios/project.yml

# Build the app for the simulator, unsigned.
build: project
    {{ xcode }} xcodebuild build \
        -project apps/ios/App.xcodeproj \
        -scheme App \
        -configuration Debug \
        -destination 'generic/platform=iOS Simulator' \
        -derivedDataPath {{ products }} \
        ARCHS=arm64 \
        CODE_SIGNING_ALLOWED=NO

# Build, install and start the app on a simulator, booting one if none is running.
run: build
    #!/usr/bin/env bash
    set -euo pipefail
    id="$(just dev config app.id)"
    device="$({{ xcode }} infra/scripts/ios-simulator.sh)"
    {{ xcode }} xcrun simctl install "$device" {{ app }}
    {{ xcode }} xcrun simctl launch "$device" "$id"
    {{ xcode }} open -a Simulator

# Sign the app and put it on the plugged-in iPhone, or say what to do next. Never tried on a real phone.
device: (project 'all')
    #!/usr/bin/env bash
    set -euo pipefail
    id="$(just dev config app.id)"
    team="$(just dev config ios.development_team)"
    jq="$(nix develop .#lean --command sh -c 'command -v jq')"
    {{ xcode }} JQ="$jq" DEVICE="${DEVICE:-}" infra/scripts/ios-device.sh "$id" "$team" apps/ios/App.xcodeproj .tmp/ios/device

# Walk the app through `infra/maestro/flow.yaml` on a headless simulator and record it into `.tmp/ui/ios`.
test-ui: build
    #!/usr/bin/env bash
    set -euo pipefail
    id="$(just dev config app.id)"
    device="$({{ xcode }} infra/scripts/ios-simulator.sh)"
    {{ xcode }} xcrun simctl install "$device" {{ app }}
    nix develop .#ios-ui --command infra/scripts/ui-flow.sh ios "$id"

# Remove what the build produced.
clean:
    @rm -rf {{ generated }} {{ inputs }} {{ products }} apps/ios/App.xcodeproj apps/ios/Assets.xcassets/AppIcon.appiconset/icon.png
