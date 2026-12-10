"""Read caches, and replace files so that a crash leaves the old file or the new one.

``replacing`` is ``riffle.common.files.replacing``, the one way a file is replaced: the
block writes a hidden temporary file beside the target, named for this process, which is
synced and renamed over it.
"""

import json
from pathlib import Path
from typing import Any

from riffle.common.files import replacing

__all__ = ["read_json_object", "replacing"]


def read_json_object(path: Path) -> dict[str, Any]:
    """Read a cache's JSON object, or return an empty dictionary when it cannot be read.

    Only for a cache that can be made again. State is read with
    ``riffle.common.files.read_json``, which refuses a damaged file instead of handing
    back an empty one to be saved over it.
    """
    try:
        value = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}
    return value if isinstance(value, dict) else {}
