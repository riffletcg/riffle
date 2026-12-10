"""What import-contracts.py and import-graph.py share.

They share the package table, the real import graph, and --check.
"""

import sys
import tomllib
from pathlib import Path
from typing import Any

import grimp

ROOT = Path(__file__).resolve().parents[1]
TABLE = ROOT / "tests" / "repo" / "names.toml"


def table() -> dict[str, Any]:
    """Return the package table, kept in tests/repo/names.toml.

    The design's page 06 gives the table.
    """
    with TABLE.open("rb") as f:
        return tomllib.load(f)


def rows(held: dict[str, Any]) -> dict[str, tuple[list[str], list[str]]]:
    """Return each package and module with a row, and what it may import.

    Each may import Riffle packages and libraries.
    """
    analyses = held["analyses"]
    found = {
        name: (row["imports"], row["libraries"])
        for name, row in held["packages"].items()
    }
    found |= {
        name: (row["imports"], row["libraries"])
        for name, row in held["modules"].items()
    }
    found |= {
        f"riffle.analysis.{name}": (
            analyses["imports"],
            analyses["libraries"].get(name, []),
        )
        for name in analyses["modules"]
    }
    return found


def graph() -> grimp.ImportGraph:
    """Return the imports the code has, each library squashed to its top-level name."""
    print("Reading the imports of src/riffle.")
    return grimp.build_graph("riffle", include_external_packages=True)


# The standard library of the newest Python Riffle supports, so every supported Python
# writes the same files: compression joined it in 3.14, and Riffle imports it there (and
# its backport, a library, before).
STANDARD = sys.stdlib_module_names | {"compression"}


def libraries(imports: grimp.ImportGraph) -> set[str]:
    """Return each library outside the standard library that Riffle's modules import."""
    return {
        module
        for module in imports.modules
        if module.split(".")[0] != "riffle" and module.split(".")[0] not in STANDARD
    }


def tops(imports: grimp.ImportGraph) -> set[str]:
    """Return Riffle's top-level packages and modules."""
    return set(imports.find_children("riffle"))


def write_or_check(path: Path, text: str, check: bool, command: str) -> int:
    """Write a generated file, or with check, say whether the committed one is current.

    Returns:
        The exit code: 1 when check finds the file stale, 0 otherwise.
    """
    shown = path.relative_to(ROOT)
    if check:
        if path.read_text(encoding="utf-8") == text:
            print(f"{shown} is current.")
            return 0
        print(
            f"{shown} is stale: run {command} and commit what it writes.",
            file=sys.stderr,
        )
        return 1
    path.write_text(text, encoding="utf-8")
    print(f"Wrote {shown}.")
    return 0
