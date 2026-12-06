"""riffle release: stage a dataset of a build, publish it, read and verify a release, and rehearse a deposit.

Publishing reads where to publish from the ``[release]`` table of the config file:

    [release]
    public = "r2:riffle-data"                 the public bucket, as an rclone remote, or a folder
    private = "r2:riffle-private"             the private channel's bucket
    zenodo = "https://zenodo.org/api"         where deposits go; "stand-in" keeps them on this machine
    signer = "cosign"                         "stand-in" signs for a rehearsal on one machine
    url = "https://data.riffletcg.gg"         where the public bucket is read from

    [release.rehearsal]                       the same keys, for ``rehearse --sandbox``
    zenodo = "https://sandbox.zenodo.org/api"

The Zenodo token is read from ``$RIFFLE_ZENODO_TOKEN``, or from ``zenodo`` in the systemd
credentials folder; nothing else holds it.
"""

import os
import tempfile
import tomllib
from collections.abc import Mapping
from dataclasses import asdict
from pathlib import Path
from typing import Annotated, Any

import typer

from riffle.cli._common import _echo
from riffle.cli._contract import FOUND, DataDir, Json, document, failing
from riffle.common import files, times

app = typer.Typer(help="Releases: stage, publish, read, and rehearse.", no_args_is_help=True)

TOKEN = "RIFFLE_ZENODO_TOKEN"
STAND_IN = "stand-in"
Dataset = Annotated[str, typer.Argument(help="The dataset, such as catalog.")]
Build = Annotated[
    str, typer.Option("--build", help="The build, by its id; the dataset's current one by default.")
]


def _settings(part: str | None = None) -> dict[str, Any]:
    """Return the ``[release]`` settings of the config file, or one table under it."""
    from riffle.config import config_path

    path = config_path()
    held = tomllib.loads(path.read_text(encoding="utf-8")).get("release", {}) if path.exists() else {}
    return held.get(part, {}) if part else held


def _token() -> str:
    named = os.environ.get(TOKEN)
    if named:
        return named
    folder = os.environ.get("CREDENTIALS_DIRECTORY")
    found = Path(folder) / "zenodo" if folder else None
    if found is None or not found.is_file():
        raise typer.BadParameter(f"no Zenodo token: set {TOKEN}, or give the unit a credential named zenodo")
    return found.read_text().strip()


def _publisher(settings: Mapping[str, Any], scratch: Path, root: Path | None):
    """Build what publishes from settings: the buckets, the signer, and Zenodo."""
    from riffle.releases import channels, signing
    from riffle.releases.publishing import Publisher
    from riffle.releases.zenodo import StandIn, Zenodo

    missing = [key for key in ("public", "private") if key not in settings]
    if missing:
        raise typer.BadParameter(f"the config's [release] table does not name {' or '.join(missing)}")

    def bucket(value: str, rules: dict[str, int]):
        if value.startswith(("/", "~", ".")):
            return channels.Folder(Path(value).expanduser(), rules)
        return channels.Rclone(value)

    signer: Any = signing.Cosign()
    if settings.get("signer") == STAND_IN:
        signer = signing.StandIn(signing.TRUST["latest"])
    zenodo = None
    if settings.get("zenodo") == STAND_IN:
        stand_in = StandIn(scratch / "zenodo")
        zenodo = Zenodo(stand_in.base, stand_in.token, transport=stand_in)
    elif settings.get("zenodo"):
        zenodo = Zenodo(settings["zenodo"], _token())
    return Publisher(
        public=bucket(settings["public"], channels.locks(_datasets(root))),
        private=bucket(settings["private"], {"": 7}),
        signer=signer,
        verifier=signer,
        zenodo=zenodo,
    )


def _datasets(root: Path | None) -> list[str]:
    from riffle import build

    return sorted(
        {
            each["dataset"]
            for name in build.builds(root=root)[-1:]
            for each in build.manifest(name, root=root)["tables"]
        }
    )


def _attempts(root: Path | None):
    from riffle.captures import reading

    return lambda source: reading.attempts(source, root=root)


def release_stage(
    dataset: Dataset,
    which: Build = "current",
    deposit: Annotated[
        bool, typer.Option("--deposit", help="Stage a deposit: reserve its DOI at Zenodo first.")
    ] = False,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Stage a dataset of a build as a release: gated, described, versioned, and checksummed.

    Exits 3 when the rights gate refused a table, naming the sources whose terms do not allow it.
    """
    from riffle.releases import staging

    with failing():
        zenodo = (
            _publisher(_settings(), files.layout(data_dir).releases, data_dir).zenodo if deposit else None
        )
        if deposit and zenodo is None:
            raise staging.Refused("a deposit needs Zenodo; name it in the config's [release] table")
        made = staging.stage(which, dataset, attempts=_attempts(data_dir), deposit=zenodo, root=data_dir)
    if json_:
        document(
            {
                "staged": [asdict(each) for each in made.staged],
                "refused": made.refused,
                "left_out": len(made.left_out),
                "registered": made.registered,
            }
        )
    else:
        if not made.registered:
            _echo("there is no register: every table that needs a source's permission is refused")
        for table, why in sorted(made.refused.items()):
            _echo(f"refused {table}: {why}")
        if made.left_out:
            _echo(f"left out {len(made.left_out)} tables fed by a source kept internal")
        for each in made.staged:
            _echo(f"staged {each.dataset} {each.version} on {each.channel} at {each.path}")
    if made.refused:
        raise typer.Exit(FOUND)


def _staged(named: str, root: Path | None):
    from riffle.releases import publishing, staging

    dataset, _, version = named.rpartition("/")
    channel = staging.PRIVATE_CHANNEL if dataset.startswith(f"{staging.PRIVATE_CHANNEL}/") else "latest"
    path = staging.home(dataset.removeprefix(f"{staging.PRIVATE_CHANNEL}/"), channel, root) / version
    return publishing.loaded(path)


def release_publish(
    named: Annotated[
        str, typer.Argument(help="The staged release, as catalog/0.20261202.0, or private/catalog/….")
    ],
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Publish a staged release: sign it, deposit it if need be, upload it, and list it in the index last."""
    from riffle.releases import publishing

    with failing():
        found = publishing.publish(
            _staged(named, data_dir), _publisher(_settings(), files.layout(data_dir).releases, data_dir)
        )
    if json_:
        document(found)
    else:
        doi = f", DOI {found.doi}" if found.doi else ""
        where = f"{found.dataset} {found.version} on {found.channel} at {found.path}"
        _echo(f"published {where}{doi}; index serial {found.serial}")


def release_external(
    path: Annotated[
        Path, typer.Argument(help="The folder of a release made outside the build, such as the engine's.")
    ],
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Stage and publish a release made outside the build, checked against the release it was built from."""
    from riffle.releases import publishing

    with failing():
        found = publishing.publish_external(
            path, _publisher(_settings(), files.layout(data_dir).releases, data_dir), root=data_dir
        )
    if json_:
        document(found)
    else:
        _echo(f"published {found.dataset} {found.version} on {found.channel} at {found.path}")


def release_read(
    where: Annotated[str, typer.Argument(help="A release's folder, or its address on a bucket.")],
    stand_in: Annotated[
        bool, typer.Option("--stand-in", help="Check signatures made by the stand-in signer of a rehearsal.")
    ] = False,
    json_: Json = False,
) -> None:
    """Verify a release: its index, signatures, manifest, and every file's digest, without pyarrow.

    Exits 3 when anything does not verify, and says update_required when the release is of a
    contract newer than this reader.
    """
    from riffle.releases import reading, signing

    verifier = signing.StandIn(signing.TRUST["latest"]) if stand_in else None
    try:
        found = reading.read(where, verifier=verifier)
    except reading.Failed as e:
        if json_:
            document({"verified": False, "code": e.code, "reason": str(e)})
        else:
            _echo(f"{e.code}: {e}", err=True)
        raise typer.Exit(FOUND) from e
    if json_:
        document(
            {
                "verified": True,
                "manifest": found.manifest,
                "layout": found.layout,
                "index": found.index,
                "signed": found.signed,
            }
        )
        return
    manifest = found.manifest
    _echo(f"{manifest['dataset']} {manifest['version']} on {manifest['channel']}: verified")
    _echo(f"{len(found.files)} files match their digests, in the {found.layout} layout")
    for name, at in sorted(found.signed.items()):
        _echo(f"{name} signed at {at}")
    if manifest.get("doi"):
        _echo(f"DOI {manifest['doi']}")
    if found.index is not None:
        _echo("listed in the bucket's signed index")


def release_list(json_: Json = False, data_dir: DataDir = None) -> None:
    """List the staged releases, oldest first, with each one's channel and DOI."""
    held = []
    base = files.layout(data_dir).releases
    for path in sorted(base.glob("**/manifest.json")) if base.is_dir() else ():
        if (
            ".partial" not in str(path)
            and ".discarded" not in path.parent.name
            and ".rehearsal" not in str(path)
        ):
            manifest = files.read_json(path)
            held.append(
                {
                    "dataset": manifest["dataset"],
                    "version": manifest["version"],
                    "channel": manifest["channel"],
                    "doi": manifest.get("doi"),
                    "path": str(path.parent),
                }
            )
    if json_:
        document({"releases": held})
        return
    for each in held:
        _echo(
            f"{each['dataset']} {each['version']} {each['channel']}"
            + (f" DOI {each['doi']}" if each["doi"] else "")
        )


def release_rehearse(
    dataset: Dataset,
    which: Build = "current",
    sandbox: Annotated[
        bool,
        typer.Option(
            "--sandbox",
            help="Use the config's [release.rehearsal] table: Zenodo's sandbox and a test bucket.",
        ),
    ] = False,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Rehearse the deposit sequence: once whole, and once with a failure after each step.

    Runs on this machine's stand-ins unless --sandbox is given. Writes a run record. Exits 3
    when anything that must hold did not.
    """
    from riffle import build, curation
    from riffle.analysis import run_record
    from riffle.releases import reading, rehearsal, staging

    started = times.now()
    with failing():
        named = build.current(dataset, root=data_dir) if which == "current" else which
        if named is None:
            raise staging.Refused(f"no build holds {dataset}")
        scratch = Path(
            tempfile.mkdtemp(prefix="rehearsal-", dir=_ready(files.layout(data_dir).releases / ".rehearsal"))
        )
        (scratch / "data" / "builds").mkdir(parents=True)
        (scratch / "data" / "builds" / named).symlink_to(files.layout(data_dir).builds / named)
        settings = (
            _settings("rehearsal")
            if sandbox
            else {
                "public": str(scratch / "public"),
                "private": str(scratch / "private"),
                "zenodo": STAND_IN,
                "signer": STAND_IN,
            }
        )
        publisher = _publisher(settings, scratch, data_dir)
        url = settings.get("url") or settings["public"]
        register = curation.register(files.layout(data_dir).private_curation)

        def stage():
            made = staging.stage(
                named,
                dataset,
                attempts=_attempts(data_dir),
                deposit=publisher.zenodo,
                root=scratch / "data",
                register=register,
            )
            return next(each for each in made.staged if each.channel == "deposit")

        def reader(path: str):
            return reading.read(
                f"{url.rstrip('/')}/{path}",
                verifier=publisher.verifier,
                trust=publisher.trust,
                seen=scratch / "seen.json",
            )

        runs = rehearsal.rehearse(stage, publisher, reader)
    outputs = scratch / "outputs"
    outputs.mkdir()
    report = [asdict(run) | {"passed": run.passed} for run in runs]
    files.write_json(outputs / "rehearsal.json", report)
    passed = all(run.passed for run in runs)
    record = run_record.Run(
        name=f"deposit rehearsal of {dataset}",
        description="The deposit sequence, once whole and once with a failure after each step, against "
        + ("Zenodo's sandbox and a test bucket" if sandbox else "stand-ins on one machine"),
        license="https://creativecommons.org/licenses/by/4.0/",
        software=run_record.Software("riffle", _version()),
        started=started,
        ended=times.now(),
        platform=run_record.this_platform(),
        parameters={"dataset": dataset, "build": named, "sandbox": sandbox, "passed": passed},
        error="" if passed else "a check did not hold",
    )
    run = run_record.write(record, outputs, root=data_dir)
    if json_:
        document({"passed": passed, "run": run, "runs": report})
    else:
        for each in runs:
            where = f"after {each.fail_after}" if each.fail_after else "none"
            state = "held" if each.passed else "; ".join(each.after_failure + each.after_recovery)
            _echo(
                f"failure {where}: staged {each.version}, recovered {each.recovered or each.version}: {state}"
            )
        _echo(f"run record {run}")
    if not passed:
        raise typer.Exit(FOUND)


def _ready(folder: Path) -> Path:
    folder.mkdir(parents=True, exist_ok=True)
    return folder


def _version() -> str:
    from importlib import metadata

    return metadata.version("riffle")


app.command("stage")(release_stage)
app.command("publish")(release_publish)
app.command("external")(release_external)
app.command("read")(release_read)
app.command("list")(release_list)
app.command("rehearse")(release_rehearse)
