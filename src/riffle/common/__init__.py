"""What every package shares.

The clock, files, the data directory, locks, hashing, the progress tracker, errors,
telemetry, and the version that runs. This package imports nothing else of Riffle, and
beyond the standard library only the OpenTelemetry API, so any package may import it.
"""

from riffle.common.files import atomic_write
from riffle.common.hashing import sha256
from riffle.common.installed import version
from riffle.common.locks import lock
from riffle.common.times import now
from riffle.common.tracker import Tracker

__all__ = ["Tracker", "atomic_write", "lock", "now", "sha256", "version"]
