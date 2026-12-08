r"""Check staged release folders before publishing, as `riffle release check` does.

Each folder is checked against its manifest and SHA256SUMS, the rights gate's result,
the size budget, and the rule that no picture is ever released. The picture cache is the
data directory's, from $RIFFLE_DATA. It prints one line per problem, or that the folder
passes, and exits 3 when any folder fails. No job runs it; it is for checking a folder
by hand, such as a copy fetched from the staging bucket.

    uv run python scripts/release-check.py \
        ~/.local/share/riffle/releases/catalog/0.20261202.0
"""

import sys
from pathlib import Path

from riffle.releases import checking


def main(folders: list[str]) -> int:
    """Check each folder, print what was found, and return the exit code."""
    if not folders:
        print("usage: release-check.py FOLDER [FOLDER ...]", file=sys.stderr)
        return 2
    failed = False
    for folder in folders:
        found = checking.check(Path(folder))
        for problem in found or ["passes the release check"]:
            print(f"{folder}: {problem}")
        failed = failed or bool(found)
    return 3 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
