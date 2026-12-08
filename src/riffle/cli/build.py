"""riffle build: parse captures, build tables, check a build, and read what it made."""

from pathlib import Path
from typing import Annotated

import typer
from sqlalchemy import text

from riffle.cli._common import _catalog
from riffle.cli._contract import FOUND, DataDir, Json, _echo, document, fail, when
from riffle.store import Catalog

SHOWN = 10
CATALOG = "catalog"
Which = Annotated[str, typer.Argument(help="The build, by its id.")]

# Each card today's catalog holds, under the oracle id Scryfall last listed it by.
_CARDS = text("""
    SELECT DISTINCT ON (e.card_id) e.external_id, e.card_id::text
    FROM external_ids AS e
    JOIN cards AS c ON c.game_id = e.game_id AND c.card_id = e.card_id
    WHERE e.game_id = :game AND e.source = :source AND c.retired_at IS NULL
    ORDER BY e.card_id, e.last_seen DESC
""")


def build_parse(json_: Json = False, data_dir: DataDir = None) -> None:
    """Parse every capture a build would read into the rows the models read, once each.

    Exits 1 and names the feed and the paths when a capture's shape fits no version a
    model reads.
    """
    from riffle import build

    parsed = build.parse(root=data_dir)
    notices = build.notices(parsed)
    if json_:
        document(
            {
                "parsed": [
                    {
                        "source": each.capture.source,
                        "feed": each.capture.feed,
                        "stamp": each.capture.stamp,
                        "sha256": each.capture.sha256,
                        "table": each.table,
                        "shape": each.shape,
                    }
                    for each in parsed
                ],
                "notices": notices,
            }
        )
        return
    for each in parsed:
        capture = each.capture
        _echo(
            f"{capture.source} {capture.feed} made {capture.stamp:%Y-%m-%dT%H:%M:%SZ}: "
            f"{each.table}"
        )
    for notice in notices:
        _echo(f"note: {notice}")
    _echo(f"{len(parsed)} captures parsed")


def build_run(
    datasets: Annotated[
        list[str] | None,
        typer.Argument(help="The datasets to build; every dataset when none is given."),
    ] = None,
    until: Annotated[
        str | None,
        typer.Option(
            "--until", help="Leave out captures made on this day or time or later."
        ),
    ] = None,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Build the tables from the store's captures.

    Each dataset that passed is then read from them.

    Exits 3 when a quality gate held a dataset, which is then still read from the build
    before.
    """
    from riffle import build

    before = when(until)
    made = build.build(datasets or None, root=data_dir, until=before)
    if json_:
        document(build.manifest(made.id, root=data_dir))
    else:
        _echo(f"build {made.id}")
        _echo(f"read {len(made.inputs)} captures, wrote {len(made.tables)} tables")
        for notice in made.notices:
            _echo(f"note: {notice}")
        for dataset, judged in sorted(made.quality.items()):
            for finding in judged.findings:
                _echo(
                    f"{finding.level}: {finding.test} found {finding.failures} "
                    f"({finding.gate})"
                )
            read = made.current[dataset]
            state = (
                f"held, still read from {read or 'no build'}"
                if judged.held
                else "current"
            )
            _echo(
                f"{dataset}: {judged.tests} tests, {len(judged.findings)} found "
                f"something, {state}"
            )
    if made.held:
        raise typer.Exit(FOUND)


def build_list(json_: Json = False, data_dir: DataDir = None) -> None:
    """List kept builds, oldest first, and say which datasets are read from each now."""
    from riffle import build

    kept = build.builds(root=data_dir)
    served = build.served(root=data_dir)
    if json_:
        document({"builds": kept, "current": served})
        return
    for each in kept:
        reads = sorted(dataset for dataset, named in served.items() if named == each)
        _echo(f"{each} (current for {', '.join(reads)})" if reads else each)


def _differences(
    content: tuple[str, ...], files: tuple[str, ...], expected: bool
) -> None:
    """Print the tables two builds differ in: by their rows, and by their files."""
    for table in content:
        _echo(f"{table}: the rows differ")
    for table in files:
        _echo(
            f"{table}: the file differs"
            + (", as it may under another engine" if expected else "")
        )


def build_verify(which: Which, json_: Json = False, data_dir: DataDir = None) -> None:
    """Make a kept build again from the captures its manifest lists; compare the two.

    Exits 3 when a table's rows differ, or its file does where nothing that decides a
    file's bytes has changed.
    """
    from riffle import build

    found = build.verify(which, root=data_dir)
    if json_:
        document(found)
    else:
        for note in found.notes:
            _echo(f"note: {note}")
        _differences(found.content, found.bytes, bool(found.notes))
        _echo(
            f"build {found.build}: {len(found.content)} tables differ in their rows, "
            f"{len(found.bytes)} in their bytes"
        )
    if not found.ok:
        raise typer.Exit(FOUND)


def build_step(
    steps: Annotated[
        list[str],
        typer.Argument(
            help="A library of the engine at another version, as duckdb==2.0.0."
        ),
    ],
    venv: Annotated[
        Path,
        typer.Option(
            "--venv", help="Where to make the second environment, outside the checkout."
        ),
    ],
    which: Annotated[
        str | None,
        typer.Option(
            "--build", help="The build to make again; the catalog's current one."
        ),
    ] = None,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Make a kept build again with the engine's libraries at other versions.

    Then compare the two builds.

    Exits 3 when a table's rows differ. A file that differs is said and is no failure:
    the bytes are only the same where the engine is.
    """
    from riffle import build
    from riffle.build import stepping

    wanted = dict(stepping.requirement(each) for each in steps)
    named = which or build.current(CATALOG, root=data_dir)
    if named is None:
        fail("no build is current, so there is nothing to make again")
    found = stepping.step(named, wanted, venv, root=data_dir)
    if json_:
        document(found)
    else:
        for name, version in sorted(found.again_with.items()):
            if found.made_with.get(name) != version:
                _echo(f"{name}: {found.made_with.get(name)} to {version}")
        _differences(found.content, found.bytes, True)
        _echo(
            f"build {found.build}: {len(found.content)} tables differ in their rows, "
            f"{len(found.bytes)} in their bytes"
        )
    if not found.ok:
        raise typer.Exit(FOUND)


def build_manifest(which: Which, json_: Json = False, data_dir: DataDir = None) -> None:
    """Say what a kept build read, what ran it, what it made, and how it was judged.

    With --json, print the manifest itself.
    """
    from riffle import build

    manifest = build.manifest(which, root=data_dir)
    if json_:
        document(manifest)
        return
    code = manifest["code"]
    tag = f" ({code['tag']})" if code.get("tag") else ""
    _echo(f"build {manifest['build_id']}, made {manifest['created']}")
    _echo(
        f"code {code.get('commit') or 'outside a checkout'}{tag}, riffle "
        f"{code.get('version')}"
    )
    _echo(f"read {len(manifest['inputs'])} captures")
    for table in manifest["tables"]:
        _echo(
            f"{table['dataset']}.{table['table']}: {table['rows']} rows, "
            f"{table['bytes']} bytes"
        )
    for dataset, judged in sorted(manifest["quality"].items()):
        state = "held" if judged.get("held") else "passed"
        _echo(
            f"{dataset}: {judged['tests']} tests, {len(judged['findings'])} found "
            f"something, {state}"
        )


def build_read(
    which: Annotated[
        str,
        typer.Argument(help="The build, by its id, or current for each dataset's own."),
    ],
    dataset: Annotated[str, typer.Argument(help="The dataset, such as catalog.")],
    table: Annotated[str, typer.Argument(help="The table in it, such as items.")],
    limit: Annotated[
        int, typer.Option("--limit", min=0, help="The most rows to print.")
    ] = SHOWN,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Show one table of a build: its file, columns, and first rows in key order."""
    from riffle import build

    path = build.where(which, dataset, table, root=data_dir)
    held = build.read(which, dataset, table, root=data_dir)
    rows = held.slice(0, limit).to_pylist()
    if json_:
        document(
            {
                "path": path,
                "rows": held.num_rows,
                "columns": held.column_names,
                "first": rows,
            }
        )
        return
    _echo(f"{path}: {held.num_rows} rows")
    _echo("\t".join(held.column_names))
    for row in rows:
        _echo("\t".join("" if value is None else str(value) for value in row.values()))


def build_contracts(
    check: Annotated[
        bool,
        typer.Option(
            "--check",
            help="Change nothing; exit 3 when a file differs from the project.",
        ),
    ] = False,
) -> None:
    """Write each released table's schema file from the dbt project.

    The files go in the checkout's contracts folder.
    """
    from riffle import build
    from riffle.common import files

    released = build.declared().released()
    if not check:
        written = build.contracts.write(released)
        _echo(
            f"wrote {len(written)} schemas in "
            f"{files.CONTRACTS / build.contracts.TABLES}"
        )
        return
    drift = build.contracts.drift(released)
    for each in drift:
        _echo(each)
    if drift:
        _echo(
            "the schema files are not what the project declares; riffle build "
            "contracts writes them"
        )
        raise typer.Exit(FOUND)
    _echo(f"{len(released)} schemas are what the project declares")


def _todays(cat: Catalog, formats: set[str]) -> dict[str, dict[str, str]]:
    """Return today's status for every card and format, by the card's oracle id.

    The formats asked about are the built table's and every one today's catalog has a
    status in, so a format either side lacks shows. A card or a format today's
    ``status`` does not know is left out.
    """
    from riffle.analysis import legality
    from riffle.build import UNKNOWN
    from riffle.db import ids
    from riffle.ingest.remote.scryfall_catalog import GAME
    from riffle.store.postgres import PostgresCatalog

    if not isinstance(cat, PostgresCatalog):
        fail(
            "today's catalog cannot list its cards, so there is nothing to compare with"
        )
    listed = cat.conn.execute(_CARDS, {"game": GAME, "source": ids.CREATORS[GAME].card})
    # A result has keys(), so dict() would read it as a mapping of its columns.
    cards: dict[str, str] = {external_id: card_id for external_id, card_id in listed}  # noqa: C416
    known = cat.rules(list(cards.values()))
    asked = sorted(
        formats | {fmt for rules in known.values() for fmt in rules.legalities}
    )
    today = {}
    for oracle, card in cards.items():
        if card in known:
            said = {fmt: legality.status(card, fmt, cat) for fmt in asked}
            today[oracle] = {
                fmt: status for fmt, status in said.items() if status != UNKNOWN
            }
    return today


def _key(
    path: Path, which: str, cat: Catalog, data_dir: Path | None
) -> list[dict[str, str]]:
    """Ask both systems each question of an answer key.

    Return every answer with what each system said.
    """
    from riffle import build
    from riffle.analysis import legality

    checked = []
    for answer in build.answers(path):
        card = cat.resolve(answer.card)
        today = legality.status(card, answer.format, cat) if card else build.UNKNOWN
        built = build.status(answer.card, answer.format, which, root=data_dir)
        checked.append(
            {
                "card": answer.card,
                "format": answer.format,
                "status": answer.status,
                "today": today,
                "built": built,
            }
        )
    return checked


def build_compare(
    key: Annotated[
        Path | None,
        typer.Option(
            "--key",
            help="An answer key to check in both systems.",
            exists=True,
            dir_okay=False,
        ),
    ] = None,
    which: Annotated[
        str, typer.Option("--build", help="The build to compare; the current one.")
    ] = "current",
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Compare a build's legality table with today's answer for every card and format.

    Exits 3 unless nothing is missing, extra, or changed, and every answer in the key is
    right in both.
    """
    from riffle import build

    with _catalog() as cat:
        built = build.statuses(which, root=data_dir)
        named = (
            build.current(CATALOG, root=data_dir) if which == build.CURRENT else which
        )
        manifest = build.manifest(named or which, root=data_dir)
        formats = {fmt for said in built.values() for fmt in said}
        found = build.compare(built, _todays(cat, formats))
        answers = _key(key, which, cat, data_dir) if key else []
        loaded = cat.prices_day()
    wrong = [
        each for each in answers if not each["status"] == each["today"] == each["built"]
    ]
    counts = {
        "missing cards": found.missing_cards,
        "missing formats": found.missing_formats,
        "extra cards": found.extra_cards,
        "extra formats": found.extra_formats,
        "changed": found.changed,
    }
    if json_:
        document(
            {
                "build": manifest["build_id"],
                "inputs": manifest["inputs"],
                "today": None if loaded is None else loaded.isoformat(),
                "compared": found.compared,
                **{name.replace(" ", "_"): rows for name, rows in counts.items()},
                "answers": answers,
                "ok": found.ok and not wrong,
            }
        )
    else:
        _echo(f"build {manifest['build_id']}")
        for each in manifest["inputs"]:
            _echo(
                f"read {each['source']} {each['feed']} made {each['stamp']}, sha256 "
                f"{each['sha256']}"
            )
        _echo(f"today's catalog holds the file of {loaded or 'no day'}")
        _echo(f"compared {found.compared} statuses")
        for name, rows in counts.items():
            _echo(f"{name}: {len(rows)}")
            for row in rows[:SHOWN]:
                _echo("  " + (row if isinstance(row, str) else " ".join(row)))
        if key:
            _echo(
                f"answer key: {len(answers) - len(wrong)} of {len(answers)} right in "
                "both"
            )
            for each in wrong:
                _echo(
                    f"  {each['card']} in {each['format']}: the key says "
                    f"{each['status']}, today {each['today']}, the table "
                    f"{each['built']}"
                )
    if not found.ok or wrong:
        raise typer.Exit(FOUND)
