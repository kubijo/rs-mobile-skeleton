#!/usr/bin/env bash
# Posts a platform's recorded UI walk to a pull request's Artifacts tab.
#
#   ci-publish-ui.sh PLATFORM PULL_REQUEST
#
# Reads what `scripts/ui-flow.sh` left in `.tmp/ui/PLATFORM`. Publishing under the same name
# again replaces the earlier report, so the tab shows one walk per platform: the latest.
# Needs GH_TOKEN with `contents: write` and `pull-requests: write`, and GITHUB_REPOSITORY.
# With APP_URL set, the report links to the built app: the address of the run's own artifact.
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
    echo "Commit \`${GITHUB_SHA:-unknown}\`, walked through \`ui/flow.yaml\` on a headless device."
    echo
    if [ -s "$recording" ]; then
        echo "The walk passed. The recording and its screenshots follow."
    else
        echo "The walk left no recording: it failed, or never started. The job's log says why."
    fi
    # This tab takes pictures and video only, so the app itself stays with the run that built it.
    if [ -n "${APP_URL:-}" ]; then
        echo
        echo "[Download the app this walk used]($APP_URL), as a zip. GitHub asks you to be signed in."
    fi
} >"$report"

# The expansion below is spelt for macOS's old bash, which calls an empty array unset.
attach=()
if [ -s "$recording" ]; then
    attach=(--attach "$recording")
fi
# The walk's screenshots follow the recording, in the order it took them.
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
