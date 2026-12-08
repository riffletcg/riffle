"""Check a JSON document against a release contract, with the standard library alone.

A release is read and verified where only the standard library is installed, so this
module holds the part of JSON Schema (draft 2020-12) the release contracts use: types,
required and known properties, enumerations and constants, patterns, bounds, lists,
local references, and the ``allOf``, ``if``, ``then``, ``else``, and ``not`` keywords. A
contract that uses any other keyword is refused, so a keyword can never be skipped
unnoticed. Formats are annotations only, as validators treat them by default.
"""

import json
import re
from collections.abc import Iterator, Mapping
from functools import cache
from typing import Any

from riffle.common.errors import RiffleError
from riffle.common.files import CONTRACTS

MANIFEST = "release-manifest.schema.json"
INDEX = "release-index.schema.json"

_TYPES: dict[str, Any] = {
    "object": dict,
    "array": list,
    "string": str,
    "boolean": bool,
    "null": type(None),
}
_ANNOTATIONS = {"$schema", "$id", "$defs", "title", "description", "format"}
_KNOWN = _ANNOTATIONS | {
    "type",
    "required",
    "properties",
    "additionalProperties",
    "enum",
    "const",
    "pattern",
    "minimum",
    "maximum",
    "exclusiveMinimum",
    "minItems",
    "items",
    "$ref",
    "allOf",
    "if",
    "then",
    "else",
    "not",
}


class Invalid(RiffleError):
    """A document does not meet its contract."""

    def __init__(self, name: str, problems: list[str]) -> None:
        """Name the contract a document breaks, with every place it does.

        The message shows the first five.
        """
        shown = "; ".join(problems[:5]) + ("; and more" if len(problems) > 5 else "")
        super().__init__(f"{name} does not meet its contract: {shown}")
        self.problems = problems


@cache
def contract(name: str) -> Mapping[str, Any]:
    """Return one of the release contracts, by file name."""
    schema = json.loads((CONTRACTS / name).read_text(encoding="utf-8"))
    unknown = sorted(_keywords(schema) - _KNOWN)
    if unknown:
        raise RiffleError(
            f"{name} uses keywords this checker does not know: {', '.join(unknown)}"
        )
    held: Mapping[str, Any] = schema
    return held


def _keywords(schema: Any) -> set[str]:
    """Return every keyword a schema uses, at any depth."""
    if isinstance(schema, list):
        return set().union(*(_keywords(each) for each in schema)) if schema else set()
    if not isinstance(schema, dict):
        return set()
    found = set(schema)
    for key, value in schema.items():
        if key in ("properties", "$defs"):
            found |= (
                set().union(*(_keywords(each) for each in value.values()))
                if value
                else set()
            )
        elif key not in ("enum", "const", "required"):
            found |= _keywords(value)
    return found


def problems(document: Any, name: str) -> list[str]:
    """Return what in a document breaks the named contract; nothing when it meets it."""
    schema = contract(name)
    return list(_check(document, schema, schema, "$"))


def check(document: Any, name: str) -> None:
    """Refuse a document that breaks the named contract.

    Raises:
        Invalid: It breaks it, with every place it does.
    """
    found = problems(document, name)
    if found:
        raise Invalid(name, found)


def _is(value: Any, kind: str) -> bool:
    if kind == "integer":
        return isinstance(value, int) and not isinstance(value, bool)
    if kind == "number":
        return isinstance(value, int | float) and not isinstance(value, bool)
    return isinstance(value, _TYPES[kind])


def _resolve(root: Mapping[str, Any], ref: str) -> Mapping[str, Any]:
    if not ref.startswith("#/"):
        raise RiffleError(
            f"only references inside the contract are followed, not {ref}"
        )
    held: Any = root
    for part in ref[2:].split("/"):
        held = held[part]
    found: Mapping[str, Any] = held
    return found


def _check(value: Any, schema: Any, root: Mapping[str, Any], at: str) -> Iterator[str]:
    if schema is True:
        return
    if schema is False:
        yield f"{at} is not allowed"
        return
    if "$ref" in schema:
        yield from _check(value, _resolve(root, schema["$ref"]), root, at)
    if "type" in schema:
        kinds = schema["type"] if isinstance(schema["type"], list) else [schema["type"]]
        if not any(_is(value, kind) for kind in kinds):
            yield f"{at} is not of type {' or '.join(kinds)}"
            return
    yield from _value(value, schema, at)
    if isinstance(value, list):
        yield from _list(value, schema, root, at)
    if isinstance(value, dict):
        yield from _object(value, schema, root, at)
    yield from _combined(value, schema, root, at)


def _value(value: Any, schema: Mapping[str, Any], at: str) -> Iterator[str]:
    """Check a value against the keywords that judge it alone.

    They are enums, constants, patterns, and bounds.
    """
    if "enum" in schema and value not in schema["enum"]:
        yield f"{at} is not one of {schema['enum']}"
    if "const" in schema and value != schema["const"]:
        yield f"{at} is not {schema['const']!r}"
    if (
        isinstance(value, str)
        and "pattern" in schema
        and not re.search(schema["pattern"], value)
    ):
        yield f"{at} does not match {schema['pattern']}"
    if _is(value, "number"):
        if "minimum" in schema and value < schema["minimum"]:
            yield f"{at} is below {schema['minimum']}"
        if "maximum" in schema and value > schema["maximum"]:
            yield f"{at} is above {schema['maximum']}"
        if "exclusiveMinimum" in schema and value <= schema["exclusiveMinimum"]:
            yield f"{at} is not above {schema['exclusiveMinimum']}"


def _list(
    value: list[Any], schema: Mapping[str, Any], root: Mapping[str, Any], at: str
) -> Iterator[str]:
    if len(value) < schema.get("minItems", 0):
        yield f"{at} has fewer than {schema['minItems']} items"
    if "items" in schema:
        for number, item in enumerate(value):
            yield from _check(item, schema["items"], root, f"{at}[{number}]")


def _combined(
    value: Any, schema: Mapping[str, Any], root: Mapping[str, Any], at: str
) -> Iterator[str]:
    """Check a value against the keywords that combine schemas.

    They are allOf, if, then, else, and not.
    """
    for each in schema.get("allOf", ()):
        yield from _check(value, each, root, at)
    if "if" in schema:
        matched = not any(True for _v in _check(value, schema["if"], root, at))
        branch = schema.get("then" if matched else "else")
        if branch is not None:
            yield from _check(value, branch, root, at)
    if "not" in schema and not any(
        True for _v in _check(value, schema["not"], root, at)
    ):
        yield f"{at} matches what is not allowed"


def _object(
    value: dict[str, Any], schema: Mapping[str, Any], root: Mapping[str, Any], at: str
) -> Iterator[str]:
    for name in schema.get("required", ()):
        if name not in value:
            yield f"{at} lacks {name}"
    known = schema.get("properties", {})
    extra = schema.get("additionalProperties", True)
    for name, held in value.items():
        if name in known:
            yield from _check(held, known[name], root, f"{at}.{name}")
        elif extra is False:
            yield f"{at} has {name}, which the contract does not name"
        elif isinstance(extra, dict):
            yield from _check(held, extra, root, f"{at}.{name}")
