"""Judge a build by its quality gates: what each test found and which datasets are held.

Every test of the project belongs to one gate, and curation gives each gate a level. A
test that finds rows has failed its gate. A gate at ``warn`` is reported and nothing
more; a gate at ``hold`` keeps every dataset the test guards on the build it was read
from before, while the other datasets move on. A test that could not run at all is not a
finding about the data: the build fails.
"""

from collections.abc import Mapping, Sequence
from dataclasses import asdict, dataclass
from typing import Any

from riffle.build.project import Check, Failed, Result
from riffle.curation import Gate

HOLD = "hold"
FOUND = "fail"
PASSED = "pass"


@dataclass(frozen=True)
class Finding:
    """One test that found rows: its gate, the gate's level, and how many rows.

    It also says what the gate measures.
    """

    test: str
    gate: str
    dimension: str
    level: str
    failures: int
    message: str


@dataclass(frozen=True)
class Judged:
    """What the gates came to for one dataset."""

    dataset: str
    tests: int
    """The tests that guard the dataset, all of which ran."""
    findings: tuple[Finding, ...]

    @property
    def held(self) -> bool:
        """Say if a ``hold`` gate failed, so the dataset stays on the build before."""
        return any(finding.level == HOLD for finding in self.findings)

    def written(self) -> dict[str, Any]:
        """Return the judgement as a manifest holds it."""
        return {
            "tests": self.tests,
            "findings": [asdict(finding) for finding in self.findings],
            "held": self.held,
        }


def judge(
    datasets: Sequence[str],
    checks: Mapping[str, Check],
    results: Sequence[Result],
    gates: Mapping[str, Gate],
) -> dict[str, Judged]:
    """Sort the tests' results by dataset and by what each gate's level makes of them.

    Raises:
        Failed: A test names no gate curation has, could not run, or guards no dataset.
    """
    tests = dict.fromkeys(datasets, 0)
    findings: dict[str, list[Finding]] = {dataset: [] for dataset in datasets}
    for result in results:
        check = checks[result.id]
        if check.gate not in gates:
            raise Failed(
                f"the test {check.name} belongs to the gate {check.gate or 'none'}, "
                "which curation has not"
            )
        if result.status not in (PASSED, FOUND):
            raise Failed(
                f"the test {check.name} could not run ({result.status}): "
                f"{result.message}"
            )
        if not check.datasets:
            raise Failed(
                f"the test {check.name} guards no dataset, so nothing would be held on "
                "it"
            )
        gate = gates[check.gate]
        for dataset in check.datasets:
            if dataset in tests:
                tests[dataset] += 1
                if result.status == FOUND:
                    findings[dataset].append(
                        Finding(
                            check.name,
                            gate.name,
                            gate.dimension,
                            gate.level,
                            result.failures,
                            result.message,
                        )
                    )
    return {
        dataset: Judged(dataset, tests[dataset], tuple(findings[dataset]))
        for dataset in datasets
    }
