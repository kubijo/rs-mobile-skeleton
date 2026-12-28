#!/usr/bin/env python3
"""Stop unless the selected Xcode is the wanted one."""

import re
import subprocess
import sys
from collections.abc import Callable
from dataclasses import dataclass
from typing import cast

import tyro
from apple import XCODE


@dataclass(frozen=True)
class Options:
    wanted: tyro.conf.Positional[str]
    """A version, as `major` or `major.minor`."""


def output(*command: str) -> str:
    """What the command printed, or nothing if it failed."""
    try:
        done = subprocess.run(
            command, check=True, env=XCODE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True
        )
    except (OSError, subprocess.CalledProcessError):
        return ''
    return done.stdout.strip()


def main() -> None:
    wanted = cast(Callable[..., Options], tyro.cli)(Options, prog='ios-xcode.py', description=__doc__).wanted
    version = re.search(r'^Xcode (\S+)', output('xcodebuild', '-version'), re.MULTILINE)
    if version is None:
        sys.exit(f'Xcode is not installed or not selected; app.toml asks for Xcode {wanted}')
    if not f'{version[1]}.'.startswith(f'{wanted}.'):
        selected = output('xcode-select', '-p')
        print(
            f'app.toml asks for Xcode {wanted}, but the selected one is {version[1]} ({selected})',
            "select the right one with 'sudo xcode-select -s', or change ios.xcode in app.toml",
            sep='\n',
            file=sys.stderr,
        )
        sys.exit(1)


if __name__ == '__main__':
    try:
        main()
    except KeyboardInterrupt:
        sys.exit(130)
