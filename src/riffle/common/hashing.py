"""SHA-256 of bytes and files, and the canonical JSON a content digest is taken over.

``plain`` turns a row read from a table into values JSON holds: a time stamped in UTC,
and a day and a decimal written as text, so the same rows give the same JSON wherever
they are read.

Canonical JSON is the JSON Canonicalization Scheme (RFC 8785): object keys sorted by
their UTF-16 code units, no white space, strings escaped the one way the scheme allows,
and numbers written as ECMAScript writes them. Two values that are equal as JSON have
one canonical form, so its digest names the value.
"""

import hashlib
import json
import math
from collections.abc import Mapping, Sequence
from datetime import date, datetime
from decimal import Decimal
from pathlib import Path
from typing import Any

from riffle.common import times

CHUNK = 1 << 20


def sha256(data: bytes | Path) -> str:
    """Return the SHA-256 of bytes, or of a file's contents, as lowercase hex."""
    digest = hashlib.sha256()
    if isinstance(data, Path):
        with data.open("rb") as f:
            while chunk := f.read(CHUNK):
                digest.update(chunk)
    else:
        digest.update(data)
    return digest.hexdigest()


def plain(value: Any) -> Any:
    """Return a value as JSON holds it: a time in UTC, a day and a decimal as text."""
    if isinstance(value, datetime):
        return times.stamp(value)
    if isinstance(value, date):
        return value.isoformat()
    if isinstance(value, Decimal):
        return str(value)
    if isinstance(value, list):
        return [plain(item) for item in value]
    if isinstance(value, dict):
        return {key: plain(item) for key, item in value.items()}
    return value


def canonical(value: object) -> bytes:
    """Serialise a JSON value in its canonical form, as UTF-8."""
    return _canonical(value).encode("utf-8")


def _canonical(value: object) -> str:
    if value is None or isinstance(value, bool):
        return json.dumps(value)
    if isinstance(value, int):
        return _number(float(value)) if abs(value) >= 2**53 else str(value)
    if isinstance(value, float):
        return _number(value)
    if isinstance(value, str):
        return json.dumps(value, ensure_ascii=False)
    if isinstance(value, Mapping):
        if not all(isinstance(key, str) for key in value):
            raise TypeError("canonical JSON takes only text keys")
        keys = sorted(value, key=lambda key: key.encode("utf-16-be"))
        return (
            "{"
            + ",".join(f"{_canonical(key)}:{_canonical(value[key])}" for key in keys)
            + "}"
        )
    if isinstance(value, Sequence) and not isinstance(value, bytes | bytearray):
        return "[" + ",".join(_canonical(item) for item in value) + "]"
    raise TypeError(
        f"canonical JSON cannot hold a {type(value).__name__}; write a decimal as text"
    )


def _number(value: float) -> str:
    """Write a float as ECMAScript's Number::toString does."""
    if not math.isfinite(value):
        raise ValueError("canonical JSON has no NaN or infinity")
    if value == 0:
        return "0"
    sign = "-" if value < 0 else ""
    # repr gives the shortest digits that read back as the same float.
    digits, point = _digits(repr(abs(value)))
    count = len(digits)
    if count <= point <= 21:
        return sign + digits + "0" * (point - count)
    if 0 < point <= 21:
        return f"{sign}{digits[:point]}.{digits[point:]}"
    if -6 < point <= 0:
        return f"{sign}0.{'0' * -point}{digits}"
    power = point - 1
    tail = f".{digits[1:]}" if count > 1 else ""
    return f"{sign}{digits[0]}{tail}e{'+' if power > 0 else '-'}{abs(power)}"


def _digits(text: str) -> tuple[str, int]:
    """Split a float's repr into its significant digits and its decimal point's place.

    The point's place counts from the left of the digits: ("125", 1) is 1.25.
    """
    base, _, exponent = text.partition("e")
    whole, _, fraction = base.partition(".")
    digits = (whole + fraction).lstrip("0")
    point = len(whole) + int(exponent or 0) - (len(whole + fraction) - len(digits))
    digits = digits.rstrip("0")
    return digits, point
