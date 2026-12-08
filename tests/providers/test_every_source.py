import re
from pathlib import Path
from urllib.parse import urlsplit

import pytest

from riffle import curation
from riffle.sources import PROVIDERS, Provider, QueueProvider
from tests.providers.support import Site, build, defined

HERE = Path(__file__).parent


@pytest.mark.parametrize("name", sorted(PROVIDERS))
def test_every_source_has_a_file_of_tests_that_runs_the_shared_outcomes(name):
    tests = (HERE / f"test_{name}.py").read_text()

    assert re.search(r"support\.shared\(\s*case", tests)
    for outcome in ("is_a_list", "empty", "partial"):
        assert outcome in tests, (
            f"{name} has no test of an answer that {outcome.replace('_', ' ')}"
        )


@pytest.mark.parametrize("name", sorted(PROVIDERS))
def test_every_source_is_one_of_the_two_shapes_and_asks_only_hosts_its_definition_names(
    name,
):
    described = defined(name)
    source = build(name, Site())

    assert source.name == name
    if hasattr(source, "feeds"):
        assert isinstance(source.feeds(), list)
        addresses = [feed.url for feed in source.feeds()]
        assert len({feed.name for feed in source.feeds()}) == len(addresses), (
            "no two feeds share a name"
        )
    else:
        assert source.discover() is not None
        addresses = [item.url for item in source.owed()] + [
            f"https://{described.hosts[0]}/"
        ]
    assert addresses
    assert {urlsplit(address).hostname for address in addresses} <= set(described.hosts)
    assert all(urlsplit(address).scheme == "https" for address in addresses)


def test_the_two_shapes_are_protocols_a_provider_meets_without_inheriting_them():
    assert Provider.__name__ == "Provider"
    assert QueueProvider.__name__ == "QueueProvider"
    assert {"feeds", "check", "fetch"} <= set(dir(build("scryfall", Site())))
    assert {"discover", "owed", "fetch"} <= set(dir(build("mtgo", Site())))


def test_every_source_a_vendor_names_has_a_definition():
    named = {
        source for vendor in curation.vendors().values() for source in vendor.sources
    }

    assert named <= set(PROVIDERS)
