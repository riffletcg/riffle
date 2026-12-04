"""Players as keyed pseudonyms: the same player gets the same id in every build, and no name.

A player's id is the HMAC-SHA-256 of the source and the handle, the handle normalised as the
core normalises it, under a key that is a secret: the owner keeps it, and the build reads it
from the environment. Without the key nobody can turn a handle into its id, so a released
id says nothing about who played. The id is written as UUID text, from the first sixteen
bytes of the digest, like every other id. A build without the key gives no player an id.
"""

import hmac
import os
import uuid
from hashlib import sha256

KEY = "RIFFLE_PSEUDONYM_KEY"
"""The environment variable that holds the key, as text."""


def key() -> bytes | None:
    """Return the key pseudonyms are made under; None where the environment does not hold one."""
    held = os.environ.get(KEY, "")
    return held.encode() if held else None


def pseudonym(source: str, handle: str, secret: bytes) -> str:
    """Return the id of a player a source knows by a handle, already normalised."""
    digest = hmac.new(secret, f"{source}:{handle}".encode(), sha256).digest()
    return str(uuid.UUID(bytes=digest[:16]))
