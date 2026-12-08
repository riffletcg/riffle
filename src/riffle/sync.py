"""The work behind `riffle sync`, free of the CLI and the database so it's testable."""

from collections import Counter
from dataclasses import dataclass, field
from functools import cached_property
from pathlib import Path
from typing import Any

from riffle import vault
from riffle.analysis import ownership, pricing
from riffle.analysis.resolve import counts, resolve_deck, resolve_holdings
from riffle.config import HIDDEN_FOLDER
from riffle.export import cards, formats, obsidian
from riffle.ingest.local import arena, manabox, precons
from riffle.models import Deck, Holding
from riffle.progress import failure
from riffle.store import Catalog


@dataclass
class Inventory:
    """The cards a collection holds, resolved against the catalog."""

    holdings: list[Holding]
    unresolved: list[str] = field(default_factory=list)
    corrected: precons.Corrected | None = None
    """The precon boxes' corrections; None when no precon box is registered."""

    @cached_property
    def owned(self) -> Counter[str]:
        """Return the copies owned per card_id.

        Computed once: holdings are resolved before an Inventory is built and never
        change after.
        """
        return counts(self.holdings)


def inventory(
    collection_csv: Path, catalog: Catalog, boxes: precons.Boxes | None = None
) -> Inventory:
    """Read the collection as the export records it.

    Each copy whose printing was misread from a precon box's is read as that printing
    (riffle.ingest.local.precons).

    Raises:
        manabox.NotExport: The file isn't an export.
    """
    holdings = manabox.load(collection_csv) if collection_csv.exists() else []
    unresolved = resolve_holdings(holdings, catalog)
    if not (boxes and boxes.boxes):
        return Inventory(holdings, unresolved)
    corrected = precons.correct(holdings, boxes, catalog)
    return Inventory(corrected.holdings, unresolved, corrected)


def arena_inventory(arena_list: Path, catalog: Catalog) -> Inventory:
    """Read the Arena collection list; an empty inventory when there is none."""
    holdings = arena.load(arena_list) if arena_list.exists() else []
    return Inventory(holdings, resolve_holdings(holdings, catalog))


@dataclass
class DeckReport:
    """A deck's ownership rows, its price, and its cards the catalog couldn't match."""

    deck: Deck
    rows: list[ownership.Row]
    price: pricing.DeckPrice
    unresolved: list[str]


def analyse(deck: Deck, inv: Inventory, catalog: Catalog) -> DeckReport:
    """Resolve a deck and report what of it is owned and what it costs."""
    missing = resolve_deck(deck, catalog)
    rows = ownership.diff(deck, inv.owned, catalog)
    return DeckReport(deck, rows, pricing.price(rows, catalog), missing)


@dataclass
class CardNotes:
    """How the sync writes the card notes (export/cards.py)."""

    vault: Path
    """The whole vault: a card name another note has gets no card note."""
    notes: Path
    """The folder whose links get card notes."""
    pictures: str = "cache"
    """The card_images setting."""
    fetch: cards.Fetch | None = None
    """How pictures are fetched; None fetches none, as offline."""
    progress: cards.Progress | None = None


@dataclass
class SyncResult:
    """What a sync wrote, moved, and removed, and what failed, for the CLI to report."""

    decks: list[str] = field(default_factory=list)
    changed_notes: int = 0
    versions: list[str] = field(default_factory=list)
    moved: list[str] = field(default_factory=list)
    """The version logs brought from the other _log/."""
    removed: list[str] = field(default_factory=list)
    warnings: list[str] = field(default_factory=list)
    failed: list[tuple[str, str]] = field(default_factory=list)
    """Each step that failed and why, for the CLI to report."""
    card_notes: cards.Result | None = None
    """None when card notes are off."""
    cards_removed: int = 0
    """With card notes off, the notes removed."""


def _homes(mtg_dir: Path, hidden: str, note: Path) -> tuple[Path, Path]:
    """Return where a deck's data note and log go, and the other place.

    That is mtg/<hidden>/ for a note in it, out of Obsidian's view, else mtg/.
    """
    inside = mtg_dir / hidden
    return (inside, mtg_dir) if note.is_relative_to(inside) else (mtg_dir, inside)


def run(
    mtg_dir: Path,
    inv: Inventory,
    catalog: Catalog,
    today: str | None = None,
    card_notes: CardNotes | None = None,
    hidden: str = HIDDEN_FOLDER,
) -> SyncResult:
    """Rebuild generated notes, writing those that changed, and append the version logs.

    The logs are dated today in UTC. A deck whose note is in mtg/<hidden>/ has both
    there, in its own _generated/ and _log/, out of Obsidian's view. The state the logs
    diff against is saved once, after the last deck, or when the run is cut off before
    it. Then a note for every card a note links, unless card_notes is None (off), which
    removes them.
    """
    today = today or obsidian.today()
    gen = mtg_dir / "_generated"
    res = SyncResult()
    # What each _generated/ keeps.
    keep = {gen: {"collection-summary.md"}}
    keep.setdefault(mtg_dir / hidden / "_generated", set())
    unreadable: vault.Unreadable = []
    shared, played = _write_decks(
        res, mtg_dir, hidden, inv, catalog, today, keep, unreadable
    )
    res.changed_notes += obsidian.write_summary(
        gen, obsidian.collection_summary(inv.holdings, catalog)
    )
    _prune(res, gen, hidden, keep, unreadable)
    obsidian.close_price_log(mtg_dir / "_log" / "prices.md", today)
    if card_notes is None:
        res.cards_removed = cards.remove(gen)
    else:
        _card_notes(res, mtg_dir, card_notes, catalog, inv, played)
    _vault_warnings(res, mtg_dir, hidden, shared, unreadable)
    if inv.unresolved:
        res.warnings.append(
            f"collection: {len(inv.unresolved)} rows unmatched, e.g. "
            f"{inv.unresolved[:3]}"
        )
    return res


def _load_state(res: SyncResult) -> dict[str, Any]:
    """Return the state the version logs diff against.

    A state that can't be read is set aside, the failure is recorded in res, and each
    deck's log starts again from a baseline.
    """
    try:
        return obsidian.load_state()
    except obsidian.Unreadable as e:
        bad = obsidian.set_aside_state()
        why = (
            f"{e}; set aside as {bad.name}, so each deck's log starts again from a "
            "baseline"
        )
        res.failed.append(("version logs", why))
        return {}


def _write_decks(
    res: SyncResult,
    mtg_dir: Path,
    hidden: str,
    inv: Inventory,
    catalog: Catalog,
    today: str,
    keep: dict[Path, set[str]],
    unreadable: vault.Unreadable,
) -> tuple[dict[str, list[Path]], set[str]]:
    """Write each deck's data note and append its version log, into res.

    Each data note written is added to keep, and each note that can't be read to
    unreadable. The state is saved after the last deck, or when a deck stops the run.

    Returns:
        The deck names more than one note has, with those notes, and the formats the
        lists are in.
    """
    pins = formats.owned_printings(inv.holdings)
    played: set[str] = set()
    state = _load_state(res)
    try:
        found = vault.decks(mtg_dir, unreadable)
        paths: dict[str, list[Path]] = {}
        for deck in found:
            paths.setdefault(deck.slug, []).append(Path(deck.meta["path"]))
        # Two notes with one name would take one log back and forth between the folders.
        shared = {slug: ps for slug, ps in paths.items() if len(ps) > 1}
        for deck in found:
            home, away = _homes(mtg_dir, hidden, Path(deck.meta["path"]))
            rep = analyse(deck, inv, catalog)
            res.decks.append(deck.slug)
            imports = {
                "Moxfield import — owned printings pinned": formats.moxfield(
                    deck, catalog, pins
                ),
                "ManaBox import — owned printings pinned": formats.manabox(
                    deck, catalog, pins
                ),
                "MTGO import": formats.mtgo(deck, catalog),
            }
            text = obsidian.deck_data(
                deck, rep.rows, rep.price, rep.unresolved, imports
            )
            res.changed_notes += obsidian.write_deck(home / "_generated", deck, text)
            played.add(deck.format.lower())
            keep[home / "_generated"].add(f"{deck.slug}-data.md")
            if deck.slug not in shared and obsidian.move_log(
                home / "_log", away / "_log", deck.slug
            ):
                res.moved.append(f"{deck.slug}-versions.md")
            if obsidian.append_version(home / "_log", deck, catalog, today, state):
                res.versions.append(deck.slug)
            if rep.unresolved:
                res.warnings.append(
                    f"{deck.slug}: unmatched {', '.join(rep.unresolved)}"
                )
    finally:
        # Save the logs appended so far, even when a deck stopped the run.
        if res.versions:
            obsidian.save_state(state)
    return shared, played


def _prune(
    res: SyncResult,
    gen: Path,
    hidden: str,
    keep: dict[Path, set[str]],
    unreadable: vault.Unreadable,
) -> None:
    """Remove from each _generated/ the data notes no deck wrote, into res.

    The data note of a note that can't be read is kept as it was, in either folder,
    until the note reads again.
    """
    for p, _v in unreadable:
        for names in keep.values():
            names.add(f"{p.stem}-data.md")
    for folder, names in keep.items():
        pruned = obsidian.prune(folder, names)
        res.removed += (
            pruned
            if folder == gen
            else [f"{hidden}/_generated/{name}" for name in pruned]
        )


def _vault_warnings(
    res: SyncResult,
    mtg_dir: Path,
    hidden: str,
    shared: dict[str, list[Path]],
    unreadable: vault.Unreadable,
) -> None:
    """Warn of what in the vault a person must sort out by hand, into res."""
    copies = [
        p.relative_to(mtg_dir.parent).as_posix()
        for p in vault.conflicts(mtg_dir, hidden)
    ]
    if copies:
        res.warnings.append(
            f"sync-conflict copies, not read; merge each by hand: {', '.join(copies)}"
        )
    doubled = vault.doubled_logs(mtg_dir, hidden)
    if doubled:
        res.warnings.append(
            f"version logs in both {mtg_dir.name}/_log/ and "
            f"{mtg_dir.name}/{hidden}/_log/: each deck logs into the one beside its "
            "list, and the other is left as it is; merge each pair by hand: "
            f"{', '.join(doubled)}"
        )
    if shared:
        each = "; ".join(
            f"{slug} "
            f"({', '.join(p.relative_to(mtg_dir.parent).as_posix() for p in ps)})"
            for slug, ps in shared.items()
        )
        res.warnings.append(
            "deck notes sharing a name, whose version logs mix and aren't moved; "
            f"rename one of each: {each}"
        )
    if unreadable:
        whys = {p.relative_to(mtg_dir.parent).as_posix(): why for p, why in unreadable}
        notes = ", ".join(f"{name} ({why})" for name, why in whys.items())
        res.failed.append(("vault notes", f"skipped, can't read {notes}"))


def _card_notes(
    res: SyncResult,
    mtg_dir: Path,
    how: CardNotes,
    catalog: Catalog,
    inv: Inventory,
    played: set[str],
) -> None:
    """Write the card notes into res, after the rest of the vault.

    They follow the tables just written. A folder that can't be written fails this step
    alone.
    """
    gen = mtg_dir / "_generated"
    try:
        found = cards.gather(vault.linking(how.notes))
        own = cards.gather(vault.riffle_notes(mtg_dir))
        links = cards.sort(found, catalog, vault.names(how.vault), own)
        res.card_notes = cards.write(
            gen,
            links,
            catalog,
            inv.holdings,
            played,
            how.pictures,
            how.fetch,
            how.progress,
        )
    except OSError as e:
        res.failed.append(
            ("card notes", f"can't write {gen / cards.FOLDER} ({e.strerror or e})")
        )
        return
    # A bug here fails this step alone: the decks' notes are written.
    except Exception as e:  # noqa: BLE001
        res.failed.append(("card notes", failure(e)))
        return
    c = res.card_notes
    if c.misses:
        n = len(c.misses)
        res.warnings.append(
            f"{n} card link{'s' * (n != 1)} can't open the card's note as written; "
            "riffle check vault lists them"
        )
    if c.taken or c.clashes:
        n = len(c.taken) + len(c.clashes)
        res.warnings.append(
            f"{n} linked card{'s have' if n != 1 else ' has'} no note, its name being "
            "another note's or card's; riffle check vault lists them"
        )
    # Only pictures tried and failed are warned of; an offline sync tries none.
    if c.unfetched and c.why:
        why = f" ({c.why})"
        res.warnings.append(
            f"card pictures: {c.unfetched:,} not fetched yet{why}; "
            "linked from Scryfall until the next sync fetches them"
        )
