#!/usr/bin/env python3
"""Run `apps/ios/HomeScreenTests` on a booted simulator: the menu on the app's icon, and its widget.

The pictures, and Xcode's own report, land in `.tmp/ui/ios`.

Maestro is no help here. It holds an icon for three seconds, and iOS takes a hold that long
for the wish to move the icons: https://support.apple.com/guide/iphone/iphcc8f419db/ios
"""

import shutil
import sys
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from typing import cast

import tyro
from apple import XCODE, xcode_for_tests
from running import run

OUT = Path('.tmp/ui/ios').absolute()


@dataclass(frozen=True)
class Options:
    products: tyro.conf.Positional[Path]
    """Where `xcodebuild build-for-testing` wrote."""
    device: tyro.conf.Positional[str]
    """The simulator's identifier."""


def built_tests(products: Path) -> Path:
    """The newest list of what to run. Every iOS SDK that has built here leaves one of its own."""
    found = list((products / 'Build/Products').glob('*.xctestrun'))
    if not found:
        sys.exit(f'no tests are built in {products}')
    return max(found, key=lambda path: path.stat().st_mtime)


def main() -> None:
    options = cast(Callable[..., Options], tyro.cli)(Options, prog='ios-home-screen.py', description=__doc__)
    OUT.mkdir(parents=True, exist_ok=True)
    report = OUT / 'home-screen.xcresult'
    shutil.rmtree(report, ignore_errors=True)
    command = [
        *('xcodebuild', 'test-without-building'),
        *('-xctestrun', str(built_tests(options.products))),
        *('-destination', f'id={options.device}'),
        # On this simulator, not on a copy of it.
        *('-parallel-testing-enabled', 'NO'),
        *('-resultBundlePath', str(report)),
    ]
    env = {
        **XCODE,
        'DEVELOPER_DIR': str(xcode_for_tests()),
        # Xcode hands this to the tests as `PICTURES`.
        'TEST_RUNNER_PICTURES': str(OUT),
    }
    status = run(command, check=False, env=env)
    if status != 0:
        names = OUT / 'failed.txt'
        if names.is_file():
            print(f'What was on the screen: {OUT / "failed.png"}, and by name in {names}', file=sys.stderr)
        sys.exit(status)


if __name__ == '__main__':
    try:
        main()
    except KeyboardInterrupt:
        sys.exit(130)
