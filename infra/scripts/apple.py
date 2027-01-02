"""What the scripts that use Apple's tools share."""

import os
import plistlib
import signal
import subprocess
import sys
from pathlib import Path
from typing import cast

SYSTEM_PATH = '/usr/bin:/bin:/usr/sbin:/sbin'

# Xcode's tools must not see the Nix shell,
# whose compiler settings are for macOS, not for a phone.
XCODE = {'HOME': os.environ['HOME'], 'PATH': SYSTEM_PATH}

APPLICATIONS = Path('/Applications')
TEST_HELPER = 'SharedFrameworks/DVTInstrumentsFoundation.framework/Versions/A/Resources/DTServiceHub'
HELPER_ANSWERS_WITHIN_SECONDS = 30


def xcode_first() -> dict[str, str]:
    """This environment, for a tool from Nix that works through Xcode's own.

    It must not find Nix's stand-in for the Apple SDK.
    """
    kept = {name: value for name, value in os.environ.items() if name not in {'DEVELOPER_DIR', 'SDKROOT'}}
    return {**kept, 'PATH': f'{SYSTEM_PATH}:{os.environ["PATH"]}'}


def can_test(developer_dir: Path) -> bool:
    """Whether macOS lets this Xcode run tests in the simulator.

    It kills the test helper of an Xcode too old for it, and the test then hangs without a reason:
    https://github.com/callstack/agent-device/issues/3449
    """
    helper = developer_dir.parent / TEST_HELPER
    if not helper.is_file():
        return True
    try:
        done = subprocess.run(
            [helper, '--help'],
            check=False,
            env=XCODE,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            timeout=HELPER_ANSWERS_WITHIN_SECONDS,
        )
    except subprocess.TimeoutExpired:
        return True
    return done.returncode != -signal.SIGKILL


def version_of(developer_dir: Path) -> tuple[int, ...]:
    with (developer_dir.parent / 'version.plist').open('rb') as file:
        version = cast(dict[str, str], plistlib.load(file))['CFBundleShortVersionString']
    return tuple(int(part) for part in version.split('.'))


def xcode_for_tests() -> Path:
    """The selected Xcode, or the newest one that can test if that can't."""
    selecting = subprocess.run(['xcode-select', '-p'], check=True, env=XCODE, stdout=subprocess.PIPE, text=True)
    selected = Path(selecting.stdout.strip())
    if can_test(selected):
        return selected
    installed = [app / 'Contents/Developer' for app in APPLICATIONS.glob('Xcode*.app')]
    for other in sorted(installed, key=version_of, reverse=True):
        if can_test(other):
            print(f'This macOS keeps {selected} from running tests, so {other} runs them', flush=True)
            return other
    sys.exit(f'this macOS keeps {selected} from running tests; install a newer Xcode beside it, for the walk alone')


def link_konan_dependencies() -> None:
    """Hand Kotlin's compiler for iOS its LLVM and `libffi`, where the Nix shell has pinned copies.

    The compiler downloads whatever is missing from its directory
    or from the list there of what it has unpacked, so both are filled in.
    """
    pinned = os.environ.get('KONAN_DEPENDENCIES')
    if not pinned:
        return
    data = os.environ.get('KONAN_DATA_DIR')
    dependencies = (Path(data) if data else Path.home() / '.konan') / 'dependencies'
    dependencies.mkdir(parents=True, exist_ok=True)
    extracted = dependencies / '.extracted'
    extracted.touch()
    for source in sorted(path for path in Path(pinned).iterdir() if path.is_dir()):
        link = dependencies / source.name
        if link.is_symlink() and not link.exists():
            # Nix has collected the copy it led to.
            link.unlink()
        if not link.exists():
            link.symlink_to(source)
        if source.name not in extracted.read_text().splitlines():
            with extracted.open('a') as names:
                _ = names.write(f'{source.name}\n')
