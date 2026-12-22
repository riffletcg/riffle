"""scripts/affected.py: which of CI's jobs a change needs."""

import importlib.util
import re
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location(
    "affected", ROOT / "scripts" / "affected.py"
)
assert SPEC and SPEC.loader
affected = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(affected)

WORKFLOW = (ROOT / ".github" / "workflows" / "ci.yml").read_text()
JOBS = dict(
    re.findall(
        r"^  ([\w-]+):\n((?:    .*\n|\n)*)",
        WORKFLOW.split("\njobs:\n", 1)[1],
        re.MULTILINE,
    )
)
GATED = [job for job in JOBS if job not in ("changes", "ci-passed")]
"""The jobs that run only when a change needs them, in ci.yml's order."""


def test_the_script_knows_every_job_ci_runs_in_ci_s_order():
    assert ["repo", *affected.PLATFORM, *affected.JOBS] == GATED


@pytest.mark.parametrize("job", GATED)
def test_each_job_runs_when_the_change_needs_it(job):
    assert f"if: contains(fromJSON(needs.changes.outputs.jobs), '{job}')" in JOBS[job]


def test_ci_passed_waits_for_every_job():
    needs = re.findall(r"^      - ([\w-]+)$", JOBS["ci-passed"], re.MULTILINE)
    assert needs == ["changes", *GATED]


@pytest.mark.parametrize(
    ("paths", "jobs"),
    [
        (
            ["src/riffle/cli/main.py", "CHANGELOG.md"],
            ["lint", "test-linux", "test-macos"],
        ),
        (["web/src/app.html"], ["repo", "wasm", "web"]),
        (["docs/guide.md"], ["repo"]),
        (["ios/App/Main.swift"], ["repo", "wasm", "bindings", "ios"]),
        (["workers/src/index.ts"], ["repo", "workers"]),
    ],
)
def test_a_change_runs_the_jobs_that_read_its_files(paths, jobs):
    assert affected.needed(paths) == jobs


def test_the_platform_s_tests_run_for_the_engine_s_golden_behaviours_alone():
    assert {"test-linux", "engine"} <= set(
        affected.needed(["engine/behaviours/mtg/bolt.json"])
    )
    assert "test-linux" not in affected.needed(["engine/crates/engine/src/lib.rs"])


def test_a_change_to_ci_runs_every_job_and_the_repo_checks_within_the_tests():
    assert affected.needed([".github/workflows/ci.yml"]) == GATED[1:]


def test_a_change_to_the_core_runs_every_job_that_builds_from_it():
    assert set(affected.needed(["core/crates/api/src/lib.rs"])) == set(GATED) - {
        "repo",
        "workers",
    }
