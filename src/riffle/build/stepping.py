"""Make a kept build again with an engine library at another version, and compare them.

The same captures, code, and curation give the same rows whatever wrote them, and the
same bytes only where the engine is the same. ``step`` shows how far that holds for one
change of the engine: it makes a second environment from the checkout's locked
requirements with the libraries named put at other versions, and there makes a kept
build again and compares it with the one kept, first file by file and then row by row. A
table whose rows differ is a fault in the build or in the library; a table whose bytes
alone differ says the library's writer changed, which is why a file's digest is only
compared where the engine is the same.

The second environment is made with ``uv`` in a folder the caller names, outside the
checkout, and reads the store through links, so nothing of the data directory is
changed.
"""

import json
import re
import shutil
import subprocess
import sys
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from tempfile import TemporaryDirectory

from riffle.build import manifests
from riffle.build.project import Failed
from riffle.captures import places
from riffle.common import files

CHECKOUT = Path(__file__).resolve().parents[3]
EXPORT = (
    "uv",
    "export",
    "--frozen",
    "--no-dev",
    "--extra",
    "build",
    "--no-hashes",
    "--no-emit-project",
)
PINNED = re.compile(
    r"(?P<name>[A-Za-z0-9][A-Za-z0-9._-]*)==(?P<version>[^\s;]+)(?P<rest>.*)"
)
FOUND = 3
"""What ``riffle build verify`` exits with when a table differs, after saying which."""


@dataclass(frozen=True)
class Stepped:
    """What making a build again with some libraries at other versions came to."""

    build: str
    made_with: dict[str, str]
    """The engine the build was made with."""
    again_with: dict[str, str]
    """The engine it was made again with."""
    bytes: tuple[str, ...]
    """The tables whose files differ."""
    content: tuple[str, ...]
    """The tables whose rows differ."""

    @property
    def ok(self) -> bool:
        """Say whether the rows are the same under both engines."""
        return not self.content


def requirement(text: str) -> tuple[str, str]:
    """Read ``library==version`` as a person types it.

    Raises:
        Failed: The text is not a library at one version.
    """
    found = PINNED.fullmatch(text.strip())
    if found is None or found["rest"]:
        raise Failed(f"{text!r} is not a library at one version, such as duckdb==2.0.0")
    return found["name"].lower(), found["version"]


def pinned(locked: str, steps: Mapping[str, str]) -> str:
    """Return the locked requirements with some libraries put at other versions.

    Raises:
        Failed: A library to step is not among the requirements.
    """
    left = dict(steps)
    lines = []
    for line in locked.splitlines():
        found = PINNED.fullmatch(line.strip())
        if found is not None and found["name"].lower() in left:
            lines.append(
                f"{found['name']}=={left.pop(found['name'].lower())}{found['rest']}"
            )
        else:
            lines.append(line)
    if left:
        raise Failed(
            f"the build does not require {', '.join(sorted(left))}, so there is "
            "nothing to step"
        )
    return "\n".join(lines) + "\n"


def _run(words: Sequence[str], doing: str, allowed: Sequence[int] = (0,)) -> str:
    """Run one command of the second environment and return what it printed.

    Raises:
        Failed: The command is not there, or did not do its work.
    """
    try:
        done = subprocess.run(
            words, cwd=CHECKOUT, capture_output=True, text=True, check=False
        )
    except OSError as e:
        raise Failed(f"could not {doing}: {e}") from e
    if done.returncode not in allowed:
        raise Failed(f"could not {doing}: {(done.stderr or done.stdout).strip()}")
    return done.stdout


def environment(venv: Path, steps: Mapping[str, str]) -> Path:
    """Make the second environment, and return its ``riffle`` command.

    Args:
        venv: The folder to make it in; anything there is replaced.
        steps: Each library to put at another version, with the version.

    Raises:
        Failed: The folder is inside the checkout, or the environment could not be made;
            two versions that cannot be installed together fail here.
    """
    venv = venv.resolve()
    if venv.is_relative_to(CHECKOUT):
        raise Failed(
            f"{venv} is inside the checkout; make the second environment somewhere else"
        )
    wanted = pinned(_run(EXPORT, "read the locked requirements"), steps)
    shutil.rmtree(venv, ignore_errors=True)
    version = (
        f"{sys.version_info.major}.{sys.version_info.minor}.{sys.version_info.micro}"
    )
    _run(["uv", "venv", "--python", version, str(venv)], "make the second environment")
    python = venv / "bin" / "python"
    requirements = venv / "requirements.txt"
    requirements.write_text(wanted, encoding="utf-8")
    install = ["uv", "pip", "install", "--python", str(python)]
    _run([*install, "-r", str(requirements)], "install the stepped requirements")
    _run([*install, "--no-deps", "-e", str(CHECKOUT)], "install the checkout")
    return venv / "bin" / "riffle"


def step(
    build_id: str, steps: Mapping[str, str], venv: Path, *, root: Path | None = None
) -> Stepped:
    """Make a kept build again with some libraries at other versions, and compare them.

    Args:
        build_id: The build to make again.
        steps: Each library to put at another version, with the version.
        venv: Where to make the second environment, outside the checkout.
        root: The data directory; the one in use when not given.

    Raises:
        Unreadable: The build is not kept.
        Failed: The second environment could not be made, or the build could not be made
            again in it.
    """
    layout = files.layout(root)
    kept = manifests.read(layout.builds / build_id / manifests.NAME)
    command = environment(venv, steps)
    with TemporaryDirectory(prefix="riffle-step-") as scratch:
        # The second environment parses every capture itself, in a data directory of its
        # own that holds the stores as links and the one build's manifest.
        beside = files.layout(Path(scratch))
        for store in places.STORES:
            if (layout.root / store).is_dir():
                (beside.root / store).symlink_to(
                    layout.root / store, target_is_directory=True
                )
        (beside.builds / build_id).mkdir(parents=True)
        shutil.copy(
            layout.builds / build_id / manifests.NAME,
            beside.builds / build_id / manifests.NAME,
        )
        asked = [
            str(command),
            "build",
            "verify",
            build_id,
            "--json",
            "--data-dir",
            str(beside.root),
        ]
        said = _run(asked, "make the build again", allowed=(0, FOUND))
    found = json.loads(said)
    return Stepped(
        kept["build_id"],
        kept["engine"],
        found["engine"],
        tuple(found["bytes"]),
        tuple(found["content"]),
    )
