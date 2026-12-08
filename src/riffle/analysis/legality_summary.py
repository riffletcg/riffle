"""Legality: every list checked against its own format, or against one format asked for.

The check is the shared core's, the one the apps and the website run, against the format
as Riffle's curation defines it and in the market that format is played in first. A list
is checked as the build resolved it, each line's card and printing as kept, so a list
reads the same here as wherever else it was matched. Its verdict is legal, not legal, or
not checked: a list with no format, or with one its game does not have, is not checked,
and is never called legal. Each problem is given in words; across the lists, each kind
of problem is counted by the lists that have it.
"""

from collections import Counter
from dataclasses import dataclass

import riffle_core as core

import riffle.lists as lists
from riffle.analysis import charts, running
from riffle.analysis.charts import Bar, Chart
from riffle.analysis.report import Decision, Report, Source, Table
from riffle.analysis.running import Analysis, Context, Parameter
from riffle.lists import Kept, Release

LEGAL, NOT_LEGAL, NOT_CHECKED = "legal", "not legal", "not checked"
ERROR, WARNING = "error", "warning"
NO_FORMAT, UNKNOWN_FORMAT = "analysis.no_format", "analysis.unknown_format"


@dataclass(frozen=True)
class Problem:
    """Something wrong with a list: its code, how much it matters, and its words."""

    code: str
    severity: str
    words: str


@dataclass(frozen=True)
class Checked:
    """A list's verdict in a format, and its problems."""

    kept: Kept
    format: str | None
    verdict: str
    problems: tuple[Problem, ...]


def _verdict(found: core.Verdict) -> str:
    """Name the core's verdict as a person reads it; any other is not checked."""
    if found == core.Verdict.Legal:
        return LEGAL
    return NOT_LEGAL if found == core.Verdict.NotLegal else NOT_CHECKED


def check(kept: Kept, format: str | None, release: Release) -> Checked:
    """Check a list against a format.

    A list with no format, or an unknown one, is not checked.
    """
    if not format:
        problem = Problem(
            NO_FORMAT, ERROR, "The list names no format, so it was not checked."
        )
        return Checked(kept, None, NOT_CHECKED, (problem,))
    try:
        found = lists.check(kept.resolved(), format, release)
    except lists.UnknownFormat as e:
        return Checked(
            kept, format, NOT_CHECKED, (Problem(UNKNOWN_FORMAT, ERROR, f"{e}."),)
        )
    words = lists.describe(found.problems)
    problems = tuple(
        Problem(
            each.code, ERROR if each.severity == core.Severity.Error else WARNING, said
        )
        for each, said in zip(found.problems, words, strict=True)
    )
    return Checked(kept, found.format, _verdict(found.verdict), problems)


def run(context: Context) -> Report:
    """Check every list, and count each kind of problem across them."""
    asked = context.parameters["format"]
    releases: dict[str, Release] = {}
    done = []
    for kept in context.lists():
        held = releases.get(kept.game) or releases.setdefault(
            kept.game, context.release(kept.game)
        )
        done.append(check(kept, asked or kept.format, held))
    severity = {
        each.code: each.severity for checked in done for each in checked.problems
    }
    lists_with = Counter(
        code for checked in done for code in {each.code for each in checked.problems}
    )
    times = Counter(each.code for checked in done for each in checked.problems)
    codes = sorted(times, key=lambda code: (-lists_with[code], code))
    verdicts = Counter(each.verdict for each in done)
    tables = [
        Table(
            "lists",
            "One row a list: the format it was checked against, its verdict, how many "
            "of its problems are errors and how many warnings, and each problem in "
            "words.",
            ("list", "game", "format", "verdict", "errors", "warnings", "problems"),
            [
                (
                    each.kept.name,
                    each.kept.game,
                    each.format,
                    each.verdict,
                    sum(problem.severity == ERROR for problem in each.problems),
                    sum(problem.severity == WARNING for problem in each.problems),
                    [problem.words for problem in each.problems],
                )
                for each in done
            ],
        ),
        Table(
            "problems",
            "One row a kind of problem, by its code: whether it is an error or a "
            "warning, how many lists have it, and how many times it was found in all.",
            ("code", "severity", "lists", "times"),
            [(code, severity[code], lists_with[code], times[code]) for code in codes],
        ),
    ]
    bars = [Bar(code, lists_with[code]) for code in codes]
    shown = (
        [
            Chart(
                "problems",
                "Lists with each kind of problem",
                "How many lists have each kind of problem: "
                + "; ".join(f"{bar.label}, {bar.value:.0f}" for bar in bars)
                + ".",
                "Each bar is one kind of problem, named by its code; its length is the "
                "number of lists that have it at least once. The longest is first.",
                "A count for each of a few kinds reads best as one bar each, in order.",
                "A list counts once for a kind however often it has it; the table "
                "gives the times found too.",
                charts.bars(
                    "Lists with each kind of problem",
                    "Lists with each kind of problem.",
                    "lists",
                    bars,
                ),
                "problems",
            )
        ]
        if bars
        else []
    )
    return Report(
        "Legality",
        [
            f"Lists checked: {len(done)}. Legal: {verdicts[LEGAL]}; not legal: "
            f"{verdicts[NOT_LEGAL]}; not checked: {verdicts[NOT_CHECKED]}"
            + (
                f". Each was checked against {asked}."
                if asked
                else ". Each was checked against its own format."
            )
        ],
        tables,
        shown,
        [
            Decision(
                "The rules",
                "the shared core's format check",
                "one check for every device, so a list's verdict cannot differ between "
                "them",
                "Nothing here: a rule is changed in the core and its format "
                "definitions.",
            ),
            Decision(
                "The market",
                "the first market the format is played in, or paper",
                "a format's own definition names where it is played",
                "A list built for another market of the same format.",
            ),
            Decision(
                "A list with no format, or an unknown one",
                "not checked",
                "a list that was not judged must not be shown as legal",
                "The list naming a format its game has.",
            ),
        ],
        [
            Source(
                "Riffle's format definitions, one file a format",
                "curation/formats/<game>/<format>.toml",
            ),
            Source(
                "Magic: The Gathering Comprehensive Rules, section 100.2 and part 9",
                "https://magic.wizards.com/en/rules",
            ),
        ],
    )


ANALYSIS = Analysis(
    "legality",
    "Every list checked against its own format, or one asked for: each verdict, each "
    "problem in words, and each kind of problem counted across the lists.",
    running.LISTS,
    run,
    (
        Parameter(
            "format",
            str,
            "",
            "A format to check every list against instead of its own.",
        ),
    ),
)
