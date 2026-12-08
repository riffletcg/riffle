import functools
import json
import re
import shutil
import subprocess
import sys
import threading
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import pytest

from riffle.common import hashing
from riffle.releases import publishing, reading
from riffle.releases.signing import WORKFLOW
from tests.unit.releases.support import TRUST, certified

READ = """
import json, sys
from datetime import datetime
from pathlib import Path
sys.modules.update(dict.fromkeys(("pyarrow", "duckdb", "dbt", "riffle.build"), None))
from riffle.releases import read
from riffle.releases.signing import StandIn, Identity, WORKFLOW
verifier = StandIn(Identity(WORKFLOW))
found = read(
    sys.argv[1],
    verifier=verifier,
    seen=Path(sys.argv[2]),
    now=datetime.fromisoformat(sys.argv[3]),
)
held = ("pyarrow", "duckdb", "riffle.build", "riffle.releases.staging")
loaded = sorted(
    name
    for name, module in sys.modules.items()
    if name.startswith(held) and module is not None
)
print(
    json.dumps(
        {
            "version": found.manifest["version"],
            "files": len(found.files),
            "loaded": loaded,
        }
    )
)
"""


@pytest.fixture
def published(at):
    (staged,) = at.stage(at.first).staged
    return publishing.publish(staged, at.publisher)


def test_a_release_is_read_and_verified_with_pyarrow_kept_out(at, published):
    done = subprocess.run(
        [
            sys.executable,
            "-c",
            READ,
            str(at.public / published.path),
            str(at.root / "seen.json"),
            at.clock().isoformat(),
        ],
        capture_output=True,
        text=True,
        check=False,
    )

    assert done.returncode == 0, done.stderr
    said = json.loads(done.stdout)
    assert (
        said["version"] == "0.20261201.0"
        and said["files"] > 100
        and said["loaded"] == []
    )


def test_a_release_is_read_and_verified_from_its_address(at, published):
    handler = functools.partial(SimpleHTTPRequestHandler, directory=str(at.public))
    server = ThreadingHTTPServer(("127.0.0.1", 0), handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        address = f"http://127.0.0.1:{server.server_port}/{published.path}"
        found = reading.read(
            address,
            verifier=at.publisher.verifier,
            trust=TRUST,
            seen=at.root / "seen.json",
            now=at.clock(),
        )
    finally:
        server.shutdown()

    assert found.index["manifest_url"] == f"{published.path}manifest.json"


def test_an_address_that_is_not_a_release_s_place_in_a_bucket_is_refused(
    at, published, tmp_path
):
    handler = functools.partial(
        SimpleHTTPRequestHandler, directory=str(at.public / published.path)
    )
    server = ThreadingHTTPServer(("127.0.0.1", 0), handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        with pytest.raises(reading.Failed, match="index cannot be checked"):
            reading.read(
                f"http://127.0.0.1:{server.server_port}/",
                verifier=at.publisher.verifier,
                trust=TRUST,
                seen=tmp_path / "seen.json",
            )
    finally:
        server.shutdown()


def test_a_staged_release_that_is_not_yet_signed_does_not_verify(at):
    (staged,) = at.stage(at.first).staged

    with pytest.raises(reading.Failed, match="is not signed"):
        reading.read(staged.path, verifier=at.publisher.verifier, trust=TRUST)


class Answering(SimpleHTTPRequestHandler):
    """A server that answers with the status a request's path names, such as /451/…."""

    def do_GET(self) -> None:
        status = int(self.path.split("/")[1])
        self.send_response(status)
        self.end_headers()
        self.wfile.write(b"taken down at a source's request")

    def log_message(self, *_v) -> None:
        pass


@pytest.mark.parametrize(
    ("status", "said"),
    [(451, "is withdrawn: taken down at a source's request"), (500, "answered 500")],
)
def test_an_address_that_answers_withdrawn_or_an_error_is_refused_with_what_it_said(
    status, said
):
    server = ThreadingHTTPServer(("127.0.0.1", 0), Answering)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        with pytest.raises(reading.Failed, match=said):
            reading.read(
                f"http://127.0.0.1:{server.server_port}/{status}/latest/catalog/0.20261201.0/"
            )
    finally:
        server.shutdown()


def test_an_address_nobody_answers_at_is_refused():
    server = ThreadingHTTPServer(("127.0.0.1", 0), Answering)
    port = server.server_port
    server.server_close()

    with pytest.raises(reading.Failed, match="could not be reached"):
        reading.read(f"http://127.0.0.1:{port}/latest/catalog/0.20261201.0/")


def copied(at, published) -> Path:
    """Copy a published release out of its bucket, so a test can damage it."""
    copy = at.root / "copy"
    shutil.copytree(at.public / published.path, copy)
    return copy


def summed(folder: Path) -> None:
    """Write SHA256SUMS again over every file but itself and the signatures."""
    listed = sorted(
        each.relative_to(folder).as_posix()
        for each in folder.rglob("*")
        if each.is_file()
        and each.name != "SHA256SUMS"
        and not each.name.endswith(".sigstore.json")
    )
    (folder / "SHA256SUMS").write_text(
        "".join(f"{hashing.sha256(folder / each)}  {each}\n" for each in listed)
    )


def damaged(folder: Path, name: str, change) -> None:
    held = json.loads((folder / name).read_text())
    change(held)
    (folder / name).write_text(json.dumps(held))


@pytest.mark.parametrize(
    ("damage", "said"),
    [
        (
            lambda folder: (folder / "manifest.json").write_text("{"),
            "manifest.json is not JSON",
        ),
        (
            lambda folder: (folder / "SHA256SUMS").write_text("not a digest\n"),
            "not a digest and a path",
        ),
        (lambda folder: (folder / "SHA256SUMS").unlink(), "SHA256SUMS is missing"),
        (
            lambda folder: damaged(
                folder, "manifest.json", lambda held: held.pop("tables")
            ),
            "does not meet its contract",
        ),
        (
            lambda folder: (folder / "manifest.json").write_text(
                json.dumps(json.loads((folder / "manifest.json").read_text()), indent=2)
            ),
            "SHA256SUMS does not list this manifest",
        ),
        (
            lambda folder: (
                damaged(
                    folder,
                    "manifest.json",
                    lambda held: held["tables"][0].update(sha256="0" * 64),
                ),
                summed(folder),
            ),
            "the manifest and SHA256SUMS disagree about",
        ),
        (lambda folder: (folder / "sets.parquet").unlink(), "sets.parquet is missing"),
        (
            lambda folder: (folder / "provenance.intoto.json.sigstore.json").unlink(),
            "provenance.intoto.json is not signed",
        ),
        (
            lambda folder: shutil.copy(
                folder / "SHA256SUMS.sigstore.json",
                folder / "provenance.intoto.json.sigstore.json",
            ),
            "provenance.intoto.json's signature does not hold",
        ),
    ],
)
def test_a_release_whose_manifest_or_checksums_do_not_hold_is_refused(
    at, published, damage, said
):
    copy = copied(at, published)
    damage(copy)

    with pytest.raises(reading.Failed, match=said):
        reading.read(
            copy,
            verifier=at.publisher.verifier,
            trust=TRUST,
            seen=at.root / "seen.json",
        )


def resigned(at, change) -> None:
    """Change the bucket's index and sign it again, as a careless publisher would."""
    damaged(at.public, "index.json", change)
    (at.public / "index.json.sigstore.json").write_bytes(
        at.publisher.signer.sign(at.public / "index.json")
    )


@pytest.mark.parametrize(
    ("change", "said", "error"),
    [
        (
            lambda held: held.update(index_version="2.0.0"),
            "the index is of contract 2.0.0",
            reading.UpdateRequired,
        ),
        (
            lambda held: held.update(serial=0),
            "the index does not meet its contract",
            reading.Failed,
        ),
        (
            lambda held: held["datasets"].clear(),
            "the index does not list catalog 0.20261201.0",
            reading.Failed,
        ),
        (
            lambda held: held["datasets"]["catalog"][0].update(
                manifest_sha256="0" * 64
            ),
            "the index names another manifest",
            reading.Failed,
        ),
    ],
)
def test_an_index_that_does_not_hold_is_refused(at, published, change, said, error):
    resigned(at, change)

    with pytest.raises(error, match=said):
        reading.read(
            at.public / published.path,
            verifier=at.publisher.verifier,
            trust=TRUST,
            seen=at.root / "seen.json",
            now=at.clock(),
        )


def test_an_index_with_no_signature_beside_it_is_refused(at, published):
    (at.public / "index.json.sigstore.json").unlink()

    with pytest.raises(reading.Failed, match=re.escape("index.json is not signed")):
        reading.read(
            at.public / published.path,
            verifier=at.publisher.verifier,
            trust=TRUST,
            now=at.clock(),
        )


def test_the_reader_says_which_ref_the_release_workflow_signed_the_manifest_at(
    at, published
):
    copy = copied(at, published)
    bundle = copy / "manifest.json.sigstore.json"
    held = json.loads(bundle.read_text()) | json.loads(
        certified(f"{WORKFLOW}@refs/tags/v0.4.0")
    )
    bundle.write_text(json.dumps(held))

    found = reading.read(
        copy, verifier=at.publisher.verifier, trust=TRUST, seen=at.root / "seen.json"
    )

    assert found.ref == "refs/tags/v0.4.0"
