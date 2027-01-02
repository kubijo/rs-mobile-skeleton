set working-directory := '../..'

import 'common.just'

generated := 'apps/ios/Generated'
inputs := '.tmp/ios/inputs'
products := '.tmp/ios/build'
app := products / 'Build/Products/Debug-iphonesimulator/App.app'

# Xcode's tools must not see the Nix shell, whose compiler settings are for macOS, not for a phone.
xcode := 'env -i HOME="$HOME" PATH=/usr/bin:/bin:/usr/sbin:/sbin'

# Has Python, but not Gradle and every Android library.
script-shell := 'nix develop .#lean --command'

# Refuse an Xcode other than the one `app.toml` names.
[private]
toolchain:
    @{{ script-shell }} infra/scripts/ios-xcode.py "$(just dev::config ios.xcode)"

[private]
config: toolchain inputs
    @mkdir -p {{ generated }}
    @cp {{ inputs }}/App.xcconfig {{ generated }}/App.xcconfig
    @chmod u+w {{ generated }}/App.xcconfig

[private]
pictures: inputs
    @cp {{ inputs }}/icon.png apps/ios/Assets.xcassets/AppIcon.appiconset/icon.png
    @chmod u+w apps/ios/Assets.xcassets/AppIcon.appiconset/icon.png
    @mkdir -p {{ generated }}
    @rm -rf {{ generated }}/Glyphs.xcassets
    @cp -R {{ inputs }}/Glyphs.xcassets {{ generated }}/Glyphs.xcassets
    @chmod -R u+w {{ generated }}/Glyphs.xcassets

# Link what Nix builds for Xcode: the core, its bindings, the glyphs, the icon and the settings.
inputs:
    @mkdir -p .tmp/ios .tmp/shared
    @nix build .#shared-inputs --out-link .tmp/shared/inputs
    @nix build .#ios-inputs --out-link {{ inputs }}

# Link the shared view for the simulator, or for the phone too when `slices` is `all`.
[private]
framework slices='simulator': toolchain inputs
    @nix develop --command infra/scripts/ios-framework.py {{ slices }} {{ generated }}/SkeletonUI.xcframework

# Generate the Xcode project from `apps/ios/project.yml` and `app.toml`.
project slices='simulator': config pictures (framework slices)
    @just in-shell xcodegen generate --spec apps/ios/project.yml

# Build the app for the simulator, which needs no certificate.
build: (xcodebuild 'build')

# Signs ad hoc, as an unsigned build would lack the App Group.
[private]
xcodebuild action: project
    {{ xcode }} xcodebuild {{ action }} \
        -project apps/ios/App.xcodeproj \
        -scheme App \
        -configuration Debug \
        -destination 'generic/platform=iOS Simulator' \
        -derivedDataPath {{ products }} \
        ARCHS=arm64 \
        CODE_SIGN_STYLE=Manual \
        CODE_SIGN_IDENTITY=-

# Build, install and start the app on `target`: `simulator`, or `device` for a plugged-in iPhone or iPad, by `name` or UDID if there are several. With none it asks.
run target='' name='':
    #!/usr/bin/env bash
    set -euo pipefail
    target={{ quote(target) }}
    if [ -z "$target" ] && [ -t 0 ]; then
        PS3='Number: '
        select target in simulator device; do
            if [ -n "$target" ]; then break; fi
        done
    fi
    case "$target" in
        simulator)
            if [ -n {{ quote(name) }} ]; then
                echo 'Only a device can be named; this uses whichever simulator is running, or boots one.' >&2
                exit 1
            fi
            just ios::run-on-simulator
            ;;
        device) just ios::run-on-device {{ quote(name) }} ;;
        *)
            echo "Name the target: \`simulator\` or \`device\`." >&2
            exit 1
            ;;
    esac

# Boots a simulator if none is running.
[private]
run-on-simulator: build
    #!/usr/bin/env bash
    set -euo pipefail
    id="$(just dev::config app.id)"
    device="$({{ script-shell }} infra/scripts/ios-simulator.py)"
    {{ xcode }} xcrun simctl install "$device" {{ app }}
    {{ xcode }} xcrun simctl launch "$device" "$id"
    {{ xcode }} open -a Simulator

# Signs the app too, or says what to do next.
[private]
run-on-device name='': (project 'all')
    #!/usr/bin/env bash
    set -euo pipefail
    id="$(just dev::config app.id)"
    team="$(just dev::config ios.development_team)"
    name={{ quote(name) }}

    # Joined by `=`, the device's name may start with a dash.
    {{ script-shell }} infra/scripts/ios-device.py \
        --app-id="$id" \
        --team="$team" \
        --project="apps/ios/App.xcodeproj" \
        --products=".tmp/ios/device" \
        --device="$name"

# Walk the app on a headless simulator, then its icon's menu and its widget, and record it into `.tmp/ui/ios`.
test-ui: (xcodebuild 'build-for-testing')
    #!/usr/bin/env bash
    set -euo pipefail
    id="$(just dev::config app.id)"
    name="$(just dev::config app.name)"
    device="$({{ script-shell }} infra/scripts/ios-simulator.py)"
    {{ xcode }} xcrun simctl install "$device" {{ app }}

    # The walk reinstalls the app to clear what it kept.
    # These lie outside it, where that may not reach.
    if ! group="$({{ xcode }} xcrun simctl get_app_container "$device" "$id" "group.$id")"; then
        echo "The build has no App Group \`group.$id\`, so its widget could not read what the app keeps." >&2
        exit 1
    fi
    rm -f "$group/settings.json" "$group/timer.json"

    nix develop .#ios-ui --command infra/scripts/ui-flow.py ios "$id" "$name"
    {{ script-shell }} infra/scripts/ios-home-screen.py {{ products }} "$device"

# Remove what the build produced.
clean:
    @rm -rf {{ generated }} {{ inputs }} {{ products }} apps/ios/App.xcodeproj apps/ios/Assets.xcassets/AppIcon.appiconset/icon.png
