#!/usr/bin/env python3
"""Start this repo's emulator unless it is running, wait until it has booted, and print its serial."""

import os
import platform
import subprocess
import sys
import time
from pathlib import Path

from running import run

NAME = 'skeleton'
# The SDK's generic phone. With no profile named,
# `avdmanager` makes a screen of 320 by 640 pixels.
PROFILE = 'medium_phone'
# `adb` names an emulator after its port,
# so a fixed port is what makes the serial known.
PORT = 5580
SERIAL = f'emulator-{PORT}'

STATE = Path('.tmp/android').absolute()
LOG = STATE / 'emulator.log'
LOG_LINES_SHOWN = 20

# For a while after booting the device still drops off `adb` and refuses
# to start apps, so it has to answer this many times running.
STEADY = 10
# Five minutes: a cold boot without a GPU is slow, but not that slow.
TRIES = 150
TRY_EVERY_SECONDS = 2


def say(words: str) -> None:
    # A caller takes whatever is on stdout for the serial.
    print(words, file=sys.stderr, flush=True)


def required(variable: str) -> str:
    value = os.environ.get(variable)
    if not value:
        sys.exit(f"{variable} is not set: run this through 'just android::run emulator' or 'just android::test-ui'")
    return value


def attached() -> bool:
    try:
        adb = subprocess.run(['adb', 'devices'], check=True, stdout=subprocess.PIPE, text=True)
    except (OSError, subprocess.CalledProcessError) as error:
        sys.exit(f'`adb` did not list the devices: {error}')
    return any(line.split()[:1] == [SERIAL] for line in adb.stdout.splitlines())


def shell(*command: str) -> str | None:
    """What the command printed on the device, or none if it failed."""
    adb = subprocess.run(
        ['adb', '-s', SERIAL, 'shell', *command],
        check=False,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        text=True,
    )
    return adb.stdout.strip() if adb.returncode == 0 else None


def ready() -> bool:
    return shell('getprop', 'sys.boot_completed') == '1' and shell('pm', 'path', 'android') is not None


def create_device(avds: Path) -> None:
    """Replace a virtual device made from anything else, along with what was installed on it."""
    image = required('ANDROID_SYSTEM_IMAGE')
    wanted = f'{PROFILE} {image}'
    made_from = avds / f'{NAME}.avd' / 'made-from'
    if made_from.exists() and made_from.read_text().strip() == wanted:
        return
    create = ['avdmanager', 'create', 'avd', '--force', '--name', NAME, '--device', PROFILE, '--package', image]
    try:
        _ = run(create, stdin=subprocess.DEVNULL, stdout=sys.stderr)
    except (OSError, subprocess.CalledProcessError) as error:
        sys.exit(f'the virtual device could not be made: {error}')
    _ = made_from.write_text(f'{wanted}\n')


def start() -> subprocess.Popen[bytes]:
    home = STATE / 'home'
    avds = home / 'avd'
    avds.mkdir(parents=True, exist_ok=True)
    os.environ['ANDROID_USER_HOME'] = str(home)
    os.environ['ANDROID_AVD_HOME'] = str(avds)
    create_device(avds)

    has_display = platform.system() == 'Darwin' or any(map(os.environ.get, ('DISPLAY', 'WAYLAND_DISPLAY')))
    command = [
        f'{required("ANDROID_HOME")}/emulator/emulator',
        *('-avd', NAME),
        *('-port', str(PORT)),
        *([] if has_display else ['-no-window']),
        '-no-audio',
        '-no-boot-anim',
        '-no-snapshot',
        *('-gpu', 'swiftshader_indirect'),
    ]
    say(f'Starting the emulator, which takes about a minute; its log is {LOG}')
    with LOG.open('wb') as log:
        # It outlives this script, so it gets a session of its own,
        # and must not hold on to anything this script was handed.
        # Determinate Nix 3.26.0 leaves `nix develop`'s command
        # a socket to its crash handler, which until that closes
        # keeps open the pipe the serial is read from.
        return subprocess.Popen(
            command,
            stdin=subprocess.DEVNULL,
            stdout=log,
            stderr=subprocess.STDOUT,
            close_fds=True,
            start_new_session=True,
        )


def wait_until_ready(emulator: subprocess.Popen[bytes] | None) -> None:
    steady = 0
    for _ in range(TRIES):
        if ready():
            steady += 1
            if steady == STEADY:
                return
        else:
            steady = 0
            if emulator is not None and emulator.poll() is not None:
                end = '\n'.join(LOG.read_text(errors='replace').splitlines()[-LOG_LINES_SHOWN:])
                sys.exit(f'the emulator stopped before it had booted; the end of {LOG}:\n{end}')
        time.sleep(TRY_EVERY_SECONDS)
    sys.exit(f'the emulator did not finish booting; see {LOG}')


def main() -> None:
    wait_until_ready(None if attached() else start())
    running = shell('getprop', 'ro.boot.qemu.avd_name')
    if running != NAME:
        sys.exit(f'port {PORT} is taken by another emulator, `{running}`; close it first')
    print(SERIAL)


if __name__ == '__main__':
    try:
        main()
    except KeyboardInterrupt:
        sys.exit(130)
