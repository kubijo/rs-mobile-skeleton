#!/usr/bin/env python3
"""Put a sketch on the Stella.

If the sketch on it is stuck, press the reset button twice quickly
and pass the port that the bootloader then appears as.
"""

import os
import subprocess
import sys
import time
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from typing import cast

import tyro

# Ten seconds.
TRIES = 50
TRY_EVERY_SECONDS = 0.2


@dataclass(frozen=True)
class Options:
    port: tyro.conf.Positional[Path]
    """The board's serial port."""
    image: tyro.conf.Positional[Path]
    """The compiled sketch."""


def ports() -> set[Path]:
    return set(Path('/dev').glob('ttyACM*'))


def restart_into_bootloader(port: Path) -> Path | None:
    """The bootloader's port: a new name, or the old one back after going away."""
    before = ports()
    # Opening the port at this speed is what asks the running sketch to restart.
    _ = subprocess.run(['stty', '-F', str(port), '1200'], check=False)
    gone = False
    for _ in range(TRIES):
        time.sleep(TRY_EVERY_SECONDS)
        appeared = ports() - before
        if appeared:
            return max(appeared)
        if not port.exists():
            gone = True
        elif gone:
            return port
    return None


def main() -> None:
    options = cast(Callable[..., Options], tyro.cli)(Options, prog='stella-flash.py', description=__doc__)
    if not options.port.exists():
        sys.exit(f'{options.port} is not there; is the board plugged in?')
    target = restart_into_bootloader(options.port)
    if target is None:
        print(
            f'The board did not restart into its bootloader; trying {options.port} as it is.',
            file=sys.stderr,
            flush=True,
        )
        target = options.port
    # As the board's own build tool calls it.
    os.execvp('bossac', ['bossac', f'--port={target}', '-U', '-i', '-e', '-w', str(options.image), '-R'])


if __name__ == '__main__':
    try:
        main()
    except KeyboardInterrupt:
        sys.exit(130)
