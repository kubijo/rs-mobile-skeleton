#!/usr/bin/env bash
# Puts the app on an iPhone plugged into this Mac, and says what to do at each thing in the way.
#
#   ios-device.sh APP_ID TEAM PROJECT PRODUCTS
#
# APP_ID and TEAM are `app.id` and `ios.development_team` from `app.toml`; TEAM may be empty.
# PROJECT is the generated Xcode project and PRODUCTS where the build may write.
# JQ names a `jq` to read Xcode's device list with: this runs with Xcode's own environment,
# outside the Nix shell, so nothing from the flake is on its path. See `just/ios.just`.
#
# Written for macOS's own bash, which is old: no arrays of arrays, no `mapfile`.
# None of this has been run against a real phone. Where Apple's tools answer differently from
# what is expected here, the step prints what they said and stops.
set -euo pipefail

app_id="$1"
team="$2"
project="$3"
products="$4"
: "${JQ:?the path to jq}"

step() { printf '\n== %s\n' "$1"; }
stop() {
    printf '\n%s\n' "$1" >&2
    exit 1
}

# ---- 1. A signing team -----------------------------------------------------------------------

step "Signing team"
# Every signing certificate in the keychain names its team in the "organisational unit" field.
# The keychain prints them one after another, and `openssl` reads one at a time, so each is
# handed over on its own.
subjects() {
    awk -v read='openssl x509 -noout -subject 2>/dev/null' '
        /BEGIN CERTIFICATE/ { pem = "" }
        { pem = pem $0 "\n" }
        /END CERTIFICATE/ { printf "%s", pem | read; close(read) }
    '
}
teams="$(security find-certificate -a -c 'Apple Development' -p 2>/dev/null \
    | subjects | sed -n 's/.*OU *= *\([A-Z0-9]\{10\}\).*/\1/p' | sort -u)"

if [ -z "$teams" ]; then
    stop "This Mac has no Apple Development certificate, so nothing can be signed yet.

  1. Open Xcode, then Settings > Accounts.
  2. Press +, choose Apple ID, and sign in. A free Apple ID is enough; it makes a 'Personal Team'.
  3. Select the team, press Manage Certificates, press +, choose Apple Development.
  4. Run this again."
fi

if [ -z "$team" ]; then
    stop "app.toml does not name a signing team. This Mac can sign for:

$(printf '%s\n' "$teams" | sed 's/^/    /')

Put one of them in app.toml as ios.development_team, then run this again."
fi

if ! printf '%s\n' "$teams" | grep -qx "$team"; then
    stop "app.toml names team $team, but this Mac holds certificates only for:

$(printf '%s\n' "$teams" | sed 's/^/    /')

Change ios.development_team in app.toml, or add that team's account in Xcode > Settings > Accounts."
fi
echo "Team $team, with a certificate in the keychain."

case "$app_id" in
com.example.*)
    echo "Note: the app's identifier is $app_id. Apple registers each identifier to one team,"
    echo "and someone else may hold this one. If the build fails to register it, change app.id"
    echo "in app.toml to one of your own, such as one starting with your reversed domain."
    ;;
esac

# ---- 2. A phone ------------------------------------------------------------------------------

step "iPhone"
list="$(mktemp)"
trap 'rm -f "$list"' EXIT
if ! xcrun devicectl list devices --json-output "$list" >/dev/null 2>&1; then
    stop "Xcode's device tool would not list devices. Open Xcode once so it finishes installing its
components, then run this again."
fi

# One line per paired iPhone or iPad: identifier, hardware identifier, name.
phones="$("$JQ" -r '
    .result.devices[]?
    | select(.hardwareProperties.platform == "iOS")
    | select(.connectionProperties.pairingState == "paired")
    | [.identifier, .hardwareProperties.udid, .deviceProperties.name] | @tsv
' "$list")"

if [ -z "$phones" ]; then
    stop "No paired iPhone is connected.

  1. Plug the iPhone into this Mac with a cable and unlock it.
  2. On the phone, answer 'Trust This Computer?' with Trust, and enter its passcode.
  3. On the phone, open Settings > Privacy & Security > Developer Mode and switch it on.
     The phone restarts; confirm when it asks again. The switch only appears once the phone
     has been connected to a Mac with Xcode, so if it is missing, open Xcode's
     Window > Devices and Simulators with the phone plugged in, then look again.
  4. Run this again."
fi

if [ "$(printf '%s\n' "$phones" | wc -l | tr -d ' ')" -gt 1 ] && [ -z "${DEVICE:-}" ]; then
    stop "More than one iPhone is paired. Say which with DEVICE, using a name from this list:

$(printf '%s\n' "$phones" | cut -f3 | sed 's/^/    /')

For example: DEVICE='My iPhone' just ios device"
fi

if [ -n "${DEVICE:-}" ]; then
    phone="$(printf '%s\n' "$phones" | awk -F '\t' -v name="$DEVICE" '$3 == name')"
    [ -n "$phone" ] || stop "No paired iPhone is called '$DEVICE'."
else
    phone="$phones"
fi
device="$(printf '%s' "$phone" | cut -f1)"
udid="$(printf '%s' "$phone" | cut -f2)"
name="$(printf '%s' "$phone" | cut -f3)"
echo "$name"

# ---- 3. Build and sign -----------------------------------------------------------------------

step "Build and sign"
log="$products/device-build.log"
mkdir -p "$products"
# `-allowProvisioningUpdates` lets Xcode register the phone and the identifier with Apple and
# fetch a profile, which is what its own Run button does.
if ! xcodebuild build \
    -project "$project" \
    -scheme App \
    -configuration Debug \
    -destination "id=$udid" \
    -derivedDataPath "$products" \
    -allowProvisioningUpdates >"$log" 2>&1; then
    grep -E 'error:' "$log" | sort -u | head -n 20 >&2 || true
    echo >&2
    if grep -q 'No Account for Team\|No account for team' "$log"; then
        echo "Xcode is not signed in to team $team: add its account in Xcode > Settings > Accounts." >&2
    fi
    if grep -q 'Failed to register bundle identifier\|cannot be registered' "$log"; then
        echo "Apple would not register $app_id to your team: change app.id in app.toml to one of your own." >&2
    fi
    if grep -q 'Developer Mode' "$log"; then
        echo "Developer Mode is off on the phone: Settings > Privacy & Security > Developer Mode." >&2
    fi
    if grep -q 'entitlement\|Entitlement' "$log"; then
        echo "The team may not sign an entitlement the app asks for. With ios.card_emulation set in" >&2
        echo "app.toml that is the card emulation one, which Apple grants on application; unset it." >&2
    fi
    if grep -q 'maximum number of\|Maximum number of' "$log"; then
        echo "A free team may register only a few apps and phones a week; wait, or use another identifier." >&2
    fi
    stop "The signed build failed. The whole log is in $log."
fi
built="$products/Build/Products/Debug-iphoneos/App.app"
[ -d "$built" ] || stop "The build succeeded but left no app at $built."
echo "Built and signed."

# ---- 4. Install and start --------------------------------------------------------------------

step "Install"
xcrun devicectl device install app --device "$device" "$built" \
    || stop "The phone refused the app. Keep it unlocked and plugged in, then run this again."

step "Start"
if ! xcrun devicectl device process launch --device "$device" "$app_id"; then
    stop "The app is installed but the phone would not start it. With a free team that is usually
the phone not trusting you yet:

  On the phone, open Settings > General > VPN & Device Management, tap your Apple ID under
  'Developer App', and tap Trust. Then open the app from the Home Screen."
fi

echo
echo "Running on $name."
echo "Signed with a free team, the app stops opening after 7 days; run this again to renew it."
