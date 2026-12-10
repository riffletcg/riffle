"""riffle release: stage a build's dataset; check, publish, read, and withdraw it.

The group also rehearses a deposit.

Publishing and withdrawing read where to publish from the ``[release]`` table of the
config file:

    [release]
    public = "r2:riffle-data"
        the public bucket, as an rclone remote, or a folder
    private = "r2:riffle-private"
        the private channel's bucket
    zenodo = "https://zenodo.org/api"
        where deposits go; "stand-in" keeps them on this machine
    signer = "workflow"
        the release workflow signs; "stand-in" signs for a rehearsal on one machine;
        "cosign" signs where it runs
    staging = "r2:riffle-staging"
        where the release workflow reads what it signs
    url = "https://data.riffle.gg"
        where the public bucket is read from

    [release.rehearsal]
        the same keys, for ``rehearse --sandbox``;
    zenodo = "https://sandbox.zenodo.org/api"
        Zenodo's sandbox when not named

The Zenodo token is read from ``$RIFFLE_ZENODO_TOKEN``, or from ``zenodo`` in the
systemd credentials folder; nothing else holds it. With ``signer = "workflow"`` the
build machine signs nothing: it starts the release workflow through ``gh`` to sign an
index, and publishes a release only once the workflow's signatures of it are in its
folder.
"""

import os
import tempfile
from collections.abc import Callable, Iterable, Mapping
from dataclasses import asdict
from pathlib import Path
from typing import TYPE_CHECKING, Annotated, Any

import typer

from riffle.cli._contract import (
    FOUND,
    Build,
    DataDir,
    Found,
    Json,
    _echo,
    document,
    group,
)
from riffle.common import files, installed, times

if TYPE_CHECKING:
    from riffle.captures.log import Attempt
    from riffle.releases.channels import Channel
    from riffle.releases.publishing import Publisher
    from riffle.releases.staging import Staged

app = group(
    "Releases: stage, check, publish, read, withdraw, list, rehearse, and publish one "
    "made outside the build."
)

TOKEN = "RIFFLE_ZENODO_TOKEN"  # noqa: S105
STAND_IN = "stand-in"
Dataset = Annotated[str, typer.Argument(help="The dataset, such as catalog.")]
Named = Annotated[
    str,
    typer.Argument(
        help="The staged release, as catalog/0.20261202.0, or "
        "private/catalog/0.20261202.0."
    ),
]


def _settings(part: str | None = None) -> dict[str, Any]:
    """Return the config file's ``[release]`` table, or one table under it.

    Raises:
        Found: The config file cannot be read, or the table is not a table.
    """
    from riffle import config

    try:
        release = config.section("release")
    except config.BadConfig as e:
        raise Found(str(e)) from e
    return dict(release.get(part, {})) if part else release


def _token() -> str:
    named = os.environ.get(TOKEN)
    if named:
        return named
    folder = os.environ.get("CREDENTIALS_DIRECTORY")
    found = Path(folder) / "zenodo" if folder else None
    if found is None or not found.is_file():
        raise Found(
            f"no Zenodo token: set {TOKEN}, or give the unit a credential named zenodo"
        )
    return found.read_text().strip()


def _publisher(
    settings: Mapping[str, Any], scratch: Path, root: Path | None
) -> "Publisher":
    """Build what publishes from settings: the buckets, the signer, and Zenodo."""
    from riffle.releases import channels, signing
    from riffle.releases.publishing import Publisher
    from riffle.releases.zenodo import StandIn, Zenodo

    missing = [key for key in ("public", "private") if key not in settings]
    if missing:
        raise Found(
            f"the config's [release] table does not name {' or '.join(missing)}"
        )

    def bucket(value: str, rules: dict[str, int]) -> "Channel":
        if value.startswith(("/", "~", ".")):
            return channels.Folder(Path(value).expanduser(), rules)
        return channels.Rclone(value)

    signer: Any = signing.Cosign()
    verifier: Any = signer
    if settings.get("signer") == STAND_IN:
        signer = verifier = signing.StandIn(signing.TRUST["latest"])
    elif settings.get("signer") == "workflow":
        if "staging" not in settings:
            raise Found(
                'signer = "workflow" needs the staging bucket: name it as staging in '
                "[release]"
            )
        signer = signing.Workflow(bucket(settings["staging"], {}))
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
        verifier=verifier,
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


def _attempts(root: Path | None) -> Callable[[str], Iterable["Attempt"]]:
    from riffle.captures import reading

    return lambda source: reading.attempts(source, root=root)


def release_stage(
    dataset: Dataset,
    which: Build = "current",
    deposit: Annotated[
        bool,
        typer.Option(
            "--deposit", help="Stage a deposit: reserve its DOI at Zenodo first."
        ),
    ] = False,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Stage a dataset of a build as a release.

    The release is gated, described, versioned, and checksummed.

    Exits 3 when the rights gate refused a table, naming the sources whose terms do not
    allow it.
    """
    from riffle.releases import staging

    zenodo = (
        _publisher(_settings(), files.layout(data_dir).releases, data_dir).zenodo
        if deposit
        else None
    )
    if deposit and zenodo is None:
        raise Found("a deposit needs Zenodo; name it in the config's [release] table")
    made = staging.stage(
        which, dataset, attempts=_attempts(data_dir), deposit=zenodo, root=data_dir
    )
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
            _echo(
                "there is no register: every table that needs a source's permission is "
                "refused"
            )
        for table, why in sorted(made.refused.items()):
            _echo(f"refused {table}: {why}")
        if made.left_out:
            _echo(f"left out {len(made.left_out)} tables fed by a source kept internal")
        for each in made.staged:
            _echo(
                f"staged {each.dataset} {each.version} on {each.channel} at {each.path}"
            )
    if made.refused:
        raise typer.Exit(FOUND)


def _named(named: str) -> tuple[str, str, str]:
    """Read a release's name.

    Examples are catalog/0.20261202.0 and private/catalog/0.20261202.0.

    Returns:
        Its dataset, its version, and the channel whose bucket holds it.
    """
    from riffle.releases import staging

    dataset, _, version = named.rpartition("/")
    private = f"{staging.PRIVATE_CHANNEL}/"
    channel = staging.PRIVATE_CHANNEL if dataset.startswith(private) else "latest"
    return dataset.removeprefix(private), version, channel


def _staged(named: str, root: Path | None) -> "Staged":
    from riffle.releases import publishing, staging

    dataset, version, channel = _named(named)
    return publishing.loaded(staging.home(dataset, channel, root) / version)


def release_check(named: Named, json_: Json = False, data_dir: DataDir = None) -> None:
    """Check a staged release before publishing: its checksums, rights, and size.

    Also check that it holds no picture.

    Exits 3 when anything does not hold, naming each problem.
    """
    from riffle.releases import checking

    staged = _staged(named, data_dir)
    found = checking.check(staged.path, root=data_dir)
    if json_:
        document({"passed": not found, "problems": found})
    elif found:
        for each in found:
            _echo(each)
    else:
        _echo(f"{staged.dataset} {staged.version} passes the release check")
    if found:
        raise typer.Exit(FOUND)


def release_publish(
    named: Named, json_: Json = False, data_dir: DataDir = None
) -> None:
    """Publish a staged release.

    Check and sign it, deposit it if need be, upload it, and list it last.
    """
    from riffle.releases import publishing

    found = publishing.publish(
        _staged(named, data_dir),
        _publisher(_settings(), files.layout(data_dir).releases, data_dir),
        root=data_dir,
    )
    if json_:
        document(found)
    else:
        doi = f", DOI {found.doi}" if found.doi else ""
        where = f"{found.dataset} {found.version} on {found.channel} at {found.path}"
        _echo(f"published {where}{doi}; index serial {found.serial}")


def release_external(
    path: Annotated[
        Path,
        typer.Argument(
            help="The folder of a release made outside the build, such as the engine's."
        ),
    ],
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Stage and publish a release made outside the build.

    It is checked against the release it was built from.
    """
    from riffle.releases import publishing

    found = publishing.publish_external(
        path,
        _publisher(_settings(), files.layout(data_dir).releases, data_dir),
        root=data_dir,
    )
    if json_:
        document(found)
    else:
        _echo(
            f"published {found.dataset} {found.version} on {found.channel} at "
            f"{found.path}"
        )


def release_read(
    where: Annotated[
        str, typer.Argument(help="A release's folder, or its address on a bucket.")
    ],
    stand_in: Annotated[
        bool,
        typer.Option(
            "--stand-in",
            help="Check signatures made by the stand-in signer of a rehearsal.",
        ),
    ] = False,
    json_: Json = False,
) -> None:
    """Verify a release: its index, signatures, manifest, and every file's digest.

    This runs without pyarrow.

    Exits 3 when anything does not verify, and says update_required when the release is
    of a contract newer than this reader.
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
                "ref": found.ref,
            }
        )
        return
    manifest = found.manifest
    _echo(
        f"{manifest['dataset']} {manifest['version']} on {manifest['channel']}: "
        "verified"
    )
    _echo(f"{len(found.files)} files match their digests, in the {found.layout} layout")
    for name, at in sorted(found.signed.items()):
        _echo(f"{name} signed at {at}")
    if found.ref:
        _echo(f"signed by the release workflow run from {found.ref}")
    if manifest.get("doi"):
        _echo(f"DOI {manifest['doi']}")
    if found.index is not None:
        _echo("listed in the bucket's signed index")


def release_withdraw(
    named: Annotated[
        str,
        typer.Argument(
            help="The published version, as catalog/0.20261202.0, or "
            "private/catalog/0.20261202.0."
        ),
    ],
    reason: Annotated[
        str, typer.Option("--reason", help="Why, as every reader is told.")
    ],
    successor: Annotated[
        str | None,
        typer.Option("--successor", help="The version a reader should read instead."),
    ] = None,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Withdraw a published version by marking it in the bucket's signed index.

    The index keeps the record for good.

    Its files stay where they are, and every reader refuses it with the reason and the
    successor. Readers trust only the release workflow's signature, so a real withdrawal
    runs there, as a publish does.
    """
    from riffle.releases import publishing

    dataset, version, channel = _named(named)
    serial = publishing.withdraw(
        dataset,
        version,
        _publisher(
            _settings() | {"zenodo": None}, files.layout(data_dir).releases, data_dir
        ),
        reason=reason,
        successor=successor,
        channel=channel,
    )
    if json_:
        document(
            {
                "dataset": dataset,
                "version": version,
                "channel": channel,
                "serial": serial,
            }
        )
    else:
        _echo(f"withdrew {dataset} {version} on {channel}; index serial {serial}")


def release_list(json_: Json = False, data_dir: DataDir = None) -> None:
    """List the staged releases, oldest first, with each one's channel and DOI."""
    from riffle.releases import versions

    held = []
    base = files.layout(data_dir).releases
    for path in sorted(base.glob("**/manifest.json")) if base.is_dir() else ():
        if (
            versions.FORM.fullmatch(path.parent.name)
            and ".partial" not in str(path)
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
            help="Use the config's [release.rehearsal] table: Zenodo's sandbox and a "
            "test bucket.",
        ),
    ] = False,
    json_: Json = False,
    data_dir: DataDir = None,
) -> None:
    """Rehearse the deposit sequence: once whole, and once failing after each step.

    Runs on this machine's stand-ins unless --sandbox is given. Writes a run record.
    Exits 3 when anything that must hold did not.
    """
    from riffle import build, curation
    from riffle.analysis import run_record
    from riffle.releases import reading, rehearsal, staging, zenodo

    started = times.now()
    named = build.current(dataset, root=data_dir) if which == "current" else which
    if named is None:
        raise staging.Refused(f"no build holds {dataset}")
    scratch = Path(
        tempfile.mkdtemp(
            prefix="rehearsal-",
            dir=_ready(files.layout(data_dir).releases / ".rehearsal"),
        )
    )
    (scratch / "data" / "builds").mkdir(parents=True)
    (scratch / "data" / "builds" / named).symlink_to(
        files.layout(data_dir).builds / named
    )
    settings = (
        {"zenodo": zenodo.SANDBOX} | _settings("rehearsal")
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

    def stage() -> "Staged":
        made = staging.stage(
            named,
            dataset,
            attempts=_attempts(data_dir),
            deposit=publisher.zenodo,
            root=scratch / "data",
            register=register,
        )
        return next(each for each in made.staged if each.channel == "deposit")

    def reader(path: str) -> reading.Release:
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
        description="The deposit sequence, once whole and once with a failure after "
        "each step, against "
        + (
            "Zenodo's sandbox and a test bucket"
            if sandbox
            else "stand-ins on one machine"
        ),
        license="https://creativecommons.org/licenses/by/4.0/",
        software=run_record.Software("riffle", installed.version()),
        started=started,
        ended=times.now(),
        platform=run_record.this_platform(),
        parameters={
            "dataset": dataset,
            "build": named,
            "sandbox": sandbox,
            "passed": passed,
        },
        error="" if passed else "a check did not hold",
    )
    run = run_record.write(record, outputs, root=data_dir)
    if json_:
        document({"passed": passed, "run": run, "runs": report})
    else:
        for each in runs:
            where = f"after {each.fail_after}" if each.fail_after else "none"
            state = (
                "held"
                if each.passed
                else "; ".join(each.after_failure + each.after_recovery)
            )
            _echo(
                f"failure {where}: staged {each.version}, recovered "
                f"{each.recovered or each.version}: {state}"
            )
        _echo(f"run record {run}")
    if not passed:
        raise typer.Exit(FOUND)


def _ready(folder: Path) -> Path:
    folder.mkdir(parents=True, exist_ok=True)
    return folder


app.command("stage")(release_stage)
app.command("check")(release_check)
app.command("publish")(release_publish)
app.command("external")(release_external)
app.command("read")(release_read)
app.command("withdraw")(release_withdraw)
app.command("list")(release_list)
app.command("rehearse")(release_rehearse)
