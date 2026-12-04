"""The words for a code the core gives, in a language the core has words for.

The core never returns prose: a problem is a code and its parameters, and the words for each
code are in the core's message files, in ICU MessageFormat. This reads the part of that form
the files use: a parameter by its name, ``select`` on a parameter's value, and ``plural`` with
``one`` and ``other`` and ``#`` for the count. A code the file does not have is given as the
code itself with its parameters, so nothing a result says is lost.
"""

import json
from collections.abc import Mapping
from functools import cache
from typing import Any

from riffle.common.errors import Unreadable
from riffle.common.files import MESSAGES

ENGLISH = "en"


@cache
def _words(language: str) -> dict[str, str]:
    path = MESSAGES / f"{language}.json"
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as e:
        raise Unreadable(path, str(e)) from e


def _close(pattern: str, start: int) -> int:
    """Return where the brace that opens at ``start`` is closed."""
    depth = 0
    for at in range(start, len(pattern)):
        if pattern[at] == "{":
            depth += 1
        elif pattern[at] == "}":
            depth -= 1
            if depth == 0:
                return at
    raise ValueError(f"an unclosed brace in {pattern!r}")


def _cases(body: str) -> dict[str, str]:
    """Return a select's or a plural's cases, each key with the pattern in its braces."""
    cases, at = {}, 0
    while (opened := body.find("{", at)) >= 0:
        closed = _close(body, opened)
        cases[body[at:opened].strip()] = body[opened + 1 : closed]
        at = closed + 1
    return cases


def _fill(pattern: str, params: Mapping[str, Any], count: Any = None) -> str:
    out, at = [], 0
    while (opened := pattern.find("{", at)) >= 0:
        out.append(pattern[at:opened])
        closed = _close(pattern, opened)
        name, _comma, rest = pattern[opened + 1 : closed].partition(",")
        name, value = name.strip(), params.get(name.strip(), "")
        kind, _comma, body = rest.partition(",")
        if kind.strip() == "select":
            cases = _cases(body)
            out.append(_fill(cases.get(str(value), cases.get("other", "")), params))
        elif kind.strip() == "plural":
            cases = _cases(body)
            chosen = cases.get(f"={value}") or cases.get("one" if value == 1 else "other", "")
            out.append(_fill(chosen, params, value))
        else:
            out.append(str(value))
        at = closed + 1
    out.append(pattern[at:])
    held = "".join(out)
    return held if count is None else held.replace("#", str(count))


def text(code: str, params: Mapping[str, Any], language: str = ENGLISH) -> str:
    """Return the words for a code and its parameters.

    Raises:
        Unreadable: The language's message file cannot be read.
    """
    pattern = _words(language).get(code)
    if pattern is None:
        named = ", ".join(f"{key}={value}" for key, value in sorted(params.items()))
        return f"{code} ({named})" if named else code
    return _fill(pattern, params)
