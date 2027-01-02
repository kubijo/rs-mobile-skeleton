#!/usr/bin/env python3
"""Sign the app and start it on an iPhone or iPad plugged into this Mac, or say what to do next."""

import json
import re
import shlex
import subprocess
import sys
import tempfile
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import NewType, NoReturn, cast

import tyro
from apple import XCODE
from running import run

Team = NewType('Team', str)
# What `devicectl` calls a device.
Identifier = NewType('Identifier', str)
# What `xcodebuild` calls it.
Udid = NewType('Udid', str)

type Json = dict[str, Json] | list[Json] | str | int | float | bool | None

ERRORS_SHOWN = 20
# `codesign` does not mark its errors as such.
ERROR = re.compile(r'error:|errSec|User interaction is not allowed|unable to build chain')

NO_CERTIFICATE = """\
This Mac has no Apple Development certificate, so nothing can be signed yet.

  1. Open Xcode, then Settings > Accounts.
  2. Press +, choose Apple ID, and sign in. A free Apple ID is enough; it makes a 'Personal Team'.
  3. Select the team, press Manage Certificates, press +, choose Apple Development.
  4. Run this again."""

NO_DEVICE = """\
No paired iPhone or iPad is connected.

  1. Plug the device into this Mac with a cable and unlock it.
  2. On the device, answer 'Trust This Computer?' with Trust, and enter its passcode.
  3. On the device, open Settings > Privacy & Security > Developer Mode and switch it on.
     The device restarts; confirm when it asks again. The switch only appears once the device
     has been connected to a Mac with Xcode, so if it is missing, open Xcode's
     Window > Devices and Simulators with the device plugged in, then look again.
  4. Run this again."""

UNTRUSTED = """\
This Mac cannot trace your certificate back to Apple. Usually Apple's certificate in between is missing:

  1. From https://www.apple.com/certificateauthority/ download the current 'Worldwide Developer
     Relations' certificate that issued yours, and open it to add it to the login keychain.
  2. In Keychain Access, see that your own certificate's trust is set to 'Use System Defaults'.
  3. Run this again."""

NOT_TRUSTED = """\
The app is installed but the device would not start it. With a free team that is usually
the device not trusting you yet:

  On the device, open Settings > General > VPN & Device Management, tap your Apple ID under
  'Developer App', and tap Trust. Then open the app from the Home Screen."""


@dataclass(frozen=True)
class Options:
    app_id: str
    """The app's bundle identifier."""
    team: str
    """The Apple developer team that signs, as `app.toml` names it."""
    project: Path
    """The Xcode project."""
    products: Path
    """Where the build may write."""
    device: str = ''
    """The device's name or UDID, for when several are paired. Without it this asks."""


@dataclass(frozen=True)
class Device:
    identifier: Identifier
    udid: Udid
    name: str


def step(name: str) -> None:
    print(f'\n== {name}', flush=True)


def listed(lines: Sequence[str]) -> str:
    return '\n'.join(f'    {line}' for line in lines)


def stop(*paragraphs: str) -> NoReturn:
    sys.exit('\n\n'.join(paragraphs))


def signing_teams() -> list[Team]:
    """The teams this Mac holds a development certificate for."""
    # It fails when there is none.
    found = subprocess.run(
        ['security', 'find-certificate', '-a', '-c', 'Apple Development', '-p'],
        check=False,
        env=XCODE,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        text=True,
    )
    teams: set[Team] = set()
    # `openssl` reads one at a time.
    for certificate in re.finditer(r'-----BEGIN CERTIFICATE-----.*?-----END CERTIFICATE-----', found.stdout, re.DOTALL):
        subject = subprocess.run(
            ['openssl', 'x509', '-noout', '-subject'],
            check=False,
            env=XCODE,
            input=certificate[0],
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
        )
        # A signing certificate names its team in the "organisational unit".
        team = re.search(r'\bOU *= *([A-Z0-9]{10})\b', subject.stdout)
        if team:
            teams.add(Team(team[1]))
    return sorted(teams)


def check_team(wanted: str) -> Team:
    teams = signing_teams()
    if not teams:
        sys.exit(NO_CERTIFICATE)
    if not wanted:
        stop(
            'app.toml does not name a signing team. This Mac can sign for:',
            listed(teams),
            'Put one of them in app.toml as ios.development_team, then run this again.',
        )
    team = Team(wanted)
    if team not in teams:
        stop(
            f'app.toml names team {team}, but this Mac holds certificates only for:',
            listed(teams),
            "Change ios.development_team in app.toml, or add that team's account in Xcode > Settings > Accounts.",
        )
    return team


def field(value: Json, *path: str) -> Json:
    for key in path:
        value = value.get(key) if isinstance(value, dict) else None
    return value


def parse_device(entry: Json) -> Device | None:
    """None if it is not a paired iPhone or iPad. Apple calls the platform of both iOS."""
    if field(entry, 'hardwareProperties', 'platform') != 'iOS':
        return None
    if field(entry, 'connectionProperties', 'pairingState') != 'paired':
        return None
    identifier = field(entry, 'identifier')
    udid = field(entry, 'hardwareProperties', 'udid')
    if not isinstance(identifier, str) or not isinstance(udid, str):
        return None
    name = field(entry, 'deviceProperties', 'name')
    return Device(Identifier(identifier), Udid(udid), name if isinstance(name, str) else udid)


def parse_devices(listing: Json) -> list[Device]:
    entries = field(listing, 'result', 'devices')
    devices = map(parse_device, entries if isinstance(entries, list) else [])
    return [device for device in devices if device is not None]


def paired_devices() -> list[Device]:
    with tempfile.TemporaryDirectory() as directory:
        output = Path(directory) / 'devices.json'
        listing = subprocess.run(
            ['xcrun', 'devicectl', 'list', 'devices', '--json-output', str(output)],
            check=False,
            env=XCODE,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        if listing.returncode != 0:
            stop(
                "Xcode's device tool would not list devices.",
                'Open Xcode once so it finishes installing its components, then run this again.',
            )
        return parse_devices(cast(Json, json.loads(output.read_text())))


def labels(devices: Sequence[Device]) -> list[str]:
    """Their names, with the UDID where several share one."""
    names = [device.name for device in devices]
    return [f'{device.name} ({device.udid})' if names.count(device.name) > 1 else device.name for device in devices]


def ask(devices: Sequence[Device]) -> Device:
    if not sys.stdin.isatty():
        first = devices[0]
        shared = any(device.name == first.name for device in devices[1:])
        stop(
            'More than one device fits:',
            listed(labels(devices)),
            f'Pick one, for example: just ios::run device {shlex.quote(first.udid if shared else first.name)}',
        )
    print('Which device?')
    for number, label in enumerate(labels(devices), start=1):
        print(f'{number}) {label}')
    while True:
        print('Number: ', end='', flush=True)
        answer = sys.stdin.readline()
        if not answer:
            sys.exit('\nNothing was chosen.')
        if answer.strip().isdecimal() and 1 <= int(answer) <= len(devices):
            return devices[int(answer) - 1]


def choose(devices: Sequence[Device], name: str) -> Device:
    if not devices:
        sys.exit(NO_DEVICE)
    fitting = [device for device in devices if name in ('', device.name, device.udid)]
    if not fitting:
        stop(f"No paired device has the name or UDID '{name}'. There are:", listed(labels(devices)))
    return fitting[0] if len(fitting) == 1 else ask(fitting)


def advice(errors: Sequence[str], app_id: str, team: Team) -> list[str]:
    """What to do about the failures that come up most."""
    text = '\n'.join(errors)
    if 'unable to build chain' in text:
        # `codesign` then also reports what it does for a locked keychain.
        return [UNTRUSTED]
    known = {
        r'errSecInternalComponent|User interaction is not allowed': (
            "`codesign` could not use the certificate's private key. Usually the keychain is locked, as it is\n"
            'over SSH. Unlock it in this terminal, then run this again:\n\n'
            '    security unlock-keychain ~/Library/Keychains/login.keychain-db\n\n'
            'If it still fails, run this once at the Mac itself, and answer its question about the key\n'
            "with 'Always Allow'."
        ),
        r'no account for team': f'Xcode is not signed in to team {team}: add its account in Xcode > Settings > Accounts.',
        r'failed to register bundle identifier|cannot be registered|group with identifier .* is not available': (
            f'Apple would not register {app_id} to your team: change app.id in app.toml to one of your own.'
        ),
        r'do(es)? not support the app groups capability': (
            'This team may not share files between the app and its widgets. Take both `entitlements` out of\n'
            'apps/ios/project.yml: the app then keeps its files to itself, and its widgets say so.'
        ),
        r'developer mode': 'Developer Mode is off on the device: Settings > Privacy & Security > Developer Mode.',
        r'maximum (number of|app id limit)': (
            'A free team may register only a few apps and devices a week; wait, or use another identifier.'
        ),
    }
    return [words for pattern, words in known.items() if re.search(pattern, text, re.IGNORECASE)]


def build(options: Options, team: Team, device: Device) -> Path:
    options.products.mkdir(parents=True, exist_ok=True)
    log = options.products / 'device-build.log'
    command = [
        *('xcodebuild', 'build'),
        *('-project', str(options.project)),
        *('-scheme', 'App'),
        *('-configuration', 'Debug'),
        *('-destination', f'id={device.udid}'),
        *('-derivedDataPath', str(options.products)),
        # Registers the device and the identifier
        # with Apple, as Xcode's own Run button does.
        '-allowProvisioningUpdates',
    ]
    with log.open('wb') as output:
        status = run(command, check=False, env=XCODE, stdout=output, stderr=subprocess.STDOUT)
    if status != 0:
        lines = log.read_text(errors='replace').splitlines()
        errors = sorted({line for line in lines if ERROR.search(line)})
        stop(
            '\n'.join(errors[:ERRORS_SHOWN] or lines[-ERRORS_SHOWN:]),
            *advice(errors, options.app_id, team),
            f'The signed build failed. The whole log is in {log}.',
        )
    app = options.products / 'Build/Products/Debug-iphoneos/App.app'
    if not app.is_dir():
        sys.exit(f'The build succeeded but left no app at {app}.')
    return app


def on_device(*command: str) -> bool:
    return run(['xcrun', 'devicectl', 'device', *command], check=False, env=XCODE) == 0


def main() -> None:
    options = cast(Callable[..., Options], tyro.cli)(Options, prog='ios-device.py', description=__doc__)

    step('Signing team')
    team = check_team(options.team)
    print(f'Team {team}, with a certificate in the keychain.')
    if options.app_id.startswith('com.example.'):
        print(
            f"Note: the app's identifier is {options.app_id}. Apple registers each identifier to one team,",
            'and someone else may hold this one. If the build fails to register it, change app.id',
            'in app.toml to one of your own, such as one starting with your reversed domain.',
            sep='\n',
        )

    step('Device')
    device = choose(paired_devices(), options.device)
    print(device.name)

    step('Build and sign')
    app = build(options, team, device)
    print('Built and signed.')

    step('Install')
    if not on_device('install', 'app', '--device', device.identifier, str(app)):
        sys.exit('The device refused the app. Keep it unlocked and plugged in, then run this again.')

    step('Start')
    if not on_device('process', 'launch', '--device', device.identifier, options.app_id):
        sys.exit(NOT_TRUSTED)

    print(f'\nRunning on {device.name}.')
    print('Signed with a free team, the app stops opening after 7 days; run this again to renew it.')


if __name__ == '__main__':
    try:
        main()
    except KeyboardInterrupt:
        sys.exit(130)
