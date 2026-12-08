"""Register command groups for the riffle executable."""

from riffle.cli import (
    analysis,
    build,
    captures,
    check,
    cutover,
    db,
    decks,
    ingest,
    jobs,
    lists,
    mtgo,
    notes,
    prices,
    release,
    schedule,
    sync,
)
from riffle.cli._contract import Executable, group

app = group(
    "Collect trading card game data, build it into tables, and read your collection, "
    "decks, and prices.\n\nThe platform's commands (captures, build, jobs, lists, "
    "analysis, notes, release) replace the earlier system's (sync, watch, schedule, "
    "status, mtgo, the deck commands, export) one source and one reader at a time: "
    "riffle cutover status says what has moved.",
    cls=Executable,
)

ingest_app = group(
    "Load card data, prices, and your collection exports, as the earlier system does."
)
meta_app = group(
    "Read the MTGO metagame the trickle keeps: league 5-0s, challenges, and showcases."
)
mtgo_app = group(
    "Collect MTGO decklists from mtgo.com a few pages at a time, as the earlier system "
    "does."
)
prices_app = group("Read card prices from the days the store keeps.")
schedule_app = group(
    "Install and show the earlier system's scheduled jobs; riffle jobs install "
    "replaces them.",
    no_args_is_help=False,
    cls=schedule.Scheduled,
)
db_app = group("Start, migrate, check, back up, and restore the Postgres database.")
build_app = group(
    "Build tables from the captures, check a build, and read what it made."
)
captures_app = group(
    "Collect sources, and read, check, and bring in what the capture store keeps."
)
notes_app = group("Write the owner's lists, their cards, and their formats as notes.")

app.add_typer(ingest_app, name="ingest")
app.add_typer(meta_app, name="meta")
app.add_typer(mtgo_app, name="mtgo")
app.add_typer(prices_app, name="prices")
app.add_typer(schedule_app, name="schedule")
app.add_typer(db_app, name="db")
app.add_typer(build_app, name="build")
app.add_typer(captures_app, name="captures")
app.add_typer(jobs.app, name="jobs")
app.add_typer(release.app, name="release")
app.add_typer(analysis.app, name="analysis")
app.add_typer(lists.app, name="lists")
app.add_typer(notes_app, name="notes")
app.add_typer(cutover.app, name="cutover")

app.command()(ingest.init)
app.command("watch")(ingest.watch_cmd)
app.command()(decks.legal)
app.command()(decks.decks)
app.command()(decks.own)
app.command()(decks.price)
app.command()(decks.compare)
app.command()(decks.similar)
app.command("export")(decks.export_deck)
app.command("card")(decks.card_cmd)
app.command("sync")(sync.sync_cmd)
app.command("status")(check.status_cmd)
app.command("check")(check.check_cmd)

ingest_app.command("scryfall")(ingest.ingest_scryfall)
ingest_app.command("manabox")(ingest.ingest_manabox)
ingest_app.command("arena")(ingest.ingest_arena)
ingest_app.command("prices")(prices.ingest_prices)

mtgo_app.command("trickle")(mtgo.mtgo_trickle)
mtgo_app.command("status")(mtgo.mtgo_status)
mtgo_app.command("forget")(mtgo.mtgo_forget)

meta_app.command("cards")(mtgo.meta_cards)
meta_app.command("decks")(mtgo.meta_decks)
meta_app.command("show")(mtgo.meta_show)

prices_app.command("log")(prices.prices_log)

schedule_app.callback(invoke_without_command=True)(schedule.schedule_main)
schedule_app.command("show")(schedule.schedule_show)
schedule_app.command("set")(schedule.schedule_set)
schedule_app.command("remove")(schedule.schedule_remove)
schedule_app.command("trickle")(schedule.schedule_trickle)
schedule_app.command("watch")(schedule.schedule_watch)

db_app.command("up")(db.db_up)
db_app.command("upgrade")(db.db_upgrade)
db_app.command("status")(db.db_status)
db_app.command("backup")(db.db_backup)
db_app.command("restore")(db.db_restore)

build_app.command("parse")(build.build_parse)
build_app.command("run")(build.build_run)
build_app.command("list")(build.build_list)
build_app.command("verify")(build.build_verify)
build_app.command("step")(build.build_step)
build_app.command("manifest")(build.build_manifest)
build_app.command("read")(build.build_read)
build_app.command("contracts")(build.build_contracts)
build_app.command("compare")(build.build_compare)

captures_app.command("collect")(captures.captures_collect)
captures_app.command("list")(captures.captures_list)
captures_app.command("read")(captures.captures_read)
captures_app.command("attempts")(captures.captures_attempts)
captures_app.command("add")(captures.captures_add)
captures_app.command("fsck")(captures.captures_fsck)
captures_app.command("digest")(captures.captures_digest)
captures_app.command("ingest")(captures.captures_ingest)
captures_app.command("migrate")(captures.captures_migrate)
captures_app.command("reconcile")(captures.captures_reconcile)
captures_app.command("sizes")(captures.captures_sizes)

notes_app.command("write")(notes.notes_write)
