#!/usr/bin/env python3
"""Walk the installed app through `infra/maestro/flow.yaml` on a booted device.

The recording, the screenshots and Maestro's report land in `.tmp/ui/PLATFORM`.
"""

import os
import plistlib
import re
import shutil
import signal
import subprocess
import sys
import time
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from typing import Literal, cast

import tyro
from apple import XCODE, xcode_first
from running import run

FLOWS = Path('infra/maestro').absolute()
LOG_LINES_SHOWN = 80
SETTLES_WITHIN_SECONDS = 10

APPLICATIONS = Path('/Applications')
TEST_HELPER = 'SharedFrameworks/DVTInstrumentsFoundation.framework/Versions/A/Resources/DTServiceHub'
HELPER_ANSWERS_WITHIN_SECONDS = 30


@dataclass(frozen=True)
class Options:
    platform: tyro.conf.Positional[Literal['android', 'ios']]
    """What the device runs."""
    app_id: tyro.conf.Positional[str]
    """The app's identifier."""
    app_name: tyro.conf.Positional[str]
    """What the device calls the app."""
    serial: str = ''
    """The Android device, as `adb` calls it."""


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


def environment(platform: str) -> dict[str, str]:
    env = {'MAESTRO_CLI_NO_ANALYTICS': '1', 'MAESTRO_DISABLE_UPDATE_CHECK': 'true'}
    if platform == 'android':
        return {**os.environ, **env}
    return {
        **xcode_first(),
        **env,
        'DEVELOPER_DIR': str(xcode_for_tests()),
        # Five minutes. On a freshly booted simulator Maestro's driver
        # has taken longer to start than the default wait.
        'MAESTRO_DRIVER_STARTUP_TIMEOUT': '300000',
    }


def change_setting(serial: str, *change: str) -> None:
    _ = run(['adb', '-s', serial, 'shell', 'settings', *change], check=False)


def walk(options: Options, out: Path) -> int:
    """Hides Android's error dialogs meanwhile.

    On a slow machine it reports in one that its own System UI is not responding, which covers the app.
    One that is already open stays open, so the flow begins by closing it.
    """
    report = out / 'report'
    shutil.rmtree(report, ignore_errors=True)
    command = [
        *('maestro', '--platform', options.platform),
        *(('--device', options.serial) if options.serial else ()),
        'test',
        *('--env', f'APP_ID={options.app_id}'),
        *('--env', f'APP_NAME={options.app_name}'),
        *('--debug-output', str(report)),
        '--flatten-debug-output',
        str(FLOWS / 'flow.yaml'),
    ]
    if options.platform == 'android':
        change_setting(options.serial, 'put', 'global', 'hide_error_dialogs', '1')
    # Maestro leaves its files where it runs.
    status = run(command, check=False, cwd=out, env=environment(options.platform))
    if options.platform == 'android':
        change_setting(options.serial, 'delete', 'global', 'hide_error_dialogs')
    return status


def log_of(out: Path) -> str:
    log = out / 'report/maestro.log'
    return log.read_text(errors='replace') if log.is_file() else ''


def reason_of(out: Path) -> list[str]:
    """Maestro prints only the step that failed; the reason is in its log.

    If its driver never starts on iOS, that log has only the attempts to reach it,
    and the reason is in the driver's own.
    """
    lines = log_of(out).splitlines()
    checks = [line for line in lines if 'xcTestDriverStatusCheck' in line]
    driver_logs = sorted((out / 'report').glob('xctest_runner_*.log'))
    if driver_logs and checks and '[Failed]' in checks[-1]:
        return driver_logs[-1].read_text(errors='replace').splitlines()
    return [line for line in lines if not re.search(r'\[(DEBUG|TRACE)\]', line)]


def collect(out: Path) -> None:
    """Maestro chooses where it puts the recording and the screenshots."""
    recording = out / 'recording.mp4'
    recorded = [path for root in (out, FLOWS) for path in root.rglob('recording.mp4') if path != recording]
    if recorded:
        _ = recorded[0].replace(recording)
    screenshots = [path for root in (out / 'report', FLOWS) for path in root.rglob('*.png')]
    for screenshot in screenshots:
        if 'takeScreenshot' in str(screenshot):
            _ = screenshot.replace(out / screenshot.name)


def main() -> None:
    options = cast(Callable[..., Options], tyro.cli)(Options, prog='ui-flow.py', description=__doc__)
    if options.platform == 'android' and not options.serial:
        sys.exit('which Android device? Name it with --serial')

    out = Path('.tmp/ui').absolute() / options.platform
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True)

    print(f'Walking {options.app_id} through {FLOWS}/flow.yaml on {options.platform}', flush=True)
    status = walk(options, out)
    # A freshly booted emulator can drop off `adb` once, as the first app
    # starts. That failure and no other earns a second walk.
    if status != 0 and options.platform == 'android' and 'device offline' in log_of(out):
        print('The emulator dropped off adb; waiting for it and walking once more', flush=True)
        if run(['adb', '-s', options.serial, 'wait-for-device'], check=False) == 0:
            time.sleep(SETTLES_WITHIN_SECONDS)
            status = walk(options, out)

    collect(out)
    for path in sorted(path for path in out.rglob('*') if path.is_file()):
        print(f'{path.stat().st_size:>12,}  {path.relative_to(out)}')

    if status != 0:
        print('\n'.join(reason_of(out)[-LOG_LINES_SHOWN:]))
        sys.exit(status)
    recording = out / 'recording.mp4'
    if not recording.is_file() or recording.stat().st_size == 0:
        sys.exit(f'the walk passed but left no recording at {recording}')


if __name__ == '__main__':
    try:
        main()
    except KeyboardInterrupt:
        sys.exit(130)
