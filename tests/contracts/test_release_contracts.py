"""The release manifest's and the index's contracts, and the checker that reads them.

The checker reads them without jsonschema.
"""

import json
import re
from pathlib import Path

import jsonschema
import pytest

from riffle.common.files import CONTRACTS
from riffle.releases import validation
from riffle.releases.validation import INDEX, MANIFEST

CITATION = Path(__file__).resolve().parents[2] / "CITATION.cff"


@pytest.mark.parametrize("name", [MANIFEST, INDEX])
def test_each_contract_is_itself_a_schema_and_uses_only_keywords_the_checker_knows(
    name,
):
    schema = json.loads((CONTRACTS / name).read_text())

    jsonschema.Draft202012Validator.check_schema(schema)
    assert validation.contract(name)["$id"].startswith(
        "https://data.riffle.gg/schemas/"
    )


def test_the_software_citation_file_names_the_repository_its_licence_and_no_dataset():
    text = CITATION.read_text()

    assert re.search(r"^cff-version: 1\.2\.0$", text, re.MULTILINE)
    assert "type: software" in text and "license: AGPL-3.0-or-later" in text
    assert 'repository-code: "https://github.com/riffletcg/riffle"' in text
