#!/usr/bin/env python3
"""Print the serial of the Android device to use.

It never chooses one itself: with no target it asks,
even about a single device, and fails without a terminal.

A device on the network is listed after `adb connect`.
"""

import contextlib
import os
import re
import subprocess
import sys
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from typing import Annotated, NewType, cast

import tyro

Serial = NewType('Serial', str)

EMULATOR = 'emulator'
EMULATOR_LINE = f"{EMULATOR}   this repo's own, started if it is not running"


@dataclass(frozen=True)
class Options:
    target: Annotated[
        str,
        tyro.conf.Positional,
        tyro.conf.arg(metavar='[emulator|SERIAL]', help_behavior_hint='(default: ask)'),
    ] = ''
    """This repo's own emulator, started if it is not running, or an attached device by its serial."""


@dataclass(frozen=True)
class Device:
    serial: Serial
    status: str
    """What `adb` says of it: a state, then details."""

    @property
    def usable(self) -> bool:
        return self.status.split()[0] == 'device'

    @property
    def line(self) -> str:
        if not self.usable:
            return f'{self.serial}   cannot be used: {self.status}'
        model = re.search(r'\bmodel:(\S+)', self.status)
        return f'{self.serial}   {model[1] if model else "unknown model"}'


def parse_options() -> Options:
    # A caller takes whatever is on stdout for the serial.
    with contextlib.redirect_stdout(sys.stderr):
        return cast(Callable[..., Options], tyro.cli)(Options, prog='android-target.py', description=__doc__)


def parse_devices(listing: str) -> list[Device]:
    # Starting its server, `adb` may talk about that first.
    _, _, rows = listing.partition('List of devices attached\n')
    fields = (row.split(maxsplit=1) for row in rows.splitlines() if row.strip())
    return [Device(Serial(serial), status) for serial, status in fields]


def attached() -> list[Device]:
    try:
        adb = subprocess.run(['adb', 'devices', '-l'], check=True, stdout=subprocess.PIPE, text=True)
    except (OSError, subprocess.CalledProcessError) as error:
        sys.exit(f'`adb` did not list the devices: {error}')
    return parse_devices(adb.stdout)


def refusal(problem: str, devices: Sequence[Device]) -> str:
    # The usable ones first.
    ordered = sorted(devices, key=lambda device: not device.usable)
    lines = [EMULATOR_LINE, *(device.line for device in ordered)]
    listed = '\n'.join(f'  {line}' for line in lines)
    return f'{problem} There are:\n\n{listed}\n\nName one of the usable ones as the target.'


def ask(devices: Sequence[Device]) -> str:
    if not sys.stdin.isatty():
        sys.exit(refusal('No target was named.', devices))

    usable = [device for device in devices if device.usable]
    print('Which device?', file=sys.stderr)
    for number, line in enumerate([EMULATOR_LINE, *(device.line for device in usable)], start=1):
        print(f'{number}) {line}', file=sys.stderr)
    for device in devices:
        if not device.usable:
            print(f'   {device.line}', file=sys.stderr)

    targets = [EMULATOR, *(device.serial for device in usable)]
    while True:
        print('Number: ', end='', file=sys.stderr, flush=True)
        answer = sys.stdin.readline()
        if not answer:
            sys.exit(refusal('Nothing was chosen.', devices))
        if answer.strip().isdecimal() and 1 <= int(answer) <= len(targets):
            return targets[int(answer) - 1]


def main() -> None:
    target = parse_options().target
    devices = attached()
    if not target:
        target = ask(devices)
    if target == EMULATOR:
        # Its shell is a large download, so only asking for the emulator enters it.
        os.execvp('nix', ['nix', 'develop', '.#android-ui', '--command', 'infra/scripts/android-emulator.py'])
    if not any(device.usable and device.serial == target for device in devices):
        sys.exit(refusal(f'`{target}` is not a device that can be used.', devices))
    print(target)


if __name__ == '__main__':
    try:
        main()
    except KeyboardInterrupt:
        sys.exit(130)
