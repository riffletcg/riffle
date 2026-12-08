#!/usr/bin/env python3
"""Write import-linter's contracts into pyproject.toml from the package table.

The table is in tests/repo/names.toml.

Each package and module with a row gets one forbidden contract: every Riffle package and
every library its row does not allow. A row says what a package may import itself, so a
contract checks direct imports only. The table's single-module rules are checked through
every import they lead to. With --check, nothing is written: the run fails when
pyproject.toml's contracts are not the ones the table gives, or when a package of Riffle
has no line in the table.

    uv run python scripts/import-contracts.py [--check]
"""

import argparse
import sys
from typing import Any

import grimp
from import_table import ROOT, graph, libraries, rows, table, tops, write_or_check

PYPROJECT = ROOT / "pyproject.toml"
# The contracts are the last thing in pyproject.toml, from this line to the end.
HEADING = (
    "# The import contracts, written by scripts/import-contracts.py from "
    "tests/repo/names.toml.\n"
)
WIDTH = 88


def strings(key: str, values: list[str]) -> str:
    """Return a TOML array of strings, wrapped to the line length when it is long."""
    one = f"{key} = [{', '.join(f'"{value}"' for value in values)}]"
    if len(one) <= WIDTH:
        return one
    lines, line = [], "   "
    for value in values:
        item = f' "{value}",'
        if len(line) + len(item) > WIDTH:
            lines.append(line)
            line = "   "
        line += item
    return "\n".join([f"{key} = [", *lines, line, "]"])


def contract(name: str, source: list[str], forbidden: list[str], direct: bool) -> str:
    """Return one forbidden contract as a TOML table."""
    lines = [
        "[[tool.importlinter.contracts]]",
        f'name = "{name}"',
        'type = "forbidden"',
        strings("source_modules", source),
        strings("forbidden_modules", forbidden),
    ]
    if direct:
        lines.append("allow_indirect_imports = true")
    return "\n".join(lines)


def siblings(module: str, packages: list[str], imports: grimp.ImportGraph) -> set[str]:
    """Return a module's sibling modules when its row does not let it import them."""
    parent = module.rsplit(".", 1)[0]
    if parent == "riffle" or parent in packages:
        return set()
    return imports.find_children(parent) - {module}


def contracts(held: dict[str, Any], imports: grimp.ImportGraph) -> str:
    """Return the [tool.importlinter] block the table gives."""
    every = sorted(tops(imports))
    used = libraries(imports) | {
        library for _, allowed in rows(held).values() for library in allowed
    }
    blocks = [
        '[tool.importlinter]\nroot_package = "riffle"\ninclude_external_packages = true'
    ]
    for name, (packages, allowed) in rows(held).items():
        own = ".".join(name.split(".")[:2])
        forbidden = {top for top in every if top not in packages and top != own}
        forbidden |= siblings(name, packages, imports) | (used - set(allowed))
        blocks.append(
            contract(
                f"{name} imports only what its row allows",
                [name],
                sorted(forbidden),
                True,
            )
        )
    blocks += [
        contract(rule["name"], rule["source"], rule["forbidden"], False)
        for rule in held["forbidden"]
    ]
    return "\n\n".join(blocks) + "\n"


def unlisted(held: dict[str, Any], imports: grimp.ImportGraph) -> list[str]:
    """Return each top-level package or module of Riffle that the table does not cover.

    A package is covered when the table gives it a row or leaves it out.
    """
    unchecked = held["unchecked"]
    named = set(held["packages"]) | {
        name for names in unchecked.values() for name in names
    }
    return sorted(tops(imports) - named)


def main() -> int:
    """Write or check the contracts, and return the exit code."""
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--check",
        action="store_true",
        help="fail when pyproject.toml's contracts are stale",
    )
    check = parser.parse_args().check
    held, imports = table(), graph()
    missing = unlisted(held, imports)
    if missing:
        print(
            f"No line in tests/repo/names.toml for {', '.join(missing)}.",
            file=sys.stderr,
        )
        return 1
    current = PYPROJECT.read_text(encoding="utf-8")
    kept = current.split(HEADING)[0].rstrip("\n")
    text = f"{kept}\n\n{HEADING}{contracts(held, imports)}"
    return write_or_check(PYPROJECT, text, check, "scripts/import-contracts.py")


if __name__ == "__main__":
    sys.exit(main())
