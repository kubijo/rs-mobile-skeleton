"""Running a command that may take a while."""

import signal
import subprocess
from collections.abc import Mapping, Sequence
from pathlib import Path
from types import FrameType
from typing import IO


def run(
    command: Sequence[str],
    *,
    check: bool = True,
    cwd: Path | None = None,
    env: Mapping[str, str] | None = None,
    stdin: int | None = None,
    stdout: IO[str] | IO[bytes] | None = None,
    stderr: int | None = None,
) -> int:
    """Run it and return its status, or with `check` raise unless that is zero.

    On Ctrl-C the command gets to clean up after itself.
    A second one kills it, though not what it has started itself.
    """
    process = subprocess.Popen(command, cwd=cwd, env=env, stdin=stdin, stdout=stdout, stderr=stderr)
    presses = 0

    def interrupted(_signal: int, _frame: FrameType | None) -> None:
        nonlocal presses
        presses += 1
        if presses > 1:
            process.kill()

    # `Popen.wait` alone gives up on the command a quarter of a second
    # after a Ctrl-C, and does not tell a second one in that time from the first.
    before = signal.getsignal(signal.SIGINT)
    # A shell's background job ignores Ctrl-C, and so does what it starts.
    if before != signal.SIG_IGN:
        _ = signal.signal(signal.SIGINT, interrupted)
    try:
        status = process.wait()
    finally:
        _ = signal.signal(signal.SIGINT, before)
    if presses:
        raise KeyboardInterrupt
    if status < 0:
        # Killed by a signal, which a shell reports this way.
        status = 128 - status
    if check and status != 0:
        raise subprocess.CalledProcessError(status, command)
    return status
