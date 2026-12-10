"""MTGJSON: compressed files, each published beside its SHA-256.

A file's checksum is a feed of its own, asked first. A file is asked for only when its
published checksum is not that of the last capture, and an answer whose bytes do not
hash to the published checksum is not whole: the build may be half way through replacing
it. The build's manifest lists every file; one the definition neither collects nor
leaves out is collected too, in one form, until a person gives it a rule.
"""

import json
import math
import re
from collections.abc import Collection, Mapping
from datetime import timedelta
from typing import Any
from urllib.parse import quote

from riffle.common import hashing
from riffle.sources import bodies
from riffle.sources.contract import Check, Feed
from riffle.sources.http import Exchange
from riffle.sources.outcomes import Reading
from riffle.sources.provider import FeedSource

SUM = ".sha256"
HEX = re.compile(r"[0-9a-f]{64}")


def stem(path: str) -> str:
    """Return a path to its name's first dot: ``csv/cards.csv.xz`` is ``csv/cards``."""
    folder, slash, name = path.rpartition("/")
    return folder + slash + name.partition(".")[0]


def unruled(
    listed: Mapping[str, Any], collected: Collection[str], left_out: re.Pattern[str]
) -> list[str]:
    """Pick the files a manifest lists that nothing yet says to collect or to leave out.

    A file is ruled when it is collected, is another form of a collected file, or
    matches the left-out pattern. Of an unruled file's forms one is picked: its
    ``.json.xz``, else its smallest ``.xz``, else its smallest, by the manifest's sizes
    and then by name.
    """
    stems = {stem(path) for path in collected}
    forms: dict[str, list[str]] = {}
    for path in listed:
        if (
            path not in collected
            and stem(path) not in stems
            and not left_out.fullmatch(path)
        ):
            forms.setdefault(stem(path), []).append(path)

    def size(path: str) -> tuple[float, str]:
        entry = listed[path]
        stated = entry.get("size_bytes") if isinstance(entry, dict) else None
        return (stated if isinstance(stated, int) else math.inf, path)

    def form(paths: list[str]) -> str:
        xz = [path for path in paths if path.endswith(".xz")]
        return min(
            [path for path in xz if path.endswith(".json.xz")] or xz or paths, key=size
        )

    return sorted(form(paths) for paths in forms.values())


def published(body: bytes | None) -> str | None:
    """Return the SHA-256 a checksum file states; None when it states none."""
    words = (body or b"").decode(errors="replace").split()
    return words[0].lower() if words and HEX.fullmatch(words[0].lower()) else None


class Mtgjson(FeedSource):
    """MTGJSON's files and their checksums."""

    name = "mtgjson"

    def _listed(self) -> Mapping[str, Any] | None:
        """Return the kept manifest's files.

        Return None when no manifest is kept or it lists none.
        """
        manifest = self.kept(self.definition.option("manifest"))
        files = manifest.get("files") if isinstance(manifest, dict) else None
        return files if isinstance(files, dict) else None

    def _left_out(self) -> re.Pattern[str]:
        return re.compile(
            "|".join(f"(?:{rule})" for rule in self.definition.option("left_out"))
        )

    def _new(self) -> list[str]:
        collected = self.definition.option("files")
        listed = self._listed()
        return [] if listed is None else unruled(listed, collected, self._left_out())

    def feeds(self) -> list[Feed]:
        """List each file after its checksum.

        The definition's files come first, then any new to the manifest.
        """
        base = self.definition.option("base")
        unchecked = self.definition.option("unchecked")
        out: list[Feed] = []
        for path in [*self.definition.option("files"), *self._new()]:
            url = f"{base}/{quote(path)}"
            needs = None
            if path not in unchecked:
                needs = path + SUM
                out.append(Feed(needs, url + SUM, max_bytes=bodies.SMALL))
            out.append(
                Feed(
                    path,
                    url,
                    max_bytes=int(self.definition.option("file_max_bytes")),
                    needs=needs,
                )
            )
        return [*out, *self.definition.terms]

    def check(self, feed: Feed) -> Check:
        """Say a file is new unless its published checksum is kept.

        A file refilled lately is not new either.
        """
        refill = self.definition.option("refill_seconds").get(feed.name)
        kept = self.known.made(feed.name)
        if refill and kept and self.clock() - kept[-1] < timedelta(seconds=refill):
            return Check(False, f"refilled at most every {refill // 86400:,} days")
        states = published(self.known.latest(feed.name + SUM))
        if states is not None and states == self.state.digests.get(feed.name):
            return Check(False, "its published SHA-256 is that of the last capture")
        return super().check(feed)

    def _manifest_note(self, body: bytes) -> str:
        """Say what a new manifest lists with no rule, and what it no longer lists."""
        try:
            listed = json.loads(body).get("files")
        except (ValueError, AttributeError):
            listed = None
        if not isinstance(listed, dict):
            return "its list of files cannot be read"
        files = [
            path
            for path in self.definition.option("files")
            if path != self.definition.option("manifest")
        ]
        new = unruled(listed, files, self._left_out())
        gone = sorted(path for path in files if path not in listed)
        said = [f"{len(new):,} files have no rule yet: {', '.join(new)}"] if new else []
        if gone:
            said.append(f"it no longer lists {', '.join(gone)}")
        return "; ".join(said)

    def read(self, feed: Feed, exchange: Exchange) -> Reading:
        """Read a checksum file, or check a file by its compression and checksum."""
        body = self.unpacked(feed, exchange)
        if feed.name.endswith(SUM):
            return Reading(missing="" if published(body) else "it states no SHA-256")
        if feed.name.endswith(".xz"):
            problem = bodies.xz_problem(body, self.most(feed))
            if problem:
                return Reading(missing=f"the file is not whole: {problem}")
        states = published(self.known.latest(feed.name + SUM))
        if states is not None and hashing.sha256(body) != states:
            return Reading(
                missing="its SHA-256 is not the published one: the build may be "
                "replacing it"
            )
        if feed.name == self.definition.option("manifest"):
            return Reading(
                missing=bodies.json_problem(body), note=self._manifest_note(body)
            )
        unchecked = feed.name in self.definition.option("unchecked")
        return Reading(
            note=""
            if states or unchecked
            else "kept without a published SHA-256 to check it by"
        )
