"""The release check: what a staged release must hold before it is published.

``check`` reads a staged release's folder and returns every problem it finds, in plain
words, and nothing when the release may be published:

- the manifest meets its contract, and every file ``SHA256SUMS`` lists matches its
  digest; the contract holds each source's permission to its channel (``release`` on the
  public channels, ``release`` or ``show`` on the private one);
- every file in the folder is listed in ``SHA256SUMS``, but the bundles of the files
  signed;
- the rest of the rights gate's result: every source attributed has a permission, and no
  table names a person;
- the files a bucket holds come to less than the budget of one release set;
- no file is a picture, or a link into the picture cache.

``ready`` is the same check as publishing runs it before anything is signed.
"""

import json
from pathlib import Path
from typing import Any

from riffle.common.errors import RiffleError
from riffle.pictures import leaked, refuse
from riffle.releases import reading, staging

BUDGET = 1_000_000_000
"""The most bytes one release set may hold on the public bucket: under 1 GB, as the
deployment's storage budget says."""


class Unready(RiffleError):
    """A staged release does not pass the release check."""


def _rights(folder: Path, manifest: dict[str, Any]) -> list[str]:
    permitted = {each["source"] for each in manifest["permissions"]}
    found = [
        f"{each['source']} is attributed and has no permission recorded"
        for each in manifest["attributions"]
        if each["source"] not in permitted
    ]
    for table, path in manifest["schemas"].items():
        named = {
            field["name"]
            for field in json.loads((folder / path).read_text(encoding="utf-8"))[
                "fields"
            ]
        }
        personal = sorted(staging.PERSONAL & named)
        if personal and manifest["dataset"] not in staging.PRIVATE_DATASETS:
            found.append(f"{table} names a person ({', '.join(personal)})")
    return found


def _problems(folder: Path) -> list[str]:
    """Return every problem but a picture.

    Only the first is returned when the release does not verify.
    """
    try:
        manifest, checked, _layout = reading.contents(reading.local(folder))
    except reading.Failed as e:
        return [str(e)]
    signatures = set(manifest["signatures"].values())
    held = staging.bucketed(folder, manifest)
    found = [
        f"{path} is not listed in {staging.SUMS}"
        for path in held
        if path not in checked and path != staging.SUMS and path not in signatures
    ]
    found += _rights(folder, manifest)
    size = sum(path.stat().st_size for path in held.values())
    if size >= BUDGET:
        found.append(f"the release holds {size:,} bytes, over the budget of {BUDGET:,}")
    return found


def check(folder: Path, *, root: Path | None = None) -> list[str]:
    """Return every problem a staged release has; nothing when it may be published.

    Args:
        folder: The staged release.
        root: The data directory whose picture cache no file may lie in; the one in use
            when not given.
    """
    return _problems(folder) + [
        f"{path.relative_to(folder).as_posix()} is a picture, and a picture is never "
        "released"
        for path in leaked(folder, root=root)
    ]


def ready(folder: Path, *, root: Path | None = None) -> None:
    """Refuse a staged release that does not pass the release check.

    Raises:
        riffle.pictures.Leaked: It holds a picture, or a link into the picture cache.
        Unready: It has any other problem, each of which the message names.
    """
    refuse(folder, root=root)
    found = _problems(folder)
    if found:
        raise Unready(f"{folder} does not pass the release check: " + "; ".join(found))
