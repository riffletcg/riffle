"""Riffle's ids: pinned answers, and the two places computing them giving one answer."""

import uuid

import duckdb
import pytest
from hypothesis import given, settings
from hypothesis import strategies as st

from riffle.build import identity

# An id is forever, so these three are written down: Sol Ring, its Alpha printing, and
# Alpha.
PINNED = {
    (
        "scryfall_oracle",
        "6ad8011d-3471-4369-9d68-b264cc027487",
    ): "268a79bb-a878-5926-8b86-3af97d552149",
    (
        "scryfall",
        "c4300d24-1cae-4dd5-be7e-38cc677cf5bd",
    ): "be90543e-dbd2-5a2f-aa0d-6bfabf0eb6c5",
    (
        "scryfall_set",
        "288bd996-960e-448b-a187-9504c1930c2c",
    ): "3312c949-9a17-5299-b809-6eea1f1a49fb",
}
SEEDS = [
    "scryfall:1",
    "mtgjson_sealed:ü and 稲妻",
    "a:" + "b" * 500,
    ":",
    *(f"scheme:{n}" for n in range(64)),
]


@pytest.fixture
def database():
    with duckdb.connect() as held:
        identity.register(held)
        yield held


@pytest.mark.parametrize(("named", "expected"), PINNED.items())
def test_an_id_is_the_same_on_every_machine_forever(named, expected):
    assert identity.derive(*named) == expected


def test_the_namespace_is_the_one_every_id_was_derived_under():
    assert (
        uuid.uuid5(uuid.NAMESPACE_URL, "https://github.com/keltzbm/riffle")
        == identity.NAMESPACE
    )


def test_an_id_is_a_version_5_uuid_of_the_scheme_and_its_identifier():
    found = uuid.UUID(identity.derive("scryfall", "abc"))

    assert found.version == 5
    assert found == uuid.uuid5(identity.NAMESPACE, identity.seed("scryfall", "abc"))
    assert identity.seed("scryfall", "abc") == "scryfall:abc"


@pytest.mark.parametrize(("named", "expected"), PINNED.items())
def test_the_database_function_gives_the_pinned_ids(database, named, expected):
    assert database.execute(
        "select riffle_id(?)", [identity.seed(*named)]
    ).fetchone() == (expected,)


def test_the_database_function_and_python_agree_on_every_seed(database):
    found = database.execute(
        "select seed, riffle_id(seed) from (select unnest(?) as seed)", [SEEDS]
    )

    assert dict(found.fetchall()) == {
        seed: str(uuid.uuid5(identity.NAMESPACE, seed)) for seed in SEEDS
    }


def test_no_seed_has_no_id(database):
    assert database.execute("select riffle_id(null)").fetchone() == (None,)


def test_the_function_stays_in_the_database_for_a_connection_opened_later(tmp_path):
    with duckdb.connect(str(tmp_path / "held.duckdb")) as held:
        identity.register(held)
    with duckdb.connect(str(tmp_path / "held.duckdb")) as later:
        (found,) = later.execute("select riffle_id('scryfall:abc')").fetchone()

    assert found == identity.derive("scryfall", "abc")


@settings(deadline=None)
@given(st.text(), st.text())
def test_an_id_derived_twice_and_in_both_places_is_one_id(scheme, value):
    with duckdb.connect() as held:
        identity.register(held)
        (in_sql,) = held.execute(
            "select riffle_id(?)", [identity.seed(scheme, value)]
        ).fetchone()

    assert identity.derive(scheme, value) == identity.derive(scheme, value) == in_sql
    assert uuid.UUID(in_sql).version == 5
