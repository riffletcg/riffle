#!/usr/bin/env python3
"""Draw the imports the platform's packages really have into docs/reference/imports.md.

The matrix and the graph are read from the code with grimp, import-linter's engine, so
the page shows what the code does; the import contracts in pyproject.toml hold it to the
table in tests/repo/names.toml. With --check, nothing is written: the run fails when the
committed page is not the one the code gives.

    uv run python scripts/import-graph.py [--check]
"""

import argparse
import sys
from graphlib import TopologicalSorter
from typing import Any

import grimp
from import_table import ROOT, graph, libraries, table, write_or_check

PAGE = ROOT / "docs" / "reference" / "imports.md"
INTRO = """Written by `scripts/import-graph.py` from the code's own imports; CI fails
when this page is stale, so edit the code or the table, never the page. What each
package may import is the table in `tests/repo/names.toml`, from the design's package
table; `pyproject.toml`'s import-linter contracts, which `scripts/import-contracts.py`
writes from that table, fail CI when an import breaks it (`uv run lint-imports`).
"""
EXPLAINED = """What it shows: which of the platform's packages import which, as the code
stands. How to read it: a row's package imports each package whose column holds a ●; the
packages are ordered so that each imports only packages listed after it. Why a matrix:
it shows every pair at once, and an empty cell is as plain as a full one. Caveat: the
earlier system's packages, which the command line and the older analyses still import,
are left out until they are retired.
"""
DRAWN = """What it shows: the same imports as the matrix, as a graph. How to read it: an
arrow points from a package to one it imports, and only the longest arrows are drawn:
where a package reaches another through a third, the direct arrow is left out, so the
matrix has every pair. Why a graph: it shows at a glance that the build imports none of
its consumers and that `common` is below everything.
"""
STYLE = (
    "%%{init: "
    '{"theme":"base","themeVariables":{"primaryColor":"#ffffff","primaryBorderColor":"#A855F7","primaryTextColor":"#111111","lineColor":"#A855F7","fontFamily":"Helvetica"}}}%%'
)


def unwrapped(text: str) -> str:
    """Return a paragraph on one line, as the repository's Markdown keeps it."""
    return " ".join(text.split()) + "\n"


def short(name: str) -> str:
    """Return a package's name without the root package's."""
    return name.removeprefix("riffle.")


def edges(packages: list[str], imports: grimp.ImportGraph) -> dict[str, set[str]]:
    """Return the packages each package imports directly, from any of its modules."""
    return {
        importer: {
            imported
            for imported in packages
            if imported != importer
            and imports.direct_import_exists(
                importer=importer, imported=imported, as_packages=True
            )
        }
        for importer in packages
    }


def reach(start: str, found: dict[str, set[str]]) -> set[str]:
    """Return every package a package reaches through its imports."""
    seen: set[str] = set()
    waiting = list(found[start])
    while waiting:
        each = waiting.pop()
        if each not in seen:
            seen.add(each)
            waiting.extend(found[each])
    return seen


def page(held: dict[str, Any], imports: grimp.ImportGraph) -> str:
    """Return the page: the matrix, the graph, and each package's libraries."""
    unchecked = held["unchecked"]
    packages = sorted(
        {*held["packages"], *unchecked["everything"], *unchecked["partly"]}
    )
    found = edges(packages, imports)
    # Each package after the packages it imports, then reversed, so the top of the page
    # imports down.
    order = list(
        reversed(
            list(
                TopologicalSorter(
                    {name: sorted(found[name]) for name in packages}
                ).static_order()
            )
        )
    )
    header = "| imports | " + " | ".join(f"`{short(name)}`" for name in order) + " |"
    rule = "|---" * (len(order) + 1) + "|"
    rows = [
        f"| `{short(row)}` | "
        + " | ".join(
            "·" if row == column else "●" if column in found[row] else ""
            for column in order
        )
        + " |"
        for row in order
    ]
    longest = [
        f"  {short(row)} --> {short(column)}"
        for row in order
        for column in order
        if column in found[row]
        and not any(column in reach(other, found) for other in found[row] - {column})
    ]
    used = sorted(libraries(imports))
    libs = [
        f"| `{short(row)}` | "
        + (
            ", ".join(
                library
                for library in used
                if imports.direct_import_exists(
                    importer=row, imported=library, as_packages=True
                )
            )
            or "none"
        )
        + " |"
        for row in order
    ]
    return "\n".join(
        [
            "# Imports between the platform's packages\n",
            unwrapped(INTRO),
            "## Which package imports which\n",
            header,
            rule,
            *rows,
            "",
            unwrapped(EXPLAINED),
            "## The graph\n",
            "```mermaid",
            STYLE,
            "graph TD",
            *longest,
            "```",
            "",
            unwrapped(DRAWN),
            "## Libraries from outside the standard library\n",
            "| Package | Imports |",
            "|---|---|",
            *libs,
            "",
        ]
    )


def main() -> int:
    """Write or check the page, and return the exit code."""
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--check", action="store_true", help="fail when the committed page is stale"
    )
    check = parser.parse_args().check
    return write_or_check(
        PAGE, page(table(), graph()), check, "scripts/import-graph.py"
    )


if __name__ == "__main__":
    sys.exit(main())
