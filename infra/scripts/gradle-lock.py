#!/usr/bin/env python3
"""Rewrite this system's Gradle lock.

This is the one time Gradle goes online. It runs the build for real,
because it resolves some of what it needs only once a task asks for it.
"""

import os
import platform
import shutil
import subprocess
import sys
from pathlib import Path

from apple import link_konan_dependencies, xcode_first
from running import run

# Both systems build the Android app and the catalog, and run the desktop tests.
TASKS = [':android:assembleDebug', ':android:lintDebug', ':ui:jvmTest', ':catalog:galleryReport']
IOS_TASKS = [':ui:linkDebugFrameworkIosSimulatorArm64', ':ui:linkDebugFrameworkIosArm64']


def required(variable: str) -> str:
    value = os.environ.get(variable)
    if not value:
        sys.exit(f"{variable} is not set: run this through 'just dev::lock'")
    return value


def gradle_home(distribution: Path) -> Path:
    # nixpkgs has kept Gradle's home in both places.
    for home in (distribution / 'lib/gradle', distribution / 'libexec/gradle'):
        if (home / 'lib').is_dir():
            return home
    sys.exit(f'no Gradle home under {distribution}')


def main() -> None:
    home = gradle_home(Path(required('GRADLE_DIST')))
    jdk = required('GRADLE_JDK')
    aapt2 = required('ANDROID_AAPT2')

    if platform.system() == 'Darwin':
        link_konan_dependencies()
        env, tasks, lock = xcode_first(), [*TASKS, *IOS_TASKS], 'apps/gradle.darwin.lock'
    else:
        env, tasks, lock = dict(os.environ), TASKS, 'apps/gradle.linux.lock'
    # gradle2nix first starts Gradle on its own Java,
    # whatever `--gradle-jdk` says.
    env = {**env, 'JAVA_HOME': jdk, 'PATH': f'{jdk}/bin:{env["PATH"]}'}

    resolved = Path('.tmp/gradle-lock').absolute()
    shutil.rmtree(resolved, ignore_errors=True)
    resolved.mkdir(parents=True)
    command = [
        'gradle2nix',
        *('--gradle-home', str(home)),
        *('--gradle-jdk', jdk),
        *('--project', 'apps'),
        *('--out-dir', str(resolved)),
        # Of several `--task` options only the last one counts.
        *('--task', ','.join(tasks)),
        '--',
        f'-Pandroid.aapt2FromMavenOverride={aapt2}',
        # Without it the build leaves the catalog out.
        f'-Pgallery.report={resolved / "report.json"}',
    ]
    _ = run(command, env=env)
    _ = shutil.move(resolved / 'gradle.lock', lock)


if __name__ == '__main__':
    try:
        main()
    except subprocess.CalledProcessError as error:
        sys.exit(error.returncode)
    except KeyboardInterrupt:
        sys.exit(130)
