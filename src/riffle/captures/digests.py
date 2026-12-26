"""The daily digest: what the index held by the end of a day, as hashes.

A digest file lists, for each index journal that gained lines since the digest before
it, which lines those are and their SHA-256, and ends with one SHA-256 over the list.
Journals only grow, so a digest stays checkable for as long as the store is kept: the
same lines must still hash the same. The journals of a source whose captures are pruned
lose lines, so no digest covers them. It names no card and no source's content, only
hashes, so the private stores are in it too.

    digests/<yyyy>/<mm>/<dd>.txt

A digest proves something to someone else only once it is signed and timestamped by a
party outside this machine. That step needs a person's sign-in and is not done here:
``check`` says of each digest whether a signature and a timestamp sit beside it, and
does not verify them.
"""

import re
from dataclasses import dataclass, field
from datetime import date
from pathlib import Path

from riffle.captures.places import stores
from riffle.captures.pruning import PRUNABLE
from riffle.common import files, hashing
from riffle.common.errors import Unreadable
from riffle.common.files import Layout

HEAD = "riffle captures digest, format 1, for "
TOTAL = "total"
LINE = re.compile(r"([0-9a-f]{64})  (\S+) lines (\d+)-(\d+)")
SIGNATURE = ".sigstore.json"
TIMESTAMP = ".tsr"


@dataclass(frozen=True)
class Span:
    """A run of one journal's lines, counted from one, and the SHA-256 of them."""

    journal: str
    first: int
    last: int
    sha256: str

    def line(self) -> str:
        """Write the span as its line of a digest."""
        return f"{self.sha256}  {self.journal} lines {self.first}-{self.last}"


@dataclass
class Digest:
    """One day's digest: where it is, what it covers, and what stands beside it."""

    day: date
    path: Path
    spans: list[Span] = field(default_factory=list)
    total: str = ""
    fresh: bool = False
    """Whether this call wrote it; a day's digest is written once and never again."""

    @property
    def signed(self) -> bool:
        """Say whether a signature stands beside the digest."""
        return self.path.with_name(self.path.name + SIGNATURE).exists()

    @property
    def timestamped(self) -> bool:
        """Say whether a timestamp stands beside the digest."""
        return self.path.with_name(self.path.name + TIMESTAMP).exists()


def _path(layout: Layout, day: date) -> Path:
    return layout.digests / f"{day:%Y}" / f"{day:%m}" / f"{day:%d}.txt"


def _body(day: date, spans: list[Span]) -> str:
    return "".join(
        line + "\n"
        for line in [HEAD + day.isoformat(), *(span.line() for span in spans)]
    )


def _hashed(lines: list[str]) -> str:
    return hashing.sha256("".join(line + "\n" for line in lines).encode())


def _read(path: Path) -> Digest:
    try:
        head, *rows, last = path.read_text(encoding="utf-8").splitlines()
        day = date.fromisoformat(head.removeprefix(HEAD))
        spans = []
        for row in rows:
            found = LINE.fullmatch(row)
            if found is None:
                raise ValueError(f"the line {row!r}")
            spans.append(Span(found[2], int(found[3]), int(found[4]), found[1]))
        total, word = last.split("  ")
        if word != TOTAL or not head.startswith(HEAD):
            raise ValueError("its first or last line")
    except (OSError, ValueError) as e:
        raise Unreadable(path, f"is not a digest ({e})") from e
    return Digest(day, path, spans, total)


def _all(layout: Layout) -> list[Digest]:
    return [
        _read(path) for path in sorted(layout.digests.glob("[0-9]*/[0-9]*/[0-9]*.txt"))
    ]


def write(day: date, *, root: Path | None = None) -> Digest:
    """Write a day's digest: every index line no earlier digest covers.

    A day that has its digest keeps it: the one on disk is handed back unchanged.

    Raises:
        Unreadable: An earlier digest cannot be read, so what it covers is not known.
        ValueError: A later day already has a digest, so this one would cover nothing
            true.
    """
    layout = files.layout(root)
    earlier = _all(layout)
    covered: dict[str, int] = {}
    for digest in earlier:
        if digest.day == day:
            return digest
        if digest.day > day:
            raise ValueError(
                f"{digest.day} already has a digest, so {day} can no longer be given "
                "one"
            )
        for span in digest.spans:
            covered[span.journal] = max(covered.get(span.journal, 0), span.last)
    spans = []
    for held in stores(layout):
        journals = held.root.glob("index/*/*/*.journal")
        for path in sorted(
            each for each in journals if each.parents[1].name not in PRUNABLE
        ):
            name = path.relative_to(layout.root).as_posix()
            lines = files.read_lines(path)
            done = covered.get(name, 0)
            if len(lines) > done:
                spans.append(Span(name, done + 1, len(lines), _hashed(lines[done:])))
    body = _body(day, spans)
    total = hashing.sha256(body.encode())
    path = _path(layout, day)
    files.atomic_write(path, f"{body}{total}  {TOTAL}\n")
    return Digest(day, path, spans, total, fresh=True)


def check(
    *, root: Path | None = None, day: date | None = None
) -> tuple[list[Digest], list[str]]:
    """Check the digests against the index as it is now, all of them or one day's.

    Returns:
        The digests read, and a sentence for each thing that no longer matches.
    """
    layout = files.layout(root)
    read = [digest for digest in _all(layout) if day is None or digest.day == day]
    wrong = []
    for digest in read:
        name = digest.path.relative_to(layout.root).as_posix()
        if hashing.sha256(_body(digest.day, digest.spans).encode()) != digest.total:
            wrong.append(f"{name}: its lines do not hash to its total")
        if digest.path != _path(layout, digest.day):
            wrong.append(f"{name}: says it is for {digest.day}")
        for span in digest.spans:
            lines = files.read_lines(layout.root / span.journal)
            if len(lines) < span.last:
                wrong.append(
                    f"{name}: {span.journal} has {len(lines):,} lines, and the digest "
                    f"covers {span.last:,}"
                )
            elif _hashed(lines[span.first - 1 : span.last]) != span.sha256:
                wrong.append(
                    f"{name}: lines {span.first:,} to {span.last:,} of {span.journal} "
                    "have changed"
                )
    return read, wrong
