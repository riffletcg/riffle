"""The one place a job runs a tool not Riffle's own: restic, rclone, zfs, a scheduler.

Every such call goes through a ``Runner``, so a test hands in one that answers as the
tool would, and no test needs the tool, an account, or a network. A tool is given its
secrets by the name of a file, never as a word of its command.
"""

import os
import subprocess
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

from riffle.common.errors import RiffleError


class Failed(RiffleError):
    """A tool could not be run, or ended with an error."""


@dataclass(frozen=True)
class Done:
    """How one run of a tool ended."""

    code: int
    out: str = ""
    err: str = ""


Runner = Callable[[Sequence[str], Path | None, Mapping[str, str] | None], Done]


def run(
    command: Sequence[str],
    cwd: Path | None = None,
    env: Mapping[str, str] | None = None,
) -> Done:
    """Run a tool to its end and hand back its exit code and what it printed.

    Args:
        command: The tool and its words.
        cwd: The folder to run it in.
        env: Variables to add to this process's own for it.
    """
    try:
        done = subprocess.run(
            list(command),
            cwd=cwd,
            env=None if env is None else {**os.environ, **env},
            capture_output=True,
            text=True,
            errors="replace",
            check=False,
        )
    except OSError as e:
        return Done(127, err=f"{command[0]} could not be started ({e})")
    return Done(done.returncode, done.stdout, done.stderr)


def must(
    runner: Runner,
    command: Sequence[str],
    cwd: Path | None = None,
    env: Mapping[str, str] | None = None,
) -> str:
    """Run a tool that has to succeed, and return what it printed.

    Raises:
        Failed: It ended with an error. The message gives the tool's own last line.
    """
    done = runner(command, cwd, env)
    if done.code != 0:
        said = (done.err.strip() or done.out.strip()).splitlines()
        doing = " ".join(command[:2])
        raise Failed(
            f"{doing} failed with exit code {done.code}: "
            f"{said[-1] if said else 'it said nothing'}"
        )
    return done.out
