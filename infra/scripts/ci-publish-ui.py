#!/usr/bin/env python3
"""Post what `ui-flow.py` recorded to a pull request's Artifacts tab.

It replaces the platform's earlier report. GH_TOKEN needs `contents: write` and
`pull-requests: write`. APP_URL, if set, is where the built app can be downloaded.
"""

import os
import sys
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from typing import Literal, cast

import tyro
from running import run


@dataclass(frozen=True)
class Options:
    platform: tyro.conf.Positional[Literal['android', 'ios']]
    """Whose walk to post."""
    pull_request: tyro.conf.Positional[int]
    """The pull request's number."""


def required(variable: str) -> str:
    value = os.environ.get(variable)
    if not value:
        sys.exit(f'{variable} is not set')
    return value


def is_filled(path: Path) -> bool:
    return path.is_file() and path.stat().st_size > 0


def report(platform: str, *, recorded: bool) -> str:
    commit = os.environ.get('GITHUB_SHA', 'unknown')
    outcome = (
        'The walk passed. The recording and its screenshots follow.'
        if recorded
        else "The walk left no recording: it failed, or never started. The job's log says why."
    )
    paragraphs = [
        f'# UI walk on {platform}',
        f'Commit `{commit}`, walked through `infra/maestro/flow.yaml` on a headless device.',
        outcome,
    ]
    # The tab takes only pictures and video, so the app is linked.
    app = os.environ.get('APP_URL')
    if app:
        paragraphs.append(f'[Download the app this walk used]({app}), as a zip. GitHub asks you to be signed in.')
    return '\n\n'.join(paragraphs) + '\n'


def main() -> None:
    options = cast(Callable[..., Options], tyro.cli)(Options, prog='ci-publish-ui.py', description=__doc__)
    _ = required('GH_TOKEN')
    repository = required('GITHUB_REPOSITORY')

    out = Path('.tmp/ui').absolute() / options.platform
    out.mkdir(parents=True, exist_ok=True)
    recording = out / 'recording.mp4'
    body = out / 'report.md'
    _ = body.write_text(report(options.platform, recorded=is_filled(recording)))

    attached = [path for path in (recording, *sorted(out.glob('*.png'))) if is_filled(path)]
    command = [
        *('nix', 'run', '.#gh-pr-artifact', '--'),
        *('publish', str(options.pull_request)),
        *('--repo', repository),
        *('--name', f'ui-walk-{options.platform}'),
        *('--body-file', str(body)),
        *(part for path in attached for part in ('--attach', str(path))),
    ]
    sys.exit(run(command, check=False))


if __name__ == '__main__':
    try:
        main()
    except KeyboardInterrupt:
        sys.exit(130)
