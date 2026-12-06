"""What the jobs need to be told about one machine: where to check in, and where the copies go.

The settings are the ``[jobs]`` table of the configuration file. Nothing here has a
default that reaches outside the machine: with no settings no check is pinged, no notice
is sent, nothing is uploaded, and no backup has anywhere to go.

    [jobs]
    notify = "https://push.example/a-topic"         where a failure notice is posted
    rclone_config = "~/.config/rclone/rclone.conf"  the file that holds rclone's remotes
    heartbeat_remote = "r2:riffle-heartbeat/heartbeat.json"
    second_capture_remote = "r2:riffle-second-capture"

    [jobs.monitor]                                  each job's own check
    backup = "https://monitor.example/ping/1234"

    [jobs.backup]
    dataset = "tank/data"                           the ZFS dataset the data directory is on
    also = ["~/riffle/curation"]                    more folders for the nightly backup

    [jobs.backup.copies.first]                      one table for each copy off the machine
    repository_file = "~/.config/riffle/first-repository"
    password_file = "~/.config/riffle/first-password"

A value that is a secret can be kept out of the file: ``notify_file`` and ``monitor_file``
name a file that holds the value, and a path may name an environment variable, so a unit
that is handed its secrets in ``$CREDENTIALS_DIRECTORY`` reads only its own.
"""

import os
from collections.abc import Mapping
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from riffle.common.errors import RiffleError


class BadSettings(RiffleError):
    """The jobs' settings hold the wrong kind of value, or lack one a job needs."""


@dataclass(frozen=True)
class Copy:
    """One restic repository off the machine: the file that says where it is, and its password's."""

    name: str
    repository_file: Path
    password_file: Path


@dataclass(frozen=True)
class Settings:
    """One machine's settings for the jobs."""

    monitor: Mapping[str, str] = field(default_factory=dict)
    """Each job's check address on the hosted monitor, by the job's name."""
    monitor_file: Path | None = None
    """A file holding the check address of whichever job is running."""
    notify: str = ""
    rclone_config: Path | None = None
    heartbeat_remote: str = ""
    second_capture_remote: str = ""
    dataset: str = ""
    also: tuple[Path, ...] = ()
    copies: tuple[Copy, ...] = ()

    def check(self, job: str) -> str:
        """Return the address of a job's check; empty when it has none."""
        return self.monitor.get(job) or _held(self.monitor_file)

    def copy(self, name: str) -> Copy:
        """Return the copy of that name.

        Raises:
            BadSettings: The settings name no such copy.
        """
        for copy in self.copies:
            if copy.name == name:
                return copy
        known = ", ".join(copy.name for copy in self.copies) or "none"
        raise BadSettings(f"the settings name no copy called {name!r}; the copies are: {known}")


def _path(text: object) -> Path:
    if not isinstance(text, str) or not text:
        raise BadSettings(f"{text!r} is not a path")
    return Path(os.path.expandvars(text)).expanduser()


def _optional(table: Mapping[str, Any], key: str) -> Path | None:
    return _path(table[key]) if key in table else None


def _held(path: Path | None) -> str:
    """Return what a secret's file holds; empty when there is no such file."""
    if path is None:
        return ""
    try:
        return path.read_text(encoding="utf-8").strip()
    except FileNotFoundError:
        return ""
    except (OSError, UnicodeDecodeError) as e:
        raise BadSettings(f"{path} cannot be read ({e})") from e


def _text(table: Mapping[str, Any], key: str) -> str:
    value = table.get(key, "")
    if not isinstance(value, str):
        raise BadSettings(f"{key} is {value!r}, not text")
    return value


def read(table: Mapping[str, Any] | None) -> Settings:
    """Build the settings from the configuration's ``[jobs]`` table; none of it is required.

    Raises:
        BadSettings: A value is of the wrong kind.
    """
    table = table or {}
    try:
        backup = table.get("backup", {})
        copies = tuple(
            Copy(name, _path(copy.get("repository_file")), _path(copy.get("password_file")))
            for name, copy in backup.get("copies", {}).items()
        )
        monitor = dict(table.get("monitor", {}))
        if not all(isinstance(address, str) for address in monitor.values()):
            raise BadSettings("a job's check in [jobs.monitor] is not an address")
        return Settings(
            monitor=monitor,
            monitor_file=_optional(table, "monitor_file"),
            notify=_text(table, "notify") or _held(_optional(table, "notify_file")),
            rclone_config=_optional(table, "rclone_config"),
            heartbeat_remote=_text(table, "heartbeat_remote"),
            second_capture_remote=_text(table, "second_capture_remote"),
            dataset=_text(backup, "dataset"),
            also=tuple(_path(each) for each in backup.get("also", ())),
            copies=copies,
        )
    except (AttributeError, TypeError) as e:
        raise BadSettings(f"the [jobs] settings are not tables of the shape they should be ({e})") from e
