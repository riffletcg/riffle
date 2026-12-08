"""Settings from $XDG_CONFIG_HOME/riffle/config.toml, with sensible defaults.

    vault = "~/notes"
    notes = "games/tcg"
    database_url = "postgresql+psycopg://tcg@localhost:5432/tcg"
    card_notes = true
    card_images = "cache"
    hidden_folder = ".data"

The vault is the Obsidian vault itself; notes is the folder in it that holds a
folder per game (mtg/, one-piece/, fab/, …), relative to the vault. Riffle reads
decks from mtg/ only for now, and a notes folder without one syncs no decks. A
config that names no notes folder was written when vault named the folder
holding tcg/, and is read that way. No vault is set until the config names one
(riffle init asks): a command that reads the vault then says what to add, and the
sync keeps the day's data but writes no notes.

card_notes puts a note behind every card link, so hovering one shows the card;
card_images is "cache" to keep each picture in the vault (about 100 KB a card), "link"
to show Scryfall's, or "off" for none. A value that can't be read is named at the next
sync, and the default is used.

hidden_folder is the folder in mtg/ whose decks stay out of Obsidian's view: a deck
whose note is in it has its data note and version log there too, in its own _generated/
and _log/, and links in it get no card notes. Obsidian never indexes a folder whose name
starts with a dot, so a name without one isn't used.

The database URL never holds a password: libpq reads it from ~/.pgpass.

backup_log names a backup job's log, for riffle status to say when the store was last
backed up: a line a step, "2026-10-22T08:31:34Z backup ok" (a UTC time, the step, ok or
failed), and a file "backup.failed" beside it while a run is failing. Without it, Time
Machine is asked.

skip lists the sources this machine no longer fetches, by the names riffle watch takes
and mtgo for the trickle: skip = ["manapool", "mtgo"]. A job for one of them asks
nothing and says so in its log; taking the name off the list starts it again.

exchanges names a folder to keep every exchange with a source in, as served
(riffle.exchanges): exchanges = "~/riffle-exchanges". Without it none is kept.

notify is a command that says a scheduled job failed, a word an item: notify =
["notify-send", "riffle"]. It's run with one more word, what failed, the first time a
job fails, and not again until that job has run clean (riffle.ops.schedule.jobs.ended).
The timer jobs' own settings, under [jobs], are riffle.jobs.settings'.

What you own comes from the ManaBox export alone: scan a precon into ManaBox
to count it.

The data itself is not configured here. Every command, the older ones and the timer jobs
alike, keeps it in one data directory: $RIFFLE_DATA, else $XDG_DATA_HOME/riffle, else
~/.local/share/riffle (riffle.common.files.data_dir, which data_dir here is).
"""

import json
import os
import re
import tomllib
from collections.abc import Callable, Mapping
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from riffle.common.errors import RiffleError, Unreadable
from riffle.common.files import data_dir, read_toml

__all__ = [
    "CARD_IMAGES",
    "DEFAULT_CONFIG",
    "DEFAULT_DATABASE_URL",
    "HIDDEN_FOLDER",
    "OBSOLETE_KEYS",
    "BadConfig",
    "Config",
    "config_home",
    "config_path",
    "data_dir",
    "load",
    "no_vault",
    "section",
    "set_vault",
    "tilde",
    "write_default",
]

OBSOLETE_KEYS = {
    "precons": "sealed precons are no longer counted; scan them into ManaBox and "
    "delete this line",
}


class BadConfig(RiffleError, ValueError):
    """The configuration file can't be read, or a table in it isn't a table.

    It is a ``ValueError`` too, as the parser's own error is, so code that reads the
    configuration where a bad one is no reason to stop goes on as before.
    """


def _xdg(var: str, default: str) -> Path:
    return Path(os.environ.get(var) or Path.home() / default)


def config_home() -> Path:
    """Return where programs keep their settings: $XDG_CONFIG_HOME, else ~/.config."""
    return _xdg("XDG_CONFIG_HOME", ".config")


def config_path() -> Path:
    """Return the configuration file's path."""
    return config_home() / "riffle" / "config.toml"


DEFAULT_DATABASE_URL = "postgresql+psycopg://tcg@localhost:5432/tcg"
NOTES = "games/tcg"
# Kept in the vault, linked from Scryfall, or none.
CARD_IMAGES = ("cache", "link", "off")
# In mtg/; Obsidian indexes no folder whose name starts with a dot.
HIDDEN_FOLDER = ".data"
# The vault key, bare or quoted.
_VAULT_KEY = re.compile(r"""\s*(?:vault|"vault"|'vault')\s*=""")
# A table's header: keys after it aren't the config's own.
_TABLE = re.compile(r"\s*\[")

DEFAULT_CONFIG = f"""\
# riffle configuration
# your Obsidian vault, e.g. "~/notes"; riffle init --vault sets it
vault = ""
# the folder in the vault that holds a folder per game (mtg/, one-piece/, …);
# Riffle reads decks from mtg/ only for now
notes = "{NOTES}"
# Postgres; the password comes from ~/.pgpass, never from this file
database_url = "{DEFAULT_DATABASE_URL}"
# a note behind every card link, so hovering a card shows it (mtg/_generated/cards/)
card_notes = true
# its pictures: "cache" keeps each in the vault, "link" shows Scryfall's, "off" none
card_images = "cache"
# the folder in mtg/ whose decks keep their data notes and logs inside it, out of
# Obsidian's view: Obsidian indexes no folder whose name starts with a dot
hidden_folder = "{HIDDEN_FOLDER}"
"""


@dataclass
class Config:
    """The settings one run reads."""

    # None until the config names one.
    vault: Path | None
    # The folder holding a folder per game, resolved against the vault.
    notes: Path | None
    database_url: str = DEFAULT_DATABASE_URL
    # Each obsolete key the config holds, and why it's ignored.
    obsolete: dict[str, str] | None = None
    # What a config without a notes line is read as, and the change it needs.
    old_notes: str | None = None
    card_notes: bool = True
    card_images: str = "cache"
    hidden_folder: str = HIDDEN_FOLDER
    # Each setting that can't be read, and what's used in its place.
    unread: list[str] = field(default_factory=list)
    # A backup job's log, for riffle status.
    backup_log: Path | None = None
    # The sources not fetched here.
    skip: tuple[str, ...] = ()
    # Where every exchange with a source is kept.
    exchanges: Path | None = None
    # The command that says a scheduled job failed.
    notify: tuple[str, ...] = ()

    @property
    def mtg_dir(self) -> Path | None:
        """Return the Magic deck notes' folder, when there is a notes folder."""
        return self.notes / "mtg" if self.notes else None

    @property
    def collection_csv(self) -> Path:
        """Return the collection: the ManaBox export in use."""
        return data_dir() / "collection.csv"

    @property
    def manabox_exports(self) -> Path:
        """Return every ManaBox export Riffle has seen, each kept as the file it was."""
        return data_dir() / "manabox"

    @property
    def arena_list(self) -> Path:
        """Return the Arena collection last read in."""
        return data_dir() / "arena-collection.txt"

    @property
    def downloads(self) -> Path:
        """Return the folder new exports land in."""
        return Path.home() / "Downloads"


def tilde(path: Path) -> str:
    """Return a path as a person writes it: under home, from ~."""
    home = Path.home()
    return (
        f"~/{path.relative_to(home).as_posix()}"
        if path.is_relative_to(home)
        else path.as_posix()
    )


def _old_notes(vault: Path) -> str:
    """Return the change that keeps an old config's notes folder, vault/tcg.

    The change also makes vault name the vault itself.
    """
    root = next(
        (d for d in (vault, *vault.parents) if (d / ".obsidian").is_dir()), vault
    )
    notes = f'add notes = "{(vault / "tcg").relative_to(root).as_posix()}"'
    return notes if root == vault else f'set vault = "{tilde(root)}" and {notes}'


def no_vault() -> str:
    """Return what a command that reads the vault says when the config names none."""
    return (
        f'no vault set: set vault = "~/your-vault" in {tilde(config_path())}, or run '
        "riffle init"
    )


def _read() -> dict[str, Any]:
    """Return the configuration file's tables; the default's when there is no file.

    Raises:
        BadConfig: The file exists and can't be read as TOML, which names the line.
    """
    path = config_path()
    try:
        read = read_toml(path)
    except Unreadable as e:
        raise BadConfig(f"{tilde(path)} {e.why}") from e
    return tomllib.loads(DEFAULT_CONFIG) if read is None else read


def section(name: str) -> dict[str, Any]:
    """Return one table of the configuration file; empty when it has none.

    Raises:
        BadConfig: The file can't be read, or the name holds something other than a
            table.
    """
    held = _read().get(name, {})
    if not isinstance(held, dict):
        raise BadConfig(f"{name} in {tilde(config_path())} is {held!r}, not a table")
    return held


def _words(value: object) -> list[str] | None:
    """Return a setting that lists words, where one may stand alone; else None."""
    if isinstance(value, str):
        return [value]
    if isinstance(value, list) and all(isinstance(word, str) for word in value):
        return value
    return None


def _text(value: object) -> str | None:
    return value if isinstance(value, str) else None


def _setting[T](
    raw: Mapping[str, object],
    key: str,
    default: T,
    read: Callable[[object], T | None],
    wrong: str,
    unread: list[str],
) -> T:
    """Return a setting as read, or its default with a line in unread.

    The line reads "<key> in <file> is <value>, <wrong>".
    """
    if key not in raw:
        return default
    value = read(raw[key])
    if value is None:
        unread.append(f"{key} in {tilde(config_path())} is {raw[key]!r}, {wrong}")
        return default
    return value


def _vault(named: str, unread: list[str]) -> Path | None:
    """Return the vault a config names, expanded; None for none or no home directory."""
    try:
        return Path(named).expanduser() if named.strip() else None
    except RuntimeError:
        # ~name for someone with no home here
        unread.append(
            f"vault in {tilde(config_path())} is {named!r}, a home no one has here; no "
            "vault is used"
        )
        return None


def _hidden(raw: Mapping[str, object], unread: list[str]) -> str:
    """Return the hidden folder's name: one starting with a dot, and only a name."""
    hidden = raw.get("hidden_folder", HIDDEN_FOLDER)
    where, used = tilde(config_path()), f'"{HIDDEN_FOLDER}" is used'
    if not isinstance(hidden, str) or hidden in ("", ".", "..") or "/" in hidden:
        shown = f'"{hidden}"' if isinstance(hidden, str) else repr(hidden)
        unread.append(
            f"hidden_folder in {where} is {shown}, not a folder's name; {used}"
        )
        return HIDDEN_FOLDER
    if not hidden.startswith("."):
        unread.append(
            f'hidden_folder in {where} is "{hidden}", which doesn\'t start with a dot, '
            f"so Obsidian would index it; {used}"
        )
        return HIDDEN_FOLDER
    return hidden


def load() -> Config:
    """Read the configuration.

    A setting that can't be read is named in ``unread``, and its default is used.

    Raises:
        BadConfig: The file exists and can't be read as TOML.
    """
    raw = _read()
    unread: list[str] = []
    vault = _vault(
        _setting(raw, "vault", "", _text, "not a folder; no vault is used", unread),
        unread,
    )
    # Written when vault named the folder holding tcg/.
    old = "notes" not in raw
    notes_named = _setting(
        raw, "notes", NOTES, _text, f'not a folder; "{NOTES}" is used', unread
    )
    notes = (
        vault / ("tcg" if old else Path(notes_named).expanduser()) if vault else None
    )
    card_notes = _setting(
        raw,
        "card_notes",
        True,
        lambda value: value if isinstance(value, bool) else None,
        "not true or false; true is used",
        unread,
    )
    choices = ", ".join(f'"{each}"' for each in CARD_IMAGES)
    images = _setting(
        raw,
        "card_images",
        "cache",
        lambda value: value if value in CARD_IMAGES else None,
        f'not one of {choices}; "cache" is used',
        unread,
    )
    backup = _setting(raw, "backup_log", "", _text, "not a path; none is used", unread)
    skip: list[str] = _setting(
        raw, "skip", [], _words, "not a list of sources; none is skipped", unread
    )
    exchanges = _setting(
        raw, "exchanges", "", _text, "not a folder; none is kept", unread
    )
    notify: list[str] = _setting(
        raw, "notify", [], _words, "not a command's words; none is run", unread
    )
    hidden = _hidden(raw, unread)
    return Config(
        vault=vault,
        notes=notes,
        database_url=raw.get("database_url", DEFAULT_DATABASE_URL),
        obsolete={k: why for k, why in OBSOLETE_KEYS.items() if k in raw} or None,
        old_notes=f"{tilde(config_path())} names no notes folder, so it's "
        f"{tilde(notes)}: {_old_notes(vault)}"
        if old and vault and notes
        else None,
        card_notes=card_notes,
        card_images=images,
        hidden_folder=hidden,
        unread=unread,
        backup_log=Path(backup).expanduser() if backup else None,
        skip=tuple(skip),
        exchanges=Path(exchanges).expanduser() if exchanges else None,
        notify=tuple(notify),
    )


def write_default() -> Path:
    """Write the default configuration where none is, and return its path."""
    path = config_path()
    if not path.exists():
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(DEFAULT_CONFIG, encoding="utf-8")
    return path


def set_vault(folder: Path) -> None:
    """Name a folder as the vault, by ~ when it's under home.

    The config's own vault line, the one before any table, is rewritten, or one added at
    the top, and every other line is left as it was.

    Raises:
        ValueError: The config wouldn't then read back with that vault; it is left
            alone.
    """
    path = config_path()
    # JSON's escapes are TOML's.
    named = json.dumps(tilde(folder), ensure_ascii=False)
    # Each line keeps its own ending, \r\n or \n.
    with path.open(encoding="utf-8", newline="") as f:
        lines = f.read().splitlines(keepends=True)
    top = next((n for n, line in enumerate(lines) if _TABLE.match(line)), len(lines))
    at = next((n for n in range(top) if _VAULT_KEY.match(lines[n])), None)
    near = lines[at if at is not None else 0] if lines else "\n"
    # The replaced line's ending, or the first line's.
    ending = near[len(near.rstrip("\r\n")) :] or "\n"
    line = f"vault = {named}{ending}"
    if at is None:
        lines.insert(0, line)
    else:
        lines[at] = line
    text = "".join(lines)
    try:
        read = tomllib.loads(text).get("vault")
    except tomllib.TOMLDecodeError:
        read = None
    if read != tilde(folder):
        raise ValueError(
            f"{tilde(path)} can't take a vault line as it is: set vault = {named} in "
            "it by hand"
        )
    with path.open("w", encoding="utf-8", newline="") as f:
        f.write(text)
