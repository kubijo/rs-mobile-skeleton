#!/usr/bin/env python3
"""Build the shared view as the one framework Xcode links."""

import shutil
import subprocess
import sys
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from typing import Literal, cast

import tyro
from apple import link_konan_dependencies, xcode_first
from running import run

# Each is the slowest step of an iOS build.
TARGETS = {
    'simulator': ['IosSimulatorArm64'],
    'all': ['IosSimulatorArm64', 'IosArm64'],
}


@dataclass(frozen=True)
class Options:
    slices: tyro.conf.Positional[Literal['simulator', 'all']]
    """What to build for: `all` adds the phone."""
    output: tyro.conf.Positional[Path]
    """The framework to write."""


def framework(target: str) -> str:
    # The directory is the target with a small first letter.
    directory = target[0].lower() + target[1:]
    return f'apps/ui/build/bin/{directory}/debugFramework/SkeletonUI.framework'


def main() -> None:
    options = cast(Callable[..., Options], tyro.cli)(Options, prog='ios-framework.py', description=__doc__)
    targets = TARGETS[options.slices]
    env = xcode_first()

    link_konan_dependencies()
    tasks = [f':ui:linkDebugFramework{target}' for target in targets]
    _ = run(['gradle', '--project-dir', 'apps', '--no-daemon', *tasks], env=env)

    shutil.rmtree(options.output, ignore_errors=True)
    options.output.parent.mkdir(parents=True, exist_ok=True)
    frameworks = [part for target in targets for part in ('-framework', framework(target))]
    command = ['xcodebuild', '-create-xcframework', *frameworks, '-output', str(options.output)]
    _ = run(command, env=env)


if __name__ == '__main__':
    try:
        main()
    except subprocess.CalledProcessError as error:
        sys.exit(error.returncode)
    except KeyboardInterrupt:
        sys.exit(130)
