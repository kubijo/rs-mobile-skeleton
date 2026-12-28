"""What the scripts that use Apple's tools share."""

import os
from pathlib import Path

SYSTEM_PATH = '/usr/bin:/bin:/usr/sbin:/sbin'

# Xcode's tools must not see the Nix shell,
# whose compiler settings are for macOS, not for a phone.
XCODE = {'HOME': os.environ['HOME'], 'PATH': SYSTEM_PATH}


def xcode_first() -> dict[str, str]:
    """This environment, for a tool from Nix that works through Xcode's own.

    It must not find Nix's stand-in for the Apple SDK.
    """
    kept = {name: value for name, value in os.environ.items() if name not in {'DEVELOPER_DIR', 'SDKROOT'}}
    return {**kept, 'PATH': f'{SYSTEM_PATH}:{os.environ["PATH"]}'}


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
