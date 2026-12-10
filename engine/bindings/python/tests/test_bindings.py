"""Hold the Python binding to the answers the native and WebAssembly builds give.

The cases and the golden calls are the ones ``engine/bindings/tests/bindings.rs`` and
``engine/bindings/wasm/tests/playtest.test.mjs`` read, so every build is held to the
same codes and the same bytes.
"""

import hashlib
import json
from pathlib import Path

import riffle_engine

ENGINE = Path(__file__).resolve().parents[3]


def text(path):
    """Read a file's text, by its path from ``engine/``, with its line endings kept."""
    return (ENGINE / path).read_bytes().decode("utf-8")


def sha256(written):
    """Give the SHA-256 of text, in hexadecimal."""
    return hashlib.sha256(written.encode("utf-8")).hexdigest()


def written(value):
    """Write a value as compact JSON text, as a browser writes it."""
    return json.dumps(value, separators=(",", ":"), ensure_ascii=False)


def behaviours(game):
    """Give a game's behaviours as the repository keeps them, as ``run`` takes them."""
    folder = f"behaviours/{game}/"
    names = sorted(
        path.name
        for path in (ENGINE / folder).glob("*.json")
        if path.name != "manifest.json"
    )
    documents = {name: text(folder + name) for name in names}
    return {"manifest": text(folder + "manifest.json"), "documents": documents}


def catalog(game):
    """Give a game's stand-in catalog, named as a catalog release names itself."""
    file = text(f"contracts/fixtures/{game}.json")
    read = json.loads(file)
    named = {
        "dataset": "catalog",
        "version": "fixture.2",
        "manifest_sha256": sha256(file),
    }
    named["names"] = read["names"]
    if "products" in read:
        named["products"] = read["products"]
    return named


def published(digest):
    """Give Magic's behaviours as the platform publishes them, from a catalog release.

    Args:
        digest: The digest of the catalog release the behaviours are built from.
    """
    release = {
        "manifest_version": "2.0.0",
        "dataset": "behaviours",
        "version": "0.20261202.0",
        "build_id": "20261202T130000Z-c0ffeec",
        "created": "2026-12-02T13:00:00Z",
        "built_from": [
            {"dataset": "catalog", "version": "fixture.2", "manifest_sha256": digest}
        ],
        "coverage": {
            "feeds": [],
            "excluded": [],
            "behaviours": {"mtg": {"items_tested": 1.0}},
        },
    }
    documents = {
        f"behaviours/{name}": document
        for name, document in behaviours("mtg")["documents"].items()
    }
    return {"release": written(release), "documents": documents}


def example(name):
    """Read an example experiment's definition."""
    return json.loads(text(f"contracts/examples/{name}"))


def inputs(name):
    """Give what an example experiment reads, as ``run`` takes it."""
    definition = example(name)

    def file(path):
        return text(f"contracts/examples/{path}")

    given = {
        "list": file(definition["list"]),
        "catalog": file(definition["releases"]["catalog"]["path"]),
    }
    if "behaviours" in definition["releases"]:
        given["behaviours"] = behaviours(definition["game"])
    if "opponent" in definition["run"]:
        given["opponent"] = file(definition["run"]["opponent"])
    if "recipe" in definition["run"]:
        given["format"] = file(definition["run"]["recipe"])
    return given


def dealt(given):
    """Give the state ``reset`` deals from a seed and a table."""
    seed, setup = given
    read = json.loads(riffle_engine.reset(seed, written(resolve(setup))))
    assert read["problems"] == []
    return read["state"]


SOURCES = {
    "file": text,
    "document": lambda path: json.loads(text(path)),
    "json": lambda given: written(resolve(given)),
    "behaviours": behaviours,
    "catalog": catalog,
    "example": example,
    "inputs": inputs,
    "published": published,
    "reset": dealt,
}


def put(value, pointer, given):
    """Put a value at a JSON pointer, or take out what is there when the value is None.

    The place just past an array's end adds the value to it.
    """
    *parts, last = pointer.split("/")[1:]
    parent = value
    for part in parts:
        parent = parent[int(part)] if isinstance(parent, list) else parent[part]
    if isinstance(parent, list):
        at = int(last)
        if given is None:
            del parent[at]
        elif at == len(parent):
            parent.append(given)
        else:
            parent[at] = given
    elif given is None:
        del parent[last]
    else:
        parent[last] = given


def resolve(given):
    """Make an argument of a case from what cases.json writes."""
    if isinstance(given, list):
        return [resolve(value) for value in given]
    if not isinstance(given, dict):
        return given
    names = [name for name in given if name != "set"]
    if len(names) == 1 and names[0] in SOURCES:
        made = SOURCES[names[0]](given[names[0]])
        for pointer, value in given.get("set", {}).items():
            put(made, pointer, resolve(value))
        return made
    return {name: resolve(value) for name, value in given.items()}


def at(value, pointer):
    """Give the value at a JSON pointer, or None when there is none."""
    for part in pointer.split("/")[1:]:
        if isinstance(value, list) and part.isdigit() and int(part) < len(value):
            value = value[int(part)]
        elif isinstance(value, dict) and part in value:
            value = value[part]
        else:
            return None
    return value


def checked(file, cases):
    """Run each case of a file, check its answer, and give each answer's SHA-256."""
    digests = []
    for case in json.loads(text(file))[cases]:
        answer = getattr(riffle_engine, case["call"])(*resolve(case["args"]))
        read = json.loads(answer)
        for pointer, expected in case["expect"].items():
            assert at(read, pointer) == expected, (
                f"{case['name']} {pointer}: {answer[:400]}"
            )
        # A record names the platform it was made on, so only the part a call names is
        # held to its digest.
        digests.append(
            sha256(at(read, case["sha256_of"]) if "sha256_of" in case else answer)
        )
    return digests


def test_every_refusal_gives_the_code_the_native_build_gives():
    """Run every case and find each answer's code where cases.json expects it."""
    checked("bindings/tests/cases.json", "cases")


def test_the_golden_calls_give_the_native_builds_answers_byte_for_byte():
    """Run every golden call and compare its answer's digest with the one kept."""
    golden = json.loads(text("bindings/tests/golden.json"))["calls"]
    digests = checked("bindings/tests/golden.json", "calls")
    assert [(call["name"], call["sha256"]) for call in golden] == [
        (call["name"], digest) for call, digest in zip(golden, digests, strict=True)
    ]


def test_version_answers_in_the_envelope_with_each_games_policies():
    """Read every game from ``version``, with the policies that can play its seats."""
    read = json.loads(riffle_engine.version())
    policies = {policy["name"] for policy in read["policies"]}
    assert read["problems"] == []
    assert read["games"] == ["mtg", "fab"]
    assert all(
        {policy["name"] for policy in read["seats"][game]} <= policies
        for game in read["games"]
    )
