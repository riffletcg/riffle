"""What an analysis hands back, and the folder it is written to.

A report is the analysis's tables, its charts, each beside a table of the same numbers,
its decisions (each choice of method or threshold, its value, where it came from, and
what would change it), and its sources. ``write`` puts it in a folder:

    README.md
        the summary, every table and chart named and explained, the decisions, the
        sources
    tables/<name>.csv
        each table
    charts/<name>.svg
        each chart

A table of estimates carries its sample, its interval, and its method, or it is refused.
"""

import csv
import io
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from riffle.analysis import statistics
from riffle.analysis.charts import Chart
from riffle.analysis.run_record import Input, Value
from riffle.common import files

README = "README.md"
SHOWN = 30
"""The most rows of a table the README shows; the file beside it holds every row."""


@dataclass(frozen=True)
class Table:
    """A table of the report.

    Attributes:
        name: Its file's name, without the suffix.
        caption: What a row is, and what each column holds where its name does not say.
        columns: Its columns.
        rows: Its rows, in order.
        estimates: Whether its rows are estimates, which must carry their sample,
            interval, and method.
        sample: The column that holds an estimate's sample size.
    """

    name: str
    caption: str
    columns: Sequence[str]
    rows: Sequence[Sequence[Any]]
    estimates: bool = False
    sample: str = "n"

    def __post_init__(self) -> None:
        """Refuse a table of estimates that lacks the columns an estimate is read by."""
        if self.estimates:
            statistics.check_columns(self.columns, self.sample)


@dataclass(frozen=True)
class Decision:
    """A choice the analysis made: its value, its source, and what would change it."""

    choice: str
    value: str
    source: str
    change: str


@dataclass(frozen=True)
class Source:
    """A work the analysis rests on, and where to find it."""

    work: str
    where: str


@dataclass(frozen=True)
class Report:
    """An analysis's result, as its folder holds it."""

    title: str
    summary: Sequence[str]
    tables: Sequence[Table] = ()
    charts: Sequence[Chart] = ()
    decisions: Sequence[Decision] = ()
    sources: Sequence[Source] = ()
    inputs: Sequence[Input] = ()
    """What the analysis read beyond its runner's datasets, such as a file of lists."""
    parameters: Mapping[str, Value] = field(default_factory=dict)
    seed: int | None = None
    generator: str = ""

    def __post_init__(self) -> None:
        """Refuse a chart drawn from a table the report does not hold."""
        named = {table.name for table in self.tables}
        for chart in self.charts:
            if chart.table not in named:
                raise ValueError(
                    f"the chart {chart.name} names the table {chart.table}, which the "
                    "report lacks"
                )


def _cell(value: Any) -> str:
    if value is None:
        return ""
    if isinstance(value, float):
        return f"{value:.6g}"
    if isinstance(value, (list, tuple)):
        return "; ".join(_cell(each) for each in value)
    return str(value)


def csv_text(table: Table) -> str:
    """Write a table as CSV, an empty cell for an unknown value."""
    out = io.StringIO()
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(table.columns)
    writer.writerows([_cell(value) for value in row] for row in table.rows)
    return out.getvalue()


def markdown(columns: Sequence[str], rows: Sequence[Sequence[Any]]) -> list[str]:
    """Write rows as a Markdown table, a pipe in a cell escaped."""

    def line(cells: Sequence[Any]) -> str:
        return (
            "| " + " | ".join(_cell(cell).replace("|", "\\|") for cell in cells) + " |"
        )

    return [line(columns), "|" + "---|" * len(columns), *(line(row) for row in rows)]


def _readme(report: Report) -> str:
    out = [f"# {report.title}", "", *report.summary, ""]
    for chart in report.charts:
        out += [
            f"## {chart.title}",
            "",
            f"![{chart.alt}](charts/{chart.name}.svg)",
            "",
            f"**What it shows.** {chart.alt}",
            f"**How to read it.** {chart.how}",
            f"**Why this chart.** {chart.why}",
            f"**Caveats.** {chart.caveats}",
            f"The same numbers are in `tables/{chart.table}.csv`.",
            "",
        ]
    for table in report.tables:
        more = len(table.rows) - SHOWN
        out += [
            f"## Table: {table.name}",
            "",
            table.caption,
            "",
            *markdown(table.columns, table.rows[:SHOWN]),
        ]
        out += (
            ["", f"{more} more rows are in `tables/{table.name}.csv`."]
            if more > 0
            else []
        )
        out.append("")
    if report.decisions:
        rows = [
            (each.choice, each.value, each.source, each.change)
            for each in report.decisions
        ]
        out += [
            "## Decisions",
            "",
            *markdown(("Choice", "Value", "Source", "What would change it"), rows),
            "",
        ]
    if report.sources:
        out += [
            "## Sources",
            "",
            *(f"- {each.work}: {each.where}" for each in report.sources),
            "",
        ]
    return "\n".join(out)


def write(report: Report, folder: Path) -> None:
    """Write a report into a folder: its README, its tables, and its charts."""
    for table in report.tables:
        files.atomic_write(folder / "tables" / f"{table.name}.csv", csv_text(table))
    for chart in report.charts:
        files.atomic_write(folder / "charts" / f"{chart.name}.svg", chart.svg)
    files.atomic_write(folder / README, _readme(report))
