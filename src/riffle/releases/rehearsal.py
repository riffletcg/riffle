"""The deposit sequence rehearsed: once whole, and once failing after each step in turn.

Each run stages a deposit, publishes it, and fails on purpose after one step; then it
recovers as the rules say (a deposit abandoned before its record is published is staged
again as a new version; one that failed after is published again) and checks, after the
failure and after the recovery, what must always hold:

- the index lists no deposit without its DOI, and every version it lists reads and
  verifies;
- the index lists no deposit whose Zenodo record is not published;
- no version is listed twice, and no Zenodo record is published twice for one version;
- after recovery, every published record is listed, with the same DOI, and its copy at
  Zenodo reads and verifies in the deposit's layout.

The same function runs against the stand-ins on one machine and against Zenodo's sandbox
and a test bucket, by what it is given.
"""

import json
import tempfile
from collections.abc import Callable, Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from riffle.common.errors import RiffleError
from riffle.releases import publishing, reading
from riffle.releases.publishing import Abandoned, Publisher
from riffle.releases.staging import Staged
from riffle.releases.zenodo import Zenodo

STEPS = ("stage", *publishing.DEPOSIT_STEPS)


class Injected(RiffleError):
    """The failure a rehearsal puts after a step."""


@dataclass
class Run:
    """One run of the sequence and where it failed.

    It says what held after the failure and after recovery.
    """

    fail_after: str | None
    failed: str = ""
    version: str = ""
    recovered: str = ""
    after_failure: list[str] = field(default_factory=list)
    after_recovery: list[str] = field(default_factory=list)

    @property
    def passed(self) -> bool:
        """Say whether everything held, after the failure and after the recovery."""
        return not self.after_failure and not self.after_recovery


def problems(
    publisher: Publisher,
    reader: Callable[[str], reading.Release],
    drafts: dict[str, int],
    dataset: str,
    *,
    whole: bool,
) -> list[str]:
    """Return what does not hold in the bucket and at Zenodo; nothing when all does.

    Args:
        publisher: The bucket and Zenodo.
        reader: Reads a release by its path in the bucket.
        drafts: Each staged deposit's draft, by version.
        dataset: The dataset rehearsed.
        whole: Whether the sequence should be finished, so every published record is
            listed.
    """
    zenodo = _zenodo(publisher)
    found = []
    held = publisher.public.get("index.json")
    listed = json.loads(held)["datasets"].get(dataset, []) if held else []
    versions = [each["version"] for each in listed]
    if len(versions) != len(set(versions)):
        found.append("a version is listed twice")
    published = {
        version: draft for version, draft in drafts.items() if zenodo.published(draft)
    }
    for each in listed:
        if each["channel"] == "deposit" and not each.get("doi"):
            found.append(f"{each['version']} is listed without a DOI")
        if each["channel"] == "deposit" and each["version"] not in published:
            found.append(
                f"{each['version']} is listed while its record is not published"
            )
        try:
            reader(each["manifest_url"].removesuffix("manifest.json"))
        except RiffleError as e:
            found.append(f"{each['version']} is listed and does not read: {e}")
    if whole:
        found += [
            f"{version}'s record is published and not listed"
            for version in sorted(set(published) - set(versions))
        ]
        for each in listed:
            if each["version"] in published:
                found += _zenodo_copy(publisher, published[each["version"]], each)
    return found


def _zenodo(publisher: Publisher) -> Zenodo:
    """Return the publisher's Zenodo, which a rehearsal of the deposit sequence needs.

    Raises:
        RiffleError: The publisher has none.
    """
    if publisher.zenodo is None:
        raise RiffleError("a rehearsal of the deposit sequence needs Zenodo")
    return publisher.zenodo


def _zenodo_copy(publisher: Publisher, record: int, entry: dict[str, Any]) -> list[str]:
    zenodo = _zenodo(publisher)
    with tempfile.TemporaryDirectory(prefix="riffle-zenodo-copy-") as scratch:
        folder = Path(scratch)
        for name in zenodo.uploaded(record):
            (folder / name).write_bytes(zenodo.download(record, name))
        try:
            copy = reading.read(
                folder, verifier=publisher.verifier, trust=publisher.trust
            )
        except RiffleError as e:
            return [f"{entry['version']}'s copy at Zenodo does not read: {e}"]
    if copy.manifest.get("doi") != entry["doi"] or copy.layout != "deposit":
        return [
            f"{entry['version']}'s copy at Zenodo is not the deposit the index lists"
        ]
    return []


def rehearse(
    stage: Callable[[], Staged],
    publisher: Publisher,
    reader: Callable[[str], reading.Release],
    steps: Sequence[str | None] = (None, *STEPS),
) -> list[Run]:
    """Run the deposit sequence once per step to fail after, none meaning a clean run.

    Args:
        stage: Stages a new deposit of the dataset, its draft reserved.
        publisher: The bucket, the signer, and Zenodo.
        reader: Reads a release by its path in the bucket.
        steps: The steps to fail after, one run each.
    """
    zenodo = _zenodo(publisher)
    drafts: dict[str, int] = {}
    runs = []
    for fail_after in steps:
        run = Run(fail_after)
        staged = _staged(stage, drafts)
        run.version = staged.version
        dataset = staged.dataset

        def fail(step: str, fail_after: str | None = fail_after) -> None:
            if step == fail_after:
                raise Injected(f"a failure put after {step}")

        try:
            if fail_after == "stage":
                publishing.abandon(staged, zenodo)
                raise Abandoned("failed after staging; set aside")
            publishing.publish(staged, publisher, after=fail)
        except (Injected, Abandoned) as e:
            run.failed = str(e)
            run.after_failure = problems(
                publisher, reader, drafts, dataset, whole=False
            )
            if isinstance(e, Abandoned):
                staged = _staged(stage, drafts)
            publishing.publish(staged, publisher)
            run.recovered = staged.version
        run.after_recovery = problems(publisher, reader, drafts, dataset, whole=True)
        runs.append(run)
    return runs


def _staged(stage: Callable[[], Staged], drafts: dict[str, int]) -> Staged:
    staged = stage()
    held = json.loads(publishing.sidecar(staged).read_text())
    drafts[staged.version] = int(held["draft"])
    return staged
