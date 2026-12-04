from datetime import date

import pytest

from riffle.common.errors import RiffleError
from riffle.releases import versions
from riffle.releases.versions import Version, chosen, parse

DAY = date(2026, 12, 2)


def column(name, kind="utf8", nullable=True):
    return {"name": name, "type": {"name": kind}, "nullable": nullable, "children": []}


def document(*fields, key='["id"]'):
    return {"fields": list(fields), "metadata": [{"key": "key", "value": key}]}


def test_a_version_reads_and_writes_as_major_day_and_count_and_sorts_as_made():
    assert str(parse("0.20261202.1")) == "0.20261202.1"
    assert parse("0.20261202.10") > parse("0.20261202.9") > parse("0.20261201.30")
    with pytest.raises(RiffleError):
        parse("2026.12.02")


def test_the_first_release_is_major_zero_and_counts_the_day_s_releases_discarded_ones_included():
    taken = [Version(0, "20261202", 0), Version(0, "20261202", 1), Version(0, "20261201", 0)]

    assert chosen(DAY, None, [], breaking=False) == Version(0, "20261202", 0)
    assert chosen(DAY, taken[0], taken, breaking=True) == Version(0, "20261202", 2)


def test_from_major_one_a_breaking_change_raises_the_major_and_an_additive_one_does_not():
    stable = Version(1, "20261201", 0)

    assert chosen(DAY, stable, [stable], breaking=True).major == 2
    assert chosen(DAY, stable, [stable], breaking=False).major == 1


def test_a_build_older_than_the_release_before_is_refused():
    with pytest.raises(RiffleError, match="older"):
        chosen(date(2026, 11, 30), Version(0, "20261201", 0), [], breaking=False)


@pytest.mark.parametrize(
    ("after", "kind"),
    [
        (document(column("id", nullable=False), column("name")), versions.NONE),
        (document(column("id", nullable=False), column("name"), column("note")), versions.ADDITIVE),
        (
            document(column("id", nullable=False), column("name"), column("rank", nullable=False)),
            versions.BREAKING,
        ),
        (document(column("id", nullable=False)), versions.BREAKING),
        (document(column("id", nullable=False), column("name", "int")), versions.BREAKING),
        (document(column("id", nullable=False), column("name"), key='["id", "name"]'), versions.BREAKING),
    ],
)
def test_a_schema_change_is_classed_by_the_compatibility_rules(after, kind):
    before = document(column("id", nullable=False), column("name"))

    assert versions.changes(before, after)[0] == kind
