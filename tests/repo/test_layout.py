"""Keep analysis and scheduler backends independent of their callers."""

import ast
import subprocess
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]


def test_metagame_analysis_imports_without_ingestion_or_database_code():
    result = subprocess.run(
        [
            sys.executable,
            "-c",
            "import sys; import riffle.analysis.metagame; "
            "assert not any(name.startswith(('riffle.ingest', 'riffle.db', 'typer', 'sqlalchemy')) "
            "for name in sys.modules)",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    assert result.returncode == 0, result.stderr


def test_sync_workflow_runs_with_cli_and_typer_imports_blocked():
    result = subprocess.run(
        [
            sys.executable,
            "-c",
            "import builtins, io, sys\n"
            "original = builtins.__import__\n"
            "def guarded(name, *args, **kwargs):\n"
            "    assert not name.startswith(('riffle.cli', 'typer')), name\n"
            "    return original(name, *args, **kwargs)\n"
            "builtins.__import__ = guarded\n"
            "from riffle.ops import sync\n"
            "from riffle.progress import LogTracker, Watched\n"
            "class Output:\n"
            "    def prices(self, snapshot): raise AssertionError('online prices')\n"
            "    def no_collection(self): pass\n"
            "    def synced(self, result): raise AssertionError('no vault exists')\n"
            "tracker = Watched(LogTracker(out=io.StringIO(), err=io.StringIO()))\n"
            "sync.run(tracker, Output())\n"
            "assert tracker.failed == ['Scryfall prices', 'vault'], tracker.failed\n"
            "assert not any(name.startswith(('riffle.cli', 'typer')) for name in sys.modules)\n",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    assert result.returncode == 0, result.stderr


def test_scheduler_backends_depend_on_shared_jobs_without_dispatch_or_each_other():
    for backend in ("launchd", "systemd"):
        source = ROOT / "src" / "riffle" / "ops" / "schedule" / f"{backend}.py"
        for node in ast.walk(ast.parse(source.read_text())):
            if isinstance(node, ast.ImportFrom) and node.module == "riffle.ops.schedule":
                assert {alias.name for alias in node.names} <= {"jobs"}
            if isinstance(node, ast.ImportFrom) and node.module:
                assert node.module not in {
                    "riffle.ops.schedule.dispatch",
                    "riffle.ops.schedule.launchd",
                    "riffle.ops.schedule.systemd",
                }


# Everything at the top of the checkout, by what it is for. A new folder or file gets a line here.
TOP_LEVEL = {
    # the Python platform and its command line
    "src",
    "tests",
    "pyproject.toml",
    "uv.lock",
    ".python-version",
    # the shared core, the rules engine, and the service, in Rust
    "core",
    "engine",
    "service",
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    # the site and the apps
    "web",
    "ios",
    "android",
    "companion",
    # the small collectors that run on another network
    "workers",
    # facts kept by hand
    "curation",
    # each released table's schema, and the build manifest's
    "contracts",
    # words for people
    "docs",
    "README.md",
    "CHANGELOG.md",
    "CONTRIBUTING.md",
    "SECURITY.md",
    "LICENSE",
    # the checkout's own tooling
    "scripts",
    "compose.yaml",
    "renovate.json",
    ".devcontainer",
    ".githooks",
    ".github",
    ".gitignore",
}


def test_everything_at_the_top_of_the_checkout_is_known():
    listed = subprocess.run(
        ["git", "-C", str(ROOT), "ls-files", "--cached", "--others", "--exclude-standard"],
        capture_output=True,
        text=True,
        check=False,
    )
    if listed.returncode != 0:
        pytest.skip("not a git checkout, so there is no saying which files are the repository's")
    found = {line.split("/")[0] for line in listed.stdout.splitlines()}

    assert found <= TOP_LEVEL, f"new at the top of the checkout: {sorted(found - TOP_LEVEL)}"
    assert {"web", "ios", "core", "curation", "Cargo.toml", "Cargo.lock", "rust-toolchain.toml"} <= found
