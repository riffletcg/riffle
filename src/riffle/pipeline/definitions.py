"""The orchestrator's definitions: what it runs on reef, in what order, and when.

Each asset is one task of ``tasks``, run through ``tasks.run`` so its run is in the job
log. The order is the data's: new captures are parsed, the public datasets are built
from the parsed forms, and the private build, the copy to the Mac, the picture fetch,
and the verification read the build; the recognition index reads the pictures. A sensor
watches the capture index journals and parses what is new; the build runs daily and the
verification weekly.

``Place`` says where the data directory is and where the Mac's copy goes. Unset, the
data directory is the one in use, and no copy is made.
"""

import os
from pathlib import Path

import dagster as dg

from riffle.common import files
from riffle.pipeline import tasks

GROUP = "riffle"
SYNC = "sync"
"""The task that copies the public datasets to the Mac."""
SYNC_TARGET = "RIFFLE_SYNC_TARGET"
"""The variable that names the Mac's ``builds`` folder, as rsync's ``host:path``."""


class Place(dg.ConfigurableResource["Place"]):
    """Where the data is, and where its public datasets are copied to."""

    data_dir: str = ""
    mac: str = ""

    @property
    def root(self) -> Path | None:
        """Return the data directory; None for the one in use."""
        return Path(self.data_dir) if self.data_dir else None


def _asset(name: str, task: str, *deps: dg.AssetsDefinition) -> dg.AssetsDefinition:
    """Define the asset that runs one task once the assets it depends on are made.

    The copy to the Mac is given where the copy goes; no other task is given anything.
    """

    @dg.asset(
        name=name, group_name=GROUP, deps=list(deps), description=tasks.TASKS[task].does
    )
    def made(place: Place) -> dg.MaterializeResult[None]:
        said = tasks.run(task, *((place.mac,) if task == SYNC else ()), root=place.root)
        return dg.MaterializeResult(metadata={"said": said})

    return made


parsed = _asset("parsed", "parse")
public_build = _asset("public_build", "build", parsed)
private_build = _asset("private_build", "build-private", public_build)
verification = _asset("verification", "verify-build", public_build)
mac_copy = _asset("mac_copy", SYNC, public_build)
picture_cache = _asset("picture_cache", "pictures", public_build)
recognition_index = _asset("recognition_index", "recognition-index", picture_cache)
ASSET_OF = {
    "parse": parsed,
    "build": public_build,
    "build-private": private_build,
    "verify-build": verification,
    SYNC: mac_copy,
    "pictures": picture_cache,
    "recognition-index": recognition_index,
}
"""The asset that runs each task."""
ASSETS = tuple(ASSET_OF.values())

parse_job = dg.define_asset_job("parse", selection=dg.AssetSelection.assets(parsed))
daily_job = dg.define_asset_job(
    "daily",
    selection=dg.AssetSelection.assets(
        parsed, public_build, private_build, mac_copy, picture_cache, recognition_index
    ),
)
verify_job = dg.define_asset_job(
    "verify", selection=dg.AssetSelection.assets(verification)
)

daily = dg.ScheduleDefinition(
    job=daily_job, cron_schedule="0 4 * * *", execution_timezone="UTC"
)
weekly = dg.ScheduleDefinition(
    job=verify_job, cron_schedule="0 6 * * 0", execution_timezone="UTC"
)


def newest_journal(root: Path | None = None) -> float:
    """Return when a capture index journal was last written; zero when there is none."""
    layout = files.layout(root)
    stores = (layout.captures, layout.captures_private, layout.captures_owner)
    return max(
        (
            path.stat().st_mtime
            for store in stores
            for path in store.glob("index/*/*/*.journal")
        ),
        default=0,
    )


@dg.sensor(job=parse_job, minimum_interval_seconds=60)
def new_captures(
    context: dg.SensorEvaluationContext, place: Place
) -> dg.SensorResult | dg.SkipReason:
    """Parse new captures when an index journal was written to since the last look."""
    newest = newest_journal(place.root)
    if newest <= float(context.cursor or 0):
        return dg.SkipReason("no capture is new")
    return dg.SensorResult(
        run_requests=[dg.RunRequest(run_key=repr(newest))], cursor=repr(newest)
    )


defs = dg.Definitions(
    assets=list(ASSETS),
    jobs=[parse_job, daily_job, verify_job],
    schedules=[daily, weekly],
    sensors=[new_captures],
    resources={
        "place": Place(
            data_dir=os.environ.get(files.DATA_ENV, ""),
            mac=os.environ.get(SYNC_TARGET, ""),
        )
    },
)
