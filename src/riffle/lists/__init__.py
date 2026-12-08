"""List records: decks, armies, and cubes.

They are read, matched, and checked through the shared core.

    release(game, build_id)
        a game's items, names, and printings in a build
    parse(text, game)
        list text read into entries, by the core
    resolve(listed, release)
        each entry matched to an item and a printing
    check(resolved, format, release)
        a resolved list against a format of its game
    lines(resolved, release)
        a resolved list's lines, each with its card
    describe(problems)
        the words for what is wrong
    from_file(path) / folder(path) / find
        the owner's list files
    owned(build_id) / published(build_id)
        the lists a build keeps: his, and the public ones
    chosen(source, build_id, names)
        his lists, the public ones, or list files, by name
    from_listed(listed, release)
        a list file as a kept list
    write(lines, form)
        a list in the form another app imports

The grammar, the matching, and every format rule are the core's, so a list reads and
checks the same here as on every device. This package imports only ``riffle.common``,
``riffle.curation``, ``riffle.build``, the core, and the standard library.
"""

from riffle.common.markdown import is_conflict
from riffle.lists.files import (
    Found,
    Listed,
    NotAList,
    buy_lines,
    find,
    folder,
    from_file,
)
from riffle.lists.forms import FORMS, write
from riffle.lists.kept import (
    OWNED,
    PUBLISHED,
    Kept,
    NotChosen,
    chosen,
    from_listed,
    owned,
    published,
)
from riffle.lists.reading import (
    Line,
    UnknownFormat,
    check,
    definition,
    describe,
    lines,
    parse,
    resolve,
)
from riffle.lists.release import Card, Release, release

__all__ = [
    "FORMS",
    "OWNED",
    "PUBLISHED",
    "Card",
    "Found",
    "Kept",
    "Line",
    "Listed",
    "NotAList",
    "NotChosen",
    "Release",
    "UnknownFormat",
    "buy_lines",
    "check",
    "chosen",
    "definition",
    "describe",
    "find",
    "folder",
    "from_file",
    "from_listed",
    "is_conflict",
    "lines",
    "owned",
    "parse",
    "published",
    "release",
    "resolve",
    "write",
]
