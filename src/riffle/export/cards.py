"""A note behind every card link, so hovering a card in any list shows it.

In the notes folder (config's notes):

    mtg/_generated/cards/<safe name>.md
        one for each card a note links: its picture, links to its pages, its text,
        price, legality, and copies owned
    mtg/_generated/cards/img/<id>.jpg
        its pictures, kept with card_images = "cache"

A card's note is named by its safe name (riffle.common.links), so a link in that form
resolves with no change to any list, and the lists that run a card are its note's
backlinks. Obsidian's page preview shows a note when its link is hovered. Each note is
written whole, only when it changed; a card no note links any more loses its note, and a
picture no note shows is removed.

Pictures come from Scryfall's image server, whose terms let software link to them and
keep copies, shown whole: nothing cropped, distorted or watermarked. A note never shows
a foil.
"""

import json
import shutil
import threading
from collections import Counter, defaultdict
from collections.abc import Callable, Iterable
from concurrent.futures import ThreadPoolExecutor
from contextlib import suppress
from dataclasses import dataclass, field
from pathlib import Path
from urllib.parse import quote, quote_plus

from riffle import net
from riffle.common import markdown
from riffle.common.links import key, link, safe_name, targets
from riffle.export.obsidian import write_whole
from riffle.models import CardRules, CardView, Face, Holding, Prices
from riffle.store import Catalog

# The folder in _generated/, and the pictures' folder in it.
FOLDER = "cards"
IMAGES = "img"
# Pictures fetched at once.
WORKERS = 4
# Failed fetches before the rest wait for the next sync: the server or network is down.
GIVE_UP = 5

# Fetch a URL to a destination; the bytes written, or None if it isn't there.
Fetch = Callable[[str, Path], int | None]
# Told the pictures fetched so far, and the pictures to fetch.
Progress = Callable[[int, int | None], None]

STATUSES = (
    ("legal", "Legal in"),
    ("restricted", "Restricted in"),
    ("banned", "Banned in"),
    ("not_legal", "Not legal in"),
)


@dataclass
class Links:
    """What the notes' card links come to."""

    cards: dict[str, str] = field(default_factory=dict)
    """Each card_id's note name, its safe name."""
    misses: dict[str, tuple[str, int]] = field(default_factory=dict)
    """Each target that misses, with the link that resolves and the notes linking it."""
    taken: dict[str, Path] = field(default_factory=dict)
    """Each card's safe name that another note already has, with that note."""
    clashes: dict[str, str] = field(default_factory=dict)
    """Each card, with the card its note's name names."""


@dataclass
class Result:
    """What writing the card notes did."""

    cards: int = 0
    written: int = 0
    removed: int = 0
    misses: dict[str, tuple[str, int]] = field(default_factory=dict)
    taken: dict[str, Path] = field(default_factory=dict)
    clashes: dict[str, str] = field(default_factory=dict)
    fetched: int = 0
    unfetched: int = 0
    """Pictures still linked from Scryfall, to fetch at the next sync."""
    why: str = ""
    """The last fetch's failure, when one failed."""


def gather(notes: Iterable[Path]) -> Counter[str]:
    """Count each link target in these notes by the notes that link it.

    A note that can't be read is passed over: the sync reports it.
    """
    found: Counter[str] = Counter()
    for p in notes:
        with suppress(OSError, UnicodeDecodeError):
            found.update(set(targets(p.read_text(encoding="utf-8"))))
    return found


def sort(
    found: Counter[str],
    catalog: Catalog,
    names: dict[str, Path],
    own: Iterable[str] = (),
) -> Links:
    """Sort the cards these targets link, each under the note it gets.

    A link whose target is a note's name opens that note, and isn't a card's. Otherwise
    it names a card when its target resolves in the catalog. One whose target isn't the
    card's note name (a full name with a slash in it, say) can't open that note: it's a
    miss, with the link that would. A card whose name another note has gets no note: a
    link would open that one. Nor does a card whose note's name is another card's (Bind
    // Liberate's is Bind): a note belongs to the card its name resolves to. Riffle's
    own links (own: its tables and version logs) get notes the same way and are never
    reported: a version log is never edited, and the tables are rewritten each sync.
    """
    out = Links()
    # The notes linking each target: none, for Riffle's alone.
    every = dict.fromkeys(own, 0) | dict(found)
    for target, n in sorted(every.items()):
        card_id = None if key(target) in names else catalog.resolve(target)
        if card_id is not None:
            name = catalog.name(card_id)
            safe = safe_name(name)
            owner = catalog.resolve(safe)
            if owner != card_id:
                if n:
                    out.clashes[name] = catalog.name(owner) if owner else safe
            elif key(safe) in names:
                if n:
                    out.taken[safe] = names[key(safe)]
            else:
                out.cards[card_id] = safe
                if n and key(target) != key(safe):
                    out.misses[target] = (link(name), n)
    return out


def scryfall_url(name: str, view: CardView | None) -> str:
    """Return the card's Scryfall page: the printing pictured, else a name search."""
    if view and view.set_code:
        return f"https://scryfall.com/card/{quote(view.set_code)}/{quote(view.collector_number)}"
    return f"https://scryfall.com/search?q={quote_plus(f'!"{name}"')}"


def pages(name: str, view: CardView | None) -> str:
    """Return links to the card's Scryfall, EDHREC, and (if any) Gatherer pages."""
    out = [
        f"[Scryfall]({scryfall_url(name, view)})",
        f"[EDHREC](https://edhrec.com/route/?cc={quote_plus(name)})",
    ]
    if view and view.multiverse_id:
        gatherer = f"https://gatherer.wizards.com/Pages/Card/Details.aspx?multiverseid={view.multiverse_id}"
        out.append(f"[Gatherer]({gatherer})")
    return " · ".join(out)


def face_lines(face: Face) -> list[str]:
    """Return a face's name and cost, type and stats, then its text a line at a time."""
    head = face.name + (f" {face.mana_cost}" if face.mana_cost else "")
    kind = " · ".join(x for x in (face.type_line, face.stats) if x)
    return [x for x in (head, kind, *face.text.splitlines()) if x]


def price_line(prices: Prices | None, day: str | None, old: str | None = None) -> str:
    """Return the card's price on the Scryfall day the catalog holds.

    It is written by riffle.common.markdown.price_line.
    """
    if day is None:
        return ""
    whose = "Scryfall's, at the cheapest printing that can be played"
    return markdown.price_line(
        day, prices.usd if prices else None, prices.tix if prices else None, whose, old
    )


def legality(rules: CardRules | None, formats: Iterable[str]) -> str:
    """Return the card's standing in each Scryfall format the vault has lists in."""
    by: dict[str, list[str]] = defaultdict(list)
    for fmt in sorted(formats):
        if rules and fmt in rules.legalities:
            by[rules.legalities[fmt]].append(fmt)
    return " ".join(
        f"{words} {', '.join(by[status])}." for status, words in STATUSES if by[status]
    )


def owned(holdings: list[Holding]) -> str:
    """Return the copies the collection has, by printing."""
    if not holdings:
        return "Not owned."
    places: Counter[str] = Counter()
    for h in holdings:
        place = " ".join(
            x for x in ((h.set_code or "").upper(), h.collector_number or "") if x
        )
        places[(place or "printing unknown") + (" foil" if h.foil else "")] += (
            h.quantity
        )
    each = ", ".join(f"{n} {place}" for place, n in sorted(places.items()))
    return f"Owned: {sum(places.values())} ({each})."


def note(
    name: str,
    safe: str,
    view: CardView | None,
    pictures: list[tuple[str, str]],
    facts: list[str],
) -> str:
    """Return a card's note: its pictures, its pages, each face, then the facts.

    The facts are its price, legality, and copies owned. The full name is an alias when
    the note's name isn't it.
    """
    out = ["---", "type: card", "game: mtg"]
    if name != safe:
        out.append(f"aliases: [{json.dumps(name, ensure_ascii=False)}]")
    out += ["---", ""]
    if pictures:
        out += [f"![{face}]({src})" for face, src in pictures] + [""]
    out += [pages(name, view), ""]
    for face in view.faces if view else ():
        head = f"**{face.name}**" + (f" {face.mana_cost}" if face.mana_cost else "")
        out += ["  \n".join([head, *face_lines(face)[1:]]), ""]
    for fact in facts:
        if fact:
            out += [fact, ""]
    out.append("> [!warning] Generated by `riffle sync` — edits here are overwritten")
    return "\n".join(out) + "\n"


def picture_files(view: CardView | None) -> list[tuple[str, str, str]]:
    """Return (face, Scryfall URL, kept file) for each picture of the pictured printing.

    The URL's query, a cache-buster that changes when Scryfall rescans, is left off.
    """
    if view is None:
        return []
    return [
        (
            face,
            url.split("?")[0],
            f"{view.scryfall_id}{'' if i == 0 else f'-{i + 1}'}.jpg",
        )
        for i, (face, url) in enumerate(view.images)
    ]


def fetch_pictures(
    wanted: dict[Path, str], fetch: Fetch, progress: Progress | None = None
) -> tuple[int, str]:
    """Fetch each picture to its file, a few at a time.

    After GIVE_UP failures the rest wait for the next sync.

    Returns:
        The pictures fetched, and the last failure's why.
    """
    lock = threading.Lock()
    fetched, failed, why = 0, 0, ""

    def one(dest: Path, url: str) -> None:
        nonlocal fetched, failed, why
        if failed >= GIVE_UP:
            return
        try:
            got = fetch(url, dest) is not None
            reason = "" if got else f"{url} isn't there"
        except (net.FetchError, OSError) as e:
            got, reason = False, str(e)
        with lock:
            fetched += got
            if not got:
                failed, why = failed + 1, reason
            if progress:
                progress(fetched, len(wanted))

    with ThreadPoolExecutor(WORKERS) as pool:
        list(pool.map(lambda item: one(*item), wanted.items()))
    return fetched, why


def _keep_pictures(
    img: Path,
    files: dict[str, list[tuple[str, str, str]]],
    res: Result,
    fetch: Fetch | None,
    progress: Progress | None,
) -> None:
    """Fetch each picture not kept yet into img, and remove those no note shows."""
    kept = {name for shown in files.values() for _, _, name in shown}
    wanted = {
        img / name: url
        for shown in files.values()
        for _, url, name in shown
        if not (img / name).exists()
    }
    if wanted and fetch:
        res.fetched, res.why = fetch_pictures(wanted, fetch, progress)
    res.unfetched = sum(not dest.exists() for dest in wanted)
    if img.is_dir():
        for p in img.iterdir():
            if p.name not in kept:
                p.unlink()


def write(
    gen_dir: Path,
    links: Links,
    catalog: Catalog,
    holdings: list[Holding],
    formats: Iterable[str],
    pictures: str = "cache",
    fetch: Fetch | None = None,
    progress: Progress | None = None,
) -> Result:
    """Write changed notes of linked cards into gen_dir/cards/, and remove the rest.

    With pictures = "cache", fetch each picture not kept yet (none when fetch is None,
    as offline) and link the copy; one not fetched yet is linked from Scryfall.
    """
    folder = gen_dir / FOLDER
    img = folder / IMAGES
    ids = list(links.cards)
    views, rules, prices = (
        catalog.card_views(ids),
        catalog.rules(ids),
        catalog.prices(ids),
    )
    day = catalog.prices_day()
    formats = sorted(set(formats))
    copies: dict[str, list[Holding]] = defaultdict(list)
    for h in holdings:
        if h.card_id:
            copies[h.card_id].append(h)
    res = Result(
        cards=len(ids), misses=links.misses, taken=links.taken, clashes=links.clashes
    )

    files = (
        {cid: picture_files(views.get(cid)) for cid in ids} if pictures != "off" else {}
    )
    if pictures == "cache":
        _keep_pictures(img, files, res, fetch, progress)
    elif img.is_dir():
        # Pictures are no longer kept.
        shutil.rmtree(img)

    existing = {key(p.name): p for p in folder.glob("*.md")} if folder.is_dir() else {}
    keep = set()
    for cid, safe in links.cards.items():
        path = folder / f"{safe}.md"
        was = existing.get(key(path.name))
        old = was.read_text(encoding="utf-8") if was else None
        shown = [
            (
                face,
                f"{IMAGES}/{name}"
                if pictures == "cache" and (img / name).exists()
                else url,
            )
            for face, url, name in files.get(cid, [])
        ]
        facts = [
            price_line(prices.get(cid), day.isoformat() if day else None, old),
            legality(rules.get(cid), formats),
            owned(copies.get(cid, [])),
        ]
        text = note(catalog.name(cid), safe, views.get(cid), shown, facts)
        if was and was.name != path.name:
            # The same name in another case or Unicode form: take its name.
            was.unlink()
        res.written += write_whole(path, text)
        keep.add(key(path.name))
    for named, p in existing.items():
        if named not in keep:
            p.unlink()
            res.removed += 1
    return res


def remove(gen_dir: Path) -> int:
    """Remove the folder, with card notes off, and say how many notes were in it."""
    folder = gen_dir / FOLDER
    if not folder.is_dir():
        return 0
    n = sum(1 for _ in folder.glob("*.md"))
    shutil.rmtree(folder)
    return n
