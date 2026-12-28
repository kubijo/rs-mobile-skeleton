#!/usr/bin/env python3
"""Print the identifier of a booted iPhone simulator, booting one first if none is running."""

import re
import subprocess
import sys

from apple import XCODE
from running import run


def last_iphone(state: str) -> str | None:
    """The one with the newest iOS, as the list runs from the oldest."""
    listing = subprocess.run(
        ['xcrun', 'simctl', 'list', 'devices', state], check=True, env=XCODE, stdout=subprocess.PIPE, text=True
    )
    # A device is printed as `    iPhone 17 (IDENTIFIER) (Booted)`.
    device = re.compile(r'^ +iPhone .*\(([0-9A-F]{8}(?:-[0-9A-F]{4}){3}-[0-9A-F]{12})\)', re.MULTILINE)
    found = [match[1] for match in device.finditer(listing.stdout)]
    return found[-1] if found else None


def boot() -> str:
    device = last_iphone('available')
    if device is None:
        sys.exit("no iPhone simulator is installed; add one in Xcode's settings")
    # A caller takes whatever is on stdout for the identifier.
    _ = run(['xcrun', 'simctl', 'boot', device], env=XCODE, stdout=sys.stderr)
    # Returns once the device has finished booting.
    _ = run(['xcrun', 'simctl', 'bootstatus', device], env=XCODE, stdout=sys.stderr)
    return device


if __name__ == '__main__':
    try:
        print(last_iphone('booted') or boot())
    except subprocess.CalledProcessError as error:
        sys.exit(f'the simulator could not be used: {error}')
    except KeyboardInterrupt:
        sys.exit(130)
