"""Lists as a build keeps them: the owner's and the public ones.

The owner's are in the private dataset, and the public ones in the metagame.

The build has already read and resolved each list through the core, so a list here is
its lines, each with the item it matched and that item's card from the release. The
owner's lists are read at their newest version; a public list carries its event's
format.
"""

from collections import defaultdict
from collections.abc import Iterable, Mapping
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import riffle_core

import riffle.build as build
from riffle.common.errors import RiffleError
from riffle.lists.files import Listed, folder, from_file
from riffle.lists.reading import Line, lines, parse, resolve
from riffle.lists.release import Release, release

METAGAME = "metagame"
OWNED, PUBLISHED = "owned", "published"
"""The two kinds of list a build keeps: the owner's, and the public ones."""


class NotChosen(RiffleError):
    """A list asked for by name that its source does not have."""


@dataclass(frozen=True)
class Kept:
    """A list a build keeps.

    Attributes:
        list_id: The list.
        name: Its name: the owner's title or file, or the event and finish of a public
            list.
        game: Its game.
        format: Its format, where the build knows it.
        lines: Its lines, in order.
        event_id: The event a public list was played in; none for the owner's.
    """

    list_id: str
    name: str
    game: str
    format: str | None
    lines: tuple[Line, ...]
    event_id: str | None = None

    def resolved(self) -> riffle_core.ResolvedList:
        """Return the list as the core reads one.

        Each line has the card and printing the build matched.
        """
        stamp = riffle_core.parse_list(self.game, "").stamp
        entries = [
            riffle_core.ResolvedEntry(
                riffle_core.Entry(
                    number,
                    f"{line.count} {line.name}",
                    line.count,
                    line.name,
                    line.section,
                    None,
                    None,
                    None,
                    None,
                    None,
                    [],
                    [],
                    None,
                ),
                line.item_id,
                line.product_id,
                None,
                [],
            )
            for number, line in enumerate(self.lines, 1)
        ]
        return riffle_core.ResolvedList(stamp, self.game, entries, [])


def _lines(
    entries: Iterable[Mapping[str, Any]], game: str, build_id: str, root: Path | None
) -> dict[str, tuple[Line, ...]]:
    """Return each list's lines, in order, with their cards.

    The cards are those of the release the lines were resolved against.
    """
    held = release(game, build_id, root=root)
    found: dict[str, list[tuple[int, Line]]] = defaultdict(list)
    for row in entries:
        item_id = row["item_id"]
        line = Line(
            row["section"],
            row["qty"],
            held.name(item_id, row.get("name") or ""),
            item_id,
            row["product_id"],
            held.cards.get(item_id or ""),
        )
        found[row["list_id"]].append((row["line"], line))
    return {
        list_id: tuple(line for _number, line in sorted(each, key=lambda pair: pair[0]))
        for list_id, each in found.items()
    }


def owned(build_id: str = build.CURRENT, *, root: Path | None = None) -> list[Kept]:
    """Return the owner's lists in a build's private dataset, by name.

    Each is at its newest version.

    Args:
        build_id: The build; the one the private dataset is read from now when not
            given.
        root: The data directory; the one in use when not given.
    """
    lists = build.rows(build_id, build.PRIVATE, "lists", root=root)
    newest = {row["list_id"]: row["current_version"] for row in lists}
    entries = [
        row | {"section": row["section_id"]}
        for row in build.rows(build_id, build.PRIVATE, "list_entries", root=root)
        if newest.get(row["list_id"]) == row["version"]
    ]
    found = []
    for game in sorted({row["game_id"] for row in lists}):
        lines = _lines(
            entries,
            game,
            build.CURRENT if build_id == build.CURRENT else build_id,
            root,
        )
        found += [
            Kept(
                row["list_id"],
                row["name"],
                game,
                row["format"],
                lines.get(row["list_id"], ()),
            )
            for row in lists
            if row["game_id"] == game
        ]
    return sorted(found, key=lambda each: (each.name, each.list_id))


def published(build_id: str = build.CURRENT, *, root: Path | None = None) -> list[Kept]:
    """Return the public lists in a build's metagame dataset.

    Each comes with its event's format.

    Args:
        build_id: The build; the one the metagame dataset is read from now when not
            given.
        root: The data directory; the one in use when not given.
    """
    events = {
        row["event_id"]: row
        for row in build.rows(build_id, METAGAME, "events", root=root)
    }
    lists = build.rows(build_id, METAGAME, "lists", root=root)
    entries = build.rows(build_id, METAGAME, "entries", root=root)
    found = []
    for game in sorted({row["game_id"] for row in lists}):
        lines = _lines(
            entries,
            game,
            build.CURRENT if build_id == build.CURRENT else build_id,
            root,
        )
        for row in lists:
            if row["game_id"] == game:
                event = events.get(row["event_id"], {})
                place = f", {row['rank']}" if row["rank"] is not None else ""
                found.append(
                    Kept(
                        row["list_id"],
                        f"{event.get('name', row['event_id'])}{place}",
                        game,
                        event.get("format"),
                        lines.get(row["list_id"], ()),
                        row["event_id"],
                    )
                )
    return sorted(found, key=lambda each: (each.name, each.list_id))


def from_listed(listed: Listed, held: Release) -> Kept:
    """Return a list file as a kept list, read and resolved against a release.

    The list is named by its path.
    """
    resolved = resolve(parse(listed.text, listed.game), held)
    return Kept(
        str(listed.path),
        listed.name,
        listed.game,
        listed.format,
        tuple(lines(resolved, held)),
    )


def chosen(
    source: str = OWNED,
    build_id: str = build.CURRENT,
    *,
    root: Path | None = None,
    names: Iterable[str] = (),
) -> list[Kept]:
    """Return the lists asked for.

    They are the owner's, the public ones, or the list files at a path.

    Args:
        source: ``owned``, ``published``, or a folder or file of list files, each
            matched against its game's release in the build.
        build_id: The build read.
        root: The data directory; the one in use when not given.
        names: The lists wanted, by name; every list of the source when none is given.

    Raises:
        NotChosen: A list named is not among the source's.
    """
    if source == OWNED:
        found = owned(build_id, root=root)
    elif source == PUBLISHED:
        found = published(build_id, root=root)
    else:
        path = Path(source).expanduser()
        read = folder(path).lists if path.is_dir() else [from_file(path)]
        found = [
            from_listed(each, release(each.game, build_id, root=root)) for each in read
        ]
    wanted = set(names)
    missing = wanted - {each.name for each in found}
    if missing:
        raise NotChosen(
            f"no list named {', '.join(sorted(missing))} among the {source} lists"
        )
    return [each for each in found if not wanted or each.name in wanted]
