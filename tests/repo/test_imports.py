"""Keep the platform's packages importing only what each is allowed to.

The packages form one direction of dependence, so a change low down cannot be reached
around from above. The table below is the rule for each package that exists so far: the
Riffle packages it may import, and the packages from outside the standard library it may
use. A package that is added gets a row here.
"""

import ast
import subprocess
import sys
from pathlib import Path

import pytest

SRC = Path(__file__).resolve().parents[2] / "src"

# The build and every package it reads through, which a reader of its tables loads.
BUILT = {
    "riffle.common",
    "riffle.sources",
    "riffle.captures",
    "riffle.curation",
    "riffle.pictures",
    "riffle.build",
}
# What to check: the package, the Riffle packages it may import, and what from outside.
ALLOWED = {
    "riffle.common": (set(), {"opentelemetry"}),
    "riffle.sources": ({"riffle.common"}, {"httpx"}),
    "riffle.curation": ({"riffle.common"}, set()),
    "riffle.captures": ({"riffle.common", "riffle.sources"}, {"warcio", "cdxj_indexer"}),
    "riffle.pictures": ({"riffle.common", "riffle.sources"}, set()),
    "riffle.build": (
        {"riffle.common", "riffle.sources", "riffle.captures", "riffle.curation", "riffle.pictures"},
        {"duckdb", "pyarrow", "dbt", "riffle_core"},
    ),
    "riffle.jobs": (
        {"riffle.common", "riffle.sources", "riffle.captures", "riffle.build"},
        {"opentelemetry"},
    ),
    "riffle.releases": ({"riffle.common", "riffle.curation", "riffle.build"}, {"httpx", "pyarrow"}),
    "riffle.lists": (BUILT, {"riffle_core"}),
    "riffle.collection": (BUILT, set()),
    "riffle.notes": (BUILT | {"riffle.lists", "riffle.collection"}, set()),
    "riffle.pipeline": (BUILT | {"riffle.jobs"}, {"dagster"}),
}
# What a new analysis module may import: never the curation, a source, or the capture store.
ANALYSED = {"riffle.common", "riffle.build", "riffle.lists", "riffle.collection", "riffle.analysis"}
# New modules of a package whose other modules are not the platform's yet.
MODULES = {
    "riffle.analysis.run_record": ({"riffle.common"}, set()),
    "riffle.analysis.statistics": ({"riffle.common", "riffle.curation"}, {"riffle_core"}),
    **{
        f"riffle.analysis.{name}": (ANALYSED, set())
        for name in (
            "charts",
            "report",
            "running",
            "mana",
            "mulligan",
            "similarity_summary",
            "distance",
            "core_flex",
            "shape",
            "pricing_summary",
            "ownership_summary",
            "metagame_summary",
            "colours",
            "gap_replay",
        )
    },
    "riffle.analysis.mana_base": (ANALYSED, {"riffle_core"}),
    "riffle.analysis.measures": (ANALYSED, {"riffle_core"}),
    "riffle.analysis.legality_summary": (ANALYSED, {"riffle_core"}),
    "riffle.analysis.merge": (ANALYSED, {"highspy"}),
}


def files(name: str) -> list[Path]:
    """Return a package's source files, or the one file of a module."""
    path = SRC.joinpath(*name.split("."))
    return sorted(path.rglob("*.py")) if path.is_dir() else [path.with_suffix(".py")]


def imported(path: Path) -> set[str]:
    """Return every module a source file imports, by full name."""
    found: set[str] = set()
    for node in ast.walk(ast.parse(path.read_text(encoding="utf-8"))):
        if isinstance(node, ast.Import):
            found |= {alias.name for alias in node.names}
        elif isinstance(node, ast.ImportFrom):
            assert node.level == 0, f"{path} uses a relative import"
            found.add(node.module or "")
    return found


def within(name: str, packages: set[str]) -> bool:
    return any(name == package or name.startswith(package + ".") for package in packages)


@pytest.mark.parametrize("name", [*ALLOWED, *MODULES])
def test_a_package_imports_only_what_it_is_allowed_to(name):
    ours, others = {**ALLOWED, **MODULES}[name]
    sources = files(name)
    assert sources, f"{name} has no source files"

    for path in sources:
        for module in imported(path):
            top = module.split(".")[0]
            if top == "riffle":
                assert within(module, ours | {name}), f"{path.name} imports {module}"
            else:
                assert top in sys.stdlib_module_names or top in others, f"{path.name} imports {module}"


def test_every_package_of_the_platform_that_exists_has_a_row():
    platform = {
        "common",
        "sources",
        "captures",
        "curation",
        "pictures",
        "build",
        "lists",
        "collection",
        "releases",
        "notes",
        "jobs",
        "pipeline",
    }
    exist = {
        f"riffle.{path.name}"
        for path in (SRC / "riffle").iterdir()
        if path.is_dir() and path.name in platform
    }

    assert exist <= set(ALLOWED), "a platform package was added without its allowed imports"


def test_a_low_package_is_imported_without_pulling_in_a_higher_one():
    for name, (ours, _others) in ALLOWED.items():
        code = (
            f"import sys, {name}; "
            f"loaded = [m for m in sys.modules if m.startswith('riffle.') and m != 'riffle']; "
            f"allowed = {sorted(ours | {name})!r}; "
            "extra = [m for m in loaded if not any(m == a or m.startswith(a + '.') for a in allowed)]; "
            "assert not extra, extra"
        )
        result = subprocess.run([sys.executable, "-c", code], capture_output=True, text=True, check=False)
        assert result.returncode == 0, f"{name}: {result.stderr}"


def test_a_release_is_read_and_verified_without_loading_what_stages_one():
    code = (
        "import sys, riffle.releases; "
        "loaded = [m for m in sys.modules if m.split('.')[0] in ('pyarrow', 'duckdb', 'dbt') "
        "or m.startswith(('riffle.build', 'riffle.curation', 'riffle.releases.staging'))]; "
        "assert not loaded, loaded"
    )
    result = subprocess.run([sys.executable, "-c", code], capture_output=True, text=True, check=False)

    assert result.returncode == 0, result.stderr
