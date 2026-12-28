#!/usr/bin/env bash
# Posts what `ui-flow.sh` recorded to a pull request's
# Artifacts tab, replacing the platform's earlier report.
#
#   ci-publish-ui.sh PLATFORM PULL_REQUEST
#
# GH_TOKEN needs `contents: write` and `pull-requests: write`.
# APP_URL, if set, is where the built app can be downloaded.
set -euo pipefail

platform="$1"
pull_request="$2"

: "${GH_TOKEN:?a token that may write to the pull request}"
: "${GITHUB_REPOSITORY:?the repository, as OWNER/NAME}"

out="$PWD/.tmp/ui/$platform"
recording="$out/recording.mp4"
report="$out/report.md"
mkdir -p "$out"

{
    echo "# UI walk on $platform"
    echo
    echo "Commit \`${GITHUB_SHA:-unknown}\`, walked through \`infra/maestro/flow.yaml\` on a headless device."
    echo
    if [ -s "$recording" ]; then
        echo "The walk passed. The recording and its screenshots follow."
    else
        echo "The walk left no recording: it failed, or never started. The job's log says why."
    fi
    # The tab takes only pictures and video, so the app is linked.
    if [ -n "${APP_URL:-}" ]; then
        echo
        echo "[Download the app this walk used]($APP_URL), as a zip. GitHub asks you to be signed in."
    fi
} >"$report"

# macOS's old bash calls an empty array unset,
# which is why its expansion below has a guard.
attach=()
if [ -s "$recording" ]; then
    attach=(--attach "$recording")
fi
for screenshot in "$out"/*.png; do
    if [ -s "$screenshot" ]; then
        attach+=(--attach "$screenshot")
    fi
done

nix run .#gh-pr-artifact -- publish "$pull_request" \
    --repo "$GITHUB_REPOSITORY" \
    --name "ui-walk-$platform" \
    --body-file "$report" \
    ${attach[@]+"${attach[@]}"}
