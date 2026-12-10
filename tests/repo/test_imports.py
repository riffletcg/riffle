"""Keep the platform's packages importing only what each is allowed to.

The packages form one direction of dependence, so a change low down cannot be reached
around from above. What each may import is its row in names.toml. import-linter holds
the code's imports to it, through contracts scripts/import-contracts.py writes from the
table, and scripts/import-graph.py draws the imports the code has. The tests here run
those checks with the suite, and check what only a running interpreter shows: what
importing a package loads.
"""

import subprocess
import sys
import tomllib
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
PACKAGES = tomllib.loads(
    (Path(__file__).with_name("names.toml")).read_text(encoding="utf-8")
)["packages"]


def run(*command: str) -> subprocess.CompletedProcess[str]:
    """Run a command from the top of the checkout."""
    return subprocess.run(
        command, capture_output=True, text=True, cwd=ROOT, check=False
    )


@pytest.mark.parametrize("script", ["import-contracts.py", "import-graph.py"])
def test_the_generated_import_files_are_current(script):
    result = run(sys.executable, f"scripts/{script}", "--check")

    assert result.returncode == 0, result.stderr


def test_every_import_keeps_its_package_s_row():
    result = run(str(Path(sys.executable).with_name("lint-imports")))

    assert result.returncode == 0, result.stdout


@pytest.mark.parametrize("name", sorted(PACKAGES))
def test_a_low_package_is_imported_without_pulling_in_a_higher_one(name):
    allowed = sorted({*PACKAGES[name]["imports"], name})
    code = (
        f"import sys, {name}; loaded = [m for m in sys.modules if "
        "m.startswith('riffle.') and m != 'riffle']; extra = [m for m in loaded if not "
        f"any(m == a or m.startswith(a + '.') for a in {allowed!r})]; assert not "
        "extra, extra"
    )
    result = run(sys.executable, "-c", code)

    assert result.returncode == 0, result.stderr


def test_a_release_is_read_and_verified_without_loading_what_stages_one():
    code = (
        "import sys, riffle.releases; loaded = [m for m in sys.modules if "
        "m.split('.')[0] in ('pyarrow', 'duckdb', 'dbt') or "
        "m.startswith(('riffle.build', 'riffle.curation', "
        "'riffle.releases.staging'))]; assert not loaded, loaded"
    )
    result = run(sys.executable, "-c", code)

    assert result.returncode == 0, result.stderr
