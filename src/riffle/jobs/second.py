"""The nightly reading of the second capture's bucket, which this machine only reads.

The bucket's objects are copied into a folder of the data directory with rclone and read
into the store there. Nothing in the bucket is changed: its own rules hold each object
against change and remove it when it is old. What this machine has dealt with it keeps
the names of, under ``reconciled`` in its folder, and leaves those out of the next copy.

Every reading is written down, a line each, so the status can say how the last one went.
"""

import json
import re
from collections.abc import Mapping
from datetime import datetime
from pathlib import Path
from typing import Any

import riffle.captures as captures
from riffle.captures import second
from riffle.captures.second import Reconciled
from riffle.common import files, times
from riffle.common.files import Layout
from riffle.jobs import heartbeat, tools
from riffle.jobs.settings import BadSettings, Settings
from riffle.jobs.tools import Runner
from riffle.sources.definition import Definition


def mirror(layout: Layout) -> Path:
    """Return the folder of the data directory the bucket's objects are copied into."""
    return layout.root / "second"


def _rules(held: Path) -> str:
    """Return rclone's filter for a copy.

    It passes the bucket's captures and misses not yet dealt with.
    """
    dealt = held / second.RECONCILED
    keys = sorted(
        path.relative_to(dealt).as_posix()
        for path in dealt.rglob("*")
        if path.is_file()
    )
    lines = [f"- /{re.sub(r'([*?{}\[\]\\])', r'\\\1', key)}" for key in keys]
    return "\n".join(
        [*lines, f"+ /{second.CAPTURES}/**", f"+ /{second.MISSES}/**", "- **", ""]
    )


def _runs(layout: Layout) -> Path:
    return layout.jobs / "reconciled.jsonl"


def last(layout: Layout) -> dict[str, Any] | None:
    """Return the last reading as it was written down; None when there has been none."""
    try:
        lines = _runs(layout).read_text(encoding="utf-8").splitlines()
    except FileNotFoundError:
        return None
    return json.loads(lines[-1]) if lines else None


def reconcile(
    definitions: Mapping[str, Definition],
    settings: Settings,
    *,
    root: Path | None = None,
    folder: Path | None = None,
    now: datetime | None = None,
    runner: Runner = tools.run,
) -> Reconciled:
    """Read the second capture's bucket into the store and write down how it went.

    Args:
        definitions: Every source, by name.
        settings: This machine's settings, which name the bucket's remote.
        root: The data directory; the one in use when not given.
        folder: A folder that already holds the bucket's objects. With one, no remote is
            read.
        now: The time; the clock's when not given.
        runner: Runs rclone.

    Raises:
        BadSettings: No folder was given and the settings name no remote.
        Failed: rclone could not copy the bucket.
    """
    now = now or times.now()
    layout = files.layout(root)
    remote = settings.second_capture_remote.rstrip("/")
    held = folder or mirror(layout)
    if folder is None:
        if not remote:
            raise BadSettings(
                "the settings name no remote for the second capture's bucket: set "
                "second_capture_remote under [jobs], or name a folder that holds its "
                "objects"
            )
        rules = layout.jobs / "reconcile.filter"
        files.atomic_write(rules, _rules(held))
        words = ["copy", "--filter-from", str(rules), remote, str(held)]
        tools.must(runner, [*heartbeat.rclone(settings), *words])
    done = captures.reconcile(definitions, held, root=root, now=now)
    if folder is None:
        # What is dealt with is in the store. Its name is kept, which keeps it out of
        # the next copy.
        for body in (held / second.RECONCILED).rglob(second.BODY):
            body.write_bytes(b"")
    said = {
        "at": times.stamp(now),
        "read": done.read,
        "imported": len(done.imported),
        "same": len(done.same),
        "differ": done.differ,
        "reef_only": len(done.reef_only),
        "lost": done.lost,
        "waiting": done.waiting,
        "stuck": done.stuck,
    }
    files.append_line(_runs(layout), json.dumps(said, ensure_ascii=False))
    return done
